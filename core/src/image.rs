use std::fs;
use std::io::Cursor;
use std::path::Path;

use exif::{Context, In, Tag};
use img_parts::jpeg::{markers, Jpeg, JpegSegment};
use img_parts::png::Png;
use img_parts::webp::{WebP, CHUNK_XMP};
use img_parts::{Bytes, ImageEXIF};

use crate::util::{self, human_bytes, latin1};
use crate::{Format, Report, Result};

const XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const XMP_EXT_PREFIX: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";

pub fn inspect(path: &Path, format: Format) -> Result<Report> {
    inspect_bytes(fs::read(path)?, format)
}

pub fn clean(src: &Path, dst: &Path, format: Format) -> Result<()> {
    fs::write(dst, clean_bytes(fs::read(src)?, format)?)?;
    Ok(())
}

/// Image format from the first bytes, for pictures found inside documents.
pub fn sniff(data: &[u8]) -> Option<Format> {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Format::Jpeg)
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Format::Png)
    } else if data.len() > 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some(Format::Webp)
    } else {
        None
    }
}

pub fn inspect_bytes(data: Vec<u8>, format: Format) -> Result<Report> {
    let mut report = Report::new(format);

    if let Ok(exif) = exif::Reader::new().read_from_container(&mut Cursor::new(&data)) {
        read_exif(&exif, &mut report);
    }

    let bytes = Bytes::from(data);
    match format {
        Format::Jpeg => inspect_jpeg(&Jpeg::from_bytes(bytes)?, &mut report),
        Format::Png => inspect_png(&Png::from_bytes(bytes)?, &mut report),
        Format::Webp => {
            let webp = WebP::from_bytes(bytes)?;
            if let Some(xmp) = webp.chunk_by_id(CHUNK_XMP).and_then(|c| c.content().data()) {
                read_xmp(xmp, &mut report);
            }
        }
        _ => unreachable!(),
    }
    Ok(report)
}

pub fn clean_bytes(data: Vec<u8>, format: Format) -> Result<Vec<u8>> {
    let bytes = Bytes::from(data);
    let out = match format {
        Format::Jpeg => {
            let mut jpeg = Jpeg::from_bytes(bytes)?;
            let orientation = orientation(jpeg.exif());
            let before = mpf_split(&jpeg);
            jpeg.segments_mut().retain(keep_segment);
            update_mpf(&mut jpeg, before);
            jpeg.set_exif(orientation.map(orientation_only));
            jpeg.encoder().bytes()
        }
        Format::Png => {
            let mut png = Png::from_bytes(bytes)?;
            let orientation = orientation(png.exif());
            png.chunks_mut().retain(|c| keep_chunk(&c.kind()));
            png.set_exif(orientation.map(orientation_only));
            png.encoder().bytes()
        }
        Format::Webp => {
            let mut webp = WebP::from_bytes(bytes)?;
            let orientation = orientation(webp.exif());
            webp.remove_chunks_by_id(CHUNK_XMP);
            // also rewrites the VP8X flags to match what's left
            webp.set_exif(orientation.map(orientation_only));
            webp.encoder().bytes()
        }
        _ => unreachable!(),
    };
    Ok(out.to_vec())
}

/// Report what a picture embedded in a document carries, under `label`.
pub(crate) fn inspect_embedded(data: &[u8], label: &str, report: &mut Report) {
    let Some(format) = sniff(data) else { return };
    let Ok(inner) = inspect_bytes(data.to_vec(), format) else {
        return;
    };
    for f in inner.fields.into_iter().filter(|f| f.sensitive) {
        report.push("embedded", format!("{} ({label})", f.name), f.value, true);
    }
}

/// Clean a picture embedded in a document, leaving it alone if it can't be parsed.
pub(crate) fn clean_embedded(data: Vec<u8>) -> Vec<u8> {
    match sniff(&data) {
        Some(format) => clean_bytes(data.clone(), format).unwrap_or(data),
        None => data,
    }
}

// --- EXIF -------------------------------------------------------------------

