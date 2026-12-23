use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::store;

pub const APP_DIR_NAME: &str = "SpectraLauncher";
/// Stays in the default folder when the player moves the rest, and says where it is.
pub const PLACE_FILE: &str = "location.json";
/// Used for a moment when the chosen folder cannot be reached, so that nothing is written
/// where the player would not find it later.
pub const UNAVAILABLE: &str = "unavailable";

#[cfg(test)]
pub static DATA_DIR_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
pub fn lock_data_dir() -> std::sync::MutexGuard<'static, ()> {
    DATA_DIR_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn data_root() -> PathBuf {
    if let Ok(custom) = std::env::var("SPECTRA_DATA_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    PLACE.0.clone()
}

static PLACE: LazyLock<(PathBuf, Option<PathBuf>)> = LazyLock::new(|| place(&default_root()));

pub fn default_root() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_DIR_NAME)
}

/// The folder the player chose, when it is not there now, such as on a disk that is unplugged.
pub fn missing() -> Option<PathBuf> {
    if std::env::var_os("SPECTRA_DATA_DIR").is_some() { None } else { PLACE.1.clone() }
}

#[derive(Serialize, Deserialize)]
pub struct Place {
    pub root: PathBuf,
    /// The folder everything was moved from, until it is removed.
    #[serde(default)]
    pub old: Option<PathBuf>,
}

impl Place {
    pub fn load(default: &Path) -> Option<Self> {
        store::read_json(&default.join(PLACE_FILE)).unwrap_or_else(|e| {
            eprintln!("{}", e.message);
            None
        })
    }

    pub fn save(&self, default: &Path) -> AppResult<()> { store::write_json(&default.join(PLACE_FILE), self) }
}

/// Where the data is, and the chosen folder when it is missing.
pub fn place(default: &Path) -> (PathBuf, Option<PathBuf>) {
    match Place::load(default) {
        None => (default.into(), None),
        // An empty folder is what an unplugged disk leaves behind on Linux.
        Some(place) if place.root.join("instances").is_dir() => (place.root, None),
        Some(place) => (default.join(UNAVAILABLE), Some(place.root)),
    }
}

pub fn launcher_config_file() -> PathBuf {
    data_root().join("launcher.json")
}

pub fn accounts_file() -> PathBuf {
    data_root().join("accounts.json")
}

pub fn spectra_account_file() -> PathBuf {
    data_root().join("spectra-account.json")
}

pub fn instances_dir() -> PathBuf {
    data_root().join("instances")
}

/// What the player wants in every new instance, such as `options.txt`.
pub fn template_dir() -> PathBuf {
    data_root().join("template")
}

/// OneDrive takes files away from the disk and locks them while it sends them, which breaks
/// games in the middle of playing.
pub fn in_onedrive(path: &std::path::Path) -> bool {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    path.components().any(|part| {
        let name = part.as_os_str().to_string_lossy();
        name == "OneDrive" || name.starts_with("OneDrive - ")
    })
}

pub fn instance_dir(id: &str) -> PathBuf {
    instances_dir().join(id)
}

pub fn instance_config_file(id: &str) -> PathBuf {
    instance_dir(id).join("instance.json")
}

pub fn instance_game_dir(id: &str) -> PathBuf {
    instance_dir(id).join("minecraft")
}

pub fn instance_content_index(id: &str) -> PathBuf {
    instance_dir(id).join("content.json")
}

pub fn instance_icon_file(id: &str) -> PathBuf {
    instance_dir(id).join("icon.png")
}

pub fn instance_lock_file(id: &str) -> PathBuf {
    instance_dir(id).join("instance.lock")
}

pub fn runtimes_dir() -> PathBuf {
    data_root().join("runtimes")
}

pub fn shared_assets_dir() -> PathBuf {
    data_root().join("assets")
}

pub fn shared_libraries_dir() -> PathBuf {
    data_root().join("libraries")
}

pub fn versions_dir() -> PathBuf {
    data_root().join("versions")
}

pub fn skins_dir() -> PathBuf {
    data_root().join("skins")
}

pub fn cache_dir() -> PathBuf {
    data_root().join("cache")
}

pub fn shared_sync_dir() -> PathBuf {
    data_root().join("shared")
}

pub fn sync_state_file() -> PathBuf {
    shared_sync_dir().join("sync.json")
}

pub fn sync_servers_file() -> PathBuf {
    shared_sync_dir().join("servers.json")
}

pub fn sync_options_file() -> PathBuf {
    shared_sync_dir().join("options.json")
}

pub fn sync_history_file() -> PathBuf {
    shared_sync_dir().join("command_history.txt")
}

pub fn sync_hotbar_file() -> PathBuf {
    shared_sync_dir().join("hotbar.nbt")
}

