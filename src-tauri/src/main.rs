#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::{Path, PathBuf};

use kondata_core::{Error, Field};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// Folders dropped on the window are walked up to this many files.
const MAX_FILES: usize = 5000;

#[derive(Serialize)]
struct Item {
    path: String,
    name: String,
    folder: String,
    size: u64,
    format: Option<&'static str>,
    fields: Vec<Field>,
    notes: Vec<String>,
    error: Option<Failure>,
}

#[derive(Serialize)]
struct Outcome {
    path: String,
    output: Option<String>,
    /// Fields still present afterwards: sensitive ones we failed to remove,
    /// plus the few kept on purpose (orientation).
    kept: usize,
    remaining: usize,
    error: Option<Failure>,
}

#[derive(Serialize)]
struct Failure {
    code: &'static str,
    detail: String,
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        let code = match &e {
            Error::Unsupported => "unsupported",
            Error::Encrypted => "encrypted",
            Error::Malformed(_) => "malformed",
            Error::Io(_) => "io",
        };
        Failure {
            code,
            detail: e.to_string(),
        }
    }
}

/// Files passed on the command line, e.g. from "Open with" in a file manager.
#[tauri::command]
fn launch_paths() -> Vec<String> {
    std::env::args()
        .skip(1)
        .filter_map(|a| fs::canonicalize(a).ok())
        .map(|p| display(&simplify(&p)))
        .collect()
}

/// Windows' canonical paths start with `\\?\`, which nobody wants to read.
fn simplify(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

#[tauri::command]
async fn scan(paths: Vec<String>) -> Vec<Item> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut files = Vec::new();
        for p in paths {
            let p = PathBuf::from(p);
            if p.is_dir() {
                walk(&p, &mut files, 0);
            } else {
                files.push(p);
            }
        }
        files.truncate(MAX_FILES);
        files.iter().map(|p| inspect(p)).collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
async fn clean(app: AppHandle, paths: Vec<String>, overwrite: bool) -> Vec<Outcome> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .into_iter()
            .map(|p| {
                let outcome = clean_one(Path::new(&p), overwrite);
                let _ = app.emit("cleaned", &outcome);
                outcome
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

fn clean_one(src: &Path, overwrite: bool) -> Outcome {
    let dst = if overwrite {
        src.to_path_buf()
    } else {
        kondata_core::clean_name(src)
    };
    let result = kondata_core::clean(src, &dst).and_then(|_| kondata_core::inspect(&dst));
    match result {
        Ok(after) => Outcome {
            path: display(src),
            output: Some(display(&dst)),
            kept: after.fields.len(),
            remaining: after.sensitive_count(),
            error: None,
        },
        Err(e) => Outcome {
            path: display(src),
            output: None,
            kept: 0,
            remaining: 0,
            error: Some(e.into()),
        },
    }
}

fn inspect(path: &Path) -> Item {
    let mut item = Item {
        path: display(path),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        folder: path.parent().map(display).unwrap_or_default(),
        size: fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        format: None,
        fields: Vec::new(),
        notes: Vec::new(),
        error: None,
    };
    match kondata_core::inspect(path) {
        Ok(r) => {
            item.format = Some(r.format.label());
            item.fields = r.fields;
            item.notes = r.notes;
        }
        Err(e) => item.error = Some(e.into()),
    }
    item
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 8 || out.len() >= MAX_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let hidden = p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if hidden {
            continue;
        }
        if p.is_dir() {
            walk(&p, out, depth + 1);
        } else if kondata_core::detect(&p).is_some() {
            out.push(p);
        }
    }
}

fn display(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![launch_paths, scan, clean])
        .run(tauri::generate_context!())
        .expect("failed to start");
}
