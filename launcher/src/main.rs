#![windows_subsystem = "windows"]
//! The single file you double-click: unpacks the buddy to %LOCALAPPDATA%\Programs\ClaudeBuddy and starts him.
use std::{env, fs, path::{Path, PathBuf}, process::Command};

const APP: &[u8] = include_bytes!("../../src-tauri/target/release/claude-buddy.exe");
const LOADER: &[u8] = include_bytes!("../../src-tauri/target/release/WebView2Loader.dll");

fn put(path: &Path, data: &[u8]) -> bool {
    if fs::read(path).is_ok_and(|old| old == data) { return true; }
    // While he is running the file is locked; he keeps running and updates on the next start.
    fs::write(path, data).is_ok()
}

fn main() {
    let dir = PathBuf::from(env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())).join("Programs").join("ClaudeBuddy");
    let _ = fs::create_dir_all(&dir);
    put(&dir.join("WebView2Loader.dll"), LOADER);
    let app = dir.join("claude-buddy.exe");
    put(&app, APP);
    let _ = Command::new(app).current_dir(&dir).spawn();
}
