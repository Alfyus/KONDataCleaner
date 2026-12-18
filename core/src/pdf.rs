use std::fs;
use std::path::Path;

use lopdf::{Document, Object};

use crate::image::read_xmp;
use crate::util::{decode_utf16, latin1};
use crate::{Error, Format, Report, Result};

pub fn inspect(path: &Path) -> Result<Report> {
    let doc = load(path)?;
    let mut report = Report::new(Format::Pdf);

    if let Some(info) = info_dict(&doc) {
        for (key, value) in info.iter() {
            let key = String::from_utf8_lossy(key).into_owned();
            let Some(text) = text(&doc, value) else { continue };
            let (group, name) = match key.as_str() {
                "Author" => ("author", "Author"),
                "Title" | "Subject" | "Keywords" => ("author", key.as_str()),
                "Creator" => ("software", "Created with"),
                "Producer" => ("software", "Producer"),
                "CreationDate" => ("dates", "Created"),
                "ModDate" => ("dates", "Modified"),
                "Trapped" => continue,
                _ => ("other", key.as_str()),
            };
            let text = if group == "dates" { pdf_date(&text) } else { text };
            report.push(group, name, text, true);
        }
    }

    if let Some(xmp) = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"Metadata").ok())
        .and_then(|m| resolve(&doc, m).as_stream().ok())
        .and_then(|s| s.decompressed_content().ok().or_else(|| Some(s.content.clone())))
    {
        read_xmp(&xmp, &mut report);
    }

    let extra = doc
        .objects
        .values()
        .filter_map(|o| dict_of(o))
        .filter(|d| d.has(b"PieceInfo"))
        .count();
    let mut n = 0;
    for obj in doc.objects.values() {
        if let Some(jpeg) = jpeg_stream(obj) {
            n += 1;
            crate::image::inspect_embedded(&jpeg.content, &format!("picture {n}"), &mut report);
        }
    }

    if extra > 0 {
        report.push(
            "software",
            "PieceInfo",
            "editor data left by Illustrator or Photoshop",
            true,
        );
    }

    Ok(report)
}

pub fn clean(src: &Path, dst: &Path) -> Result<()> {
    let mut doc = load(src)?;

    if let Ok(id) = doc.trailer.get(b"Info").and_then(Object::as_reference) {
        doc.objects.remove(&id);
    }
    doc.trailer.remove(b"Info");
    doc.trailer.remove(b"ID");

    for obj in doc.objects.values_mut() {
        let dict = match obj {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        // the XMP packets themselves become unreferenced and get pruned below
        dict.remove(b"Metadata");
        dict.remove(b"PieceInfo");
    }
    doc.prune_objects();

    // JPEGs are stored in PDFs as-is, EXIF and all
    for obj in doc.objects.values_mut() {
        if let Object::Stream(stream) = obj {
            if is_jpeg(stream) {
                let cleaned = crate::image::clean_embedded(stream.content.clone());
                if cleaned.len() != stream.content.len() {
                    stream.set_content(cleaned);
                }
            }
        }
    }
    doc.save(dst)?;
    Ok(())
}

fn load(path: &Path) -> Result<Document> {
    let data = fs::read(path)?;
    let doc = Document::load_mem(&data)?;
    if doc.is_encrypted() || doc.trailer.has(b"Encrypt") {
        return Err(Error::Encrypted);
    }
    Ok(doc)
}

fn info_dict(doc: &Document) -> Option<&lopdf::Dictionary> {
    resolve(doc, doc.trailer.get(b"Info").ok()?).as_dict().ok()
}

fn resolve<'a>(doc: &'a Document, obj: &'a Object) -> &'a Object {
    match obj {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(obj),
        _ => obj,
    }
}

fn is_jpeg(stream: &lopdf::Stream) -> bool {
    let only_dct = match stream.dict.get(b"Filter") {
        Ok(Object::Name(n)) => n == b"DCTDecode",
        Ok(Object::Array(a)) => a.len() == 1 && matches!(&a[0], Object::Name(n) if n == b"DCTDecode"),
        _ => false,
    };
    only_dct && stream.content.starts_with(&[0xFF, 0xD8])
}

fn jpeg_stream(obj: &Object) -> Option<&lopdf::Stream> {
    match obj {
        Object::Stream(s) if is_jpeg(s) => Some(s),
        _ => None,
    }
}

fn dict_of(obj: &Object) -> Option<&lopdf::Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

fn text(doc: &Document, obj: &Object) -> Option<String> {
    match resolve(doc, obj) {
        Object::String(b, _) => Some(if let Some(rest) = b.strip_prefix(&[0xFE, 0xFF]) {
            decode_utf16(rest, true)
        } else if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
            String::from_utf8_lossy(rest).into_owned()
        } else {
            latin1(b)
        }),
        Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
        _ => None,
    }
}

/// `D:20231011143000+02'00'` → `2023-10-11 14:30 +02:00`
fn pdf_date(s: &str) -> String {
    let d = s.strip_prefix("D:").unwrap_or(s);
    if d.len() < 8 || !d[..8].bytes().all(|b| b.is_ascii_digit()) {
        return s.to_string();
    }
    let part = |a: usize, b: usize| d.get(a..b).filter(|p| p.bytes().all(|c| c.is_ascii_digit()));
    let mut out = format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..8]);
    if let (Some(h), Some(m)) = (part(8, 10), part(10, 12)) {
        out.push_str(&format!(" {h}:{m}"));
    }
    let tz = d.get(14..).unwrap_or("");
    if tz.starts_with('Z') {
        out.push_str(" UTC");
    } else if tz.len() >= 3 && (tz.starts_with('+') || tz.starts_with('-')) {
        let mins = tz.get(4..6).unwrap_or("00");
        out.push_str(&format!(" {}:{mins}", &tz[..3]));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(
            super::pdf_date("D:20231011143000+02'00'"),
            "2023-10-11 14:30 +02:00"
        );
        assert_eq!(super::pdf_date("D:2023"), "D:2023");
        assert_eq!(super::pdf_date("D:20231011"), "2023-10-11");
    }
}
