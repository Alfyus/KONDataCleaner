//! MP3: ID3v2 at the front, APEv2 and ID3v1 at the back. The audio frames
//! in between are copied untouched.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::util::{decode_utf16, human_bytes, latin1};
use crate::{Format, Report, Result};

struct Layout {
    /// First byte of audio.
    start: u64,
    /// One past the last byte of audio.
    end: u64,
    id3v2: Vec<Vec<u8>>,
    id3v1: Option<[u8; 128]>,
    ape: u64,
}

pub fn inspect(path: &Path) -> Result<Report> {
    let layout = layout(path)?;
    let mut report = Report::new(Format::Mp3);

    for tag in &layout.id3v2 {
        read_id3v2(tag, &mut report);
    }
    if let Some(t) = layout.id3v1 {
        let field = |a: usize, b: usize| latin1(&t[a..b]).trim().to_string();
        report.push("author", "Title", field(3, 33), false);
        report.push("author", "Artist", field(33, 63), false);
        report.push("author", "Album", field(63, 93), false);
        report.push("dates", "Year", field(93, 97), true);
        report.push("author", "Comment", field(97, 125), true);
    }
    if layout.ape > 0 {
        report.push("other", "APE tag", human_bytes(layout.ape as usize), true);
    }
    Ok(report)
}

pub fn clean(src: &Path, dst: &Path) -> Result<()> {
    let layout = layout(src)?;
    let mut input = BufReader::new(File::open(src)?);
    input.seek(SeekFrom::Start(layout.start))?;
    let mut out = BufWriter::new(File::create(dst)?);
    io::copy(&mut input.take(layout.end - layout.start), &mut out)?;
    out.flush()?;
    Ok(())
}

fn layout(path: &Path) -> Result<Layout> {
    let mut f = BufReader::new(File::open(path)?);
    let len = fs::metadata(path)?.len();
    let mut l = Layout {
        start: 0,
        end: len,
        id3v2: Vec::new(),
        id3v1: None,
        ape: 0,
    };

    // ID3v2, possibly more than one in a row
    loop {
        let mut h = [0u8; 10];
        f.seek(SeekFrom::Start(l.start))?;
        if f.read_exact(&mut h).is_err() || &h[..3] != b"ID3" {
            break;
        }
        let size = syncsafe(&h[6..10]) as u64;
        let footer = if h[5] & 0x10 != 0 { 10 } else { 0 };
        let total = 10 + size + footer;
        if l.start + total > len {
            break;
        }
        let mut tag = vec![0u8; (10 + size) as usize];
        f.seek(SeekFrom::Start(l.start))?;
        f.read_exact(&mut tag)?;
        l.id3v2.push(tag);
        l.start += total;
    }

    if l.end >= l.start + 128 {
        let mut t = [0u8; 128];
        f.seek(SeekFrom::Start(l.end - 128))?;
        f.read_exact(&mut t)?;
        if &t[..3] == b"TAG" {
            l.id3v1 = Some(t);
            l.end -= 128;
        }
    }

    if l.end >= l.start + 32 {
        let mut foot = [0u8; 32];
        f.seek(SeekFrom::Start(l.end - 32))?;
        f.read_exact(&mut foot)?;
        if &foot[..8] == b"APETAGEX" {
            let size = u32::from_le_bytes(foot[12..16].try_into().unwrap()) as u64;
            let flags = u32::from_le_bytes(foot[20..24].try_into().unwrap());
            let total = size + if flags & 0x8000_0000 != 0 { 32 } else { 0 };
            if total <= l.end - l.start {
                l.ape = total;
                l.end -= total;
            }
        }
    }
    Ok(l)
}

fn syncsafe(b: &[u8]) -> u32 {
    b.iter().fold(0, |acc, &x| (acc << 7) | (x & 0x7F) as u32)
}

