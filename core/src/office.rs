//! Office Open XML (docx, xlsx, pptx) and OpenDocument (odt, ods, odp).
//! Both are zip files with the metadata kept in a couple of XML parts.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::util::{unescape, xml_value};
use crate::{Format, Report, Result};

const CORE_EMPTY: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"></cp:coreProperties>"#;

const APP_EMPTY: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"></Properties>"#;

const CUSTOM_EMPTY: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"></Properties>"#;

pub fn detect(path: &Path) -> Option<Format> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(path).ok()?)).ok()?;
    if zip.index_for_name("[Content_Types].xml").is_some() {
        return Some(Format::Ooxml);
    }
    let mut mime = String::new();
    zip.by_name("mimetype").ok()?.read_to_string(&mut mime).ok()?;
    mime.starts_with("application/vnd.oasis.opendocument")
        .then_some(Format::Odf)
}

pub fn inspect(path: &Path, format: Format) -> Result<Report> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(path)?))?;
    let mut report = Report::new(format);

    let names: Vec<String> = zip
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .collect();
    for name in names.iter().filter(|n| is_picture(n)) {
        if let Ok(mut f) = zip.by_name(name) {
            let mut data = Vec::new();
            if f.read_to_end(&mut data).is_ok() {
                let short = name.rsplit('/').next().unwrap_or(name);
                crate::image::inspect_embedded(&data, short, &mut report);
            }
        }
    }

    if format == Format::Ooxml {
        if let Some(core) = read_entry(&mut zip, "docProps/core.xml") {
            for (key, group, label) in [
                ("dc:creator", "author", "Author"),
                ("cp:lastModifiedBy", "author", "Last saved by"),
                ("dc:title", "author", "Title"),
                ("dc:subject", "author", "Subject"),
                ("cp:keywords", "author", "Keywords"),
                ("dc:description", "author", "Description"),
                ("cp:category", "author", "Category"),
                ("dcterms:created", "dates", "Created"),
                ("dcterms:modified", "dates", "Modified"),
                ("cp:lastPrinted", "dates", "Last printed"),
                ("cp:revision", "other", "Revision"),
            ] {
                if let Some(v) = xml_value(&core, key) {
                    report.push(group, label, v, true);
                }
            }
        }
        if let Some(app) = read_entry(&mut zip, "docProps/app.xml") {
            let program = [xml_value(&app, "Application"), xml_value(&app, "AppVersion")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ");
            report.push("software", "Created with", program, true);
            for (key, group, label) in [
                ("Company", "author", "Company"),
                ("Manager", "author", "Manager"),
                ("Template", "software", "Template"),
            ] {
                if let Some(v) = xml_value(&app, key) {
                    report.push(group, label, v, true);
                }
            }
            if let Some(mins) = xml_value(&app, "TotalTime").filter(|m| m != "0") {
                report.push("other", "Editing time", format!("{mins} min"), true);
            }
        }
        if let Some(custom) = read_entry(&mut zip, "docProps/custom.xml") {
            for name in attr_values(&custom, "name") {
                report.push("other", "Custom property", name, true);
            }
        }

        let mut people = BTreeSet::new();
        for name in names.iter().filter(|n| n.ends_with(".xml")) {
            let Some(rule) = people_rule(name) else { continue };
            let Some(xml) = read_entry(&mut zip, name) else {
                continue;
            };
            people.extend(rule.attrs.iter().flat_map(|a| attr_values(&xml, a)));
            people.extend(rule.elements.iter().flat_map(|e| element_values(&xml, e)));
        }
        for p in people.into_iter().filter(|p| !p.trim().is_empty()) {
            report.push("author", "Comments or tracked changes by", p, true);
        }
    } else {
        if let Some(meta) = read_entry(&mut zip, "meta.xml") {
            for (key, group, label) in [
                ("meta:initial-creator", "author", "Author"),
                ("dc:creator", "author", "Last saved by"),
                ("meta:printed-by", "author", "Printed by"),
                ("dc:title", "author", "Title"),
                ("dc:subject", "author", "Subject"),
                ("meta:keyword", "author", "Keywords"),
                ("dc:description", "author", "Description"),
                ("meta:creation-date", "dates", "Created"),
                ("dc:date", "dates", "Modified"),
                ("meta:print-date", "dates", "Last printed"),
                ("meta:generator", "software", "Created with"),
                ("meta:editing-cycles", "other", "Revision"),
                ("meta:editing-duration", "other", "Editing time"),
            ] {
                if let Some(v) = xml_value(&meta, key) {
                    report.push(group, label, v, true);
                }
            }
            for name in attr_values(&meta, "meta:name") {
                report.push("other", "Custom property", name, true);
            }
        }
        let mut people = BTreeSet::new();
        for part in ["content.xml", "styles.xml"] {
            if let Some(xml) = read_entry(&mut zip, part) {
                people.extend(element_values(&xml, "dc:creator"));
            }
        }
        for p in people.into_iter().filter(|p| !p.trim().is_empty()) {
            report.push("author", "Comments or tracked changes by", p, true);
        }
        if let Some(settings) = read_entry(&mut zip, "settings.xml") {
            if let Some(printer) = config_item(&settings, "PrinterName").filter(|p| !p.is_empty()) {
                report.push("device", "Printer", printer, true);
            }
        }
    }

    Ok(report)
}

