//! ISO base media files: MP4, MOV, M4A, 3GP.
//!
//! Metadata boxes are turned into `free` boxes of the same size and zeroed,
//! so every offset in the file stays valid and the media data is never
//! touched or rewritten. Cleaning a 4 GB video costs one file copy.

use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::util::{be16, be32, be64, format_unix, human_bytes, iso6709};
use crate::{Error, Format, Report, Result};

const XMP_UUID: [u8; 16] = [
    0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC,
];
/// Seconds between 1904-01-01 (QuickTime epoch) and 1970-01-01.
const MAC_EPOCH: i64 = 2_082_844_800;
const MAX_MOOV: u64 = 256 * 1024 * 1024;

pub fn is_video_brand(head: &[u8]) -> bool {
    !matches!(
        &head[8..12],
        b"heic" | b"heix" | b"heim" | b"heis" | b"mif1" | b"msf1" | b"avif" | b"avis"
    )
}

#[derive(Clone, Copy)]
struct Atom {
    start: u64,
    header: u64,
    size: u64,
    kind: [u8; 4],
}

impl Atom {
    fn body(&self) -> u64 {
        self.start + self.header
    }
}

enum Edit {
    /// Rename to `free` and zero the payload.
    Free(Atom),
    Zero {
        at: u64,
        len: usize,
    },
}

#[derive(Default)]
struct Scan {
    edits: Vec<Edit>,
}

pub fn inspect(path: &Path) -> Result<Report> {
    let mut report = Report::new(Format::Mp4);
    scan(path, &mut report)?;
    Ok(report)
}

pub fn clean(src: &Path, dst: &Path) -> Result<()> {
    let mut throwaway = Report::new(Format::Mp4);
    let plan = scan(src, &mut throwaway)?;

    fs::copy(src, dst)?;
    let mut f = OpenOptions::new().write(true).open(dst)?;
    let zeros = vec![0u8; 64 * 1024];
    let zero = |f: &mut File, at: u64, mut len: u64| -> Result<()> {
        f.seek(SeekFrom::Start(at))?;
        while len > 0 {
            let n = len.min(zeros.len() as u64) as usize;
            f.write_all(&zeros[..n])?;
            len -= n as u64;
        }
        Ok(())
    };

    for edit in plan.edits {
        match edit {
            Edit::Free(a) => {
                f.seek(SeekFrom::Start(a.start + 4))?;
                f.write_all(b"free")?;
                zero(&mut f, a.body(), a.size - a.header)?;
            }
            Edit::Zero { at, len } => zero(&mut f, at, len as u64)?,
        }
    }
    f.sync_all()?;
    Ok(())
}

fn scan(path: &Path, report: &mut Report) -> Result<Scan> {
    let mut file = BufReader::new(File::open(path)?);
    let len = file.get_ref().metadata()?.len();
    let mut plan = Scan::default();
    let mut moov = None;

    let mut pos = 0;
    while pos + 8 <= len {
        let atom = read_atom(&mut file, pos, len)?;
        match &atom.kind {
            b"moov" => moov = Some(atom),
            b"meta" | b"udta" => {
                report.push(
                    "other",
                    "Top-level metadata",
                    human_bytes(atom.size as usize),
                    true,
                );
                plan.edits.push(Edit::Free(atom));
            }
            b"uuid" => {
                let mut id = [0u8; 16];
                file.seek(SeekFrom::Start(atom.body()))?;
                if file.read_exact(&mut id).is_ok() && id == XMP_UUID {
                    report.push("embedded", "XMP", human_bytes(atom.size as usize), true);
                    plan.edits.push(Edit::Free(atom));
                }
            }
            _ => {}
        }
        pos += atom.size;
    }

    let moov = moov.ok_or_else(|| Error::Malformed("no movie header".into()))?;
    if moov.size > MAX_MOOV {
        return Err(Error::Malformed("movie header is too large".into()));
    }
    let mut buf = vec![0u8; (moov.size - moov.header) as usize];
    file.seek(SeekFrom::Start(moov.body()))?;
    file.read_exact(&mut buf)?;

    for (a, body) in children(&buf, moov.body()) {
        match &a.kind {
            b"mvhd" => {
                if let Some(t) = creation_time(body) {
                    report.push("dates", "Recorded", t, true);
                }
                plan.edits.extend(timestamps(a, body));
            }
            b"udta" => {
                read_udta(body, report);
                plan.edits.push(Edit::Free(a));
            }
            b"meta" => {
                read_meta(body, report);
                plan.edits.push(Edit::Free(a));
            }
            b"trak" => scan_trak(body, a.body(), &mut plan, report),
            b"cmov" => return Err(Error::Malformed("compressed movie header".into())),
            _ => {}
        }
    }
    Ok(plan)
}

