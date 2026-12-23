//! One copy on the disk for a mod that many instances have. Each file lies in
//! `shared-content` under its SHA-1, and the instances hold hard links to it, which mods
//! and loaders cannot tell from an ordinary file.
//!
//! Only files downloaded from a catalog are shared, never the player's own jars: a program
//! that writes over a linked file changes it in every instance. For the same reason the
//! launcher itself always replaces such a file (`jobs::write`) and never writes into it.

use std::path::{Path, PathBuf};

use crate::error::AppResult;
use crate::models::Instance;
use crate::{paths, store};

fn folder() -> PathBuf { paths::data_root().join("shared-content") }

fn sha1_of(path: &Path) -> std::io::Result<String> {
    use sha1::{Digest, Sha1};
    let mut digest = Sha1::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

#[cfg(unix)]
fn links(path: &Path) -> std::io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(std::fs::metadata(path)?.nlink())
}

#[cfg(windows)]
fn links(path: &Path) -> std::io::Result<u64> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
    let file = std::fs::File::open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open for the whole call and `info` is a valid place to write.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }?;
    Ok(info.nNumberOfLinks.into())
}

/// The file with this hash, if some instance has it. A changed one is thrown out.
pub fn find(sha1: &str) -> Option<Vec<u8>> {
    use sha1::{Digest, Sha1};
    if sha1.len() != 40 || !sha1.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let path = folder().join(sha1.to_ascii_lowercase());
    let bytes = std::fs::read(&path).ok()?;
    if format!("{:x}", Sha1::digest(&bytes)).eq_ignore_ascii_case(sha1) { return Some(bytes); }
    log::warn!("a shared file was changed from outside: {}", path.display());
    let _ = std::fs::remove_file(path);
    None
}

/// A game in the sandbox may write to its own folder, so its mods must not be the very files
/// other instances run.
fn allowed(id: &str) -> bool {
    let Ok(settings) = super::settings::load() else { return false };
    let Ok(Some(instance)) = store::read_json::<Instance>(&paths::instance_config_file(id)) else { return false };
    settings.share_mod_files && !instance.sandbox.as_ref().unwrap_or(&settings.sandbox).enabled
}

fn catalog_files(id: &str) -> Vec<PathBuf> {
    super::modrinth::read_content_index(id).items.into_iter().filter(|item| item.provider != "local").flat_map(|item| {
        let folder = paths::instance_game_dir(id).join(super::share::folder_for_kind(&item.kind));
        [folder.join(&item.filename), folder.join(format!("{}.disabled", item.filename))]
    }).filter(|path| path.is_file()).collect()
}

/// Links the instance's downloaded files with the same ones in other instances.
pub fn share(id: &str) {
    if !allowed(id) { return; }
    let turn = super::jobs::turn(id);
    let _turn = turn.blocking_lock();
    for path in catalog_files(id) {
        if links(&path).ok() != Some(1) { continue; }
        if let Err(e) = link(&path) { log::info!("{} keeps its own copy: {}", path.display(), e.message); }
    }
}

fn link(path: &Path) -> AppResult<()> {
    let folder = folder();
    std::fs::create_dir_all(&folder)?;
    let sha1 = sha1_of(path)?;
    let shared = folder.join(&sha1);
    if !shared.exists() || sha1_of(&shared)? != sha1 {
        // A copy, not the file itself: that one may still carry rights a sandboxed game had.
        let part = folder.join(format!("{}.part", uuid::Uuid::new_v4()));
        std::fs::copy(path, &part)?;
        std::fs::rename(part, &shared)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    let part = path.with_file_name(name);
    let _ = std::fs::remove_file(&part);
    std::fs::hard_link(&shared, &part)?;
    // The player can remove a mod at any time.
    let placed = if path.is_file() { std::fs::rename(&part, path) } else { Ok(()) };
    if placed.is_err() || !path.is_file() { let _ = std::fs::remove_file(&part); }
    Ok(placed?)
}

/// Gives the instance files of its own again, before a start that needs them.
pub fn separate(id: &str) -> AppResult<()> {
    if allowed(id) { return Ok(()); }
    let game = paths::instance_game_dir(id);
    for folder in ["mods", "resourcepacks", "shaderpacks", "datapacks"] {
        for entry in std::fs::read_dir(game.join(folder)).into_iter().flatten().flatten() {
            let path = entry.path();
            if !path.is_file() || links(&path)? < 2 { continue; }
            let part = path.with_file_name(format!("{}.part", entry.file_name().to_string_lossy()));
            std::fs::copy(&path, &part)?;
            std::fs::rename(part, path)?;
        }
    }
    Ok(())
}

/// Shares what is new in every instance and drops files that no instance has any more.
pub fn tidy() {
    for entry in std::fs::read_dir(paths::instances_dir()).into_iter().flatten().flatten() {
        share(&entry.file_name().to_string_lossy());
    }
    for entry in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
        if links(&entry.path()).ok() == Some(1) { let _ = std::fs::remove_file(entry.path()); }
    }
}

/// The disk space the shared files would take a second time.
pub fn saved() -> u64 {
    std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|entry| {
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        links(&entry.path()).unwrap_or(1).saturating_sub(2) * size
    }).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Sandbox, Settings};
    use crate::commands::{jobs, modrinth::{ContentIndex, InstalledItem}};

    #[test]
    fn instances_share_a_mod_and_change_it_alone() {
        let _lock = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-shared-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        let mod_in = |id: &str| paths::instance_game_dir(id).join("mods/a.jar");
        let set = |id: &str, protected: bool| store::write_json(&paths::instance_config_file(id), &Instance {
            sandbox: protected.then(|| Sandbox { enabled: true, ..Sandbox::default() }), ..Default::default()
        }).unwrap();
        for id in ["one", "two", "safe"] {
            std::fs::create_dir_all(mod_in(id).parent().unwrap()).unwrap();
            std::fs::write(mod_in(id), "the same mod").unwrap();
            std::fs::write(mod_in(id).with_file_name("mine.jar"), "my own").unwrap();
            let item = InstalledItem { kind: "mod".into(), provider: "modrinth".into(), filename: "a.jar".into(), ..Default::default() };
            crate::commands::modrinth::write_content_index(id, &ContentIndex { items: vec![item] }).unwrap();
            set(id, id == "safe");
        }
        store::write_json(&paths::launcher_config_file(), &Settings { sandbox: Sandbox { enabled: false, ..Sandbox::default() }, ..Default::default() }).unwrap();

        tidy();
        assert_eq!(["one", "two", "safe"].map(|id| links(&mod_in(id)).unwrap()), [3, 3, 1]);
        assert_eq!(links(&mod_in("one").with_file_name("mine.jar")).unwrap(), 1);
        assert_eq!(saved(), 12);
        let sha1 = sha1_of(&mod_in("one")).unwrap();
        assert_eq!(find(&sha1).unwrap(), b"the same mod");
        assert_eq!(find("../../accounts.json"), None);

        jobs::write(&mod_in("one"), b"newer").unwrap();
        assert_eq!(std::fs::read(mod_in("two")).unwrap(), b"the same mod", "the other instance keeps its version");

        set("two", true);
        separate("two").unwrap();
        assert_eq!(links(&mod_in("two")).unwrap(), 1);
        tidy();
        assert_eq!(find(&sha1), None, "nobody shares it any more");
        std::env::remove_var("SPECTRA_DATA_DIR");
        std::fs::remove_dir_all(root).unwrap();
    }
}
