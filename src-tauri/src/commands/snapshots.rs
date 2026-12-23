use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::commands::share::{
    self, folder_for_kind, loader_str, plan_sync, ShareManifest, SyncPlan, FORMAT, ICON,
    KEEP_ON_SYNC, MANIFEST,
};
use crate::commands::{curseforge, import, jobs, modrinth, settings};
use crate::models::Instance;
use crate::{paths, store};
use crate::error::AppResult;

#[derive(Serialize, Deserialize, Clone)]
pub struct Snapshot {
    pub file: String,
    pub label: String,
    pub created: i64,
    pub size: u64,
    pub auto: bool,
    pub items: usize,
}

#[derive(Serialize, Deserialize, Default)]
struct SnapshotIndex {
    #[serde(default)]
    snapshots: Vec<Snapshot>,
}

#[derive(Serialize)]
pub struct RestoreResult {
    pub installed: usize,
    pub removed: usize,
    pub failed: Vec<String>,
    pub needs_curseforge: usize,
}

fn snapshots_dir(id: &str) -> std::path::PathBuf {
    paths::instance_dir(id).join("snapshots")
}

fn index_file(id: &str) -> std::path::PathBuf {
    snapshots_dir(id).join("index.json")
}

fn read_index(id: &str) -> SnapshotIndex {
    store::read_json(&index_file(id)).ok().flatten().unwrap_or_default()
}

fn write_index(id: &str, index: &SnapshotIndex) -> AppResult<()> {
    store::write_json(&index_file(id), index)
}

#[tauri::command]
pub async fn list_snapshots(id: String) -> AppResult<Vec<Snapshot>> {
    crate::blocking(move || {
        let mut list = read_index(&id).snapshots;
        let dir = snapshots_dir(&id);
        list.retain(|s| dir.join(&s.file).exists());
        list.sort_by(|a, b| b.created.cmp(&a.created));
        Ok(list)
    })
    .await
}

#[tauri::command]
pub async fn create_snapshot(
    app: AppHandle,
    id: String,
    label: Option<String>,
    auto: bool,
) -> AppResult<Snapshot> {
    let instance: Instance =
        store::read_json(&paths::instance_config_file(&id))?.ok_or("instance not found")?;

    let items = modrinth::read_content_index(&id).items;
    let (unresolved, _) = share::scan_unresolved(&id, &items);
    let paths_set: HashSet<String> = unresolved.iter().map(|u| u.path.clone()).collect();

    let manifest = ShareManifest {
        format: FORMAT.into(),
        version: 1,
        name: instance.name.clone(),
        mc_version: instance.mc_version.clone(),
        loader: instance.loader.clone(),
        items: items.clone(),
        unresolved: paths_set.iter().cloned().collect(),
    };

    let created = chrono::Utc::now().timestamp_millis();
    let dir = snapshots_dir(&id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("create snapshots dir: {e}"))?;
    let file = format!("{created}.zip");
    let dest = dir.join(&file);

    let _ = app.emit("snapshot://progress", serde_json::json!({ "instance_id": id, "stage": "packing" }));
    share::write_pack(&dest, &manifest, &id, &paths_set, &paths_set, &mut |_| {})?;
    if instance.modpack_project_id.is_some() { add_modpack(&dest, &instance)?; }

    let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    let snapshot = Snapshot {
        file,
        label: label.unwrap_or_default(),
        created,
        size,
        auto,
        items: items.len(),
    };

    let mut index = read_index(&id);
    index.snapshots.push(snapshot.clone());
    prune(&id, &mut index);
    write_index(&id, &index)?;

    let _ = app.emit("snapshot://progress", serde_json::json!({ "instance_id": id, "stage": "done" }));
    Ok(snapshot)
}

/// What an instance keeps about its modpack next to its config: the files the pack brought.
const MODPACK_FILES: [&str; 3] = ["modrinth.index.json", "manifest.json", modrinth::CARRIED];