fn scan_trak(buf: &[u8], base: u64, plan: &mut Scan, report: &mut Report) {
    for (a, body) in children(buf, base) {
        match &a.kind {
            b"tkhd" => plan.edits.extend(timestamps(a, body)),
            b"udta" => {
                read_udta(body, report);
                plan.edits.push(Edit::Free(a));
            }
            b"meta" => {
                read_meta(body, report);
                plan.edits.push(Edit::Free(a));
            }
            b"mdia" => {
                let mut handler = [0u8; 4];
                let mut format = [0u8; 4];
                let mut entry = None;
                for (m, mbody) in children(body, a.body()) {
                    match &m.kind {
                        b"mdhd" => plan.edits.extend(timestamps(m, mbody)),
                        b"hdlr" => {
                            if let Some(h) = mbody.get(8..12) {
                                handler.copy_from_slice(h);
                            }
                        }
                        b"minf" => {
                            if let Some((f, at, data)) = sample_entry(mbody, m.body()) {
                                format = f;
                                entry = Some((at, data));
                            }
                        }
                        _ => {}
                    }
                }
                // the encoder's name, stored in a fixed 32-byte field of
                // every video sample description
                if let (b"vide", Some((at, data))) = (&handler, entry) {
                    if let Some(name) = data.get(42..74) {
                        let n = (name[0] as usize).min(31);
                        let text = String::from_utf8_lossy(&name[1..1 + n]).into_owned();
                        report.push("software", "Encoder", text, true);
                        plan.edits.push(Edit::Zero { at: at + 42, len: 32 });
                    }
                }
                // GoPro, Insta360 and dashcams keep GPS tracks as a timed
                // data stream. That's content, not a tag, so we don't drop it.
                if matches!(&format, b"gpmd" | b"camm" | b"mett" | b"marl") || &handler == b"meta" {
                    let note = "telemetry-track".to_string();
                    if !report.notes.contains(&note) {
                        report.notes.push(note);
                    }
                }
            }
            _ => {}
        }
    }
}

/// First sample description: its format, and the absolute offset and bytes
/// of its body (after the 8-byte box header).
fn sample_entry(minf: &[u8], base: u64) -> Option<([u8; 4], u64, &[u8])> {
    let (stbl, sb) = children(minf, base)
        .into_iter()
        .find(|(a, _)| &a.kind == b"stbl")?;
    let (stsd, db) = children(sb, stbl.body())
        .into_iter()
        .find(|(a, _)| &a.kind == b"stsd")?;
    // version/flags and entry count, then the first entry
    let (entry, body) = children(db.get(8..)?, stsd.body() + 8).into_iter().next()?;
    Some((entry.kind, entry.body(), body))
}

fn timestamps(a: Atom, body: &[u8]) -> Option<Edit> {
    let len = match body.first()? {
        0 => 8,
        1 => 16,
        _ => return None,
    };
    (body.len() >= 4 + len).then_some(Edit::Zero {
        at: a.body() + 4,
        len,
    })
}

fn creation_time(mvhd: &[u8]) -> Option<String> {
    let t = match mvhd.first()? {
        0 => be32(mvhd, 4)? as i64,
        _ => be64(mvhd, 4)? as i64,
    };
    (t > 0).then(|| format_unix(t - MAC_EPOCH))
}

fn read_udta(buf: &[u8], report: &mut Report) {
    for (a, body) in children(buf, 0) {
        if &a.kind == b"loci" {
            report.push("location", "Location", "3GPP location box", true);
        } else if a.kind[0] == 0xA9 {
            // QuickTime text: u16 length, u16 language, text
            if let Some(n) = be16(body, 0) {
                let text = body.get(4..4 + n as usize).unwrap_or(&body[body.len().min(4)..]);
                push_tag(report, &key_name(&a.kind), &String::from_utf8_lossy(text));
            }
        } else if &a.kind == b"meta" {
            read_meta(body, report);
        } else {
            let name = String::from_utf8_lossy(&a.kind).trim().to_string();
            report.push(
                "other",
                name,
                format!("vendor data, {}", human_bytes(body.len())),
                true,
            );
        }
    }
}

