use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::commands::instances;
use crate::models::{Instance, Loader};
use crate::{paths, store};
use crate::error::{AppError, AppResult};

#[derive(Serialize, Clone)]
pub struct ExternalInstance {
    pub launcher: String,
    pub name: String,
    pub path: String,
    pub game_dir: String,
    pub mc_version: Option<String>,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
}

#[tauri::command]
pub async fn detect_external_instances() -> Vec<ExternalInstance> {
    crate::blocking(|| {
        let mut out = Vec::new();
        out.extend(scan_prism());
        out.extend(scan_curseforge());
        out.extend(scan_modrinth());
        Ok(out)
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn import_external_instance(
    name: String,
    game_dir: String,
    mc_version: String,
    loader: Option<String>,
    loader_version: Option<String>,
) -> AppResult<Instance> {
    crate::blocking(move || {
        import_game_dir(name, game_dir, mc_version, loader, loader_version)
    })
    .await
}

fn import_game_dir(
    name: String,
    game_dir: String,
    mc_version: String,
    loader: Option<String>,
    loader_version: Option<String>,
) -> AppResult<Instance> {
    if mc_version.trim().is_empty() {
        return Err("could not determine the Minecraft version of this instance".into());
    }
    let src = PathBuf::from(&game_dir);
    if !src.is_dir() {
        return Err("source game directory not found".into());
    }

    let lver = loader_version.filter(|s| !s.trim().is_empty());
    let loader_enum = build_loader(loader.as_deref(), lver);
    let instance = instances::make_instance(name, mc_version, loader_enum, None, None)?;

    let dst = paths::instance_game_dir(&instance.id);
    if let Err(e) = copy_game_dir(&src, &dst) {
        let _ = std::fs::remove_dir_all(paths::instance_dir(&instance.id));
        return Err(e);
    }
    Ok(instance)
}

#[derive(Serialize, Deserialize)]
struct BackupManifest {
    format: String,
    version: u32,
    instance: Instance,
}

const BACKUP_FORMAT: &str = "spectra-instance-backup";
pub const BACKUP_MANIFEST: &str = "spectra-instance.json";

#[derive(Serialize)]
pub struct DirChild {
    name: String,
    is_dir: bool,
    size: u64,
}

const NEVER: &[&str] = &[
    "versions", "libraries", "assets", "bin", "natives", "logs", ".cache",
    ".fabric", ".quilt", ".mixin.out", "asm",
];

#[tauri::command]
pub async fn list_dir(id: String, rel: String) -> AppResult<Vec<DirChild>> {
    crate::blocking(move || dir_children(&id, &rel)).await
}

fn dir_children(id: &str, rel: &str) -> AppResult<Vec<DirChild>> {
    let base = paths::instance_game_dir(id);
    let dir = join_safe(&base, rel)?;
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).map_err(|e| format!("read dir: {e}"))?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if rel.is_empty() && NEVER.contains(&name.to_lowercase().as_str()) {
            continue;
        }
        let path = e.path();
        let is_dir = path.is_dir();
        let size = if is_dir { 0 } else { e.metadata().map(|m| m.len()).unwrap_or(0) };
        out.push(DirChild { name, is_dir, size });
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

#[derive(Serialize, Default)]
pub struct DropResult {
    instances: Vec<Instance>,
    added: usize,
    skipped: usize,
}

#[tauri::command]
pub async fn import_dropped(
    app: AppHandle,
    webview: tauri::Webview,
    instance_id: Option<String>,
    paths: Vec<String>,
) -> AppResult<DropResult> {
    let mut result = DropResult::default();
    for p in paths {
        let path = PathBuf::from(&p);
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();

        if ext == "mrpack" || (ext == "zip" && is_instance_archive(&path)) {
            match crate::commands::modrinth::import_file_in_window(&app, webview.label(), p, None).await {
                Ok(inst) => result.instances.push(inst),
                Err(_) => result.skipped += 1,
            }
            continue;
        }

        if (ext == "jar" || ext == "zip" || is_schematic(&ext)) && instance_id.is_some() {
            let id = instance_id.as_deref().unwrap();
            if copy_dropped_content(id, &path).is_ok() {
                result.added += 1;
            } else {
                result.skipped += 1;
            }
            continue;
        }
        result.skipped += 1;
    }
    Ok(result)
}

fn is_schematic(ext: &str) -> bool {
    super::mods::SCHEMATICS.iter().any(|known| known[1..] == *ext)
}

fn is_instance_archive(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    let Ok(mut z) = zip::ZipArchive::new(Cursor::new(bytes)) else { return false };
    z.by_name("modrinth.index.json").is_ok()
        || z.by_name("manifest.json").is_ok()
        || z.by_name(BACKUP_MANIFEST).is_ok()
}

fn copy_dropped_content(instance_id: &str, path: &Path) -> AppResult<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or("bad filename")?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ext == "zip" && super::maps::is_map(path) {
        super::maps::unpack(instance_id, std::fs::read(path)?, name.trim_end_matches(".zip"))?;
        return Ok(());
    }
    let folder = if is_schematic(&ext) { "schematics" } else if ext == "jar" { "mods" } else { sniff_zip_folder(path) };
    let dir = paths::instance_game_dir(instance_id).join(folder);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::commands::jobs::write(&dir.join(&name), &std::fs::read(path)?)?;
    Ok(())
}

fn sniff_zip_folder(path: &Path) -> &'static str {
    let Ok(bytes) = std::fs::read(path) else { return "resourcepacks" };
    let Ok(mut z) = zip::ZipArchive::new(Cursor::new(bytes)) else { return "resourcepacks" };
    let mut has_data = false;
    let mut has_assets = false;
    for i in 0..z.len() {
        if let Ok(f) = z.by_index(i) {
            let n = f.name();
            if n.starts_with("shaders/") {
                return "shaderpacks";
            }
            if n.starts_with("data/") {
                has_data = true;
            }
            if n.starts_with("assets/") {
                has_assets = true;
            }
        }
    }
    if has_data && !has_assets {
        "datapacks"
    } else {
        "resourcepacks"
    }
}

pub fn is_never_top(name: &str) -> bool {
    NEVER.contains(&name.to_lowercase().as_str())
}

#[tauri::command]
pub async fn write_text_file(path: String, content: String) -> AppResult<()> {
    crate::blocking(move || (std::fs::write(&path, content).map_err(|e| format!("write {path}: {e}"))).map_err(Into::into))
        .await
}

pub struct ExportFilter {
    pub included: std::collections::HashSet<String>,
    pub excluded: std::collections::HashSet<String>,
}

impl ExportFilter {
    pub fn new(include: Vec<String>, exclude: Vec<String>) -> Self {
        Self { included: include.into_iter().collect(), excluded: exclude.into_iter().collect() }
    }

    pub fn includes(&self, rel: &str) -> bool {
        if super::cosmetics_managed::is_private_path(rel) { return false; }
        let parts: Vec<&str> = rel.split('/').collect();
        for i in (1..=parts.len()).rev() {
            let p = parts[..i].join("/");
            if self.included.contains(&p) {
                return true;
            }
            if self.excluded.contains(&p) {
                return false;
            }
        }
        true
    }

    pub fn should_descend(&self, dir_rel: &str) -> bool {
        if self.includes(dir_rel) {
            return true;
        }
        let prefix = format!("{dir_rel}/");
        self.included.iter().any(|p| p.starts_with(&prefix))
    }
}

#[tauri::command]
pub async fn export_instance(
    id: String,
    dest: String,
    exclude: Vec<String>,
    include: Vec<String>,
) -> AppResult<()> {
    crate::blocking(move || write_export(&id, &dest, exclude, include)).await
}

fn write_export(
    id: &str,
    dest: &str,
    exclude: Vec<String>,
    include: Vec<String>,
) -> AppResult<()> {
    let instance: Instance =
        store::read_json(&paths::instance_config_file(id))?.ok_or("instance not found")?;
    let game_dir = paths::instance_game_dir(id);
    let filter = ExportFilter::new(include, exclude);

    let file = std::fs::File::create(&dest).map_err(|e| format!("create {dest}: {e}"))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    let manifest = BackupManifest { format: BACKUP_FORMAT.into(), version: 1, instance };
    let manifest_json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    zip.start_file(BACKUP_MANIFEST, opts).map_err(|e| e.to_string())?;
    zip.write_all(&manifest_json).map_err(|e| e.to_string())?;

    let icon = paths::instance_icon_file(&id);
    if let Ok(bytes) = std::fs::read(&icon) {
        zip.start_file("icon.png", opts).map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
    }

    zip_game_files(&mut zip, &game_dir, "", &filter, opts)?;
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn zip_game_files(
    zip: &mut zip::ZipWriter<std::fs::File>,
    base: &Path,
    rel: &str,
    filter: &ExportFilter,
    opts: zip::write::SimpleFileOptions,
) -> AppResult<()> {
    let dir = if rel.is_empty() { base.to_path_buf() } else { base.join(rel) };
    let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(()) };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if rel.is_empty() && NEVER.contains(&name.to_lowercase().as_str()) {
            continue;
        }
        let child_rel = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let path = e.path();
        if path.is_dir() {
            if filter.should_descend(&child_rel) {
                zip_game_files(zip, base, &child_rel, filter, opts)?;
            }
        } else if filter.includes(&child_rel) {
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            zip.start_file(format!("minecraft/{child_rel}"), opts).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn is_backup_zip(bytes: &[u8]) -> bool {
    let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(bytes)) else { return false };
    let found = archive.by_name(BACKUP_MANIFEST).is_ok();
    found
}

pub fn restore_backup_from_bytes(bytes: &[u8]) -> AppResult<Instance> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("open backup: {e}"))?;

    let manifest: BackupManifest = {
        let mut f = archive
            .by_name(BACKUP_MANIFEST)
            .map_err(|_| "not a Spectra backup".to_string())?;
        let mut s = String::new();
        f.read_to_string(&mut s).map_err(|e| e.to_string())?;
        serde_json::from_str(&s).map_err(|e| format!("parse manifest: {e}"))?
    };
    let src = manifest.instance;

    let created = instances::make_instance(
        src.name.clone(),
        src.mc_version.clone(),
        src.loader.clone(),
        None,
        None,
    )?;
    let new_id = created.id.clone();

    let mut instance = Instance {
        id: new_id.clone(),
        created_at: created.created_at,
        last_played: None,
        last_joined: None,
        playtime_seconds: 0,
        icon: None,
        ..src
    };

    let game_dir = paths::instance_game_dir(&new_id);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if name == "icon.png" {
            let mut buf = Vec::new();
            if entry.read_to_end(&mut buf).is_ok()
                && std::fs::write(paths::instance_icon_file(&new_id), &buf).is_ok()
            {
                instance.icon = Some("icon.png".into());
            }
            continue;
        }
        if let Some(rel) = name.strip_prefix("minecraft/") {
            let dest = join_safe(&game_dir, rel)?;
            if let Some(p) = dest.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            std::fs::write(&dest, &buf).map_err(|e| e.to_string())?;
        }
    }

    store::write_json(&paths::instance_config_file(&new_id), &instance)?;
    Ok(instance)
}