/// A snapshot also remembers the version of the modpack, so going back is a real return to it.
fn add_modpack(snapshot: &Path, instance: &Instance) -> AppResult<()> {
    let zip_error = |e: zip::result::ZipError| e.to_string();
    let file = std::fs::OpenOptions::new().read(true).write(true).open(snapshot)?;
    let mut zip = zip::ZipWriter::new_append(file).map_err(zip_error)?;
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("modpack/version", options).map_err(zip_error)?;
    zip.write_all(instance.modpack_version_id.as_deref().unwrap_or_default().as_bytes())?;
    for name in MODPACK_FILES {
        let Ok(bytes) = std::fs::read(paths::instance_dir(&instance.id).join(name)) else { continue };
        zip.start_file(format!("modpack/{name}"), options).map_err(zip_error)?;
        zip.write_all(&bytes)?;
    }
    zip.finish().map_err(zip_error)?;
    Ok(())
}

/// Puts back the game version, the loader and the modpack version a snapshot was made with.
fn restore_versions(archive: &mut zip::ZipArchive<std::io::Cursor<Vec<u8>>>, manifest: &ShareManifest, instance: &mut Instance) -> AppResult<()> {
    let mut entry = |name: &str| {
        let mut bytes = Vec::new();
        archive.by_name(&format!("modpack/{name}")).ok()?.read_to_end(&mut bytes).ok()?;
        Some(bytes)
    };
    instance.mc_version = manifest.mc_version.clone();
    instance.loader = manifest.loader.clone();
    if let Some(version) = entry("version").and_then(|bytes| String::from_utf8(bytes).ok()) {
        instance.modpack_version_id = Some(version).filter(|id| !id.is_empty());
    }
    if let Some(carried) = entry(modrinth::CARRIED).and_then(|bytes| serde_json::from_slice::<Vec<String>>(&bytes).ok()) {
        let brought = manifest.items.iter().map(|item| format!("{}/{}", folder_for_kind(&item.kind), item.filename)).collect();
        modrinth::replace_carried(&instance.id, &carried, &brought)?;
    }
    for name in MODPACK_FILES {
        if let Some(bytes) = entry(name) { jobs::write(&paths::instance_dir(&instance.id).join(name), &bytes)?; }
    }
    let config = paths::instance_config_file(&instance.id);
    jobs::keep_copy(&config)?;
    store::write_json(&config, instance)
}

fn prune(id: &str, index: &mut SnapshotIndex) {
    let keep = settings::load()
        .map(|s| s.snapshot_keep.max(1) as usize)
        .unwrap_or(5);

    let mut by_age: Vec<Snapshot> = index.snapshots.iter().filter(|s| s.auto).cloned().collect();
    by_age.sort_by_key(|s| s.created);
    let over = by_age.len().saturating_sub(keep);
    let dir = snapshots_dir(id);
    for old in by_age.into_iter().take(over) {
        let _ = std::fs::remove_file(dir.join(&old.file));
        index.snapshots.retain(|s| s.file != old.file);
    }
}

#[tauri::command]
pub fn delete_snapshot(id: String, file: String) -> AppResult<()> {
    if file.contains('/') || file.contains('\\') || file.contains("..") {
        return Err("bad snapshot name".into());
    }
    let _ = std::fs::remove_file(snapshots_dir(&id).join(&file));
    let mut index = read_index(&id);
    index.snapshots.retain(|s| s.file != file);
    write_index(&id, &index)
}

#[tauri::command]
pub async fn restore_snapshot(
    app: AppHandle,
    id: String,
    file: String,
) -> AppResult<RestoreResult> {
    if file.contains('/') || file.contains('\\') || file.contains("..") {
        return Err("bad snapshot name".into());
    }
    let path = snapshots_dir(&id).join(&file);
    let bytes = std::fs::read(&path).map_err(|e| format!("read snapshot: {e}"))?;
    let name = store::read_json::<Instance>(&paths::instance_config_file(&id))?.ok_or("instance not found")?.name;
    jobs::run(&app, "modpack", &name, Some(&id), restore(app.clone(), id.clone(), bytes)).await
}