fn read_meta(buf: &[u8], report: &mut Report) {
    // QuickTime's moov/meta has no version/flags, the ISO one does
    let buf = if buf.get(4..8) == Some(b"hdlr") {
        buf
    } else {
        buf.get(4..).unwrap_or_default()
    };

    let mut keys = Vec::new();
    let mut items = Vec::new();
    for (a, body) in children(buf, 0) {
        match &a.kind {
            b"keys" => {
                let mut p = 8;
                while let Some(size) = be32(body, p) {
                    let size = size as usize;
                    if size < 8 || p + size > body.len() {
                        break;
                    }
                    keys.push(String::from_utf8_lossy(&body[p + 8..p + size]).into_owned());
                    p += size;
                }
            }
            b"ilst" => {
                items = children(body, 0)
                    .into_iter()
                    .map(|(a, b)| (a.kind, b.to_vec()))
                    .collect()
            }
            _ => {}
        }
    }

    for (kind, body) in items {
        let name = match u32::from_be_bytes(kind) as usize {
            i if i >= 1 && i <= keys.len() && kind[0] != 0xA9 => keys[i - 1].clone(),
            _ => key_name(&kind),
        };
        for (d, data) in children(&body, 0) {
            if &d.kind != b"data" || data.len() < 8 {
                continue;
            }
            let value = match be32(data, 0).unwrap_or(0) & 0xFF_FFFF {
                0 | 1 => String::from_utf8_lossy(&data[8..]).into_owned(),
                2 => crate::util::decode_utf16(&data[8..], true),
                13 | 14 => "picture".into(),
                _ => continue,
            };
            push_tag(report, &name, &value);
        }
    }
}

fn key_name(kind: &[u8; 4]) -> String {
    if kind[0] == 0xA9 {
        format!("©{}", String::from_utf8_lossy(&kind[1..]))
    } else {
        String::from_utf8_lossy(kind).into_owned()
    }
}

fn push_tag(report: &mut Report, key: &str, value: &str) {
    let short = key.rsplit('.').next().unwrap_or(key).to_ascii_lowercase();
    let (group, name) = match (key, short.as_str()) {
        ("©xyz", _) | (_, "iso6709" | "location") => {
            let v = iso6709(value).unwrap_or_else(|| value.to_string());
            report.push("location", "GPS position", v, true);
            return;
        }
        ("©mak", _) | (_, "make") => ("device", "Make"),
        ("©mod", _) | (_, "model") => ("device", "Model"),
        ("©swr" | "©too", _) | (_, "software" | "encoder") => ("software", "Software"),
        ("loci", _) => ("location", "Location"),
        ("©enc", _) => ("software", "Encoded by"),
        ("©day", _) | (_, "creationdate" | "creation_time" | "date") => ("dates", "Recorded"),
        ("©ART" | "©aut", _) | (_, "author" | "artist") => ("author", "Author"),
        ("©nam", _) | (_, "title" | "displayname") => ("author", "Title"),
        ("©cmt" | "©des", _) | (_, "comment" | "description") => ("author", "Comment"),
        _ => ("other", key),
    };
    report.push(group, name, value, true);
}

fn read_atom<R: Read + Seek>(r: &mut R, pos: u64, file_len: u64) -> Result<Atom> {
    let mut h = [0u8; 16];
    r.seek(SeekFrom::Start(pos))?;
    r.read_exact(&mut h[..8])?;
    let mut size = u32::from_be_bytes(h[..4].try_into().unwrap()) as u64;
    let mut header = 8;
    if size == 1 {
        r.read_exact(&mut h[8..16])?;
        size = u64::from_be_bytes(h[8..16].try_into().unwrap());
        header = 16;
    } else if size == 0 {
        size = file_len - pos;
    }
    if size < header || pos + size > file_len {
        return Err(Error::Malformed(format!("broken box at byte {pos}")));
    }
    Ok(Atom {
        start: pos,
        header,
        size,
        kind: h[4..8].try_into().unwrap(),
    })
}

/// Child boxes of an in-memory container. `base` is the absolute file
/// offset of `buf[0]`.
fn children(buf: &[u8], base: u64) -> Vec<(Atom, &[u8])> {
    let mut out = Vec::new();
    let mut p = 0usize;
    while p + 8 <= buf.len() {
        let mut size = be32(buf, p).unwrap() as u64;
        let mut header = 8u64;
        if size == 1 {
            let Some(s) = be64(buf, p + 8) else { break };
            size = s;
            header = 16;
        } else if size == 0 {
            size = (buf.len() - p) as u64;
        }
        if size < header || p as u64 + size > buf.len() as u64 {
            break;
        }
        let kind = buf[p + 4..p + 8].try_into().unwrap();
        let atom = Atom {
            start: base + p as u64,
            header,
            size,
            kind,
        };
        out.push((atom, &buf[p + header as usize..p + size as usize]));
        p += size as usize;
    }
    out
}