pub fn join_safe(base: &Path, rel: &str) -> AppResult<PathBuf> {
    let mut out = base.to_path_buf();
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(c) => out.push(c),
            Component::CurDir => {}
            _ => return Err(AppError::invalid(format!("unsafe path in backup: {rel}"))),
        }
    }
    Ok(out)
}

fn build_loader(loader: Option<&str>, version: Option<String>) -> Loader {
    match loader.unwrap_or("vanilla") {
        "fabric" => Loader::Fabric(version.unwrap_or_default()),
        "quilt" => Loader::Quilt(version.unwrap_or_default()),
        "forge" => Loader::Forge(version.unwrap_or_default()),
        "neoforge" => Loader::NeoForge(version.unwrap_or_default()),
        _ => Loader::Vanilla,
    }
}

const SKIP: &[&str] = &[
    "versions", "libraries", "assets", "bin", "natives", "logs", ".cache",
    ".fabric", ".quilt", ".mixin.out", "asm", "patchouli_books",
];

fn copy_game_dir(src: &Path, dst: &Path) -> AppResult<()> {
    std::fs::create_dir_all(dst).map_err(|e| format!("create dest: {e}"))?;
    for entry in std::fs::read_dir(src).map_err(|e| format!("read source: {e}"))?.flatten() {
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_lowercase();
        if SKIP.contains(&lower.as_str()) {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|e| format!("copy {}: {e}", from.display()))?;
        }
    }
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> AppResult<()> {
    if instances::clone_dir(src, dst) {
        return Ok(());
    }
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn scan_prism() -> Vec<ExternalInstance> {
    let mut out = Vec::new();

    let mut roots: Vec<PathBuf> = Vec::new();

    if let Some(data) = dirs::data_dir() {
        for app in ["PrismLauncher", "PolyMC", "MultiMC"] {
            roots.push(data.join(app).join("instances"));
        }
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = dirs::home_dir() {
        for app in ["PrismLauncher", "PolyMC", "MultiMC"] {
            roots.push(home.join(".local").join("share").join(app).join("instances"));
        }
    }

    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        for e in entries.flatten() {
            let dir = e.path();
            let pack = dir.join("mmc-pack.json");
            if !dir.is_dir() || !pack.exists() {
                continue;
            }
            let game = if dir.join(".minecraft").is_dir() {
                dir.join(".minecraft")
            } else if dir.join("minecraft").is_dir() {
                dir.join("minecraft")
            } else {
                continue;
            };
            let name = read_cfg_value(&dir.join("instance.cfg"), "name")
                .unwrap_or_else(|| dir_name(&dir));
            let (mc, loader, lver) = parse_mmc_pack(&pack);
            if out.iter().any(|x: &ExternalInstance| x.path == dir.to_string_lossy()) {
                continue;
            }
            out.push(ExternalInstance {
                launcher: "prism".into(),
                name,
                path: dir.to_string_lossy().into_owned(),
                game_dir: game.to_string_lossy().into_owned(),
                mc_version: mc,
                loader,
                loader_version: lver,
            });
        }
    }
    out
}

fn parse_mmc_pack(path: &Path) -> (Option<String>, Option<String>, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(path) else { return (None, None, None) };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else { return (None, None, None) };
    let (mut mc, mut loader, mut lver) = (None, None, None);
    if let Some(comps) = val.get("components").and_then(|c| c.as_array()) {
        for c in comps {
            let uid = c.get("uid").and_then(|u| u.as_str()).unwrap_or("");
            let ver = c.get("version").and_then(|v| v.as_str()).map(String::from);
            match uid {
                "net.minecraft" => mc = ver,
                "net.fabricmc.fabric-loader" => { loader = Some("fabric".into()); lver = ver; }
                "org.quiltmc.quilt-loader" => { loader = Some("quilt".into()); lver = ver; }
                "net.minecraftforge" => { loader = Some("forge".into()); lver = ver; }
                "net.neoforged" => { loader = Some("neoforge".into()); lver = ver; }
                _ => {}
            }
        }
    }
    (mc, loader, lver)
}

fn read_cfg_value(path: &Path, key: &str) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    for line in raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

fn scan_curseforge() -> Vec<ExternalInstance> {
    let mut out = Vec::new();
    let mut roots = Vec::new();
    if let Some(d) = dirs::document_dir() {
        roots.push(d.join("Curseforge").join("Minecraft").join("Instances"));
    }
    if let Some(h) = dirs::home_dir() {
        roots.push(h.join("curseforge").join("minecraft").join("Instances"));
    }
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        for e in entries.flatten() {
            let dir = e.path();
            let meta = dir.join("minecraftinstance.json");
            if !dir.is_dir() || !meta.exists() {
                continue;
            }
            let (name, mc, loader, lver) = parse_cf(&meta);
            out.push(ExternalInstance {
                launcher: "curseforge".into(),
                name: name.unwrap_or_else(|| dir_name(&dir)),
                game_dir: dir.to_string_lossy().into_owned(),
                path: dir.to_string_lossy().into_owned(),
                mc_version: mc,
                loader,
                loader_version: lver,
            });
        }
    }
    out
}