async fn restore(app: AppHandle, id: String, bytes: Vec<u8>) -> AppResult<RestoreResult> {
    let _ = create_snapshot(app.clone(), id.clone(), Some("before restore".into()), true).await;

    let mut instance: Instance =
        store::read_json(&paths::instance_config_file(&id))?.ok_or("instance not found")?;

    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("open snapshot: {e}"))?;
    let manifest: ShareManifest = {
        let mut f = archive.by_name(MANIFEST).map_err(|_| "not a Spectra snapshot".to_string())?;
        let mut text = String::new();
        f.read_to_string(&mut text).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| format!("parse manifest: {e}"))?
    };

    restore_versions(&mut archive, &manifest, &mut instance)?;

    let installed_now = modrinth::read_content_index(&id).items;
    let owned: HashSet<String> = installed_now.iter().map(|i| i.project_id.clone()).collect();
    let SyncPlan { install: todo, remove } = plan_sync(&manifest.items, &installed_now, &owned);

    let game_dir = paths::instance_game_dir(&id);
    let mut removed = 0usize;
    for item in remove {
        let file = game_dir.join(folder_for_kind(&item.kind)).join(&item.filename);
        jobs::remove(&file)?;
        jobs::remove(&file.with_file_name(format!("{}.disabled", item.filename)))?;
        modrinth::remove_index_entry(&id, &item.filename);
        removed += 1;
    }

    if let Ok(mut entry) = archive.by_name(ICON) {
        let mut buf = Vec::new();
        if entry.read_to_end(&mut buf).is_ok()
            && std::fs::write(paths::instance_icon_file(&id), &buf).is_ok()
        {
            instance.icon = Some(ICON.to_string());
            let _ = store::write_json(&paths::instance_config_file(&id), &instance);
        }
    }

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = entry.name().strip_prefix("overrides/").map(str::to_string) else { continue };
        if KEEP_ON_SYNC.iter().any(|k| rel.eq_ignore_ascii_case(k)) {
            continue;
        }
        let dest = import::join_safe(&game_dir, &rel)?;
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        jobs::write(&dest, &buf).map_err(|e| format!("write {rel}: {e}"))?;
    }

    let cf_enabled = curseforge::cf_enabled();
    let loader = loader_str(&manifest.loader);
    let mc = Some(manifest.mc_version.clone());
    let pinned: HashSet<String> = manifest.items.iter().map(|i| i.project_id.clone()).collect();
    let total = todo.len() as u64;
    let mut installed = 0usize;
    let mut failed: Vec<String> = Vec::new();
    let mut needs_curseforge = 0usize;

    for (i, item) in todo.iter().enumerate() {
        let outcome = if item.provider == "curseforge" {
            if !cf_enabled {
                needs_curseforge += 1;
                continue;
            }
            curseforge::install_with_deps(&id, &item.project_id, &item.version_id, &mc, &loader, &pinned)
                .await
                .map(|_| ())
        } else {
            modrinth::install_target(&id, &modrinth::InstallTarget::from_item(item), &mc, &loader, &pinned, None)
                .await
                .map(|_| ())
        };

        if let Err(e) = outcome {
            log::warn!("restore: {} failed: {e}", item.name);
            failed.push(item.name.clone());
        } else {
            installed += 1;
        }

        jobs::files(i as u64 + 1, total);
        let _ = app.emit(
            "modrinth://modpack-progress",
            serde_json::json!({
                "instance_id": id,
                "name": manifest.name,
                "current": i as u64 + 1,
                "total": total,
            }),
        );
    }

    Ok(RestoreResult { installed, removed, failed, needs_curseforge })
}

