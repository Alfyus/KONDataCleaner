//! Inspect and strip metadata from common file types.
//!
//! Everything here works on the container level: pixels, audio and video
//! streams are copied byte for byte, never re-encoded.

mod error;
mod image;
mod mp3;
mod mp4;
mod office;
mod pdf;
mod util;

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

pub use error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Jpeg,
    Png,
    Webp,
    Pdf,
    Ooxml,
    Odf,
    Mp4,
    Mp3,
}

impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Format::Jpeg => "JPEG",
            Format::Png => "PNG",
            Format::Webp => "WebP",
            Format::Pdf => "PDF",
            Format::Ooxml => "Office",
            Format::Odf => "OpenDocument",
            Format::Mp4 => "MP4 / MOV",
            Format::Mp3 => "MP3",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Field {
    pub group: String,
    pub name: String,
    pub value: String,
    /// Fields that point to a person, a place, a device or a moment in time.
    pub sensitive: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub format: Format,
    pub fields: Vec<Field>,
    /// Things we saw but can't (or won't) remove.
    pub notes: Vec<String>,
}

impl Report {
    fn new(format: Format) -> Self {
        Report {
            format,
            fields: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn push(&mut self, group: &str, name: impl Into<String>, value: impl Into<String>, sensitive: bool) {
        let value = util::shorten(value.into().trim(), 120);
        let name = name.into();
        if value.is_empty()
            || self
                .fields
                .iter()
                .any(|f| f.group == group && f.name == name && f.value == value)
        {
            return;
        }
        self.fields.push(Field {
            group: group.into(),
            name,
            value,
            sensitive,
        });
    }

    pub fn sensitive_count(&self) -> usize {
        self.fields.iter().filter(|f| f.sensitive).count()
    }
}

/// Sniff the format from the file's first bytes, falling back to the
/// extension only to tell zip-based documents apart.
pub fn detect(path: &Path) -> Option<Format> {
    let mut head = [0u8; 64];
    let n = File::open(path).ok()?.read(&mut head).ok()?;
    let head = &head[..n];

    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(Format::Jpeg);
    }
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(Format::Png);
    }
    if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return Some(Format::Webp);
    }
    if head.starts_with(b"%PDF-") {
        return Some(Format::Pdf);
    }
    if head.starts_with(b"ID3") || (head.len() > 1 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0) {
        return Some(Format::Mp3);
    }
    if head.len() >= 12 && &head[4..8] == b"ftyp" && mp4::is_video_brand(head) {
        return Some(Format::Mp4);
    }
    if head.len() >= 8 && matches!(&head[4..8], b"moov" | b"mdat" | b"wide" | b"free") {
        return Some(Format::Mp4);
    }
    if head.starts_with(b"PK\x03\x04") {
        return office::detect(path);
    }
    None
}

pub fn inspect(path: &Path) -> Result<Report> {
    let format = detect(path).ok_or(Error::Unsupported)?;
    match format {
        Format::Jpeg | Format::Png | Format::Webp => image::inspect(path, format),
        Format::Pdf => pdf::inspect(path),
        Format::Ooxml | Format::Odf => office::inspect(path, format),
        Format::Mp4 => mp4::inspect(path),
        Format::Mp3 => mp3::inspect(path),
    }
}

/// Write a cleaned copy of `src` to `dst`. `dst` may be the same path as
/// `src`: the result is written next to it first and moved into place only
/// once it's complete.
pub fn clean(src: &Path, dst: &Path) -> Result<()> {
    let format = detect(src).ok_or(Error::Unsupported)?;
    let tmp = temp_path(dst);

    let result = match format {
        Format::Jpeg | Format::Png | Format::Webp => image::clean(src, &tmp, format),
        Format::Pdf => pdf::clean(src, &tmp),
        Format::Ooxml | Format::Odf => office::clean(src, &tmp, format),
        Format::Mp4 => mp4::clean(src, &tmp),
        Format::Mp3 => mp3::clean(src, &tmp),
    };

    match result.and_then(|_| fs::rename(&tmp, dst).map_err(Error::from)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// `photo.jpg` → `photo_clean.jpg`, or `photo_clean-2.jpg` if that's taken.
pub fn clean_name(src: &Path) -> PathBuf {
    let stem = src.file_stem().unwrap_or_default().to_string_lossy();
    let ext = src
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let dir = src.parent().unwrap_or(Path::new(""));

    let mut candidate = dir.join(format!("{stem}_clean{ext}"));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{stem}_clean-{n}{ext}"));
        n += 1;
    }
    candidate
}

fn temp_path(dst: &Path) -> PathBuf {
    let name = dst.file_name().unwrap_or_default().to_string_lossy();
    dst.with_file_name(format!(".{name}.kondata-tmp"))
}