fn parse_cf(path: &Path) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(path) else { return (None, None, None, None) };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else { return (None, None, None, None) };
    let name = v.get("name").and_then(|x| x.as_str()).map(String::from);
    let mc = v
        .get("gameVersion")
        .and_then(|x| x.as_str())
        .map(String::from)
        .or_else(|| {
            v.get("baseModLoader")
                .and_then(|b| b.get("minecraftVersion"))
                .and_then(|x| x.as_str())
                .map(String::from)
        });
    let (loader, lver) = v
        .get("baseModLoader")
        .and_then(|b| b.get("name"))
        .and_then(|x| x.as_str())
        .map(parse_cf_loader)
        .unwrap_or((None, None));
    (name, mc, loader, lver)
}

fn parse_cf_loader(name: &str) -> (Option<String>, Option<String>) {
    let (kind, ver) = name.split_once('-').unwrap_or((name, ""));
    let loader = match kind.to_lowercase().as_str() {
        "forge" => "forge",
        "fabric" => "fabric",
        "neoforge" => "neoforge",
        "quilt" => "quilt",
        _ => return (None, None),
    };
    (Some(loader.into()), (!ver.is_empty()).then(|| ver.to_string()))
}

fn scan_modrinth() -> Vec<ExternalInstance> {
    let mut out = Vec::new();
    let Some(data) = dirs::data_dir() else { return out };
    for app in ["ModrinthApp", "com.modrinth.theseus"] {
        let base = data.join(app);
        match read_modrinth_db(&base) {
            Ok(found) => out.extend(found),
            Err(e) => log::warn!("could not read the Modrinth app's database: {e}"),
        }
        // Before 2024 every profile carried its own profile.json instead.
        let root = base.join("profiles");
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        for e in entries.flatten() {
            let dir = e.path();
            let meta = dir.join("profile.json");
            if !dir.is_dir() || !meta.exists() {
                continue;
            }
            if out.iter().any(|i: &ExternalInstance| Path::new(&i.path) == dir) {
                continue;
            }
            let (name, mc, loader, lver) = parse_modrinth_profile(&meta, &dir_name(&dir));
            out.push(ExternalInstance {
                launcher: "modrinth".into(),
                name,
                game_dir: dir.to_string_lossy().into_owned(),
                path: dir.to_string_lossy().into_owned(),
                mc_version: mc,
                loader,
                loader_version: lver,
            });
        }
    }
    out
}

