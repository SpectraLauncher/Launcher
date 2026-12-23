//! Maps other people made: a zip with one or more worlds somewhere inside.

use std::collections::BTreeSet;
use std::io::{Cursor, Read};
use std::path::Path;

use super::import::join_safe;
use crate::error::{AppError, AppResult};
use crate::paths;

type Zip = zip::ZipArchive<Cursor<Vec<u8>>>;

fn open(bytes: Vec<u8>) -> AppResult<Zip> {
    zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| AppError::invalid(format!("not a readable zip: {e}")))
}

/// The folders of a zip that are worlds, each ending with `/`; the whole zip is "".
/// A world kept inside another one, such as a backup, is a part of that one.
fn worlds<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let all: BTreeSet<&str> = names.filter(|name| !name.starts_with("__MACOSX/"))
        .filter_map(|name| name.strip_suffix("level.dat")).filter(|folder| folder.is_empty() || folder.ends_with('/')).collect();
    let mut out: Vec<String> = Vec::new();
    for folder in all {
        if !out.iter().any(|kept| folder.starts_with(kept.as_str())) { out.push(folder.to_owned()); }
    }
    out
}

pub(super) fn is_map(path: &Path) -> bool {
    std::fs::File::open(path).ok().and_then(|file| zip::ZipArchive::new(file).ok())
        .is_some_and(|zip| !worlds(zip.file_names()).is_empty())
}

/// A folder name every system takes, without the color codes map makers like.
fn folder_name(name: &str) -> String {
    let mut out = String::new();
    let mut letters = name.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '§' => { letters.next(); }
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => out.push('_'),
            letter if letter.is_control() => {}
            letter => out.push(letter),
        }
    }
    let out: String = out.trim().chars().take(80).collect();
    let out = out.trim_end_matches(['.', ' ']);
    if out.is_empty() { "Map".into() } else { out.into() }
}

/// Puts the worlds of a downloaded map among the instance's, each under a name that is free,
/// and returns those names. A world shows up there only once it is whole.
pub(super) fn unpack(instance_id: &str, bytes: Vec<u8>, name: &str) -> AppResult<Vec<String>> {
    let mut zip = open(bytes)?;
    let found = worlds(zip.file_names());
    if found.is_empty() {
        // "UNZIP THIS.zip": the map is one more zip further in.
        let inner: Vec<String> = zip.file_names().filter(|name| name.to_lowercase().ends_with(".zip") && !name.starts_with("__MACOSX/")).map(str::to_owned).collect();
        for path in inner {
            let mut bytes = Vec::new();
            let mut entry = zip.by_name(&path).map_err(|e| e.to_string())?;
            fits(instance_id, entry.size())?;
            let size = entry.size();
            entry.by_ref().take(size).read_to_end(&mut bytes)?;
            if open(bytes.clone()).is_ok_and(|zip| !worlds(zip.file_names()).is_empty()) { return unpack(instance_id, bytes, name); }
        }
        return Err(AppError::invalid("there is no world in this file"));
    }

    let mut size = 0;
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|e| e.to_string())?;
        if found.iter().any(|folder| entry.name().starts_with(folder.as_str())) { size += entry.size(); }
    }
    fits(instance_id, size)?;

    let saves = paths::instance_game_dir(instance_id).join("saves");
    std::fs::create_dir_all(&saves)?;
    let mut placed = Vec::new();
    for folder in found {
        let own = folder.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let base = folder_name(if own.is_empty() { name } else { own });
        let unfinished = paths::instance_dir(instance_id).join(format!("map-{}", uuid::Uuid::new_v4()));
        let done = extract(&mut zip, &folder, &unfinished).and_then(|_| {
            let free = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base} ({n})"))).find(|name| !saves.join(name).exists()).unwrap_or(base);
            std::fs::rename(&unfinished, saves.join(&free))?;
            Ok(free)
        });
        if done.is_err() { let _ = std::fs::remove_dir_all(&unfinished); }
        placed.push(done?);
    }
    Ok(placed)
}

fn fits(instance_id: &str, size: u64) -> AppResult<()> {
    match super::data_folder::disk(&paths::instance_dir(instance_id)) {
        Some((_, free)) if free < size => Err(AppError::new("disk_full", format!("the map needs {size} bytes and {free} are free"))),
        _ => Ok(()),
    }
}

