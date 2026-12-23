use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::commands::instances;
use crate::error::{AppError, AppResult};
use crate::models::Instance;
use crate::{paths, store};

#[derive(Serialize)]
pub struct StorageEntry {
    /// The name the interface has for this folder.
    pub key: &'static str,
    pub bytes: u64,
}

#[derive(Serialize)]
pub struct InstanceUsage {
    pub id: String,
    pub name: String,
    pub bytes: u64,
}

#[derive(Serialize)]
pub struct StorageUsage {
    pub total: u64,
    /// What the mods shared by instances would take more as separate copies.
    pub shared: u64,
    pub entries: Vec<StorageEntry>,
    pub instances: Vec<InstanceUsage>,
}

/// Every folder the storage page names. Adding one takes a line here and a
/// label under `settings.storage.entry`.
fn folder(key: &str) -> Option<PathBuf> {
    Some(match key {
        "root" => paths::data_root(),
        "instances" => paths::instances_dir(),
        "assets" => paths::shared_assets_dir(),
        "libraries" => paths::shared_libraries_dir(),
        "versions" => paths::versions_dir(),
        "runtimes" => paths::runtimes_dir(),
        "cache" => paths::cache_dir(),
        "shared" => paths::shared_sync_dir(),
        "skins" => paths::skins_dir(),
        "addons" => paths::addons_dir(),
        "logs" => paths::logs_dir(),
        "template" => paths::template_dir(),
        _ => return None,
    })
}

const ENTRIES: &[&str] = &["assets", "libraries", "versions", "runtimes", "cache", "shared", "skins", "addons", "logs"];

/// Links are not followed, so nothing outside the folder is counted.
pub fn size_of(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_symlink() => 0,
            Ok(t) if t.is_dir() => size_of(&e.path()),
            Ok(_) => e.metadata().map(|m| m.len()).unwrap_or(0),
            Err(_) => 0,
        })
        .sum()
}

#[tauri::command]
pub async fn storage_usage() -> AppResult<StorageUsage> {
    crate::blocking(|| {
        let entries: Vec<StorageEntry> = ENTRIES
            .iter()
            .map(|key| StorageEntry { key, bytes: folder(key).map(|p| size_of(&p)).unwrap_or(0) })
            .collect();

        let mut instances: Vec<InstanceUsage> = std::fs::read_dir(paths::instances_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| {
                let id = e.file_name().to_string_lossy().into_owned();
                let name = store::read_json::<Instance>(&paths::instance_config_file(&id))
                    .ok()
                    .flatten()
                    .map(|i| i.name)
                    .unwrap_or_else(|| id.clone());
                InstanceUsage { name, bytes: size_of(&e.path()), id }
            })
            .collect();
        instances.sort_by(|a, b| b.bytes.cmp(&a.bytes));

        let total = entries.iter().map(|e| e.bytes).sum::<u64>() + instances.iter().map(|i| i.bytes).sum::<u64>();
        let shared = super::shared_files::saved();
        Ok(StorageUsage { total: total.saturating_sub(shared), shared, entries, instances })
    })
    .await
}

/// Empties a folder the launcher fills again by itself. Returns the bytes freed.
#[tauri::command]
pub async fn clean_storage(key: String) -> AppResult<u64> {
    crate::blocking(move || {
        if !["cache", "logs"].contains(&key.as_str()) {
            return Err(AppError::invalid(format!("refusing to empty {key}")));
        }
        let dir = folder(&key).ok_or_else(|| AppError::not_found("no such folder"))?;
        Ok(empty(&dir))
    })
    .await
}

fn empty(dir: &Path) -> u64 {
    let before = size_of(dir);
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        // A file in use, such as the log being written, simply stays.
        let _ = match entry.file_type() {
            Ok(t) if t.is_dir() && !t.is_symlink() => std::fs::remove_dir_all(entry.path()),
            _ => std::fs::remove_file(entry.path()),
        };
    }
    before.saturating_sub(size_of(dir))
}

#[tauri::command]
pub async fn open_storage_folder(key: String) -> AppResult<()> {
    crate::blocking(move || {
        let dir = folder(&key).ok_or_else(|| AppError::not_found("no such folder"))?;
        std::fs::create_dir_all(&dir)?;
        instances::open_in_file_manager(&dir)
    })
    .await
}

/// Removes a Java the launcher downloaded; it comes back when a game needs it.
/// Anything outside the launcher's own folder is not ours to delete.
#[tauri::command]
pub async fn remove_java_runtime(path: String) -> AppResult<()> {
    crate::blocking(move || {
        let dir = owned_runtime(&paths::runtimes_dir(), Path::new(&path))
            .ok_or_else(|| AppError::invalid("this Java was not installed by the launcher"))?;
        std::fs::remove_dir_all(dir)?;
        Ok(())
    })
    .await
}

/// The folder directly under `runtimes` that holds `java`, if it is there at all.
fn owned_runtime(runtimes: &Path, java: &Path) -> Option<PathBuf> {
    let runtimes = runtimes.canonicalize().ok()?;
    let java = java.canonicalize().ok()?;
    let first = java.strip_prefix(&runtimes).ok()?.components().next()?;
    let dir = runtimes.join(first);
    dir.is_dir().then_some(dir)
}

#[derive(Serialize)]
pub struct SystemInfo {
    pub os: Option<String>,
    pub cpu: Option<String>,
    pub memory_mb: u64,
}

#[tauri::command]
pub fn in_onedrive() -> bool { paths::in_onedrive(&paths::data_root()) }

#[tauri::command]
pub async fn get_system_info() -> AppResult<SystemInfo> {
    crate::blocking(|| {
        let mut sys = sysinfo::System::new();
        sys.refresh_memory();
        sys.refresh_cpu_all();
        Ok(SystemInfo {
            os: sysinfo::System::long_os_version(),
            cpu: sys.cpus().first().map(|c| c.brand().trim().to_string()).filter(|b| !b.is_empty()),
            memory_mb: sys.total_memory() / (1024 * 1024),
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("spectra-storage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn counts_and_empties_nested_folders() {
        let dir = scratch("size");
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join("one"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("a/b/two"), [0u8; 32]).unwrap();
        assert_eq!(size_of(&dir), 42);
        assert_eq!(empty(&dir), 42);
        assert!(dir.is_dir(), "the folder itself stays");
        assert_eq!(size_of(&dir), 0);
        assert_eq!(size_of(&dir.join("missing")), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_the_launchers_own_java_can_be_removed() {
        let dir = scratch("java");
        let runtimes = dir.join("runtimes");
        std::fs::create_dir_all(runtimes.join("delta/bin")).unwrap();
        std::fs::create_dir_all(dir.join("system/bin")).unwrap();
        std::fs::write(runtimes.join("delta/bin/java"), "").unwrap();
        std::fs::write(dir.join("system/bin/java"), "").unwrap();

        let owned = owned_runtime(&runtimes, &runtimes.join("delta/bin/java")).unwrap();
        assert!(owned.ends_with("delta"));
        assert!(owned_runtime(&runtimes, &dir.join("system/bin/java")).is_none());
        assert!(owned_runtime(&runtimes, &runtimes.join("delta/../../system/bin/java")).is_none());
        assert!(owned_runtime(&runtimes, &runtimes).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