fn read_exif(exif: &exif::Exif, report: &mut Report) {
    if let Some(loc) = gps_location(exif) {
        report.push("location", "GPS position", loc, true);
    }

    let altitude_empty = exif
        .get_field(Tag::GPSAltitude, In::PRIMARY)
        .is_none_or(|f| is_placeholder(&f.value));
    let mut thumbnail = false;
    for f in exif.fields() {
        if f.ifd_num != In::PRIMARY {
            thumbnail = true;
            continue;
        }
        // Pixels and many other phones write the GPS block even with location
        // turned off, filled with 0/0 and NUL bytes. That's not a location.
        if is_placeholder(&f.value) || (f.tag == Tag::GPSAltitudeRef && altitude_empty) {
            continue;
        }
        let name = f.tag.to_string();
        if matches!(
            name.as_str(),
            "GPSLatitude" | "GPSLatitudeRef" | "GPSLongitude" | "GPSLongitudeRef" | "GPSVersionID"
        ) || name.starts_with("Tag(")
        {
            continue;
        }
        if f.tag == Tag::MakerNote {
            let len = match &f.value {
                exif::Value::Undefined(v, _) => v.len(),
                _ => 0,
            };
            report.push(
                "device",
                "MakerNote",
                format!("vendor data, {}", human_bytes(len)),
                true,
            );
            continue;
        }

        let (group, sensitive) = classify(f.tag, &name);
        let value = f.display_value().with_unit(exif).to_string();
        report.push(group, name, value.trim_matches('"'), sensitive);
    }

    if thumbnail {
        report.push(
            "embedded",
            "Thumbnail",
            "a small copy of the original photo",
            true,
        );
    }
}

fn is_placeholder(value: &exif::Value) -> bool {
    use exif::Value;
    match value {
        Value::Rational(v) => !v.is_empty() && v.iter().all(|r| r.denom == 0),
        Value::SRational(v) => !v.is_empty() && v.iter().all(|r| r.denom == 0),
        Value::Ascii(v) => v.iter().all(|s| s.iter().all(|&b| b == 0 || b == b' ')),
        _ => false,
    }
}

fn classify(tag: Tag, name: &str) -> (&'static str, bool) {
    if tag.context() == Context::Gps {
        return ("location", true);
    }
    match name {
        "Make" | "Model" | "LensMake" | "LensModel" | "LensSpecification" | "BodySerialNumber"
        | "LensSerialNumber" | "ImageUniqueID" | "HostComputer" => ("device", true),
        "Artist" | "Copyright" | "CameraOwnerName" | "ImageDescription" | "UserComment" | "XPAuthor"
        | "XPComment" => ("author", true),
        "Software" | "ProcessingSoftware" => ("software", true),
        n if n.starts_with("DateTime") || n.starts_with("OffsetTime") || n.starts_with("SubSecTime") => {
            ("dates", true)
        }
        _ if tag.context() == Context::Exif => ("capture", false),
        _ => ("other", false),
    }
}

fn gps_location(exif: &exif::Exif) -> Option<String> {
    let coord = |tag: Tag, ref_tag: Tag, neg: &str| -> Option<f64> {
        let exif::Value::Rational(v) = &exif.get_field(tag, In::PRIMARY)?.value else {
            return None;
        };
        let mut deg = 0.0;
        for (part, div) in v.iter().zip([1.0, 60.0, 3600.0]) {
            deg += part.to_f64() / div;
        }
        let r = exif.get_field(ref_tag, In::PRIMARY)?.display_value().to_string();
        Some(if r.contains(neg) { -deg } else { deg })
    };
    let lat = coord(Tag::GPSLatitude, Tag::GPSLatitudeRef, "S")?;
    let lon = coord(Tag::GPSLongitude, Tag::GPSLongitudeRef, "W")?;
    if !lat.is_finite() || !lon.is_finite() || (lat == 0.0 && lon == 0.0) {
        return None;
    }
    Some(format!("{lat:.5}, {lon:.5}"))
}

fn orientation(exif: Option<Bytes>) -> Option<u16> {
    let exif = exif::Reader::new().read_raw(exif?.to_vec()).ok()?;
    let v = exif.get_field(Tag::Orientation, In::PRIMARY)?.value.get_uint(0)?;
    (2..=8).contains(&v).then_some(v as u16)
}

/// A minimal TIFF block holding nothing but the orientation, so photos taken
/// sideways don't suddenly show up rotated once cleaned.
fn orientation_only(value: u16) -> Bytes {
    let mut b = Vec::with_capacity(26);
    b.extend_from_slice(b"MM\0\x2a\0\0\0\x08"); // header, IFD0 at 8
    b.extend_from_slice(&1u16.to_be_bytes()); // one entry
    b.extend_from_slice(&0x0112u16.to_be_bytes()); // Orientation
    b.extend_from_slice(&3u16.to_be_bytes()); // SHORT
    b.extend_from_slice(&1u32.to_be_bytes());
    b.extend_from_slice(&value.to_be_bytes());
    b.extend_from_slice(&[0, 0]);
    b.extend_from_slice(&0u32.to_be_bytes()); // no next IFD
    Bytes::from(b)
}