pub fn clean(src: &Path, dst: &Path, format: Format) -> Result<()> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(src)?))?;
    let mut out = ZipWriter::new(BufWriter::new(File::create(dst)?));

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name()?.into_owned();
        // fixed timestamps: zip entries otherwise record when the file was saved
        let opts = SimpleFileOptions::default().last_modified_time(DateTime::default());

        if entry.is_dir() {
            out.add_directory(name, opts)?;
            continue;
        }

        let mut data = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut data)?;
        let method = match entry.compression() {
            CompressionMethod::Stored => CompressionMethod::Stored,
            _ => CompressionMethod::Deflated,
        };
        drop(entry);

        let data = if is_picture(&name) {
            crate::image::clean_embedded(data)
        } else if format == Format::Ooxml {
            clean_ooxml_part(&name, data)
        } else {
            clean_odf_part(&name, data)
        };
        out.start_file(name, opts.compression_method(method))?;
        out.write_all(&data)?;
    }
    out.finish()?.flush()?;
    Ok(())
}

fn clean_ooxml_part(name: &str, data: Vec<u8>) -> Vec<u8> {
    match name {
        "docProps/core.xml" => return CORE_EMPTY.into(),
        "docProps/app.xml" => return APP_EMPTY.into(),
        "docProps/custom.xml" => return CUSTOM_EMPTY.into(),
        _ => {}
    }
    let Some(rule) = people_rule(name).filter(|_| name.ends_with(".xml")) else {
        return data;
    };
    let Ok(mut xml) = String::from_utf8(data.clone()) else {
        return data;
    };
    for a in rule.attrs {
        xml = blank_attr(&xml, a);
    }
    for e in rule.elements {
        xml = blank_element(&xml, e);
    }
    xml.into_bytes()
}

fn clean_odf_part(name: &str, data: Vec<u8>) -> Vec<u8> {
    let Ok(xml) = String::from_utf8(data.clone()) else {
        return data;
    };
    match name {
        "meta.xml" => {
            let version = attr_values(&xml, "office:version")
                .into_iter()
                .next()
                .unwrap_or("1.2".into());
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" office:version="{version}"><office:meta/></office:document-meta>"#
            )
            .into_bytes()
        }
        "content.xml" | "styles.xml" => blank_element(&xml, "dc:creator").into_bytes(),
        "settings.xml" => {
            let xml = blank_config_item(&xml, "PrinterName");
            blank_config_item(&xml, "PrinterSetup").into_bytes()
        }
        _ => data,
    }
}

/// Pictures pasted into the document. Their own EXIF survives inside the
/// zip unless we clean them too. Thumbnails are generated by the editor and
/// carry nothing.
fn is_picture(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let in_media = lower.contains("/media/") || lower.starts_with("pictures/");
    in_media
        && [".jpg", ".jpeg", ".png", ".webp"]
            .iter()
            .any(|e| lower.ends_with(e))
}

/// Where Office stores the names of people who commented or tracked changes.
struct PeopleRule {
    attrs: &'static [&'static str],
    elements: &'static [&'static str],
}