pub fn sync_packs_dir() -> PathBuf {
    shared_sync_dir().join("resourcepacks")
}

pub fn sync_packs_file() -> PathBuf {
    shared_sync_dir().join("resourcepacks.json")
}

pub fn symbols_dir() -> PathBuf {
    data_root().join("symbols")
}

pub fn addons_dir() -> PathBuf {
    data_root().join("addons")
}

pub fn addons_state_file() -> PathBuf {
    addons_dir().join("installed.json")
}

pub fn addons_staging_dir() -> PathBuf {
    addons_dir().join(".staging")
}

pub fn logs_dir() -> PathBuf {
    data_root().join("logs")
}

pub fn ensure_base_dirs() -> std::io::Result<()> {
    for dir in [
        data_root(),
        instances_dir(),
        runtimes_dir(),
        skins_dir(),
        symbols_dir(),
        cache_dir(),
        logs_dir(),
    ] {
        std::fs::create_dir_all(dir)?;
    }
    Ok(())
}

/// The app identifier up to 1.3.3.
const OLD_IDENTIFIER: &str = "pl.makoto.spectra-launcher";

/// The webview keeps the library layout, favourites, outfits, theme and language
/// in a folder named after the app identifier, so a new identifier would start
/// with none of them. Moves that folder over from the old name once.
pub fn move_webview_data(identifier: &str) {
    #[cfg(target_os = "macos")]
    let places = dirs::home_dir().map(|home| {
        let library = home.join("Library");
        vec![
            (library.join("WebKit"), ""),
            (library.join("HTTPStorages"), ""),
            (library.join("HTTPStorages"), ".binarycookies"),
        ]
    });
    #[cfg(not(target_os = "macos"))]
    let places = dirs::data_local_dir().map(|dir| vec![(dir, "")]);

    for (parent, suffix) in places.unwrap_or_default() {
        let old = parent.join(format!("{OLD_IDENTIFIER}{suffix}"));
        let new = parent.join(format!("{identifier}{suffix}"));
        if let Err(e) = move_once(&old, &new) {
            eprintln!("could not move {} to {}: {e}", old.display(), new.display());
        }
    }
}

/// Right after an update the old webview may still hold its files for a moment,
/// and Windows refuses to rename a folder in use, so this tries for a few seconds.
fn move_once(old: &std::path::Path, new: &std::path::Path) -> std::io::Result<()> {
    if !old.exists() || new.exists() {
        return Ok(());
    }
    let mut attempt = 0;
    loop {
        match std::fs::rename(old, new) {
            Err(_) if attempt < 20 => attempt += 1,
            result => return result,
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

#[derive(serde::Serialize)]
pub struct LauncherPaths {
    pub data_root: String,
    pub instances: String,
    pub runtimes: String,
    pub skins: String,
    pub cache: String,
    pub logs: String,
    pub missing: Option<PathBuf>,
    /// The folder is set from outside, so the launcher cannot move it.
    pub fixed: bool,
}

#[tauri::command]
pub fn get_launcher_paths() -> LauncherPaths {
    LauncherPaths {
        data_root: data_root().to_string_lossy().into_owned(),
        instances: instances_dir().to_string_lossy().into_owned(),
        runtimes: runtimes_dir().to_string_lossy().into_owned(),
        skins: skins_dir().to_string_lossy().into_owned(),
        cache: cache_dir().to_string_lossy().into_owned(),
        logs: logs_dir().to_string_lossy().into_owned(),
        missing: missing(),
        fixed: std::env::var_os("SPECTRA_DATA_DIR").is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview_data_moves_once_and_never_overwrites() {
        let root = std::env::temp_dir().join(format!("spectra-webview-{}", uuid::Uuid::new_v4()));
        let (old, new) = (root.join("old"), root.join("new"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("layout"), "mine").unwrap();

        // Held open for a moment, as by a webview that is still closing.
        let held = std::fs::File::open(old.join("layout")).unwrap();
        let closing = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(600));
            drop(held);
        });
        move_once(&old, &new).unwrap();
        closing.join().unwrap();
        assert!(!old.exists());
        assert_eq!(std::fs::read_to_string(new.join("layout")).unwrap(), "mine");

        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("layout"), "stale").unwrap();
        move_once(&old, &new).unwrap();
        assert_eq!(std::fs::read_to_string(new.join("layout")).unwrap(), "mine");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn onedrive_folders_are_recognized() {
        let inside = |path: &str| super::in_onedrive(std::path::Path::new(path));
        assert!(inside("X:/Users/me/OneDrive/SpectraLauncher") && inside("X:/Users/me/OneDrive - School/Games"));
        assert!(!inside("X:/Users/me/AppData/Roaming/SpectraLauncher") && !inside("X:/OneDriveBackup/x"));
    }
}