// --- XMP ----------------------------------------------------------------------

pub(crate) fn read_xmp(xmp: &[u8], report: &mut Report) {
    let text = String::from_utf8_lossy(xmp);
    report.push(
        "embedded",
        "XMP",
        format!("{} of extra metadata", human_bytes(xmp.len())),
        true,
    );

    let keys = [
        ("xmp:CreatorTool", "software", "Edited with"),
        ("tiff:Make", "device", "Make"),
        ("tiff:Model", "device", "Model"),
        ("aux:SerialNumber", "device", "Serial number"),
        ("aux:Lens", "device", "Lens"),
        ("dc:creator", "author", "Creator"),
        ("dc:rights", "author", "Rights"),
        ("photoshop:AuthorsPosition", "author", "Author's position"),
        ("xmp:CreateDate", "dates", "Created"),
        ("xmp:ModifyDate", "dates", "Modified"),
        ("photoshop:DateCreated", "dates", "Created"),
        ("exif:GPSLatitude", "location", "Latitude"),
        ("exif:GPSLongitude", "location", "Longitude"),
    ];
    for (key, group, name) in keys {
        if let Some(v) = util::xml_value(&text, key) {
            report.push(group, name, v, true);
        }
    }
}

// --- JPEG -----------------------------------------------------------------

fn inspect_jpeg(jpeg: &Jpeg, report: &mut Report) {
    for s in jpeg.segments() {
        let c = s.contents();
        match s.marker() {
            markers::APP1 if c.starts_with(XMP_PREFIX) => read_xmp(&c[XMP_PREFIX.len()..], report),
            markers::APP1 if c.starts_with(XMP_EXT_PREFIX) => {}
            markers::APP13 => report.push("embedded", "IPTC / Photoshop", human_bytes(c.len()), true),
            markers::COM => report.push("author", "Comment", latin1(c), true),
            m if (markers::APP3..=markers::APP15).contains(&m) && m != markers::APP14 => report.push(
                "other",
                format!("APP{}", m - markers::APP0),
                human_bytes(c.len()),
                false,
            ),
            _ => {}
        }
    }
    if jpeg.segments().iter().any(is_mpf) {
        report.notes.push("embedded-images".into());
    }
}

fn keep_segment(s: &JpegSegment) -> bool {
    let c = s.contents();
    match s.marker() {
        markers::APP0 => c.starts_with(b"JFIF\0") || c.starts_with(b"JFXX\0"),
        markers::APP1 => false,
        // colour profile and the index of embedded images (HDR gain maps,
        // depth maps) are kept, the rest of APP2 goes
        markers::APP2 => c.starts_with(b"ICC_PROFILE\0") || c.starts_with(b"MPF\0"),
        // Adobe's segment tells decoders how to read CMYK files
        markers::APP14 => true,
        m if (markers::APP3..=markers::APP15).contains(&m) => false,
        markers::COM => false,
        _ => true,
    }
}

fn is_mpf(s: &JpegSegment) -> bool {
    s.marker() == markers::APP2 && s.contents().starts_with(b"MPF\0")
}

/// Bytes before and after the MPF segment.
fn mpf_split(jpeg: &Jpeg) -> Option<(usize, usize)> {
    let segs = jpeg.segments();
    let pos = segs.iter().position(is_mpf)?;
    let len = |s: &[JpegSegment]| s.iter().map(JpegSegment::len).sum::<usize>();
    Some((len(&segs[..pos]), len(&segs[pos + 1..])))
}

/// Removing segments shrinks the first image and moves the ones stored after
/// it. The MPF index records both, so it has to follow.
fn update_mpf(jpeg: &mut Jpeg, before: Option<(usize, usize)>) {
    let (Some((old_pre, old_post)), Some((pre, post))) = (before, mpf_split(jpeg)) else {
        return;
    };
    let shift = post as i64 - old_post as i64;
    let shrink = shift + (pre as i64 - old_pre as i64);
    if shrink == 0 {
        return;
    }

    let Some(seg) = jpeg.segments_mut().iter_mut().find(|s| is_mpf(s)) else {
        return;
    };
    let mut c = seg.contents().to_vec();
    if patch_mpf(&mut c[4..], shrink, shift).is_some() {
        *seg = JpegSegment::new_with_contents(markers::APP2, Bytes::from(c));
    }
}