/// The Modrinth app keeps its instances in `app.db`. Its schema changed in 2026:
/// `profiles` became `instances` with the game version in a content set.
fn read_modrinth_db(base: &Path) -> Result<Vec<ExternalInstance>, rusqlite::Error> {
    use rusqlite::{Connection, OpenFlags};

    const CURRENT: &str = "SELECT i.path, i.name, s.game_version, s.loader, s.loader_version
        FROM instances i
        LEFT JOIN instance_content_sets s ON s.id = i.applied_content_set_id
        ORDER BY i.last_played IS NULL, i.last_played DESC, i.name";
    const BEFORE_2026: &str = "SELECT path, name, game_version, mod_loader, mod_loader_version
        FROM profiles ORDER BY last_played IS NULL, last_played DESC, name";

    let file = base.join("app.db");
    if !file.is_file() {
        return Ok(Vec::new());
    }
    // Read-only: the app may be running and the file is not ours.
    let db = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(std::time::Duration::from_secs(2))?;

    let has = |table: &str| {
        db.query_row("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |_| Ok(()))
            .is_ok()
    };
    let sql = if has("instances") {
        CURRENT
    } else if has("profiles") {
        BEFORE_2026
    } else {
        return Ok(Vec::new());
    };

    let root = db
        .query_row("SELECT custom_dir FROM settings", [], |r| r.get::<_, Option<String>>(0))
        .ok()
        .flatten()
        .map(PathBuf::from)
        .unwrap_or_else(|| base.to_path_buf())
        .join("profiles");

    let mut query = db.prepare(sql)?;
    let rows = query.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, Option<String>>(4)?,
        ))
    })?;

    let mut out = Vec::new();
    for row in rows {
        let (path, name, mc_version, loader, loader_version) = row?;
        let dir = root.join(path);
        if !dir.is_dir() {
            continue;
        }
        let dir = dir.to_string_lossy().into_owned();
        out.push(ExternalInstance {
            launcher: "modrinth".into(),
            name,
            game_dir: dir.clone(),
            path: dir,
            mc_version,
            loader: loader.map(|l| l.to_lowercase()).filter(|l| l != "vanilla"),
            loader_version,
        });
    }
    Ok(out)
}