fn read_id3v2(tag: &[u8], report: &mut Report) {
    let (major, flags) = (tag[3], tag[5]);
    if !(3..=4).contains(&major) || flags & 0x80 != 0 {
        report.push(
            "other",
            format!("ID3v2.{major} tag"),
            human_bytes(tag.len()),
            true,
        );
        return;
    }

    let mut p = 10;
    if flags & 0x40 != 0 {
        let n = if major == 4 {
            syncsafe(&tag[10..14]) as usize
        } else {
            u32_be(&tag[10..14]) as usize + 4
        };
        p += n;
    }

    while p + 10 <= tag.len() && tag[p] != 0 {
        let id = String::from_utf8_lossy(&tag[p..p + 4]).into_owned();
        let size = if major == 4 {
            syncsafe(&tag[p + 4..p + 8])
        } else {
            u32_be(&tag[p + 4..p + 8])
        } as usize;
        let body = &tag[(p + 10).min(tag.len())..(p + 10 + size).min(tag.len())];
        p += 10 + size;
        if body.is_empty() {
            continue;
        }

        match id.as_str() {
            "APIC" => report.push("embedded", "Cover art", human_bytes(body.len()), false),
            "PRIV" | "GEOB" => {
                let owner = latin1(body.split(|&b| b == 0).next().unwrap_or_default());
                report.push(
                    "other",
                    id,
                    format!("{owner} ({})", human_bytes(body.len())),
                    true,
                );
            }
            "COMM" | "USLT" if body.len() > 4 => {
                // encoding, language, description, text
                let parts = split_text(body[0], &body[4..]);
                let text = parts.last().cloned().unwrap_or_default();
                let name = if id == "COMM" { "Comment" } else { "Lyrics" };
                report.push("author", name, text, id == "COMM");
            }
            "TXXX" => {
                let parts = split_text(body[0], &body[1..]);
                let name = parts.first().cloned().unwrap_or_else(|| "TXXX".into());
                report.push("other", name, parts.get(1..).unwrap_or_default().join(", "), true);
            }
            t if t.starts_with('T') => {
                let value = split_text(body[0], &body[1..]).join(", ");
                let (group, name, sensitive) = frame_label(t);
                report.push(group, name, value, sensitive);
            }
            t if t.starts_with('W') => report.push("other", t.to_string(), latin1(body), true),
            _ => {}
        }
    }
}

fn frame_label(id: &str) -> (&'static str, String, bool) {
    let (group, name, sensitive) = match id {
        "TIT2" => ("author", "Title", false),
        "TPE1" => ("author", "Artist", false),
        "TPE2" => ("author", "Album artist", false),
        "TALB" => ("author", "Album", false),
        "TCON" => ("author", "Genre", false),
        "TRCK" => ("other", "Track", false),
        "TCOM" => ("author", "Composer", false),
        "TCOP" => ("author", "Copyright", true),
        "TPUB" => ("author", "Publisher", false),
        "TENC" => ("software", "Encoded by", true),
        "TSSE" => ("software", "Encoder", true),
        "TYER" | "TDRC" | "TDAT" | "TDEN" | "TDTG" => ("dates", "Date", true),
        _ => return ("other", id.to_string(), true),
    };
    (group, name.to_string(), sensitive)
}

fn u32_be(b: &[u8]) -> u32 {
    u32::from_be_bytes(b[..4].try_into().unwrap())
}

/// Decode an ID3 text field, which may hold several NUL-separated values.
fn split_text(encoding: u8, b: &[u8]) -> Vec<String> {
    let parts: Vec<String> = match encoding {
        1 | 2 => b
            .chunks(2)
            .collect::<Vec<_>>()
            .split(|c| c == &[0, 0])
            .map(|units| {
                let bytes: Vec<u8> = units.concat();
                match bytes.get(..2) {
                    Some([0xFF, 0xFE]) => decode_utf16(&bytes[2..], false),
                    Some([0xFE, 0xFF]) => decode_utf16(&bytes[2..], true),
                    _ => decode_utf16(&bytes, encoding == 2),
                }
            })
            .collect(),
        3 => b
            .split(|&x| x == 0)
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect(),
        _ => b.split(|&x| x == 0).map(latin1).collect(),
    };
    parts
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}
