//! The file browser of an instance. Every path is relative to the game folder, and a link
//! that leads out of it is not followed.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::commands::{import, jobs};
use crate::error::{AppError, AppResult};
use crate::paths;

const LARGEST_TEXT: u64 = 2 * 1024 * 1024;

#[derive(Serialize)]
pub struct FileEntry {
    name: String,
    path: String,
    is_dir: bool,
    size: u64,
    modified: u64,
}

fn inside(id: &str, rel: &str) -> AppResult<PathBuf> {
    let base = paths::instance_game_dir(id);
    let path = import::join_safe(&base, rel)?;
    let outside = || AppError::invalid(format!("{rel} leads out of the instance"));
    // A file that does not exist yet is judged by its folder.
    let existing = path.ancestors().find(|p| p.symlink_metadata().is_ok()).ok_or_else(outside)?;
    if !existing.canonicalize()?.starts_with(base.canonicalize()?) { return Err(outside()); }
    Ok(path)
}

/// The game folder itself can be listed, but not renamed or removed.
fn entry(id: &str, rel: &str) -> AppResult<PathBuf> {
    let path = inside(id, rel)?;
    if path == paths::instance_game_dir(id) { return Err(AppError::invalid("the game folder has to stay")); }
    Ok(path)
}

fn plain_name(name: &str) -> AppResult<&str> {
    let name = name.trim();
    let bad = name.is_empty() || name == "." || name == ".." || name.ends_with('.')
        || name.chars().any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c));
    if bad { Err(AppError::invalid(format!("{name} cannot be a file name"))) } else { Ok(name) }
}

fn list(id: &str, rel: &str) -> AppResult<Vec<FileEntry>> {
    let mut entries: Vec<FileEntry> = std::fs::read_dir(inside(id, rel)?)?.flatten().map(|e| {
        let path = e.path();
        let meta = std::fs::metadata(&path).or_else(|_| e.metadata()).ok();
        FileEntry {
            name: e.file_name().to_string_lossy().into_owned(),
            is_dir: path.is_dir(),
            size: meta.as_ref().filter(|m| m.is_file()).map_or(0, |m| m.len()),
            modified: meta.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64),
            path: path.to_string_lossy().into_owned(),
        }
    }).collect();
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(entries)
}

fn read(id: &str, rel: &str) -> AppResult<String> {
    let path = inside(id, rel)?;
    if std::fs::metadata(&path)?.len() > LARGEST_TEXT { return Err(AppError::invalid("the file is too big to open here")); }
    String::from_utf8(std::fs::read(path)?).ok().filter(|text| !text.contains('\0')).ok_or_else(|| AppError::invalid("this is not a text file"))
}

fn rename(id: &str, rel: &str, name: &str) -> AppResult<()> {
    let from = entry(id, rel)?;
    let to = from.with_file_name(plain_name(name)?);
    // Changing only the size of letters finds the same file on Windows.
    let same = to.exists() && to.canonicalize()? == from.canonicalize()?;
    if to.exists() && !same { return Err(AppError::invalid(format!("{name} already exists"))); }
    Ok(std::fs::rename(from, to)?)
}

fn delete(id: &str, rel: &str) -> AppResult<()> {
    let path = entry(id, rel)?;
    let meta = path.symlink_metadata()?;
    Ok(if meta.is_dir() { std::fs::remove_dir_all(path)? } else { std::fs::remove_file(path)? })
}

/// Copies files into a folder. One that is already there is left alone and named in the answer.
fn add(id: &str, rel: &str, files: &[String]) -> AppResult<Vec<String>> {
    let folder = inside(id, rel)?;
    let mut taken = Vec::new();
    for file in files.iter().map(Path::new) {
        let Some(name) = file.file_name() else { continue };
        let target = folder.join(name);
        if target.exists() { taken.push(name.to_string_lossy().into_owned()); } else { std::fs::copy(file, target)?; }
    }
    Ok(taken)
}

#[tauri::command]
pub async fn files_list(id: String, rel: String) -> AppResult<Vec<FileEntry>> { crate::blocking(move || list(&id, &rel)).await }

#[tauri::command]
pub async fn files_read(id: String, rel: String) -> AppResult<String> { crate::blocking(move || read(&id, &rel)).await }

#[tauri::command]
pub async fn files_write(id: String, rel: String, text: String) -> AppResult<()> {
    crate::blocking(move || jobs::write(&entry(&id, &rel)?, text.as_bytes())).await
}

#[tauri::command]
pub async fn files_create(id: String, rel: String, name: String, folder: bool) -> AppResult<()> {
    crate::blocking(move || {
        let path = inside(&id, &rel)?.join(plain_name(&name)?);
        Ok(if folder { std::fs::create_dir(path)? } else { std::fs::File::create_new(path).map(drop)? })
    }).await
}

#[tauri::command]
pub async fn files_rename(id: String, rel: String, name: String) -> AppResult<()> { crate::blocking(move || rename(&id, &rel, &name)).await }

#[tauri::command]
pub async fn files_delete(id: String, rel: String) -> AppResult<()> { crate::blocking(move || delete(&id, &rel)).await }

#[tauri::command]
pub async fn files_add(id: String, rel: String, files: Vec<String>) -> AppResult<Vec<String>> { crate::blocking(move || add(&id, &rel, &files)).await }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_stays_inside_the_instance() {
        let _lock = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-files-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        let game = paths::instance_game_dir("one");
        std::fs::create_dir_all(game.join("config")).unwrap();
        std::fs::write(game.join("config/a.txt"), "hello").unwrap();
        std::fs::write(game.join("raw.bin"), [0, 159, 146]).unwrap();
        std::fs::write(root.join("accounts.json"), "secret").unwrap();

        assert_eq!(list("one", "").unwrap().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["config", "raw.bin"]);
        assert_eq!(read("one", "config/a.txt").unwrap(), "hello");
        assert!(read("one", "raw.bin").is_err());
        for rel in ["../../../accounts.json", "/etc/passwd", "config/../../instance.json"] { assert!(read("one", rel).is_err(), "{rel}"); }
        #[cfg(windows)]
        let linked = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(game.join("out")).arg(&root).output().is_ok_and(|o| o.status.success());
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&root, game.join("out")).is_ok();
        assert!(linked);
        assert!(read("one", "out/accounts.json").is_err() && list("one", "out").is_err());
        assert!(delete("one", "").is_err() && rename("one", "raw.bin", "../x").is_err() && rename("one", "raw.bin", "config").is_err());

        rename("one", "config/a.txt", "b.txt").unwrap();
        assert_eq!(add("one", "", &[game.join("config/b.txt").to_string_lossy().into_owned(), game.join("raw.bin").to_string_lossy().into_owned()]).unwrap(), ["raw.bin"]);
        assert!(game.join("b.txt").exists());
        delete("one", "config").unwrap();
        assert!(!game.join("config").exists() && root.join("accounts.json").exists());
        std::env::remove_var("SPECTRA_DATA_DIR");
        std::fs::remove_dir_all(root).unwrap();
    }
}