fn patch_mpf(t: &mut [u8], shrink: i64, shift: i64) -> Option<()> {
    let be = match t.get(..2)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let r16 = |t: &[u8], at: usize| -> Option<u32> {
        let b: [u8; 2] = t.get(at..at + 2)?.try_into().ok()?;
        Some(if be {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        } as u32)
    };
    let r32 = |t: &[u8], at: usize| -> Option<u32> {
        let b: [u8; 4] = t.get(at..at + 4)?.try_into().ok()?;
        Some(if be {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    };
    let w32 = |t: &mut [u8], at: usize, v: u32| -> Option<()> {
        let b = if be { v.to_be_bytes() } else { v.to_le_bytes() };
        t.get_mut(at..at + 4)?.copy_from_slice(&b);
        Some(())
    };

    let ifd = r32(t, 4)? as usize;
    let count = r16(t, ifd)? as usize;
    for i in 0..count {
        let e = ifd + 2 + i * 12;
        if r16(t, e)? != 0xB002 {
            continue;
        }
        let entries = r32(t, e + 4)? as usize / 16;
        let base = r32(t, e + 8)? as usize;
        for n in 0..entries {
            let at = base + n * 16;
            if n == 0 {
                let size = r32(t, at + 4)? as i64 + shrink;
                w32(t, at + 4, size.max(0) as u32)?;
            } else {
                let off = r32(t, at + 8)? as i64;
                if off != 0 {
                    w32(t, at + 8, (off + shift).max(0) as u32)?;
                }
            }
        }
        return Some(());
    }
    None
}

// --- PNG ------------------------------------------------------------------

fn inspect_png(png: &Png, report: &mut Report) {
    for c in png.chunks() {
        let data = c.contents();
        match &c.kind() {
            b"tEXt" => {
                let (k, v) = split_nul(data);
                report.push("author", latin1(k), latin1(v), true);
            }
            b"iTXt" => {
                let (k, rest) = split_nul(data);
                if k == b"XML:com.adobe.xmp" {
                    read_xmp(itxt_text(rest).unwrap_or_default(), report);
                } else {
                    let v = itxt_text(rest).map(|t| String::from_utf8_lossy(t).into_owned());
                    report.push(
                        "author",
                        latin1(k),
                        v.unwrap_or_else(|| "compressed text".into()),
                        true,
                    );
                }
            }
            b"zTXt" => {
                let (k, _) = split_nul(data);
                report.push("author", latin1(k), "compressed text", true);
            }
            b"tIME" if data.len() >= 7 => {
                let y = u16::from_be_bytes([data[0], data[1]]);
                report.push(
                    "dates",
                    "Last modified",
                    format!(
                        "{y:04}-{:02}-{:02} {:02}:{:02}",
                        data[2], data[3], data[4], data[5]
                    ),
                    true,
                );
            }
            _ => {}
        }
    }
}

fn keep_chunk(kind: &[u8; 4]) -> bool {
    matches!(
        kind,
        b"IHDR"
            | b"PLTE"
            | b"IDAT"
            | b"IEND"
            | b"tRNS"
            | b"gAMA"
            | b"cHRM"
            | b"sRGB"
            | b"iCCP"
            | b"sBIT"
            | b"pHYs"
            | b"bKGD"
            | b"cICP"
            | b"mDCv"
            | b"cLLi"
            | b"acTL"
            | b"fcTL"
            | b"fdAT"
    )
}

fn split_nul(b: &[u8]) -> (&[u8], &[u8]) {
    match b.iter().position(|&x| x == 0) {
        Some(i) => (&b[..i], &b[i + 1..]),
        None => (b, &[]),
    }
}

/// Text of an uncompressed iTXt chunk, after the keyword.
fn itxt_text(rest: &[u8]) -> Option<&[u8]> {
    if rest.first() != Some(&0) {
        return None;
    }
    let (_lang, rest) = split_nul(rest.get(2..)?);
    let (_translated, text) = split_nul(rest);
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation_block_parses() {
        let tiff = orientation_only(6);
        assert_eq!(orientation(Some(tiff)), Some(6));
    }
}
