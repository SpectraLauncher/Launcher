use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Seek, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::commands::modrinth::InstalledItem;
use crate::commands::{curseforge, import, instances, jobs, modrinth};
use crate::models::{Instance, Loader, ShareOrigin};
use crate::{paths, store};
use crate::error::{AppError, AppResult};

const SHARE_API: &str = concat!(crate::spectra_site!(), "/api/share");

pub(crate) const MANIFEST: &str = "spectra-share.json";
pub(crate) const FORMAT: &str = "spectra-share";

pub(crate) const KEEP_ON_SYNC: &[&str] = &["options.txt", "servers.dat", "servers.dat_old"];

const CONTENT_DIRS: &[&str] = &["mods", "resourcepacks", "shaderpacks", "datapacks"];

const SHARED_DIRS: &[&str] = &["mods", "resourcepacks", "shaderpacks", "datapacks", "config"];

pub(crate) const ICON: &str = "icon.png";

#[derive(Serialize, Deserialize)]
pub(crate) struct ShareManifest {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) name: String,
    pub(crate) mc_version: String,
    pub(crate) loader: Loader,
    pub(crate) items: Vec<InstalledItem>,
    #[serde(default)]
    pub(crate) unresolved: Vec<String>,
}

#[derive(Serialize, Clone)]
pub struct UnresolvedFile {
    pub path: String,
    pub size: u64,
}

#[derive(Serialize)]
pub struct SharePreview {
    pub modrinth: usize,
    pub curseforge: usize,
    pub spectra: usize,
    pub unresolved: Vec<UnresolvedFile>,
    pub unresolved_bytes: u64,
}

#[derive(Deserialize, Serialize)]
pub struct ShareResult {
    pub code: String,
    pub url: String,
    pub expires: i64,
    #[serde(default = "one")]
    pub revision: u32,
    #[serde(default)]
    pub pushed: bool,
}

fn one() -> u32 {
    1
}

#[derive(Serialize)]
pub struct ShareImportResult {
    pub instance: Instance,
    pub installed: usize,
    pub failed: Vec<String>,
    pub needs_curseforge: usize,
}

pub(crate) fn folder_for_kind(kind: &str) -> &'static str {
    match kind {
        "resourcepack" => "resourcepacks",
        "shader" => "shaderpacks",
        "datapack" => "datapacks",
        "schematic" => "schematics",
        "world" => "saves",
        _ => "mods",
    }
}

pub(crate) fn loader_str(loader: &Loader) -> Option<String> {
    match loader {
        Loader::Vanilla => None,
        Loader::Fabric(_) => Some("fabric".into()),
        Loader::Quilt(_) => Some("quilt".into()),
        Loader::Forge(_) => Some("forge".into()),
        Loader::NeoForge(_) => Some("neoforge".into()),
    }
}

async fn link_local_files(id: &str) {
    let _ = modrinth::match_local_mods(id.to_string()).await;
    if curseforge::cf_enabled() {
        let _ = curseforge::curseforge_match_local(id.to_string()).await;
    }
}