fn extract(zip: &mut Zip, folder: &str, to: &Path) -> AppResult<()> {
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.name().strip_prefix(folder).filter(|rel| !rel.is_empty()).map(str::to_owned) else { continue };
        let path = join_safe(to, &rel)?;
        if entry.is_dir() {
            std::fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
        // Never more than the zip says, which is what was checked against the free space.
        let size = entry.size();
        std::io::copy(&mut entry.by_ref().take(size), &mut std::fs::File::create(&path)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    /// Needs the internet: cargo test -- --ignored a_map_from_curseforge_lands_in_the_worlds
    #[tokio::test]
    #[ignore]
    #[allow(clippy::await_holding_lock)]
    async fn a_map_from_curseforge_lands_in_the_worlds() {
        let _lock = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-live-map-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        std::fs::create_dir_all(paths::instance_game_dir("one")).unwrap();
        let done = super::super::curseforge::install_with_deps("one", "563455", "3590460", &None, &None, &Default::default()).await.unwrap();
        assert_eq!(serde_json::to_value(&done).unwrap()["added"][0]["kind"], "world");
        let worlds: Vec<_> = std::fs::read_dir(paths::instance_game_dir("one").join("saves")).unwrap().map(|entry| entry.unwrap().path()).collect();
        assert!(worlds.len() == 1 && worlds[0].join("level.dat").is_file(), "{worlds:?}");
        assert!(super::super::modrinth::installed_items("one").is_empty(), "a world is not content to update");
        std::env::remove_var("SPECTRA_DATA_DIR");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn worlds_are_found_wherever_the_map_keeps_them() {
        let find = |names: &[&str]| worlds(names.iter().copied());
        assert_eq!(find(&["level.dat", "region/r.0.0.mca", "backup/level.dat"]), [""]);
        assert_eq!(find(&["Pack/A/level.dat", "Pack/B/level.dat", "Pack/A/old/level.dat", "__MACOSX/Pack/A/level.dat", "Pack/not-level.dat"]), ["Pack/A/", "Pack/B/"]);
        assert!(find(&["readme.txt", "assets/level.dat.txt"]).is_empty());
    }

    #[test]
    fn a_map_becomes_a_world_without_touching_the_others() {
        let _lock = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-map-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        let saves = paths::instance_game_dir("one").join("saves");
        std::fs::create_dir_all(saves.join("Sky")).unwrap();
        std::fs::write(saves.join("Sky/level.dat"), "mine").unwrap();
        let read = |path: &str| std::fs::read_to_string(saves.join(path)).unwrap_or_default();

        let map = zip_of(&[("Pack/Sky/level.dat", b"map"), ("Pack/Sky/region/r.0.0.mca", b"land"), ("Pack/readme.txt", b"hi")]);
        assert_eq!(unpack("one", map.clone(), "Sky Pack").unwrap(), ["Sky (2)"]);
        assert_eq!((read("Sky/level.dat").as_str(), read("Sky (2)/level.dat").as_str(), read("Sky (2)/region/r.0.0.mca").as_str()), ("mine", "map", "land"));

        // A map that is the whole zip takes the project's name; one more zip around it is fine.
        let bare = zip_of(&[("level.dat", b"bare")]);
        assert_eq!(unpack("one", zip_of(&[("UNZIP THIS.zip", &bare), ("credits.txt", b"")]), "§aMoss: v4.0.").unwrap(), ["Moss_ v4.0"]);
        assert_eq!(read("Moss_ v4.0/level.dat"), "bare");

        let before = std::fs::read_dir(&saves).unwrap().count();
        assert!(unpack("one", zip_of(&[("notes.txt", b"")]), "x").is_err());
        assert!(unpack("one", zip_of(&[("W/level.dat", b""), ("W/../../../evil.txt", b"")]), "x").is_err());
        assert_eq!(std::fs::read_dir(&saves).unwrap().count(), before);
        assert_eq!(std::fs::read_dir(paths::instance_dir("one")).unwrap().count(), 1, "nothing unfinished stays");
        assert!(!root.join("evil.txt").exists());

        std::env::remove_var("SPECTRA_DATA_DIR");
        std::fs::remove_dir_all(root).unwrap();
    }
}