fn people_rule(name: &str) -> Option<PeopleRule> {
    if name.starts_with("word/") {
        Some(PeopleRule {
            attrs: &[
                "w:author",
                "w:initials",
                "w15:author",
                "w15:userId",
                "w15:providerId",
            ],
            elements: &[],
        })
    } else if name.starts_with("xl/comments") {
        Some(PeopleRule {
            attrs: &[],
            elements: &["author"],
        })
    } else if name.starts_with("xl/persons/") || name == "ppt/authors.xml" {
        Some(PeopleRule {
            attrs: &["displayName", "name", "initials", "userId", "providerId"],
            elements: &[],
        })
    } else if name == "ppt/commentAuthors.xml" {
        Some(PeopleRule {
            attrs: &["name", "initials"],
            elements: &[],
        })
    } else {
        None
    }
}

fn read_entry<R: Read + std::io::Seek>(zip: &mut ZipArchive<R>, name: &str) -> Option<String> {
    let mut s = String::new();
    zip.by_name(name).ok()?.read_to_string(&mut s).ok()?;
    Some(s)
}

/// Every value of ` attr="…"` in the document.
fn attr_values(xml: &str, attr: &str) -> Vec<String> {
    let needle = format!(" {attr}=\"");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find(&needle) {
        rest = &rest[i + needle.len()..];
        if let Some(end) = rest.find('"') {
            out.push(unescape(&rest[..end]));
            rest = &rest[end..];
        }
    }
    out
}

fn element_values(xml: &str, tag: &str) -> Vec<String> {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        rest = &rest[i + open.len()..];
        if let Some(end) = rest.find(&close) {
            out.push(unescape(&rest[..end]));
            rest = &rest[end..];
        }
    }
    out
}

fn blank_attr(xml: &str, attr: &str) -> String {
    let needle = format!(" {attr}=\"");
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(i) = rest.find(&needle) {
        out.push_str(&rest[..i + needle.len()]);
        rest = &rest[i + needle.len()..];
        match rest.find('"') {
            Some(end) => rest = &rest[end..],
            None => break,
        }
    }
    out.push_str(rest);
    out
}

fn blank_element(xml: &str, tag: &str) -> String {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        out.push_str(&rest[..i + open.len()]);
        rest = &rest[i + open.len()..];
        match rest.find(&close) {
            Some(end) => rest = &rest[end..],
            None => break,
        }
    }
    out.push_str(rest);
    out
}

fn config_item(xml: &str, name: &str) -> Option<String> {
    let needle = format!("config:name=\"{name}\"");
    let rest = &xml[xml.find(&needle)? + needle.len()..];
    let start = rest.find('>')? + 1;
    let end = rest.find("</config:config-item>")?;
    (start <= end).then(|| unescape(&rest[start..end]))
}

fn blank_config_item(xml: &str, name: &str) -> String {
    let needle = format!("config:name=\"{name}\"");
    let Some(at) = xml.find(&needle) else {
        return xml.to_string();
    };
    let rest = &xml[at..];
    let (Some(gt), Some(end)) = (rest.find('>'), rest.find("</config:config-item>")) else {
        return xml.to_string();
    };
    if gt > end || rest[..gt].ends_with('/') {
        return xml.to_string();
    }
    format!("{}{}", &xml[..at + gt + 1], &xml[at + end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blanking() {
        let x = r#"<w:ins w:id="1" w:author="Mario Rossi" w:date="2024"><w:author>keep</w:author>"#;
        assert_eq!(attr_values(x, "w:author"), ["Mario Rossi"]);
        let b = blank_attr(x, "w:author");
        assert!(b.contains(r#"w:author="" w:date"#));
        assert_eq!(
            blank_element("<a><author>Bob</author><author>Al</author></a>", "author"),
            "<a><author></author><author></author></a>"
        );
        let s =
            r#"<config:config-item config:name="PrinterName" config:type="string">HP 1</config:config-item>"#;
        assert_eq!(config_item(s, "PrinterName").unwrap(), "HP 1");
        assert!(!blank_config_item(s, "PrinterName").contains("HP"));
    }
}