pub(crate) fn scan_unresolved(id: &str, items: &[InstalledItem]) -> (Vec<UnresolvedFile>, u64) {
    let known: HashSet<&str> = items.iter().map(|i| i.filename.as_str()).collect();
    let game_dir = paths::instance_game_dir(id);
    let mut out = Vec::new();
    let mut bytes = 0u64;

    for sub in CONTENT_DIRS {
        let Ok(entries) = std::fs::read_dir(game_dir.join(sub)) else { continue };
        for e in entries.flatten() {
            if !e.path().is_file() {
                continue;
            }
            let raw = e.file_name().to_string_lossy().into_owned();
            if super::cosmetics_managed::is_private_path(&format!("{sub}/{raw}")) { continue; }
            let base = raw.strip_suffix(".disabled").unwrap_or(&raw);
            if known.contains(base) {
                continue;
            }
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            bytes += size;
            out.push(UnresolvedFile { path: format!("{sub}/{raw}"), size });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    (out, bytes)
}

#[tauri::command]
pub async fn share_preview(id: String) -> AppResult<SharePreview> {
    link_local_files(&id).await;
    let items = modrinth::read_content_index(&id).items;
    let (unresolved, unresolved_bytes) = scan_unresolved(&id, &items);
    Ok(SharePreview {
        curseforge: items.iter().filter(|i| i.provider == "curseforge").count(),
        modrinth: items.iter().filter(|i| i.provider == "modrinth").count(),
        spectra: items.iter().filter(|i| i.provider == "spectra").count(),
        unresolved,
        unresolved_bytes,
    })
}

/// `code` and `base` are sent when pushing to a pack that already exists: the
/// code it lives under and the revision this copy started from. The server
/// refuses a push from an old revision with the `share_stale` error code.
#[tauri::command]
pub async fn share_instance(
    app: AppHandle,
    id: String,
    include: Vec<String>,
    code: Option<String>,
    base: Option<u32>,
) -> AppResult<ShareResult> {
    // Uploads are tied to an account — the server has no anonymous route any
    // more. Check before packing so a gigabyte of mods is not zipped for nothing.
    let Some(token) = crate::commands::spectra::stored_token() else {
        return Err("sign in to your Spectra account to share an instance".into());
    };

    emit_progress(&app, "scanning", 0, 0);
    link_local_files(&id).await;

    let instance: Instance =
        store::read_json(&paths::instance_config_file(&id))?.ok_or("instance not found")?;
    let items = modrinth::read_content_index(&id).items;
    let (unresolved, _) = scan_unresolved(&id, &items);
    let unresolved_paths: HashSet<String> = unresolved.iter().map(|u| u.path.clone()).collect();
    let include: HashSet<String> =
        include.into_iter().filter(|p| unresolved_paths.contains(p)).collect();

    let tmp = std::env::temp_dir().join(format!("spectra-share-{id}.zip"));
    let manifest = ShareManifest {
        format: FORMAT.into(),
        version: 1,
        name: instance.name.clone(),
        mc_version: instance.mc_version.clone(),
        loader: instance.loader.clone(),
        items: items.clone(),
        unresolved: include.iter().cloned().collect(),
    };

    let total = overrides_bytes(&paths::instance_game_dir(&id), &handled_files(&manifest, &unresolved_paths, &include));
    let mut packed = 0u64;
    {
        let app = app.clone();
        write_pack(&tmp, &manifest, &id, &unresolved_paths, &include, &mut move |bytes| {
            packed += bytes;
            emit_progress(&app, "packing", packed, total);
        })?;
    }

    let target = Target { code: code.as_deref(), base };
    let result = upload_to_storage(&app, &tmp, &instance, &id, items.len(), &token, target).await;
    let _ = std::fs::remove_file(&tmp);
    emit_progress(&app, "done", 1, 1);

    // What was just pushed is now this copy's base, so the next push starts
    // from it and updates pushed by others reach this instance too. A copy that
    // came from someone else's code and was shared under a new one keeps
    // following the original.
    if let Ok(done) = &result {
        let path = paths::instance_config_file(&id);
        if let Ok(Some(mut fresh)) = store::read_json::<Instance>(&path) {
            if fresh.share_origin.as_ref().is_none_or(|o| o.code == done.code) {
                fresh.share_origin = Some(origin_for(&done.code, done.revision, &items));
                let _ = store::write_json(&path, &fresh);
            }
        }
    }
    result
}

pub(crate) fn origin_for(code: &str, revision: u32, items: &[InstalledItem]) -> ShareOrigin {
    ShareOrigin {
        code: code.to_string(),
        revision,
        item_ids: items.iter().map(|i| i.project_id.clone()).collect(),
        versions: items.iter().map(|i| (i.project_id.clone(), i.version_id.clone())).collect(),
    }
}

struct Target<'a> {
    code: Option<&'a str>,
    base: Option<u32>,
}

fn server_error(body: &str, fallback: String) -> AppError {
    let reason = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.pointer("/data/reason")?.as_str().map(str::to_string));
    let message = extract_message(body).unwrap_or(fallback);
    match reason.as_deref() {
        Some("stale") => AppError::new("share_stale", message),
        Some("busy") => AppError::busy(message),
        _ => message.into(),
    }
}

fn emit_progress(app: &AppHandle, stage: &str, current: u64, total: u64) {
    let _ = app.emit(
        "share://progress",
        serde_json::json!({ "stage": stage, "current": current, "total": total }),
    );
}

fn overrides_bytes(game_dir: &std::path::Path, handled: &HashSet<String>) -> u64 {
    fn walk(dir: &std::path::Path, rel: &str, handled: &HashSet<String>, total: &mut u64) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if super::cosmetics_managed::is_private_path(&child) { continue; }
            match e.file_type() {
                Ok(t) if t.is_dir() => walk(&e.path(), &child, handled, total),
                Ok(_) if !handled.contains(&child) => {
                    *total += e.metadata().map(|m| m.len()).unwrap_or(0);
                }
                _ => {}
            }
        }
    }
    let mut total = 0;
    for sub in SHARED_DIRS {
        walk(&game_dir.join(sub), sub, handled, &mut total);
    }
    total
}