pub async fn snapshot_before(app: &AppHandle, id: &str, reason: &str) {
    let enabled = settings::load().map(|s| s.snapshot_before_updates).unwrap_or(true);
    if !enabled {
        return;
    }
    if let Err(e) = create_snapshot(app.clone(), id.to_string(), Some(reason.to_string()), true).await
    {
        log::warn!("could not take a snapshot before {reason}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Loader;

    #[test]
    fn going_back_returns_the_version_of_the_modpack() {
        let _lock = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-snapshot-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        let dir = paths::instance_dir("one");
        std::fs::create_dir_all(paths::instance_game_dir("one")).unwrap();
        let mut instance = Instance {
            id: "one".into(), mc_version: "1.20.1".into(), loader: Loader::Fabric("0.15".into()),
            modpack_project_id: Some("pack".into()), modpack_version_id: Some("old".into()), ..Default::default()
        };
        std::fs::write(dir.join("modrinth.index.json"), "old files").unwrap();
        std::fs::write(dir.join(modrinth::CARRIED), r#"["mods/own-1.jar"]"#).unwrap();
        let manifest = ShareManifest { format: FORMAT.into(), version: 1, name: String::new(), mc_version: "1.20.1".into(), loader: instance.loader.clone(), items: vec![], unresolved: vec![] };
        let zip = root.join("snapshot.zip");
        share::write_pack(&zip, &manifest, "one", &HashSet::new(), &HashSet::new(), &mut |_| {}).unwrap();
        add_modpack(&zip, &instance).unwrap();

        instance.mc_version = "1.21.1".into();
        instance.loader = Loader::NeoForge("21".into());
        instance.modpack_version_id = Some("new".into());
        std::fs::write(dir.join("modrinth.index.json"), "new files").unwrap();
        std::fs::write(dir.join(modrinth::CARRIED), r#"["mods/own-2.jar"]"#).unwrap();
        let mods = paths::instance_game_dir("one").join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        for name in ["own-1.jar", "own-2.jar", "mine.jar"] { std::fs::write(mods.join(name), name).unwrap(); }

        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(std::fs::read(&zip).unwrap())).unwrap();
        assert!(archive.by_name(MANIFEST).is_ok(), "the rest of the snapshot is still there");
        restore_versions(&mut archive, &manifest, &mut instance).unwrap();
        let saved: Instance = store::read_json(&paths::instance_config_file("one")).unwrap().unwrap();
        assert_eq!((saved.mc_version.as_str(), saved.modpack_version_id.as_deref()), ("1.20.1", Some("old")));
        assert!(matches!(saved.loader, Loader::Fabric(ref version) if version == "0.15"));
        assert_eq!(std::fs::read_to_string(dir.join("modrinth.index.json")).unwrap(), "old files");
        assert!(!mods.join("own-2.jar").exists() && mods.join("own-1.jar").exists() && mods.join("mine.jar").exists());
        std::env::remove_var("SPECTRA_DATA_DIR");
        std::fs::remove_dir_all(root).unwrap();
    }

    fn snap(created: i64, auto: bool) -> Snapshot {
        Snapshot {
            file: format!("{created}.zip"),
            label: String::new(),
            created,
            size: 0,
            auto,
            items: 0,
        }
    }

    fn survivors(index: &SnapshotIndex, keep: usize) -> Vec<i64> {
        let mut autos: Vec<&Snapshot> = index.snapshots.iter().filter(|s| s.auto).collect();
        autos.sort_by_key(|s| s.created);
        let over = autos.len().saturating_sub(keep);
        let doomed: Vec<String> = autos.into_iter().take(over).map(|s| s.file.clone()).collect();
        index
            .snapshots
            .iter()
            .filter(|s| !doomed.contains(&s.file))
            .map(|s| s.created)
            .collect()
    }

    #[test]
    fn pruning_keeps_the_newest_and_spares_manual_ones() {
        let index = SnapshotIndex {
            snapshots: vec![
                snap(1, true),
                snap(2, false),
                snap(3, true),
                snap(4, true),
            ],
        };
        let left = survivors(&index, 2);
        assert!(left.contains(&2), "a hand-made point must never be pruned");
        assert!(left.contains(&3) && left.contains(&4), "the newest automatic ones stay");
        assert!(!left.contains(&1), "the oldest automatic one goes");
    }

    #[test]
    fn nothing_is_pruned_under_the_limit() {
        let index = SnapshotIndex { snapshots: vec![snap(1, true), snap(2, true)] };
        assert_eq!(survivors(&index, 5).len(), 2);
    }
}
