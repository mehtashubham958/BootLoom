pub mod automation;
pub mod disk;
pub mod iso;
pub mod storage;
pub mod system;

use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, serde::Serialize)]
pub struct TaskProgress {
    pub pct: u8,
    pub label: String,
    pub indeterminate: bool,
}

pub fn emit_progress(app: &AppHandle, pct: u8, label: &str) {
    let _ = app.emit(
        "task-progress",
        TaskProgress {
            pct,
            label: label.to_string(),
            indeterminate: false,
        },
    );
}

pub fn emit_indeterminate(app: &AppHandle, label: &str) {
    let _ = app.emit(
        "task-progress",
        TaskProgress {
            pct: 0,
            label: label.to_string(),
            indeterminate: true,
        },
    );
}

pub fn resolve_resources_dir(app: &AppHandle) -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(res_dir) = app.path().resource_dir() {
        candidates.push(res_dir.join("resources"));
        candidates.push(res_dir.join("_up_").join("resources"));
        candidates.push(res_dir);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("resources"));
            candidates.push(dir.join("_up_").join("resources"));
            if let Some(up1) = dir.parent() {
                candidates.push(up1.join("resources"));
            }
        }
    }
    candidates.push(PathBuf::from("resources"));
    candidates.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../resources")));

    candidates
        .iter()
        .find(|p| {
            p.join("installer").join("Ventoy2Disk.sh").is_file()
                || p.join("theme").is_dir()
                || p.join("installer").join("ventoy").is_dir()
        })
        .cloned()
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../resources")))
}