async fn upload_to_storage(
    app: &AppHandle,
    path: &std::path::Path,
    instance: &Instance,
    id: &str,
    mods: usize,
    token: &str,
    target: Target<'_>,
) -> AppResult<ShareResult> {
    let size = std::fs::metadata(path).map_err(|e| format!("stat pack: {e}"))?.len();
    let client = crate::http();

    #[derive(Deserialize)]
    struct Ticket {
        code: String,
        revision: u32,
        url: String,
        #[serde(rename = "uploadUrl")]
        upload_url: String,
        #[serde(rename = "uploadId")]
        upload_id: Option<String>,
    }

    let ticket: Ticket = {
        let resp = client
            .post(format!("{SHARE_API}/upload-url"))
            .header("origin", crate::commands::spectra::ORIGIN)
            .bearer_auth(token)
            .json(&serde_json::json!({
                "size": size,
                "name": instance.name,
                "mc": instance.mc_version,
                "loader": loader_str(&instance.loader).unwrap_or_else(|| "vanilla".into()),
                "mods": mods,
                "instance": id,
                "code": target.code,
                "base": target.base,
            }))
            .send()
            .await
            .map_err(|e| format!("upload failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            return Err(server_error(&detail, format!("upload failed ({status})")));
        }
        resp.json().await.map_err(|e| format!("bad server reply: {e}"))?
    };

    let file = tokio::fs::File::open(path).await.map_err(|e| format!("open pack: {e}"))?;
    let handle = app.clone();
    let mut sent = 0u64;
    let mut last_emit = 0u64;
    let checksum = Arc::new(Mutex::new(Sha256::new()));
    let stream_checksum = Arc::clone(&checksum);
    let stream = tokio_util::io::ReaderStream::new(file).map_ok(move |chunk| {
        stream_checksum.lock().unwrap_or_else(|e| e.into_inner()).update(&chunk);
        sent += chunk.len() as u64;
        if sent - last_emit >= 2 * 1024 * 1024 || sent == size {
            last_emit = sent;
            emit_progress(&handle, "uploading", sent, size);
        }
        chunk
    });

    let put = client
        .put(&ticket.upload_url)
        .header("content-type", "application/zip")
        .header("content-length", size.to_string())
        .body(reqwest::Body::wrap_stream(stream))
        .send()
        .await
        .map_err(|e| format!("upload failed: {e}"))?;
    if !put.status().is_success() {
        return Err(AppError::network(format!("storage rejected the pack ({})", put.status())));
    }

    emit_progress(app, "finishing", 0, 0);
    let hash = checksum.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let sha256 = format!("{:x}", hash.finalize());
    let mut completion = serde_json::json!({ "size": size, "sha256": sha256 });
    if let Some(upload_id) = &ticket.upload_id {
        completion["uploadId"] = serde_json::json!(upload_id);
    }
    let done = client
        .post(format!("{SHARE_API}/{}/complete", ticket.code))
        .header("origin", crate::commands::spectra::ORIGIN)
        .bearer_auth(token)
        .json(&completion)
        .send()
        .await
        .map_err(|e| format!("could not finish the share: {e}"))?;
    if !done.status().is_success() {
        let status = done.status();
        let detail = done.text().await.unwrap_or_default();
        return Err((extract_message(&detail).unwrap_or_else(|| format!("could not finish the share ({status})"))).into());
    }

    #[derive(Deserialize)]
    struct Completed {
        revision: u32,
        expires: i64,
        pushed: bool,
    }
    let completed: Completed = done.json().await.map_err(|e| format!("bad server reply: {e}"))?;

    Ok(ShareResult {
        code: ticket.code,
        url: ticket.url,
        expires: completed.expires,
        revision: completed.revision.max(ticket.revision),
        pushed: completed.pushed,
    })
}

fn handled_files(
    manifest: &ShareManifest,
    unresolved: &HashSet<String>,
    include: &HashSet<String>,
) -> HashSet<String> {
    let mut handled: HashSet<String> = HashSet::new();
    for item in &manifest.items {
        let rel = format!("{}/{}", folder_for_kind(&item.kind), item.filename);
        handled.insert(format!("{rel}.disabled"));
        handled.insert(rel);
    }
    handled.extend(unresolved.difference(include).cloned());
    handled
}

pub(crate) fn write_pack(
    dest: &std::path::Path,
    manifest: &ShareManifest,
    id: &str,
    unresolved: &HashSet<String>,
    include: &HashSet<String>,
    on_file: &mut dyn FnMut(u64),
) -> AppResult<()> {
    let handled = handled_files(manifest, unresolved, include);

    let file = std::fs::File::create(dest).map_err(|e| format!("create pack: {e}"))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    let json = serde_json::to_vec_pretty(manifest).map_err(|e| e.to_string())?;
    zip.start_file(MANIFEST, opts).map_err(|e| e.to_string())?;
    zip.write_all(&json).map_err(|e| e.to_string())?;

    let icon_path = paths::instance_icon_file(id);
    if let Ok(bytes) = std::fs::read(&icon_path) {
        zip.start_file(ICON, opts).map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
    }

    let game_dir = paths::instance_game_dir(id);
    let filter = import::ExportFilter::new(Vec::new(), Vec::new());
    for sub in SHARED_DIRS {
        modrinth::add_overrides(
            &mut zip,
            &game_dir,
            sub,
            "overrides/",
            &filter,
            &handled,
            true,
            opts,
            &mut |_, bytes| on_file(bytes.len() as u64),
        )?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn extract_message(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.get("statusMessage")
        .or_else(|| v.get("message"))
        .and_then(|m| m.as_str())
        .map(|s| s.to_string())
}

#[tauri::command]
pub async fn import_share(
    app: AppHandle,
    window: WebviewWindow,
    code: String,
    warning: LocalModsWarning,
) -> AppResult<Option<ShareImportResult>> {
    if code.to_lowercase().contains("curseforge.com") {
        return Err("That's a CurseForge profile link. Spectra can't redeem those — \
                    ask the sender to use the CurseForge app's \"Export profile\" \
                    and import the .zip instead."
            .into());
    }

    let code = normalize_code(&code)?;
    let DownloadedShare { manifest, mut archive, revision } = fetch_pack(&code).await?;
    let revision = match revision {
        Some(revision) => Some(revision),
        None => revision_of(&code).await.ok(),
    };
    if !confirm_local_mods(&window, &mut archive, warning).await? {
        return Ok(None);
    }

    let name = manifest.name.clone();
    jobs::run(&app, "modpack", &name, None, make_from_share(&app, code, manifest, archive, revision)).await.map(Some)
}

type PackArchive = zip::ZipArchive<Cursor<Vec<u8>>>;

async fn make_from_share(app: &AppHandle, code: String, manifest: ShareManifest, mut archive: PackArchive, revision: Option<u32>) -> AppResult<ShareImportResult> {
    let instance = instances::make_instance(
        manifest.name.clone(),
        manifest.mc_version.clone(),
        manifest.loader.clone(),
        None,
        None,
    )?;
    jobs::made_instance(&instance.id)?;

    let mut instance = instance;
    if let Ok(mut entry) = archive.by_name(ICON) {
        let mut buf = Vec::new();
        if entry.read_to_end(&mut buf).is_ok()
            && std::fs::write(paths::instance_icon_file(&instance.id), &buf).is_ok()
        {
            instance.icon = Some(ICON.to_string());
            let _ = store::write_json(&paths::instance_config_file(&instance.id), &instance);
        }
    }

    let game_dir = paths::instance_game_dir(&instance.id);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = override_path(entry.name()).map(str::to_string) else { continue };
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
    let total = manifest.items.len() as u64;
    let mut installed = 0usize;
    let mut failed: Vec<String> = Vec::new();
    let mut needs_curseforge = 0usize;

    for (i, item) in manifest.items.iter().enumerate() {
        let result = if item.provider == "curseforge" {
            if !cf_enabled {
                needs_curseforge += 1;
                continue;
            }
            curseforge::install_with_deps(&instance.id, &item.project_id, &item.version_id, &mc, &loader, &pinned)
                .await
                .map(|_| ())
        } else {
            modrinth::install_target(&instance.id, &modrinth::InstallTarget::from_item(item), &mc, &loader, &pinned, None)
                .await
                .map(|_| ())
        };

        match result {
            Ok(()) => installed += 1,
            Err(e) => {
                log::warn!("share: {} failed: {e}", item.name);
                failed.push(item.name.clone());
            }
        }

        jobs::files(i as u64 + 1, total);
        let _ = app.emit(
            "modrinth://modpack-progress",
            serde_json::json!({
                "instance_id": instance.id,
                "name": manifest.name,
                "current": i as u64 + 1,
                "total": total,
            }),
        );
    }

    if let Some(revision) = revision {
        instance.share_origin = Some(origin_for(&code, revision, &manifest.items));
        let _ = store::write_json(&paths::instance_config_file(&instance.id), &instance);
        record_share_import(&code, revision).await;
    }

    Ok(ShareImportResult { instance, installed, failed, needs_curseforge })
}

fn normalize_code(raw: &str) -> AppResult<String> {
    let code: String = raw
        .trim()
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let code = if code.len() > 6 { code[code.len() - 6..].to_string() } else { code };
    if code.len() != 6 {
        return Err("a share code is 6 characters".into());
    }
    Ok(code)
}

async fn revision_of(code: &str) -> AppResult<u32> {
    let resp = crate::http()
        .get(format!("{SHARE_API}/{code}"))
        .query(&[("meta", "1")])
        .header("origin", crate::commands::spectra::ORIGIN)
        .send()
        .await
        .map_err(|e| format!("network error: {e}"))?;
    if !resp.status().is_success() {
        return Err("this code does not exist or has expired".into());
    }
    let meta: ShareMeta = resp.json().await.map_err(|e| format!("bad server reply: {e}"))?;
    Ok(meta.revision)
}

/// The revision now live, so a copy can tell it is behind without downloading
/// the pack and without an account.
#[tauri::command]
pub async fn share_revision(code: String) -> AppResult<u32> {
    revision_of(&normalize_code(&code)?).await
}

#[derive(Serialize)]
pub struct ShareSyncResult {
    pub revision: u32,
    pub installed: usize,
    pub removed: usize,
    pub failed: Vec<String>,
    pub needs_curseforge: usize,
}

#[derive(Deserialize)]
struct ShareMeta {
    #[serde(default = "one")]
    revision: u32,
}

fn override_path(name: &str) -> Option<&str> {
    name.strip_prefix("overrides/")
        .filter(|rel| !super::cosmetics_managed::is_private_path(rel))
}

fn has_local_mods(archive: &mut zip::ZipArchive<impl Read + Seek>) -> AppResult<bool> {
    // Older packs may omit these files from the manifest, but the overrides still install them.
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = override_path(entry.name()) else { continue };
        let path = import::join_safe(Path::new(""), rel)?;
        let in_mods = path.iter().next().is_some_and(|part| part.eq_ignore_ascii_case("mods"));
        let is_jar = path.file_name().and_then(|name| name.to_str()).is_some_and(|name| {
            let name = name.to_ascii_lowercase();
            name.ends_with(".jar") || name.ends_with(".jar.disabled")
        });
        if in_mods && is_jar {
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Deserialize)]
pub struct LocalModsWarning {
    title: String,
    message: String,
    confirm: String,
    cancel: String,
}

async fn confirm_local_mods(
    window: &WebviewWindow,
    archive: &mut zip::ZipArchive<Cursor<Vec<u8>>>,
    warning: LocalModsWarning,
) -> AppResult<bool> {
    if !has_local_mods(archive)? {
        return Ok(true);
    }
    let (send, receive) = tokio::sync::oneshot::channel();
    window.dialog().message(warning.message)
        .parent(window)
        .title(warning.title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(warning.confirm, warning.cancel))
        .show(move |confirmed| { let _ = send.send(confirmed); });
    receive.await.map_err(|_| AppError::from("could not show the local mods warning"))
}

struct DownloadedShare {
    manifest: ShareManifest,
    archive: zip::ZipArchive<Cursor<Vec<u8>>>,
    revision: Option<u32>,
}

async fn fetch_pack(code: &str) -> AppResult<DownloadedShare> {
    // Account attribution only happens after the downloaded revision is applied.
    let client = crate::http();
    let resp = client
        .get(format!("{SHARE_API}/{code}"))
        .query(&[("url", "1"), ("preview", "1")])
        .header("origin", crate::commands::spectra::ORIGIN)
        .send().await.map_err(|e| format!("download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err("this code does not exist or has expired".into());
    }

    #[derive(Deserialize)]
    struct Address {
        url: String,
        revision: Option<u32>,
    }

    let json = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| t.contains("json"));

    let (bytes, revision) = if json {
        let address: Address = resp.json().await.map_err(|e| format!("bad server reply: {e}"))?;
        let stored = client
            .get(address.url)
            .send()
            .await
            .map_err(|e| format!("download failed: {e}"))?;
        if !stored.status().is_success() {
            return Err(AppError::network(format!("storage refused the download ({})", stored.status())));
        }
        (stored.bytes().await.map_err(|e| e.to_string())?.to_vec(), address.revision)
    } else {
        (resp.bytes().await.map_err(|e| e.to_string())?.to_vec(), None)
    };

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("open pack: {e}"))?;
    let manifest: ShareManifest = {
        let mut f = archive
            .by_name(MANIFEST)
            .map_err(|_| "not a Spectra share pack".to_string())?;
        let mut s = String::new();
        f.read_to_string(&mut s).map_err(|e| e.to_string())?;
        serde_json::from_str(&s).map_err(|e| format!("parse manifest: {e}"))?
    };
    if manifest.format != FORMAT {
        return Err("not a Spectra share pack".into());
    }
    Ok(DownloadedShare { manifest, archive, revision })
}

async fn record_share_import(code: &str, revision: u32) {
    let mut req = crate::http()
        .get(format!("{SHARE_API}/{code}"))
        .query(&[("url", "1"), ("revision", &revision.to_string())])
        .header("origin", crate::commands::spectra::ORIGIN);
    if let Some(token) = crate::commands::spectra::stored_token() {
        req = req.bearer_auth(token);
    }
    match req.send().await {
        Ok(resp) if resp.status().is_success() => {}
        Ok(resp) => log::warn!("share: could not record revision {revision} of {code}: {}", resp.status()),
        Err(e) => log::warn!("share: could not record revision {revision} of {code}: {e}"),
    }
}

pub(crate) struct SyncPlan<'a> {
    pub(crate) install: Vec<&'a InstalledItem>,
    pub(crate) remove: Vec<&'a InstalledItem>,
}

pub(crate) fn plan_sync<'a>(
    wanted: &'a [InstalledItem],
    installed: &'a [InstalledItem],
    from_share: &HashSet<String>,
) -> SyncPlan<'a> {
    let have: HashMap<&str, &str> = installed
        .iter()
        .map(|i| (i.project_id.as_str(), i.version_id.as_str()))
        .collect();
    let keep: HashSet<&str> = wanted.iter().map(|i| i.project_id.as_str()).collect();

    SyncPlan {
        install: wanted
            .iter()
            .filter(|i| have.get(i.project_id.as_str()) != Some(&i.version_id.as_str()))
            .collect(),
        remove: installed
            .iter()
            .filter(|i| !keep.contains(i.project_id.as_str()) && from_share.contains(&i.project_id))
            .collect(),
    }
}