fn parse_modrinth_profile(
    path: &Path,
    fallback: &str,
) -> (String, Option<String>, Option<String>, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(path) else { return (fallback.into(), None, None, None) };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else { return (fallback.into(), None, None, None) };
    let meta = v.get("metadata").unwrap_or(&v);
    let name = meta.get("name").and_then(|x| x.as_str()).map(String::from).unwrap_or_else(|| fallback.into());
    let mc = meta.get("game_version").and_then(|x| x.as_str()).map(String::from);
    let loader = meta
        .get("loader")
        .and_then(|x| x.as_str())
        .map(|s| s.to_lowercase())
        .filter(|s| s != "vanilla");
    let lver = meta.get("loader_version").and_then(|lv| {
        lv.as_str()
            .map(String::from)
            .or_else(|| lv.get("id").and_then(|i| i.as_str()).map(String::from))
    });
    (name, mc, loader, lver)
}

fn dir_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod modrinth_tests {
    use super::read_modrinth_db;

    fn app(schema: &str) -> std::path::PathBuf {
        let base = std::env::temp_dir().join(format!("spectra-mrapp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(base.join("profiles").join("Pack")).unwrap();
        rusqlite::Connection::open(base.join("app.db")).unwrap().execute_batch(schema).unwrap();
        base
    }

    #[test]
    fn reads_the_current_schema() {
        let base = app("
            CREATE TABLE settings (custom_dir TEXT);
            INSERT INTO settings VALUES (NULL);
            CREATE TABLE instances (path TEXT, name TEXT, applied_content_set_id TEXT, last_played INTEGER);
            CREATE TABLE instance_content_sets (id TEXT, game_version TEXT, loader TEXT, loader_version TEXT);
            INSERT INTO instances VALUES ('Pack', 'My pack', 'a', 5), ('Gone', 'Deleted', 'a', 9);
            INSERT INTO instance_content_sets VALUES ('a', '26.1.2', 'neoforge', '26.1.2.130');");
        let found = read_modrinth_db(&base).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "My pack");
        assert_eq!(found[0].mc_version.as_deref(), Some("26.1.2"));
        assert_eq!(found[0].loader.as_deref(), Some("neoforge"));
        assert_eq!(found[0].loader_version.as_deref(), Some("26.1.2.130"));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn reads_the_older_schema_and_skips_no_database() {
        let base = app("
            CREATE TABLE settings (custom_dir TEXT);
            INSERT INTO settings VALUES (NULL);
            CREATE TABLE profiles (path TEXT, name TEXT, game_version TEXT, mod_loader TEXT,
                                   mod_loader_version TEXT, last_played INTEGER);
            INSERT INTO profiles VALUES ('Pack', 'Old pack', '1.20.1', 'vanilla', NULL, NULL);");
        let found = read_modrinth_db(&base).unwrap();
        assert_eq!((found.len(), found[0].loader.clone()), (1, None));
        std::fs::remove_dir_all(&base).unwrap();
        assert!(read_modrinth_db(&base).unwrap().is_empty());
    }

    #[test]
    #[ignore = "reads the Modrinth app installed on this computer"]
    fn lists_this_computer() {
        for i in super::scan_modrinth() {
            println!("{} | {:?} | {:?} {:?}", i.name, i.mc_version, i.loader, i.loader_version);
        }
    }
}
