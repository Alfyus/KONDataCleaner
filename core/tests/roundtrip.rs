use std::fs;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kondata-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn roundtrip(name: &str) {
    let src = fixture(name);
    let before = kondata_core::inspect(&src).unwrap();
    assert!(
        before.sensitive_count() > 0,
        "{name}: nothing found to begin with"
    );

    let dst = scratch(name);
    kondata_core::clean(&src, &dst).unwrap();
    let after = kondata_core::inspect(&dst).unwrap();
    let left: Vec<_> = after.fields.iter().filter(|f| f.sensitive).collect();
    assert!(left.is_empty(), "{name}: still has {left:?}");
    fs::remove_file(dst).ok();
}

#[test]
fn jpeg() {
    roundtrip("photo.jpg");
}

#[test]
fn png() {
    roundtrip("screenshot.png");
}

#[test]
fn webp() {
    roundtrip("photo.webp");
}

#[test]
fn pdf() {
    roundtrip("report.pdf");
}

#[test]
fn docx() {
    roundtrip("offer.docx");
}

#[test]
fn odt() {
    roundtrip("letter.odt");
}

#[test]
fn mp4() {
    roundtrip("clip.mp4");
}

#[test]
fn mp3() {
    roundtrip("voice.mp3");
}

#[test]
fn keeps_orientation() {
    let dst = scratch("rotated.jpg");
    kondata_core::clean(&fixture("photo.jpg"), &dst).unwrap();
    let r = kondata_core::inspect(&dst).unwrap();
    assert!(r.fields.iter().any(|f| f.name == "Orientation"));
    fs::remove_file(dst).ok();
}

#[test]
fn clean_in_place() {
    let dst = scratch("in-place.mp3");
    fs::copy(fixture("voice.mp3"), &dst).unwrap();
    kondata_core::clean(&dst, &dst).unwrap();
    assert_eq!(kondata_core::inspect(&dst).unwrap().sensitive_count(), 0);
    fs::remove_file(dst).ok();
}

#[test]
fn unknown_files_are_refused() {
    let dst = scratch("notes.txt");
    fs::write(&dst, "hello").unwrap();
    assert!(kondata_core::inspect(&dst).is_err());
    fs::remove_file(dst).ok();
}

#[test]
fn empty_gps_is_not_a_location() {
    let r = kondata_core::inspect(&fixture("no_location.jpg")).unwrap();
    let gps: Vec<_> = r.fields.iter().filter(|f| f.group == "location").collect();
    assert!(gps.is_empty(), "placeholder GPS shown as data: {gps:?}");
    assert!(r.fields.iter().any(|f| f.name == "Model"));
}