#[tauri::command]
pub async fn sync_share(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    code: String,
    warning: LocalModsWarning,
) -> AppResult<Option<ShareSyncResult>> {
    let code = normalize_code(&code)?;

    let DownloadedShare { manifest, mut archive, revision } = fetch_pack(&code).await?;
    let revision = match revision {
        Some(revision) => revision,
        None => revision_of(&code).await?,
    };
    if !confirm_local_mods(&window, &mut archive, warning).await? {
        return Ok(None);
    }

    let instance: Instance =
        store::read_json(&paths::instance_config_file(&id))?.ok_or("instance not found")?;
    crate::commands::snapshots::snapshot_before(&app, &id, "before update").await;
    let name = instance.name.clone();
    jobs::run(&app, "modpack", &name, Some(&id), sync_from_pack(&app, &id, code, instance, manifest, archive, revision)).await.map(Some)
}

async fn sync_from_pack(app: &AppHandle, id: &str, code: String, mut instance: Instance, manifest: ShareManifest, mut archive: PackArchive, revision: u32) -> AppResult<ShareSyncResult> {
    let owned: HashSet<String> = instance
        .share_origin
        .as_ref()
        .map(|o| o.item_ids.iter().cloned().collect())
        .unwrap_or_default();

    let installed_now = modrinth::read_content_index(&id).items;
    let SyncPlan { install: mut todo, mut remove } = plan_sync(&manifest.items, &installed_now, &owned);
    let locked = crate::commands::mod_lists::read(id).locked;
    // A locked mod keeps its version. One the pack added since then still comes.
    todo.retain(|item| !locked.contains(&item.project_id) || !installed_now.iter().any(|mine| mine.project_id == item.project_id));
    remove.retain(|item| !locked.contains(&item.project_id));

    let mut removed = 0usize;
    for item in remove {
        let path = paths::instance_game_dir(&id)
            .join(folder_for_kind(&item.kind))
            .join(&item.filename);
        jobs::remove(&path)?;
        jobs::remove(&path.with_file_name(format!("{}.disabled", item.filename)))?;
        modrinth::remove_index_entry(&id, &item.filename);
        removed += 1;
    }

    let game_dir = paths::instance_game_dir(&id);

    if let Ok(mut entry) = archive.by_name(ICON) {
        let mut buf = Vec::new();
        if entry.read_to_end(&mut buf).is_ok()
            && std::fs::write(paths::instance_icon_file(&id), &buf).is_ok()
        {
            instance.icon = Some(ICON.to_string());
        }
    }

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = override_path(entry.name()).map(str::to_string) else { continue };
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
        let result = if item.provider == "curseforge" {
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

        match result {
            Ok(()) => installed += 1,
            Err(e) => {
                log::warn!("sync: {} failed: {e}", item.name);
                failed.push(item.name.clone());
            }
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

    instance.share_origin = Some(origin_for(&code, revision, &manifest.items));
    store::write_json(&paths::instance_config_file(&id), &instance)?;

    record_share_import(&code, revision).await;
    Ok(ShareSyncResult { revision, installed, removed, failed, needs_curseforge })
}

#[derive(Serialize, Debug)]
pub struct ShareChange {
    pub project_id: String,
    pub name: String,
    pub kind: String,
    /// version_number on each side; `None` where that side does not have it.
    pub ours: Option<String>,
    pub theirs: Option<String>,
    /// Who moved it away from the revision both copies started from:
    /// "them", "you", or "both" when that cannot be told apart.
    pub by: &'static str,
}

#[derive(Serialize)]
pub struct ShareDiff {
    pub revision: u32,
    pub changes: Vec<ShareChange>,
}

/// Differences between this copy and the pack now live, for a push that was
/// refused because someone else pushed first. Dependencies are left out: they
/// come and go with the item that pulled them in.
pub(crate) fn diff_items(
    base: Option<&ShareOrigin>,
    ours: &[InstalledItem],
    theirs: &[InstalledItem],
) -> Vec<ShareChange> {
    let in_base = |id: &str| base.is_some_and(|b| b.item_ids.iter().any(|i| i == id));
    let ours_by: HashMap<&str, &InstalledItem> = ours.iter().map(|i| (i.project_id.as_str(), i)).collect();
    let theirs_by: HashMap<&str, &InstalledItem> =
        theirs.iter().map(|i| (i.project_id.as_str(), i)).collect();
    let change = |item: &InstalledItem, o: Option<&InstalledItem>, t: Option<&InstalledItem>, by| ShareChange {
        project_id: item.project_id.clone(),
        name: item.name.clone(),
        kind: item.kind.clone(),
        ours: o.map(|i| i.version_number.clone()),
        theirs: t.map(|i| i.version_number.clone()),
        by,
    };

    let mut out = Vec::new();
    for t in theirs.iter().filter(|i| !i.dependency) {
        match ours_by.get(t.project_id.as_str()) {
            None => out.push(change(t, None, Some(t), if in_base(&t.project_id) { "you" } else { "them" })),
            Some(o) if o.version_id != t.version_id => {
                let by = match base.and_then(|b| b.versions.get(&t.project_id)) {
                    Some(v) if *v == o.version_id => "them",
                    Some(v) if *v == t.version_id => "you",
                    _ => "both",
                };
                out.push(change(t, Some(o), Some(t), by));
            }
            Some(_) => {}
        }
    }
    for o in ours.iter().filter(|i| !i.dependency && !theirs_by.contains_key(i.project_id.as_str())) {
        out.push(change(o, Some(o), None, if in_base(&o.project_id) { "them" } else { "you" }));
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

#[tauri::command]
pub async fn share_changes(id: String, code: String) -> AppResult<ShareDiff> {
    let code = normalize_code(&code)?;
    let instance: Instance =
        store::read_json(&paths::instance_config_file(&id))?.ok_or("instance not found")?;
    let DownloadedShare { manifest, revision, .. } = fetch_pack(&code).await?;
    let revision = match revision {
        Some(revision) => revision,
        None => revision_of(&code).await?,
    };
    let ours = modrinth::read_content_index(&id).items;
    let base = instance.share_origin.as_ref().filter(|o| o.code == code);
    Ok(ShareDiff { revision, changes: diff_items(base, &ours, &manifest.items) })
}

/// Takes the live version of every item in `take` and makes the live revision
/// this copy's base, so the push that follows is accepted. Items left out of
/// `take` stay as they are here and win when this copy is pushed.
// ponytail: downloads the pack a second time after share_changes; keep the
// manifest from that call if packs with large overrides make this slow.
#[tauri::command]
pub async fn share_resolve(
    app: AppHandle,
    id: String,
    code: String,
    take: Vec<String>,
) -> AppResult<ShareSyncResult> {
    let code = normalize_code(&code)?;
    let DownloadedShare { manifest, revision, .. } = fetch_pack(&code).await?;
    let revision = match revision {
        Some(revision) => revision,
        None => revision_of(&code).await?,
    };

    crate::commands::snapshots::snapshot_before(&app, &id, "before merge").await;
    let name = store::read_json::<Instance>(&paths::instance_config_file(&id))?.ok_or("instance not found")?.name;
    jobs::run(&app, "modpack", &name, Some(&id), take_from_pack(&id, code, &take, manifest, revision)).await
}

async fn take_from_pack(id: &str, code: String, take: &[String], manifest: ShareManifest, revision: u32) -> AppResult<ShareSyncResult> {
    let ours = modrinth::read_content_index(&id).items;
    let game_dir = paths::instance_game_dir(&id);
    let loader = loader_str(&manifest.loader);
    let mc = Some(manifest.mc_version.clone());
    let cf_enabled = curseforge::cf_enabled();
    let pinned: HashSet<String> = manifest.items.iter().map(|i| i.project_id.clone()).collect();
    let (mut installed, mut removed, mut needs_curseforge) = (0usize, 0usize, 0usize);
    let mut failed: Vec<String> = Vec::new();

    for project in take {
        let mine = ours.iter().find(|i| &i.project_id == project);
        let Some(item) = manifest.items.iter().find(|i| &i.project_id == project) else {
            if let Some(mine) = mine {
                let path = game_dir.join(folder_for_kind(&mine.kind)).join(&mine.filename);
                jobs::remove(&path)?;
                jobs::remove(&path.with_file_name(format!("{}.disabled", mine.filename)))?;
                modrinth::remove_index_entry(&id, &mine.filename);
                removed += 1;
            }
            continue;
        };

        let result = if item.provider == "curseforge" {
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
        match result {
            Ok(()) => installed += 1,
            Err(e) => {
                log::warn!("merge: {} failed: {e}", item.name);
                failed.push(item.name.clone());
            }
        }
    }

    let path = paths::instance_config_file(&id);
    let mut instance: Instance = store::read_json(&path)?.ok_or("instance not found")?;
    instance.share_origin = Some(origin_for(&code, revision, &manifest.items));
    store::write_json(&path, &instance)?;

    Ok(ShareSyncResult { revision, installed, removed, failed, needs_curseforge })
}

pub fn code_from_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("spectra://")?.trim_start_matches('/');
    let rest = rest.strip_prefix("share/").or_else(|| rest.strip_prefix("share"))?;
    let code: String = rest.trim_matches('/').chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    (code.len() == 6).then(|| code.to_uppercase())
}

#[tauri::command]
pub fn take_pending_share(state: tauri::State<'_, crate::AppState>) -> Option<String> {
    state.pending_share.lock().ok()?.take()
}

#[cfg(test)]
mod tests {
    use super::{code_from_url, diff_items, has_local_mods, origin_for, plan_sync};
    use crate::commands::modrinth::{install_with_deps, remove_replaced, ContentIndex, InstalledItem};
    use std::collections::HashSet;
    use std::io::{Cursor, Write};

    fn archive_with_files(files: &[&str]) -> zip::ZipArchive<Cursor<Vec<u8>>> {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for &path in files {
            archive.start_file(path, zip::write::SimpleFileOptions::default()).unwrap();
            archive.write_all(b"test").unwrap();
        }
        zip::ZipArchive::new(archive.finish().unwrap()).unwrap()
    }

    #[test]
    fn detects_local_jars_even_without_a_manifest_entry() {
        for path in [
            "overrides/mods/custom.jar",
            "overrides/./Mods/custom.JAR",
            "overrides/mods/1.21/custom.jar.disabled",
        ] {
            let mut archive = archive_with_files(&[path]);
            assert!(has_local_mods(&mut archive).unwrap(), "{path}");
        }
    }

    #[test]
    fn ignores_files_that_are_not_installed_as_local_mods() {
        let mut archive = archive_with_files(&[
            "mods/outside-overrides.jar",
            "overrides/mods/readme.txt",
            "overrides/mods/archive.jar.backup",
            "overrides/resourcepacks/resource.jar",
            "overrides/config/config.jar",
        ]);
        assert!(!has_local_mods(&mut archive).unwrap());
    }

    fn item(project: &str, version: &str) -> InstalledItem {
        InstalledItem {
            project_id: project.into(),
            version_id: version.into(),
            kind: "mod".into(),
            name: project.into(),
            filename: format!("{project}.jar"),
            version_number: version.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_sync_leaves_the_players_own_mods_alone() {
        let wanted = vec![item("b", "v2")];
        let installed = vec![item("a", "v1"), item("b", "v1"), item("c", "v1")];
        let from_share: HashSet<String> = ["a".to_string(), "b".to_string()].into_iter().collect();

        let plan = plan_sync(&wanted, &installed, &from_share);

        assert_eq!(plan.install.len(), 1, "only the bumped item is reinstalled");
        assert_eq!(plan.install[0].project_id, "b");
        assert_eq!(plan.remove.len(), 1, "only the author's dropped item goes");
        assert_eq!(plan.remove[0].project_id, "a");
    }

    #[test]
    fn an_unchanged_pack_is_a_no_op() {
        let wanted = vec![item("a", "v1")];
        let installed = vec![item("a", "v1")];
        let from_share: HashSet<String> = ["a".to_string()].into_iter().collect();

        let plan = plan_sync(&wanted, &installed, &from_share);

        assert!(plan.install.is_empty());
        assert!(plan.remove.is_empty());
    }

    fn by(changes: &[super::ShareChange], project: &str) -> &'static str {
        changes.iter().find(|c| c.project_id == project).expect(project).by
    }

    #[test]
    fn a_lost_race_says_who_changed_what() {
        let base = origin_for("ABC123", 3, &[item("kept", "v1"), item("gone", "v1"), item("bumped", "v1")]);
        // They dropped "gone", bumped "bumped" and added "theirs".
        let theirs = vec![item("kept", "v1"), item("bumped", "v2"), item("theirs", "v1")];
        // I added "mine" and still have everything else as it was.
        let ours = vec![item("kept", "v1"), item("gone", "v1"), item("bumped", "v1"), item("mine", "v1")];

        let changes = diff_items(Some(&base), &ours, &theirs);

        assert_eq!(changes.len(), 4, "the untouched item is not a change");
        assert_eq!(by(&changes, "theirs"), "them");
        assert_eq!(by(&changes, "gone"), "them");
        assert_eq!(by(&changes, "bumped"), "them");
        assert_eq!(by(&changes, "mine"), "you");
    }

    #[test]
    fn both_sides_moving_one_item_is_a_real_conflict() {
        let base = origin_for("ABC123", 3, &[item("a", "v1"), item("b", "v1")]);
        let theirs = vec![item("a", "v2"), item("b", "v1")];
        let ours = vec![item("a", "v3")];

        let changes = diff_items(Some(&base), &ours, &theirs);

        assert_eq!(by(&changes, "a"), "both");
        assert_eq!(by(&changes, "b"), "you", "I removed b, they did not touch it");
    }

    #[test]
    fn dependencies_are_not_listed() {
        let mut dep = item("lib", "v1");
        dep.dependency = true;
        let changes = diff_items(None, &[], &[dep]);
        assert!(changes.is_empty());
    }

    #[test]
    fn parses_deep_links() {
        assert_eq!(code_from_url("spectra://share/ABC123"), Some("ABC123".into()));
        assert_eq!(code_from_url("spectra://share/abc123/"), Some("ABC123".into()));
        assert_eq!(code_from_url("spectra://share?x=1"), None);
        assert_eq!(code_from_url("spectra://share/AB"), None);
        assert_eq!(code_from_url("https://usespectra.app/s/ABC123"), None);
    }

    #[test]
    fn a_new_version_replaces_the_old_file() {
        let _guard = crate::paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-replace-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        let mods = crate::paths::instance_game_dir("replace").join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        for f in ["sodium-1.jar.disabled", "sodium-2.jar", "lithium.jar"] {
            std::fs::write(mods.join(f), b"x").unwrap();
        }
        let old = InstalledItem { filename: "sodium-1.jar".into(), ..item("sodium", "v1") };
        let mut index = ContentIndex { items: vec![old, item("lithium", "v1")] };

        remove_replaced("replace", &mut index, "sodium", "sodium-2.jar").unwrap();
        assert!(!mods.join("sodium-1.jar.disabled").exists());
        assert!(mods.join("sodium-2.jar").exists() && mods.join("lithium.jar").exists());
        assert_eq!(index.items.len(), 1);

        // Installing the very same file again must not delete it.
        index.items.push(InstalledItem { filename: "Sodium-2.jar".into(), ..item("sodium", "v2") });
        remove_replaced("replace", &mut index, "sodium", "sodium-2.jar").unwrap();
        assert!(mods.join("sodium-2.jar").exists());

        std::fs::remove_dir_all(&root).unwrap();
        std::env::remove_var("SPECTRA_DATA_DIR");
    }

    #[tokio::test]
    #[ignore = "downloads from Modrinth"]
    async fn a_pack_keeps_the_version_it_names() {
        const SODIUM: &str = "AANobbMI";
        const SODIUM_OLD: &str = "SMxNOGZ6";
        const SODIUM_NEW: &str = "S7r4WOXY";
        // Requires Sodium without naming a version of it.
        const SODIUM_EXTRA: &str = "F1bh5wGE";

        let _guard = crate::paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-pinned-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        let (mc, loader) = (Some("1.21.1".to_string()), Some("fabric".to_string()));
        let sodiums = |id: &str| {
            let mods = crate::paths::instance_game_dir(id).join("mods");
            let mut out: Vec<String> = std::fs::read_dir(mods).unwrap().flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|f| f.starts_with("sodium-fabric"))
                .collect();
            out.sort();
            out
        };

        // Pinned: the latest Sodium is never downloaded.
        let pinned: HashSet<String> = [SODIUM.to_string()].into();
        install_with_deps("pack", SODIUM_EXTRA, &mc, &loader, &pinned).await.unwrap();
        assert!(sodiums("pack").is_empty());
        install_with_deps("pack", SODIUM_OLD, &mc, &loader, &pinned).await.unwrap();
        assert_eq!(sodiums("pack"), ["sodium-fabric-0.8.13+mc1.21.1.jar"]);

        // An update of the pack swaps the version instead of adding it.
        install_with_deps("pack", SODIUM_NEW, &mc, &loader, &pinned).await.unwrap();
        assert_eq!(sodiums("pack"), ["sodium-fabric-0.8.14-beta.2+mc1.21.1.jar"]);

        // Not pinned: the dependency comes along, then gives way to the chosen version.
        let none = HashSet::new();
        install_with_deps("by-hand", SODIUM_EXTRA, &mc, &loader, &none).await.unwrap();
        assert_eq!(sodiums("by-hand").len(), 1);
        install_with_deps("by-hand", SODIUM_OLD, &mc, &loader, &none).await.unwrap();
        assert_eq!(sodiums("by-hand"), ["sodium-fabric-0.8.13+mc1.21.1.jar"]);

        std::fs::remove_dir_all(&root).unwrap();
        std::env::remove_var("SPECTRA_DATA_DIR");
    }
}
