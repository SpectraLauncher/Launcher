use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri::ipc::{Channel, JavaScriptChannelId};

use super::content_progress::{self, ContentProgress, Fetch, PackProgress};
use super::{jobs, modgrade, spectra_content};
use crate::commands::instances;
use crate::models::{Instance, Loader};
use crate::{paths, store};
use crate::error::{AppError, AppResult};

const API: &str = "https://api.modrinth.com/v2";
const USER_AGENT: &str = concat!("MakotoPD/Spectra-Launcher/", env!("CARGO_PKG_VERSION"), " (spectra launcher)");

pub(super) fn http() -> reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .build()
                .expect("build reqwest client")
        })
        .clone()
}

fn client() -> AppResult<reqwest::Client> {
    Ok(http())
}

fn rate_gate() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(6))
}

pub(super) async fn send(req: reqwest::RequestBuilder) -> AppResult<reqwest::Response> {
    let _permit = rate_gate().acquire().await.map_err(|e| e.to_string())?;
    let mut attempt: u32 = 0;
    loop {
        let attempt_req = req.try_clone().ok_or("request is not retryable")?;
        let resp = attempt_req.send().await.map_err(|e| e.to_string())?;
        if resp.status().as_u16() != 429 || attempt >= 5 {
            return Ok(resp);
        }
        let retry_after = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());
        let wait = retry_after.unwrap_or_else(|| (1u64 << attempt).min(15)).clamp(1, 15);
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        attempt += 1;
    }
}

#[derive(Deserialize)]
pub struct SearchParams {
    pub(super) query: String,
    pub(super) project_type: String,
    #[serde(default)]
    pub(super) loaders: Vec<String>,
    #[serde(default)]
    pub(super) game_versions: Vec<String>,
    #[serde(default)]
    pub(super) categories: Vec<String>,
    #[serde(default = "default_index")]
    pub(super) index: String,
    #[serde(default)]
    pub(super) offset: u32,
    #[serde(default = "default_limit")]
    pub(super) limit: u32,
}

fn default_index() -> String {
    "relevance".to_string()
}
fn default_limit() -> u32 {
    20
}

#[derive(Serialize, Deserialize)]
pub struct SearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub project_type: String,
    pub downloads: u64,
    pub follows: u64,
    pub icon_url: Option<String>,
    pub categories: Vec<String>,
    pub versions: Vec<String>,
    pub client_side: Option<String>,
    pub server_side: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct SearchResponse {
    pub hits: Vec<SearchHit>,
    pub total_hits: u64,
    pub offset: u64,
    pub limit: u64,
}

#[tauri::command]
pub async fn modrinth_search(params: SearchParams) -> AppResult<SearchResponse> {
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", params.project_type)]];

    if !params.loaders.is_empty() {
        facets.push(params.loaders.iter().map(|l| format!("categories:{l}")).collect());
    }
    for c in &params.categories {
        facets.push(vec![format!("categories:{c}")]);
    }
    if !params.game_versions.is_empty() {
        facets.push(params.game_versions.iter().map(|v| format!("versions:{v}")).collect());
    }

    let facets_json = serde_json::to_string(&facets).map_err(|e| e.to_string())?;

    let resp = send(http().get(format!("{API}/search")).query(&[
        ("query", params.query.as_str()),
        ("facets", facets_json.as_str()),
        ("index", params.index.as_str()),
        ("offset", &params.offset.to_string()),
        ("limit", &params.limit.to_string()),
    ]))
    .await?;

    if !resp.status().is_success() {
        return Err(AppError::network(format!("Modrinth search failed: {}", resp.status())));
    }
    (resp.json::<SearchResponse>().await.map_err(|e| e.to_string())).map_err(Into::into)
}

#[derive(Serialize, Deserialize, Clone)]
pub struct VersionFileHashes {
    pub sha1: Option<String>,
    pub sha512: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
    pub hashes: VersionFileHashes,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Dependency {
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Version {
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub version_type: String,
    pub loaders: Vec<String>,
    pub game_versions: Vec<String>,
    pub downloads: u64,
    pub date_published: String,
    #[serde(default)]
    pub changelog: Option<String>,
    pub files: Vec<VersionFile>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
}

#[tauri::command]
pub async fn modrinth_versions(
    project_id: String,
    loaders: Option<Vec<String>>,
    game_versions: Option<Vec<String>>,
) -> AppResult<Vec<Version>> {
    let mut req = http().get(format!("{API}/project/{project_id}/version"));
    if let Some(l) = loaders.filter(|l| !l.is_empty()) {
        req = req.query(&[("loaders", serde_json::to_string(&l).map_err(|e| e.to_string())?)]);
    }
    if let Some(g) = game_versions.filter(|g| !g.is_empty()) {
        req = req.query(&[("game_versions", serde_json::to_string(&g).map_err(|e| e.to_string())?)]);
    }

    let resp = send(req).await?;
    if !resp.status().is_success() {
        return Err(AppError::network(format!("Modrinth versions failed: {}", resp.status())));
    }
    (resp.json::<Vec<Version>>().await.map_err(|e| e.to_string())).map_err(Into::into)
}

#[tauri::command]
pub async fn modrinth_match_file(instance_id: String, filename: String) -> AppResult<bool> {
    use sha1::{Digest, Sha1};

    let dir = paths::instance_game_dir(&instance_id).join("mods");
    let path = if dir.join(&filename).is_file() {
        dir.join(&filename)
    } else {
        dir.join(format!("{filename}.disabled"))
    };
    let bytes = std::fs::read(&path).map_err(|e| format!("read {filename}: {e}"))?;
    let mut hasher = Sha1::new();
    hasher.update(&bytes);
    let sha1 = format!("{:x}", hasher.finalize());

    let http = http();
    let resp = send(
        http.post(format!("{API}/version_files"))
            .json(&serde_json::json!({ "hashes": [sha1], "algorithm": "sha1" })),
    )
    .await?;
    if !resp.status().is_success() {
        return Ok(false);
    }
    let versions: HashMap<String, Version> = resp.json().await.map_err(|e| e.to_string())?;
    let Some(version) = versions.into_values().next() else { return Ok(false) };

    let project = fetch_project(&http, &version.project_id).await.ok();
    let (kind, _folder) = match &project {
        Some(p) => kind_and_folder(&version, p),
        None => ("mod", "mods"),
    };
    let mut index = read_content_index(&instance_id);
    let item = InstalledItem {
        project_id: version.project_id.clone(),
        version_id: version.id.clone(),
        kind: kind.to_string(),
        name: project.as_ref().map(|p| p.title.clone()).unwrap_or_else(|| filename.clone()),
        filename: filename.clone(),
        version_number: version.version_number.clone(),
        icon_url: project.as_ref().and_then(|p| p.icon_url.clone()),
        game_versions: version.game_versions.clone(),
        loaders: version.loaders.clone(),
        dependency: false,
        dependencies: Vec::new(),
        installed_at: chrono::Utc::now().to_rfc3339(),
        provider: "modrinth".to_string(),
        author: None,
        env: project
            .as_ref()
            .and_then(|p| env_from_sides(p.client_side.as_deref(), p.server_side.as_deref())),
    };
    index.items.retain(|i| i.project_id != item.project_id && i.filename != item.filename);
    index.items.push(item);
    write_content_index(&instance_id, &index)?;
    Ok(true)
}

#[derive(Serialize)]
pub struct ModUpdate {
    pub(super) project_id: String,
    pub(super) version_id: String,
    pub(super) version_number: String,
}

fn hash_modrinth_mods(instance_id: &str, index: &ContentIndex) -> Vec<(String, InstalledItem)> {
    use sha1::{Digest, Sha1};
    let dir = paths::instance_game_dir(instance_id).join("mods");
    let mut out = Vec::new();
    for item in index.items.iter().filter(|i| i.kind == "mod" && i.provider == "modrinth") {
        let path = if dir.join(&item.filename).is_file() {
            dir.join(&item.filename)
        } else {
            dir.join(format!("{}.disabled", item.filename))
        };
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let mut h = Sha1::new();
        h.update(&bytes);
        out.push((format!("{:x}", h.finalize()), item.clone()));
    }
    out
}

async fn bulk_latest_versions(
    hashes: &[String],
    loaders: &Option<Vec<String>>,
    game_versions: &Option<Vec<String>>,
    channels: Option<&[&str]>,
) -> AppResult<HashMap<String, Version>> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let mut body = serde_json::json!({ "hashes": hashes, "algorithm": "sha1" });
    if let Some(l) = loaders.as_ref().filter(|l| !l.is_empty()) {
        body["loaders"] = serde_json::json!(l);
    }
    if let Some(g) = game_versions.as_ref().filter(|g| !g.is_empty()) {
        body["game_versions"] = serde_json::json!(g);
    }
    if let Some(channels) = channels {
        body["version_types"] = serde_json::json!(channels);
    }
    let resp = send(http().post(format!("{API}/version_files/update")).json(&body)).await?;
    if !resp.status().is_success() {
        return Err(AppError::network(format!("update check failed: {}", resp.status())));
    }
    (resp.json::<HashMap<String, Version>>().await.map_err(|e| e.to_string())).map_err(Into::into)
}

#[tauri::command]
pub async fn check_mod_updates(
    instance_id: String,
    loaders: Option<Vec<String>>,
    game_versions: Option<Vec<String>>,
) -> AppResult<Vec<ModUpdate>> {
    let index = read_content_index(&instance_id);
    let channels = super::mod_lists::read(&instance_id).channels();
    let mut out = Vec::new();

    let hashed = hash_modrinth_mods(&instance_id, &index);
    if !hashed.is_empty() {
        let hashes: Vec<String> = hashed.iter().map(|(h, _)| h.clone()).collect();
        if let Ok(map) = bulk_latest_versions(&hashes, &loaders, &game_versions, channels).await {
            // The newest version of a channel can be older than the one installed.
            let installed: HashMap<String, Version> = match channels {
                Some(_) => {
                    let ids: Vec<&str> = hashed.iter().map(|(_, item)| item.version_id.as_str()).collect();
                    fetch_versions(&ids).await?.into_iter().map(|version| (version.id.clone(), version)).collect()
                }
                None => HashMap::new(),
            };
            for (hash, item) in &hashed {
                if let Some(v) = map.get(hash) {
                    if v.id != item.version_id && installed.get(&item.version_id).is_none_or(|old| v.date_published > old.date_published) {
                        out.push(ModUpdate {
                            project_id: item.project_id.clone(),
                            version_id: v.id.clone(),
                            version_number: v.version_number.clone(),
                        });
                    }
                }
            }
        }
    }

    let cf_items: Vec<&InstalledItem> =
        index.items.iter().filter(|i| i.kind == "mod" && i.provider == "curseforge").collect();
    if !cf_items.is_empty() {
        let pids: Vec<String> = cf_items.iter().map(|i| i.project_id.clone()).collect();
        let map = crate::commands::curseforge::bulk_latest_files(&pids, &loaders, &game_versions, channels).await;
        for item in cf_items {
            if let Some((vid, vnum)) = map.get(&item.project_id) {
                let newer = || vid.parse::<i64>().ok() > item.version_id.parse().ok();
                if vid != &item.version_id && (channels.is_none() || newer()) {
                    out.push(ModUpdate {
                        project_id: item.project_id.clone(),
                        version_id: vid.clone(),
                        version_number: vnum.clone(),
                    });
                }
            }
        }
    }
    out.extend(spectra_content::updates(
        &index.items, loaders.as_deref().unwrap_or_default(), game_versions.as_deref().unwrap_or_default(), channels,
    ).await);
    Ok(out)
}

#[derive(Deserialize, Clone)]
pub struct Pick {
    pub(super) project_id: String,
    pub(super) version_id: String,
}

/// Moves the picked mods to the picked versions, whichever catalog each came from.
#[tauri::command]
pub async fn update_mods(
    app: AppHandle,
    instance_id: String,
    picks: Vec<Pick>,
    loader: Option<String>,
    game_version: Option<String>,
) -> AppResult<usize> {
    jobs::run(&app, "update", "", Some(&instance_id), async {
        let index = read_content_index(&instance_id);
        let from = |provider: &str| picks.iter().filter(|pick| index.items.iter()
            .any(|item| item.project_id == pick.project_id && item.provider == provider)).cloned().collect::<Vec<_>>();
        let mut updated = update_modrinth_mods(&instance_id, from("modrinth"), &loader, &game_version).await?;
        updated += super::curseforge::update_mods(&instance_id, from("curseforge")).await?;
        let pinned = picks.iter().map(|pick| pick.project_id.clone()).collect();
        for pick in from("spectra") {
            let target = InstallTarget::spectra(pick.project_id, pick.version_id);
            install_target(&instance_id, &target, &game_version, &loader, &pinned, None).await?;
            updated += 1;
        }
        Ok(updated)
    }).await
}

async fn fetch_versions(ids: &[&str]) -> AppResult<Vec<Version>> {
    let mut versions = Vec::new();
    for batch in ids.chunks(100) {
        let response = send(http().get(format!("{API}/versions")).query(&[("ids", serde_json::to_string(batch)?)])).await?.error_for_status()?;
        versions.extend(response.json::<Vec<Version>>().await?);
    }
    Ok(versions)
}

async fn update_modrinth_mods(
    instance_id: &str,
    picks: Vec<Pick>,
    loader: &Option<String>,
    game_version: &Option<String>,
) -> AppResult<usize> {
    if picks.is_empty() { return Ok(0); }
    let mut index = read_content_index(instance_id);
    let versions = fetch_versions(&picks.iter().map(|pick| pick.version_id.as_str()).collect::<Vec<_>>()).await?;

    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(8));
    let mut set = tokio::task::JoinSet::new();
    for version in versions {
        let Some(file) = primary_file(&version).cloned() else { continue };
        if !picks.iter().any(|pick| pick.version_id == version.id && pick.project_id == version.project_id) { continue; }
        let target = content_file(instance_id, &index, "mod", &version.project_id, &file.filename);
        let sem = sem.clone();
        set.spawn(jobs::inherit(async move {
            let _permit = sem.acquire_owned().await.map_err(|e| e.to_string())?;
            let bytes = content_progress::download(&http(), of_version(&file), None).await?;
            jobs::write(&target, &bytes)?;
            Ok::<_, AppError>((version, safe_name(&file.filename)))
        }));
    }

    let mut updated = 0;
    let mut needed: Vec<Dependency> = Vec::new();
    while let Some(result) = set.join_next().await {
        let (version, filename) = result.map_err(|e| e.to_string())??;
        needed.extend(version.dependencies.iter().filter(|d| d.dependency_type == "required").cloned());
        let Some(old) = index.items.iter().find(|item| item.project_id == version.project_id).cloned() else { continue };
        remove_replaced(instance_id, &mut index, &version.project_id, &filename)?;
        index.items.push(InstalledItem {
            version_id: version.id,
            version_number: version.version_number,
            filename,
            game_versions: version.game_versions,
            loaders: version.loaders,
            dependencies: version.dependencies.into_iter().filter(|d| d.dependency_type == "required").filter_map(|d| d.project_id).collect(),
            installed_at: chrono::Utc::now().to_rfc3339(),
            ..old
        });
        updated += 1;
    }

    // A newer version can need a mod the old one did not.
    let mut visited: HashSet<String> = index.items.iter().map(|item| item.project_id.clone()).collect();
    for dependency in needed {
        let Some(project) = dependency.project_id.filter(|id| !visited.contains(id)) else { continue };
        let version = match dependency.version_id {
            Some(id) => Some(id),
            None => resolve_latest_version(&http(), &project, loader, game_version).await?,
        };
        if let Some(version) = version {
            install_rec(&http(), instance_id, &InstallTarget::Modrinth(version), true, game_version, loader, &mut visited, &mut index, &mut Vec::new(), None).await?;
        }
    }
    write_content_index(instance_id, &index)?;
    Ok(updated)
}

/// Where a project's file goes. The new version of a mod that is turned off stays off.
pub(super) fn content_file(instance_id: &str, index: &ContentIndex, kind: &str, project_id: &str, filename: &str) -> PathBuf {
    let folder = paths::instance_game_dir(instance_id).join(crate::commands::share::folder_for_kind(kind));
    let off = index.items.iter().any(|old| old.project_id == project_id
        && folder.join(format!("{}.disabled", safe_name(&old.filename))).is_file()
        && !folder.join(safe_name(&old.filename)).is_file());
    folder.join(if off { format!("{}.disabled", safe_name(filename)) } else { safe_name(filename) })
}

fn of_version(file: &VersionFile) -> Fetch<'_> {
    Fetch { url: &file.url, filename: &file.filename, size: Some(file.size), sha1: file.hashes.sha1.as_deref() }
}

#[derive(Deserialize)]
struct RawCategory {
    name: String,
    project_type: String,
    header: String,
}

#[derive(Serialize)]
pub struct Category {
    pub name: String,
    pub header: String,
}

#[tauri::command]
pub async fn modrinth_categories(project_type: String) -> AppResult<Vec<Category>> {
    let resp = send(http().get(format!("{API}/tag/category"))).await?;
    let all: Vec<RawCategory> = resp.json().await.map_err(|e| e.to_string())?;
    Ok(all
        .into_iter()
        .filter(|c| c.project_type == project_type)
        .map(|c| Category { name: c.name, header: c.header })
        .collect())
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct InstalledItem {
    pub project_id: String,
    pub version_id: String,
    pub kind: String,
    pub name: String,
    pub filename: String,
    pub version_number: String,
    pub icon_url: Option<String>,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub dependency: bool,
    #[serde(default)]
    pub dependencies: Vec<String>,
    pub installed_at: String,
    #[serde(default = "default_provider")]
    pub provider: String,

    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub env: Option<String>,
}

pub fn default_provider() -> String {
    "modrinth".to_string()
}

#[derive(Serialize, Deserialize, Default)]
pub struct ContentIndex {
    pub items: Vec<InstalledItem>,
}

pub fn read_content_index(instance_id: &str) -> ContentIndex {
    store::read_json(&paths::instance_content_index(instance_id))
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn write_content_index(instance_id: &str, index: &ContentIndex) -> AppResult<()> {
    let path = paths::instance_content_index(instance_id);
    jobs::keep_copy(&path)?;
    store::write_json(&path, index)
}

pub fn installed_by_other_provider(
    index: &ContentIndex,
    name: &str,
    filename: &str,
    provider: &str,
) -> bool {
    let key = |s: &str| s.trim().to_lowercase();
    let (name, filename) = (key(name), key(filename));
    index.items.iter().any(|i| {
        i.provider != provider
            && ((!name.is_empty() && key(&i.name) == name)
                || (!filename.is_empty() && key(&i.filename) == filename))
    })
}

#[tauri::command]
pub async fn get_installed_content(instance_id: String) -> AppResult<Vec<InstalledItem>> {
    crate::blocking(move || Ok(read_content_index(&instance_id).items)).await
}

#[derive(Serialize)]
pub struct Conflict {
    filename: String,
    name: String,
    kind: String,
    detail: String,
}

fn accepted_loaders(loader: &Loader) -> Vec<&'static str> {
    match loader {
        Loader::Fabric(_) => vec!["fabric"],
        Loader::Quilt(_) => vec!["quilt", "fabric"],
        Loader::Forge(_) => vec!["forge"],
        Loader::NeoForge(_) => vec!["neoforge"],
        Loader::Vanilla => vec![],
    }
}

#[tauri::command]
pub async fn check_conflicts(instance_id: String) -> AppResult<Vec<Conflict>> {
    crate::blocking(move || conflicts(&instance_id)).await
}

fn conflicts(instance_id: &str) -> AppResult<Vec<Conflict>> {
    let instance: Instance =
        store::read_json(&paths::instance_config_file(instance_id))?.ok_or("instance not found")?;
    let mut accepted = accepted_loaders(&instance.loader);
    let loader_label = match &instance.loader {
        Loader::Vanilla => "Vanilla",
        Loader::Fabric(_) => "Fabric",
        Loader::Quilt(_) => "Quilt",
        Loader::Forge(_) => "Forge",
        Loader::NeoForge(_) => "NeoForge",
    };
    let index = read_content_index(&instance_id);
    let mut out = Vec::new();

    let has_fabric_compat = index.items.iter().filter(|i| i.kind == "mod").any(|i| {
        let name = i.name.to_lowercase();
        let file = i.filename.to_lowercase();
        name.contains("sinytra connector") || file.contains("sinytra") ||
        name.contains("forgified fabric api") || file.contains("forgified")
    });

    if has_fabric_compat && (matches!(instance.loader, Loader::Forge(_)) || matches!(instance.loader, Loader::NeoForge(_))) {
        accepted.push("fabric");
    }

    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for item in &index.items {
        *seen.entry(item.project_id.as_str()).or_insert(0) += 1;
    }

    for item in index.items.iter().filter(|i| i.kind == "mod") {
        let loaders: Vec<String> = item.loaders.iter().map(|l| l.to_lowercase()).collect();
        let agnostic = loaders.iter().any(|l| l == "minecraft" || l == "datapack");
        if !loaders.is_empty() && !agnostic && !loaders.iter().any(|l| accepted.contains(&l.as_str())) {
            out.push(Conflict {
                filename: item.filename.clone(),
                name: item.name.clone(),
                kind: "loader".into(),
                detail: format!("{} ≠ {loader_label}", item.loaders.join("/")),
            });
        }
        if seen.get(item.project_id.as_str()).copied().unwrap_or(0) > 1 {
            out.push(Conflict {
                filename: item.filename.clone(),
                name: item.name.clone(),
                kind: "duplicate".into(),
                detail: String::new(),
            });
        }
    }
    Ok(out)
}

pub fn installed_items(instance_id: &str) -> Vec<InstalledItem> {
    read_content_index(instance_id).items
}

pub fn remove_index_entry(instance_id: &str, filename: &str) {
    let mut index = read_content_index(instance_id);
    let before = index.items.len();
    index.items.retain(|i| i.filename != filename);
    if index.items.len() != before {
        let _ = write_content_index(instance_id, &index);
    }
}

#[derive(Serialize)]
pub struct RemovableDep {
    pub project_id: String,
    pub name: String,
    pub filename: String,
    pub icon_url: Option<String>,
    pub kind: String,
}

#[tauri::command]
pub async fn get_removable_dependencies(
    instance_id: String,
    filename: String,
) -> AppResult<Vec<RemovableDep>> {
    crate::blocking(move || removable_dependencies(&instance_id, &filename)).await
}

fn removable_dependencies(
    instance_id: &str,
    filename: &str,
) -> AppResult<Vec<RemovableDep>> {
    use std::collections::{HashMap, HashSet, VecDeque};

    let index = read_content_index(instance_id);
    let items = &index.items;

    let Some(root) = items.iter().find(|i| i.filename == filename) else {
        return Ok(Vec::new());
    };

    let by_pid: HashMap<&str, &InstalledItem> =
        items.iter().map(|i| (i.project_id.as_str(), i)).collect();

    let mut removing: HashSet<String> = HashSet::new();
    removing.insert(root.project_id.clone());

    let mut result: Vec<RemovableDep> = Vec::new();
    let mut queue: VecDeque<String> = root.dependencies.iter().cloned().collect();

    while let Some(pid) = queue.pop_front() {
        if removing.contains(&pid) {
            continue;
        }
        let Some(dep) = by_pid.get(pid.as_str()) else { continue };
        if !dep.dependency {
            continue;
        }
        let still_needed = items.iter().any(|i| {
            !removing.contains(&i.project_id)
                && i.project_id != pid
                && i.dependencies.iter().any(|d| d == &pid)
        });
        if still_needed {
            continue;
        }
        removing.insert(pid.clone());
        result.push(RemovableDep {
            project_id: dep.project_id.clone(),
            name: dep.name.clone(),
            filename: dep.filename.clone(),
            icon_url: dep.icon_url.clone(),
            kind: dep.kind.clone(),
        });
        for d in &dep.dependencies {
            queue.push_back(d.clone());
        }
    }

    Ok(result)
}

#[derive(Serialize, Deserialize)]
pub struct GalleryItem {
    pub url: String,
    #[serde(default)]
    pub raw_url: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub featured: bool,
}

#[derive(Serialize, Deserialize)]
pub struct ProjectFull {
    pub id: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub body: String,
    pub icon_url: Option<String>,
    #[serde(default)]
    pub gallery: Vec<GalleryItem>,
    #[serde(default)]
    pub author: Option<String>,
}

#[tauri::command]
pub async fn modrinth_project(id: String) -> AppResult<ProjectFull> {
    let resp = send(http().get(format!("{API}/project/{id}"))).await?;
    if !resp.status().is_success() {
        return Err(AppError::network(format!("Modrinth project failed: {}", resp.status())));
    }
    (resp.json::<ProjectFull>().await.map_err(|e| e.to_string())).map_err(Into::into)
}

#[derive(Deserialize)]
pub(super) struct ProjectInfo {
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub project_type: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub client_side: Option<String>,
    #[serde(default)]
    pub server_side: Option<String>,
}

pub(crate) fn env_from_sides(client: Option<&str>, server: Option<&str>) -> Option<String> {
    let needed = |v: Option<&str>| matches!(v, Some("required") | Some("optional"));
    match (needed(client), needed(server)) {
        (true, true) => Some("both".into()),
        (true, false) => Some("client".into()),
        (false, true) => Some("server".into()),
        // Nobody filled it in, or it says the mod runs nowhere.
        (false, false) => None,
    }
}

fn kind_and_folder(version: &Version, project: &ProjectInfo) -> (&'static str, &'static str) {
    match project.project_type.as_str() {
        "resourcepack" => ("resourcepack", "resourcepacks"),
        "shader" => ("shader", "shaderpacks"),
        "datapack" => ("datapack", "datapacks"),
        "schematic" => ("schematic", "schematics"),
        _ => {
            let is_datapack =
                version.loaders.iter().any(|l| l == "datapack") || project.categories.iter().any(|c| c == "datapack");
            if is_datapack {
                ("datapack", "datapacks")
            } else {
                ("mod", "mods")
            }
        }
    }
}

async fn fetch_version(http: &reqwest::Client, version_id: &str) -> AppResult<Version> {
    let resp = send(http.get(format!("{API}/version/{version_id}"))).await?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        // Removed from Modrinth (the version or its whole project): retrying will not help.
        return Err(AppError::not_found(format!("version {version_id} is no longer on Modrinth")));
    }
    if !resp.status().is_success() {
        return Err(AppError::network(format!("version {version_id} failed: {}", resp.status())));
    }
    (resp.json::<Version>().await.map_err(|e| e.to_string())).map_err(Into::into)
}

/// Where the file an index entry names can be downloaded, with its sha1, so cloud
/// sync can put an instance back together on another computer.
pub async fn installed_file_url(item: &InstalledItem) -> AppResult<(String, Option<String>)> {
    let version = fetch_version(&client()?, &item.version_id).await?;
    let file = version.files.iter().find(|f| f.filename == item.filename)
        .or_else(|| version.files.iter().find(|f| f.primary))
        .ok_or_else(|| AppError::not_found(format!("{} has no file to download", item.name)))?;
    Ok((file.url.clone(), file.hashes.sha1.clone()))
}

pub async fn download_file(url: &str) -> AppResult<Vec<u8>> {
    download(&client()?, url).await
}

async fn fetch_project(http: &reqwest::Client, project_id: &str) -> AppResult<ProjectInfo> {
    let resp = send(http.get(format!("{API}/project/{project_id}"))).await?;
    if !resp.status().is_success() {
        return Err(AppError::network(format!("project {project_id} failed: {}", resp.status())));
    }
    (resp.json::<ProjectInfo>().await.map_err(|e| e.to_string())).map_err(Into::into)
}

pub(super) async fn resolve_latest_version(
    http: &reqwest::Client,
    project_id: &str,
    loader: &Option<String>,
    game_version: &Option<String>,
) -> AppResult<Option<String>> {
    let mut req = http.get(format!("{API}/project/{project_id}/version"));
    if let Some(l) = loader.as_ref().filter(|l| !l.is_empty()) {
        req = req.query(&[("loaders", serde_json::to_string(&[l]).map_err(|e| e.to_string())?)]);
    }
    if let Some(g) = game_version.as_ref().filter(|g| !g.is_empty()) {
        req = req.query(&[("game_versions", serde_json::to_string(&[g]).map_err(|e| e.to_string())?)]);
    }
    let list: Vec<Version> = send(req).await?.json().await.map_err(|e| e.to_string())?;
    Ok(list.into_iter().next().map(|v| v.id))
}

#[tauri::command]
pub async fn modrinth_install_with_deps(
    webview: tauri::Webview,
    instance_id: String,
    version_id: String,
    game_version: Option<String>,
    loader: Option<String>,
    progress: Option<JavaScriptChannelId>,
) -> AppResult<Vec<InstalledItem>> {
    let target = InstallTarget::Modrinth(version_id);
    let app = webview.app_handle().clone();
    let progress = progress.map(|id| id.channel_on(webview));
    jobs::run(&app, "content", "", Some(&instance_id),
        install_target(&instance_id, &target, &game_version, &loader, &Default::default(), progress.as_ref())).await
}

pub(crate) enum InstallTarget {
    Modrinth(String),
    Spectra { project_id: String, version_id: String },
}

impl InstallTarget {
    pub(crate) fn spectra(project_id: String, version_id: String) -> Self {
        Self::Spectra { project_id, version_id }
    }

    pub(crate) fn from_item(item: &InstalledItem) -> Self {
        if item.provider == "spectra" {
            return Self::spectra(item.project_id.clone(), item.version_id.clone());
        }
        Self::Modrinth(item.version_id.clone())
    }

    fn provider(&self) -> &'static str {
        match self {
            Self::Modrinth(_) => "modrinth",
            Self::Spectra { .. } => "spectra",
        }
    }
}

#[cfg(test)]
pub(crate) async fn install_with_deps(
    instance_id: &str,
    version_id: &str,
    game_version: &Option<String>,
    loader: &Option<String>,
    pinned: &std::collections::HashSet<String>,
) -> AppResult<Vec<InstalledItem>> {
    let target = InstallTarget::Modrinth(version_id.to_owned());
    install_target(instance_id, &target, game_version, loader, pinned, None).await
}

/// `pinned` are projects the caller installs itself, at a version of its own
/// choosing: they are never pulled in as someone's dependency at the latest one.
pub(crate) async fn install_target(
    instance_id: &str,
    target: &InstallTarget,
    game_version: &Option<String>,
    loader: &Option<String>,
    pinned: &std::collections::HashSet<String>,
    progress: Option<&Channel<ContentProgress>>,
) -> AppResult<Vec<InstalledItem>> {
    let http = client()?;
    let mut index = read_content_index(instance_id);
    let mut visited: std::collections::HashSet<String> =
        index.items.iter().map(|i| i.project_id.clone()).chain(pinned.iter().cloned()).collect();
    let mut added: Vec<InstalledItem> = Vec::new();

    let result =
        install_rec(&http, instance_id, target, false, game_version, loader, &mut visited, &mut index, &mut added, progress)
            .await;

    // Written even when a dependency failed: the files installed before it are on disk.
    write_content_index(instance_id, &index)?;
    result?;
    Ok(added)
}

/// Drops a project's previous entry from the index together with its file, so
/// a new version never ends up next to the old one.
pub(crate) fn remove_replaced(instance_id: &str, index: &mut ContentIndex, project_id: &str, filename: &str) -> AppResult<()> {
    let mut result = Ok(());
    index.items.retain(|old| {
        if old.project_id != project_id {
            return true;
        }
        // Windows names ignore case: removing one would remove the new file.
        if !old.filename.eq_ignore_ascii_case(filename) {
            let dir = paths::instance_game_dir(instance_id)
                .join(crate::commands::share::folder_for_kind(&old.kind));
            let name = safe_name(&old.filename);
            for name in [format!("{name}.disabled"), name] {
                if let Err(e) = jobs::remove(&dir.join(name)) { result = Err(e); }
            }
        }
        false
    });
    result
}

#[allow(clippy::too_many_arguments)]
fn install_rec<'a>(
    http: &'a reqwest::Client,
    instance_id: &'a str,
    target: &'a InstallTarget,
    is_dependency: bool,
    game_version: &'a Option<String>,
    loader: &'a Option<String>,
    visited: &'a mut std::collections::HashSet<String>,
    index: &'a mut ContentIndex,
    added: &'a mut Vec<InstalledItem>,
    progress: Option<&'a Channel<ContentProgress>>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = AppResult<()>> + Send + 'a>> {
    Box::pin(async move {
        let (version, project, spectra_deps) = match target {
            InstallTarget::Modrinth(version_id) => {
                let version = fetch_version(http, version_id).await?;
                if is_dependency && visited.contains(&version.project_id) {
                    return Ok(());
                }
                let project = fetch_project(http, &version.project_id).await?;
                (version, project, Vec::new())
            }
            InstallTarget::Spectra { project_id, version_id } => {
                let entry = spectra_content::version_and_project(project_id, version_id).await?;
                if !matches!(entry.1.project_type.as_str(), "mod" | "plugin" | "datapack" | "resourcepack" | "shader" | "schematic") {
                    return Err(AppError::invalid("Unsupported Spectra content type"));
                }
                entry
            }
        };
        let provider = target.provider();
        let (kind, folder) = kind_and_folder(&version, &project);
        jobs::call_it(&project.title);

        let file = primary_file(&version).ok_or("content version has no downloadable file")?;

        if is_dependency
            && installed_by_other_provider(index, &project.title, &file.filename, provider)
        {
            visited.insert(version.project_id.clone());
            return Ok(());
        }

        let mut dep_project_ids: Vec<String> = version
            .dependencies
            .iter()
            .filter(|d| d.dependency_type == "required")
            .filter_map(|d| d.project_id.clone())
            .collect();
        let mut spectra_targets = Vec::new();
        for dep in spectra_deps {
            if let Some((id, dependency)) = dep.resolve(loader, game_version).await? {
                dep_project_ids.push(id.clone());
                spectra_targets.push((id, dependency));
            }
        }
        let dir = paths::instance_game_dir(instance_id).join(folder);
        std::fs::create_dir_all(&dir).map_err(|e| format!("create {folder}: {e}"))?;
        let bytes = content_progress::download(http, of_version(file), progress).await?;
        jobs::write(&content_file(instance_id, index, kind, &version.project_id, &file.filename), &bytes)?;

        visited.insert(version.project_id.clone());
        let item = InstalledItem {
            project_id: version.project_id.clone(),
            version_id: version.id.clone(),
            kind: kind.to_string(),
            name: project.title.clone(),
            filename: safe_name(&file.filename),
            version_number: version.version_number.clone(),
            icon_url: project.icon_url.clone(),
            game_versions: version.game_versions.clone(),
            loaders: version.loaders.clone(),
            dependency: is_dependency,
            dependencies: dep_project_ids,
            installed_at: chrono::Utc::now().to_rfc3339(),
            provider: provider.to_owned(),
            author: None,
            env: None,
        };
        remove_replaced(instance_id, index, &item.project_id, &item.filename)?;
        index.items.push(item.clone());
        added.push(item);

        for dep in version.dependencies.iter().filter(|d| d.dependency_type == "required") {
            if dep.project_id.as_ref().is_some_and(|pid| visited.contains(pid)) {
                continue;
            }
            let dep_version_id = if let Some(vid) = &dep.version_id {
                Some(vid.clone())
            } else if let Some(pid) = &dep.project_id {
                resolve_latest_version(http, pid, loader, game_version).await?
            } else {
                None
            };
            if let Some(dvid) = dep_version_id {
                install_rec(http, instance_id, &InstallTarget::Modrinth(dvid), true, game_version, loader, visited, index, added, progress).await?;
            }
        }
        for (id, dependency) in spectra_targets {
            if !visited.contains(&id) {
                install_rec(http, instance_id, &dependency, true, game_version, loader, visited, index, added, progress).await?;
            }
        }
        Ok(())
    })
}

pub(super) fn primary_file(version: &Version) -> Option<&VersionFile> {
    version.files.iter().find(|f| f.primary).or_else(|| version.files.first())
}

#[derive(Deserialize)]
struct MrIndex {
    name: String,
    files: Vec<MrFile>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
}

#[derive(Deserialize)]
struct MrFile {
    path: String,
    downloads: Vec<String>,
    #[serde(default)]
    hashes: Option<MrHashes>,
    #[serde(default)]
    env: Option<MrEnv>,
    #[serde(default, rename = "fileSize")]
    size: u64,
}

#[derive(Deserialize)]
struct MrHashes {
    #[serde(default)]
    sha1: Option<String>,
    #[serde(default)]
    sha512: Option<String>,
}

fn mrpack_checksums(file: &MrFile) -> Result<(String, String), String> {
    let hashes = file.hashes.as_ref();
    let digest = |value: Option<&String>, len, algorithm| {
        value.filter(|value| value.len() == len && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .cloned()
            .ok_or_else(|| format!("{} has no valid {algorithm} in its modpack index", file.path))
    };
    Ok((
        digest(hashes.and_then(|h| h.sha1.as_ref()), 40, "SHA-1")?,
        digest(hashes.and_then(|h| h.sha512.as_ref()), 128, "SHA-512")?,
    ))
}

fn verify_mrpack_download(bytes: &[u8], sha1: &str, sha512: &str) -> bool {
    use sha2::Digest;
    format!("{:x}", sha2::Sha512::digest(bytes)).eq_ignore_ascii_case(sha512)
        && format!("{:x}", sha1::Sha1::digest(bytes)).eq_ignore_ascii_case(sha1)
}

#[derive(Deserialize)]
struct MrEnv {
    #[serde(default)]
    client: Option<String>,
}

#[derive(Clone, Serialize)]
struct ModpackProgress {
    instance_id: String,
    current: u64,
    total: u64,
    name: String,
}

#[tauri::command]
pub async fn modrinth_install_modpack(
    app: AppHandle,
    webview: tauri::Webview,
    url: String,
    name_override: Option<String>,
    icon_url: Option<String>,
    project_id: Option<String>,
    version_id: Option<String>,
    filename: Option<String>,
    size: Option<u64>,
    progress: Option<JavaScriptChannelId>,
) -> AppResult<Instance> {
    let window = webview.label().to_owned();
    let progress = progress.map(|id| id.channel_on(webview));
    install_remote_pack(&app, &window, RemotePack {
        url: &url,
        filename: filename.as_deref().unwrap_or("modpack.mrpack"),
        size,
        name_override,
        icon_url,
        project_id,
        version_id,
        provider: None,
    }, progress.as_ref()).await
}

pub(super) struct RemotePack<'a> {
    pub url: &'a str,
    pub filename: &'a str,
    pub size: Option<u64>,
    pub name_override: Option<String>,
    pub icon_url: Option<String>,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub provider: Option<String>,
}

pub(super) async fn install_remote_pack(
    app: &AppHandle,
    window: &str,
    pack: RemotePack<'_>,
    progress: Option<&Channel<ContentProgress>>,
) -> AppResult<Instance> {
    let name = pack.name_override.clone().unwrap_or_else(|| pack.filename.trim_end_matches(".mrpack").to_owned());
    jobs::run(app, "modpack", &name, None, make_from_pack(app, window, pack, progress)).await
}

async fn make_from_pack(app: &AppHandle, window: &str, pack: RemotePack<'_>, progress: Option<&Channel<ContentProgress>>) -> AppResult<Instance> {
    let http = client()?;
    let pack_bytes = download_with_progress(&http, pack.url, progress, pack.filename, pack.size).await?;
    let (raw_index, index) = parse_mrpack(&pack_bytes)?;
    let excluded = review_mrpack(app, window, pack.filename, &pack_bytes, &index, None).await?;

    let mc_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .ok_or("modpack has no Minecraft version")?;
    let loader = loader_from_deps(&index.dependencies);

    let name = pack.name_override
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| index.name.clone());

    let mut instance = instances::make_instance(name, mc_version, loader, None, None)?;
    jobs::made_instance(&instance.id)?;
    instances::use_template(&instance.id, false)?;

    if let Some(icon) = pack.icon_url.filter(|u| !u.trim().is_empty()) {
        if let Ok(bytes) = download(&http, &icon).await {
            if std::fs::write(paths::instance_icon_file(&instance.id), &bytes).is_ok() {
                instance.icon = Some("icon.png".to_string());
            }
        }
    }
    instance.modpack_project_id = pack.project_id;
    instance.modpack_version_id = pack.version_id;
    instance.modpack_provider = pack.provider;
    let _ = store::write_json(&paths::instance_config_file(&instance.id), &instance);

    apply_mrpack_files(app, &http, &instance.id, &pack_bytes, &index, &raw_index, &instance.name, progress, &excluded).await?;
    Ok(instance)
}

#[tauri::command]
pub async fn import_file(
    app: AppHandle,
    webview: tauri::Webview,
    path: String,
    name_override: Option<String>,
) -> AppResult<Instance> {
    import_file_in_window(&app, webview.label(), path, name_override).await
}

pub(super) async fn import_file_in_window(
    app: &AppHandle,
    window: &str,
    path: String,
    name_override: Option<String>,
) -> AppResult<Instance> {
    let name = Path::new(&path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    jobs::run(app, "modpack", &name, None, make_from_file(app, window, path, name_override)).await
}

async fn make_from_file(app: &AppHandle, window: &str, path: String, name_override: Option<String>) -> AppResult<Instance> {
    let pack_bytes = std::fs::read(&path).map_err(|e| format!("read file: {e}"))?;

    if crate::commands::import::is_backup_zip(&pack_bytes) {
        return crate::commands::import::restore_backup_from_bytes(&pack_bytes);
    }

    if let Ok((raw_index, index)) = parse_mrpack(&pack_bytes) {
        let filename = Path::new(&path).file_name().and_then(|name| name.to_str()).unwrap_or("modpack.mrpack");
        let excluded = review_mrpack(app, window, filename, &pack_bytes, &index, None).await?;
        let mc_version = index
            .dependencies
            .get("minecraft")
            .cloned()
            .ok_or("modpack has no Minecraft version")?;
        let loader = loader_from_deps(&index.dependencies);
        let name = name_override
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| index.name.clone());
        let http = client()?;
        let instance = instances::make_instance(name, mc_version, loader, None, None)?;
        jobs::made_instance(&instance.id)?;
        instances::use_template(&instance.id, false)?;
        apply_mrpack_files(app, &http, &instance.id, &pack_bytes, &index, &raw_index, &instance.name, None, &excluded).await?;
        return Ok(instance);
    }

    if zip_has_curseforge_manifest(&pack_bytes) {
        if crate::commands::curseforge::cf_enabled() {
            return crate::commands::curseforge::install_modpack_bytes(app, window, pack_bytes, name_override, None).await;
        }
        return Err("This is a CurseForge modpack — add a CurseForge API key to import it.".into());
    }

    Err("Unrecognized file — expected a Modrinth .mrpack or CurseForge .zip.".into())
}

fn zip_has_curseforge_manifest(pack_bytes: &[u8]) -> bool {
    let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(pack_bytes)) else { return false };
    let Ok(mut f) = archive.by_name("manifest.json") else { return false };
    let mut s = String::new();
    f.read_to_string(&mut s).is_ok() && (s.contains("minecraftModpack") || s.contains("\"manifestType\""))
}

#[derive(Serialize)]
struct MrpackIndex {
    #[serde(rename = "formatVersion")]
    format_version: u32,
    game: String,
    #[serde(rename = "versionId")]
    version_id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    files: Vec<MrpackFile>,
    dependencies: HashMap<String, String>,
}

#[derive(Serialize)]
struct MrpackFile {
    path: String,
    hashes: MrpackHashes,
    #[serde(skip_serializing_if = "Option::is_none")]
    env: Option<MrpackEnv>,
    downloads: Vec<String>,
    #[serde(rename = "fileSize")]
    file_size: u64,
}

#[derive(Serialize)]
struct MrpackHashes {
    sha1: String,
    sha512: String,
}

#[derive(Serialize)]
struct MrpackEnv {
    client: String,
    server: String,
}

/// A mod or a pack that an export takes along.
pub(super) struct ExportedFile {
    pub rel: String,
    pub sha1: String,
    pub disabled: bool,
    /// The same file on Modrinth, when it is there.
    pub on_modrinth: Option<(Version, VersionFile)>,
}

pub(super) async fn exported_files(id: &str, filter: &crate::commands::import::ExportFilter, optional_disabled: bool) -> AppResult<Vec<ExportedFile>> {
    use sha1::{Digest, Sha1};

    let game_dir = paths::instance_game_dir(id);
    let mut cands: Vec<ExportedFile> = Vec::new();
    for sub in ["mods", "resourcepacks", "shaderpacks"] {
        let Ok(entries) = std::fs::read_dir(game_dir.join(sub)) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if !path.is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let disabled = name.ends_with(".disabled");
            if disabled && !optional_disabled {
                continue;
            }
            let rel = format!("{sub}/{name}");
            if !filter.includes(&rel) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            cands.push(ExportedFile { rel, sha1: format!("{:x}", Sha1::digest(&bytes)), disabled, on_modrinth: None });
        }
    }

    if !cands.is_empty() {
        let hashes: Vec<&str> = cands.iter().map(|c| c.sha1.as_str()).collect();
        let resp = send(
            http()
                .post(format!("{API}/version_files"))
                .json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" })),
        )
        .await?;
        if resp.status().is_success() {
            let versions: HashMap<String, Version> = resp.json().await.map_err(|e| e.to_string())?;
            for c in &mut cands {
                let Some(version) = versions.get(&c.sha1) else { continue };
                c.on_modrinth = version.files.iter()
                    .find(|f| f.hashes.sha1.as_deref() == Some(c.sha1.as_str()) && f.url.starts_with("https://cdn.modrinth.com/"))
                    .map(|file| (version.clone(), file.clone()));
            }
        }
    }
    Ok(cands)
}

#[tauri::command]
pub async fn export_mrpack(
    id: String,
    dest: String,
    version: Option<String>,
    summary: Option<String>,
    exclude: Vec<String>,
    include: Vec<String>,
    optional_disabled: bool,
) -> AppResult<()> {
    let instance: Instance =
        store::read_json(&paths::instance_config_file(&id))?.ok_or("instance not found")?;
    let game_dir = paths::instance_game_dir(&id);
    let filter = crate::commands::import::ExportFilter::new(include, exclude);

    let sides = super::mod_sides::for_pack(&id).await?;

    let mut files: Vec<MrpackFile> = Vec::new();
    let mut matched: std::collections::HashSet<String> = std::collections::HashSet::new();
    for c in exported_files(&id, &filter, optional_disabled).await? {
        let Some((_, file)) = c.on_modrinth else { continue };
        let (Some(sha1), Some(sha512)) = (file.hashes.sha1, file.hashes.sha512) else { continue };
        let path_out = c.rel.strip_suffix(".disabled").unwrap_or(&c.rel).to_string();
        let env = if c.disabled {
            Some(MrpackEnv { client: "optional".into(), server: "optional".into() })
        } else if c.rel.strip_prefix("mods/").is_none_or(|name| sides.get(name) == Some(&"client")) {
            Some(MrpackEnv { client: "required".into(), server: "unsupported".into() })
        } else {
            None
        };
        files.push(MrpackFile {
            path: path_out,
            hashes: MrpackHashes { sha1, sha512 },
            env,
            downloads: vec![file.url],
            file_size: file.size,
        });
        matched.insert(c.rel);
    }
    let mut dependencies = HashMap::new();
    dependencies.insert("minecraft".to_string(), instance.mc_version.clone());
    match &instance.loader {
        Loader::Fabric(v) => { dependencies.insert("fabric-loader".into(), v.clone()); }
        Loader::Quilt(v) => { dependencies.insert("quilt-loader".into(), v.clone()); }
        Loader::Forge(v) => { dependencies.insert("forge".into(), v.clone()); }
        Loader::NeoForge(v) => { dependencies.insert("neoforge".into(), v.clone()); }
        Loader::Vanilla => {}
    }

    let index = MrpackIndex {
        format_version: 1,
        game: "minecraft".into(),
        version_id: version.filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "1.0.0".into()),
        name: instance.name.clone(),
        summary: summary.filter(|s| !s.trim().is_empty()),
        files,
        dependencies,
    };

    let out = std::fs::File::create(&dest).map_err(|e| format!("create {dest}: {e}"))?;
    let mut zip = zip::ZipWriter::new(out);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let json = serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?;
    zip.start_file("modrinth.index.json", opts).map_err(|e| e.to_string())?;
    zip.write_all(&json).map_err(|e| e.to_string())?;

    add_overrides(&mut zip, &game_dir, "", "overrides/", &filter, &matched, optional_disabled, opts, &mut |_, _| {})?;

    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// Zips the files nobody else brings, from `rel` down, each under `prefix`.
#[allow(clippy::too_many_arguments)]
pub fn add_overrides(
    zip: &mut zip::ZipWriter<std::fs::File>,
    base: &Path,
    rel: &str,
    prefix: &str,
    filter: &crate::commands::import::ExportFilter,
    matched: &std::collections::HashSet<String>,
    optional_disabled: bool,
    opts: zip::write::SimpleFileOptions,
    on_file: &mut dyn FnMut(&str, &[u8]),
) -> AppResult<()> {
    let dir = if rel.is_empty() { base.to_path_buf() } else { base.join(rel) };
    let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(()) };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if rel.is_empty() && crate::commands::import::is_never_top(&name) {
            continue;
        }
        let child_rel = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let path = e.path();
        if path.is_dir() {
            if filter.should_descend(&child_rel) {
                add_overrides(zip, base, &child_rel, prefix, filter, matched, optional_disabled, opts, on_file)?;
            }
            continue;
        }
        if !filter.includes(&child_rel) || matched.contains(&child_rel) || is_junk(&child_rel) {
            continue;
        }
        if child_rel.ends_with(".disabled") && !optional_disabled {
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        zip.start_file(format!("{prefix}{child_rel}"), entry_opts(&child_rel, opts))
            .map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
        on_file(&child_rel, &bytes);
    }
    Ok(())
}

fn entry_opts(
    rel: &str,
    opts: zip::write::SimpleFileOptions,
) -> zip::write::SimpleFileOptions {
    const ALREADY_COMPRESSED: &[&str] = &[
        ".jar", ".zip", ".png", ".jpg", ".jpeg", ".webp", ".ogg", ".mp3", ".gz", ".xz", ".7z",
    ];
    let name = rel.rsplit('/').next().unwrap_or(rel).to_lowercase();
    let name = name.strip_suffix(".disabled").unwrap_or(&name);
    if ALREADY_COMPRESSED.iter().any(|ext| name.ends_with(ext)) {
        opts.compression_method(zip::CompressionMethod::Stored)
    } else {
        opts
    }
}

fn is_junk(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    matches!(name, ".DS_Store" | "Thumbs.db" | "thumbs.db") || name.ends_with(".pw.toml")
}

fn parse_mrpack(pack_bytes: &[u8]) -> AppResult<(String, MrIndex)> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(pack_bytes)).map_err(|e| format!("open mrpack: {e}"))?;
    let mut f = archive
        .by_name("modrinth.index.json")
        .map_err(|_| "mrpack missing modrinth.index.json".to_string())?;
    let mut raw = String::new();
    f.read_to_string(&mut raw).map_err(|e| e.to_string())?;
    let index: MrIndex = serde_json::from_str(&raw).map_err(|e| format!("parse index: {e}"))?;
    Ok((raw, index))
}

#[derive(Default)]
struct PackExclusions {
    downloads: HashSet<usize>,
    overrides: HashSet<usize>,
    detected_paths: Vec<(String, String)>,
}

struct PackReport {
    whole_pack: bool,
    incomplete: bool,
    files: Vec<modgrade::WarningFile>,
    excluded: PackExclusions,
}

fn client_download(file: &MrFile) -> bool {
    !file.downloads.is_empty() && file.env.as_ref().and_then(|env| env.client.as_deref()) != Some("unsupported")
}

fn client_override(name: &str) -> Option<&str> {
    name.strip_prefix("overrides/").or_else(|| name.strip_prefix("client-overrides/"))
        .filter(|path| !super::cosmetics_managed::is_private_path(path))
}

/// Names the mods and packs a modpack had inside itself, for its next version to take away.
pub(super) const CARRIED: &str = "pack-files.json";

fn carried_by<R: Read + Seek>(pack: &zip::ZipArchive<R>) -> Vec<String> {
    pack.file_names().filter_map(client_override)
        .filter(|path| !path.ends_with('/') && ["mods/", "resourcepacks/", "shaderpacks/"].iter().any(|folder| path.starts_with(folder)))
        .map(str::to_owned).collect()
}

pub(super) fn carried(instance_id: &str) -> Vec<String> {
    store::read_json(&paths::instance_dir(instance_id).join(CARRIED)).ok().flatten().unwrap_or_default()
}

/// Removes what a pack had inside itself and now neither has there (`now`) nor downloads (`brought`).
pub(super) fn replace_carried(instance_id: &str, now: &[String], brought: &HashSet<String>) -> AppResult<()> {
    let game_dir = paths::instance_game_dir(instance_id);
    for path in carried(instance_id) {
        if now.contains(&path) || brought.contains(&path) { continue; }
        let Ok(file) = join_safe(&game_dir, path.strip_suffix(".disabled").unwrap_or(&path)) else { continue };
        jobs::remove(&PathBuf::from(format!("{}.disabled", file.display())))?;
        jobs::remove(&file)?;
    }
    jobs::write(&paths::instance_dir(instance_id).join(CARRIED), &serde_json::to_vec(now)?)
}

/// Unpacks what a pack has inside itself, and takes away what its last version had there.
pub(super) fn unpack_carried(instance_id: &str, pack: &[u8], excluded: &HashSet<usize>, brought: &HashSet<String>) -> AppResult<()> {
    let mut archive = zip::ZipArchive::new(Cursor::new(pack)).map_err(|e| format!("open modpack: {e}"))?;
    replace_carried(instance_id, &carried_by(&archive), brought)?;
    extract_overrides(&mut archive, &paths::instance_game_dir(instance_id), excluded)
}

fn inspect_pack(filename: &str, pack_bytes: &[u8], index: &MrIndex, feed: &modgrade::Feed) -> AppResult<PackReport> {
    use sha1::Digest;
    let mut report = PackReport {
        whole_pack: false, incomplete: false, files: Vec::new(), excluded: PackExclusions::default(),
    };
    if let Some(finding) = feed.get(&format!("{:x}", sha1::Sha1::digest(pack_bytes))) {
        report.whole_pack = true;
        report.files.push(modgrade::WarningFile::new(filename, finding));
    }

    for (position, file) in index.files.iter().enumerate().filter(|(_, file)| client_download(file)) {
        let sha1 = file.hashes.as_ref().and_then(|hashes| hashes.sha1.as_deref());
        let Some(sha1) = sha1.map(str::to_ascii_lowercase) else { continue };
        if let Some(finding) = feed.get(&sha1) {
            report.excluded.downloads.insert(position);
            report.files.push(modgrade::WarningFile::new(file.path.clone(), finding));
            report.excluded.detected_paths.push((file.path.clone(), sha1));
        }
    }
    if feed.is_empty() {
        return Ok(report);
    }

    // Hash only files the client could extract. Streaming keeps this pass from
    // buffering another copy of a large archive's uncompressed contents.
    let mut archive = zip::ZipArchive::new(Cursor::new(pack_bytes)).map_err(|e| format!("open mrpack: {e}"))?;
    let mut remaining = 768 * 1024 * 1024_u64;
    let mut buffer = [0; 32 * 1024];
    for position in 0..archive.len() {
        let entry = archive.by_index(position).map_err(|e| e.to_string())?;
        if entry.is_dir() { continue; }
        let Some(path) = client_override(entry.name()).map(str::to_owned) else { continue };
        if entry.size() > remaining {
            report.incomplete = true;
            continue;
        }
        let mut reader = entry.take(remaining + 1);
        let mut digest = sha1::Sha1::new();
        loop {
            let count = reader.read(&mut buffer).map_err(|e| e.to_string())?;
            if count == 0 { break; }
            if count as u64 > remaining {
                report.incomplete = true;
                return Ok(report);
            }
            remaining -= count as u64;
            digest.update(&buffer[..count]);
        }
        let sha1 = format!("{:x}", digest.finalize());
        if let Some(finding) = feed.get(&sha1) {
            report.excluded.overrides.insert(position);
            report.files.push(modgrade::WarningFile::new(path.clone(), finding));
            report.excluded.detected_paths.push((path, sha1));
        }
    }
    Ok(report)
}

/// Programs a pack carries inside itself, with a path in the game folder and a hash.
fn carried_programs(pack: &[u8]) -> AppResult<Vec<(String, String, Vec<u8>)>> {
    const PROGRAMS: &[&str] = &["jar", "exe", "msi", "scr", "com", "dll", "bat", "cmd", "ps1", "vbs", "js", "lnk", "sh", "so", "dylib", "command"];
    let mut zip = zip::ZipArchive::new(Cursor::new(pack)).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().replace('\\', "/");
        let Some(rel) = name.strip_prefix("overrides/").or_else(|| name.strip_prefix("client-overrides/")) else { continue };
        let plain = rel.to_lowercase();
        let Some((_, kind)) = plain.trim_end_matches(".disabled").rsplit_once('.') else { continue };
        // KubeJS packs are full of scripts, which only KubeJS runs.
        if !PROGRAMS.contains(&kind) || (kind == "js" && plain.starts_with("kubejs/")) { continue; }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        out.push((rel.to_owned(), format!("{:x}", <sha1::Sha1 as sha1::Digest>::digest(&bytes)), bytes));
    }
    Ok(out)
}

/// Stops for the player's decision when a pack carries programs that no catalog has checked.
pub(super) async fn warn_about_unknown(app: &AppHandle, window: &str, pack: &[u8], instance: Option<&str>) -> AppResult<()> {
    let mut programs = carried_programs(pack)?;
    if let Some(game) = instance.map(paths::instance_game_dir) {
        // The player has already agreed to the ones that are here.
        programs.retain(|(rel, _, bytes)| !join_safe(&game, rel).is_ok_and(|path| std::fs::read(path).is_ok_and(|mine| mine == *bytes)));
    }
    if programs.is_empty() { return Ok(()); }
    let hashes: Vec<&str> = programs.iter().map(|(_, sha1, _)| sha1.as_str()).collect();
    let known: HashMap<String, Version> = match send(http().post(format!("{API}/version_files")).json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" }))).await {
        Ok(response) => response.json().await.unwrap_or_default(),
        Err(_) => HashMap::new(),
    };
    programs.retain(|(_, sha1, _)| !known.contains_key(sha1));
    let prints = programs.iter().map(|(rel, _, bytes)| (rel.clone(), u64::from(super::curseforge::cf_fingerprint(bytes)))).collect();
    let on_curseforge = super::curseforge::known_files(prints).await.unwrap_or_default();
    let unknown: Vec<String> = programs.into_iter().map(|(rel, ..)| rel).filter(|rel| !on_curseforge.contains(rel)).collect();
    if !unknown.is_empty() && modgrade::ask_about_unknown(app, window, unknown).await? {
        return Err(AppError::new("cancelled", "Modpack installation cancelled"));
    }
    Ok(())
}

async fn review_mrpack(app: &AppHandle, window: &str, filename: &str, pack_bytes: &[u8], index: &MrIndex, instance: Option<&str>) -> AppResult<PackExclusions> {
    warn_about_unknown(app, window, pack_bytes, instance).await?;
    let Some(feed) = modgrade::feed().await else {
        let _ = app.emit_to(window, "modgrade://pack-check", "unavailable");
        return Ok(PackExclusions::default());
    };
    let report = inspect_pack(filename, pack_bytes, index, &feed)?;
    if report.incomplete {
        let _ = app.emit_to(window, "modgrade://pack-check", "incomplete");
    }
    if report.files.is_empty() || !modgrade::ask(app, window, report.whole_pack, report.files).await? {
        return Ok(PackExclusions::default());
    }
    if report.whole_pack {
        return Err(AppError::new("cancelled", "Modpack installation cancelled"));
    }
    Ok(report.excluded)
}

async fn apply_mrpack_files(
    app: &AppHandle,
    http: &reqwest::Client,
    instance_id: &str,
    pack_bytes: &Vec<u8>,
    index: &MrIndex,
    raw_index: &str,
    name: &str,
    progress: Option<&Channel<ContentProgress>>,
    excluded: &PackExclusions,
) -> AppResult<()> {
    let game_dir = paths::instance_game_dir(instance_id);

    let downloadable: Vec<&MrFile> = index.files.iter().enumerate()
        .filter(|(index, file)| client_download(file) && !excluded.downloads.contains(index))
        .map(|(_, file)| file)
        .collect();
    let checksums = downloadable.iter().map(|file| mrpack_checksums(file)).collect::<Result<Vec<_>, _>>()?;
    let total = downloadable.len() as u64;
    jobs::expect_in_all(downloadable.iter().map(|file| file.size).sum());
    let pack_progress = std::sync::Arc::new(PackProgress::new(progress, total));

    let installed = read_content_index(instance_id);
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(10));
    let done = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut set = tokio::task::JoinSet::new();
    for (file, (expected_sha1, expected_sha512)) in downloadable.into_iter().zip(checksums) {
        let Some(src) = file.downloads.first().cloned() else { continue };
        let mut dest = join_safe(&game_dir, &file.path)?;
        let kind = match file.path.split_once('/') {
            Some(("mods", name)) if !name.contains('/') => "mod",
            Some(("resourcepacks", name)) if !name.contains('/') => "resourcepack",
            Some(("shaderpacks", name)) if !name.contains('/') => "shader",
            _ => "",
        };
        if let Some(project) = pack_project(file).filter(|_| !kind.is_empty()) {
            dest = content_file(instance_id, &installed, kind, &project, &file.path);
        }
        let path_label = file.path.clone();
        let http = http.clone();
        let sem = sem.clone();
        let done = done.clone();
        let pack_progress = pack_progress.clone();
        let app = app.clone();
        let id = instance_id.to_string();
        let name = name.to_string();
        set.spawn(jobs::inherit(async move {
            let _permit = sem.acquire_owned().await.map_err(|e| e.to_string())?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            pack_progress.started(&path_label);
            let file = Fetch { url: &src, filename: &path_label, size: None, sha1: Some(&expected_sha1) };
            let bytes = content_progress::download(&http, file, None).await
                .map_err(|e| format!("download {path_label}: {e}"))?;
            if !verify_mrpack_download(&bytes, &expected_sha1, &expected_sha512) {
                return Err(format!("{path_label} did not match its modpack checksums"));
            }
            jobs::write(&dest, &bytes).map_err(|e| format!("write {path_label}: {e}"))?;
            pack_progress.finished(&path_label);
            let current = done.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            let _ = app.emit(
                "modrinth://modpack-progress",
                ModpackProgress { instance_id: id, current, total, name },
            );
            Ok::<(), String>(())
        }));
    }
    while let Some(res) = set.join_next().await {
        res.map_err(|e| format!("modpack download task failed: {e}"))??;
    }

    let installed_index = installed_pack_index(raw_index, &excluded.downloads)?;
    jobs::write(&paths::instance_dir(instance_id).join("modrinth.index.json"), installed_index.as_bytes())?;
    unpack_carried(instance_id, pack_bytes, &excluded.overrides, &pack_paths(instance_id).into_iter().map(|(path, _)| path).collect())?;

    if let Err(e) = index_modpack_content(http, instance_id, &index.files.iter().enumerate()
        .filter(|(index, file)| client_download(file) && !excluded.downloads.contains(index))
        .map(|(_, file)| file).collect::<Vec<_>>()).await {
        log::warn!("modpack content index failed: {e}");
    }
    Ok(())
}

fn installed_pack_index(raw: &str, excluded: &HashSet<usize>) -> AppResult<String> {
    if excluded.is_empty() { return Ok(raw.to_owned()); }
    let mut index: serde_json::Value = serde_json::from_str(raw)?;
    if let Some(files) = index.get_mut("files").and_then(serde_json::Value::as_array_mut) {
        let mut pos = 0;
        files.retain(|_| {
            let keep = !excluded.contains(&pos);
            pos += 1;
            keep
        });
    }
    Ok(serde_json::to_string(&index)?)
}

#[derive(Serialize)]
pub struct ModpackUpdate {
    version_id: String,
    version_number: String,
    version_type: String,
    changelog: String,
    date_published: String,
}

fn pick_modpack_candidate(versions: Vec<Version>, mc_version: &str) -> Option<Version> {
    versions
        .into_iter()
        .filter(|v| v.version_type != "alpha")
        .find(|v| v.game_versions.iter().any(|g| g == mc_version))
}

#[tauri::command]
pub async fn check_modpack_update(instance_id: String) -> AppResult<Option<ModpackUpdate>> {
    let instance: Instance =
        store::read_json(&paths::instance_config_file(&instance_id))?.ok_or("instance not found")?;
    let (Some(pid), Some(current)) = (instance.modpack_project_id, instance.modpack_version_id) else {
        return Ok(None);
    };

    let versions = modpack_versions(pid, instance.modpack_provider.as_deref()).await?;

    let Some(candidate) = pick_modpack_candidate(versions, &instance.mc_version) else {
        return Ok(None);
    };
    if candidate.id == current {
        return Ok(None);
    }
    Ok(Some(ModpackUpdate {
        version_id: candidate.id,
        version_number: candidate.version_number,
        version_type: candidate.version_type,
        changelog: candidate.changelog.unwrap_or_default(),
        date_published: candidate.date_published,
    }))
}

/// Every version of the modpack an instance was made from, the newest first.
#[tauri::command]
pub async fn list_modpack_versions(instance_id: String) -> AppResult<Vec<Version>> {
    let instance: Instance =
        store::read_json(&paths::instance_config_file(&instance_id))?.ok_or("instance not found")?;
    let id = instance.modpack_project_id.ok_or("not a modpack instance")?;
    modpack_versions(id, instance.modpack_provider.as_deref()).await
}

/// Moves the instance to the given version of its modpack, or to the newest one for its game.
#[tauri::command]
pub async fn update_modpack(app: AppHandle, webview: tauri::Webview, instance_id: String, version_id: Option<String>) -> AppResult<()> {
    let window = webview.label().to_owned();
    crate::commands::snapshots::snapshot_before(&app, &instance_id, "before modpack update").await;
    let name = store::read_json::<Instance>(&paths::instance_config_file(&instance_id))?.ok_or("instance not found")?.name;
    jobs::run(&app, "modpack", &name, Some(&instance_id), move_to_pack(&app, &window, &instance_id, version_id.as_deref())).await
}

async fn move_to_pack(app: &AppHandle, window: &str, instance_id: &str, version_id: Option<&str>) -> AppResult<()> {
    let config = paths::instance_config_file(instance_id);
    let instance: Instance = store::read_json(&config)?.ok_or("instance not found")?;
    let pid = instance.modpack_project_id.clone().ok_or("not a modpack instance")?;

    let versions = modpack_versions(pid, instance.modpack_provider.as_deref()).await?;
    let version = match version_id {
        Some(id) => versions.into_iter().find(|version| version.id == id),
        None => pick_modpack_candidate(versions, &instance.mc_version),
    }.ok_or("no compatible modpack version")?;
    let file = primary_file(&version).ok_or("modpack version has no file")?;
    if file.url.is_empty() { return Err("this modpack file is not available for third-party download".into()); }

    // The settings and the server list are the player's by now, though packs bring them too.
    let game_dir = paths::instance_game_dir(instance_id);
    let own: Vec<(PathBuf, Vec<u8>)> = super::share::KEEP_ON_SYNC.iter().map(|name| game_dir.join(name))
        .filter_map(|path| std::fs::read(&path).ok().map(|bytes| (path, bytes))).collect();

    let bytes = download(&http(), &file.url).await?;
    let (mc_version, loader) = if instance.modpack_provider.as_deref() == Some("curseforge") {
        super::curseforge::replace_pack(app, window, &instance, bytes).await?
    } else {
        replace_pack(app, window, &instance, &file.filename, bytes).await?
    };
    for (path, bytes) in own { jobs::write(&path, &bytes)?; }

    // Read again: the player can change the settings while the pack downloads.
    let mut instance: Instance = store::read_json(&config)?.ok_or("instance not found")?;
    instance.modpack_version_id = Some(version.id);
    instance.mc_version = mc_version;
    instance.loader = loader;
    jobs::keep_copy(&config)?;
    store::write_json(&config, &instance)
}

/// Puts the files of another version of the pack in place of the installed one.
async fn replace_pack(app: &AppHandle, window: &str, instance: &Instance, filename: &str, pack_bytes: Vec<u8>) -> AppResult<(String, Loader)> {
    let instance_id = instance.id.as_str();
    let (raw_index, index) = parse_mrpack(&pack_bytes)?;
    let mut excluded = review_mrpack(app, window, filename, &pack_bytes, &index, Some(instance_id)).await?;
    let old = pack_paths(instance_id);
    let locked = super::mod_lists::read(instance_id).locked;
    for (position, file) in index.files.iter().enumerate() {
        if pack_project(file).is_some_and(|project| locked.contains(&project)) { excluded.downloads.insert(position); }
    }
    apply_mrpack_files(app, &http(), instance_id, &pack_bytes, &index, &raw_index, &instance.name, None, &excluded).await?;
    remove_existing_detections(&paths::instance_game_dir(&instance_id), &excluded.detected_paths)?;
    let new: HashSet<String> = pack_paths(instance_id).into_iter().map(|(path, _)| path).chain(carried(instance_id)).collect();
    for (path, project) in old {
        if new.contains(&path) || project.is_some_and(|project| locked.contains(&project)) { continue; }
        for path in [format!("{path}.disabled"), path] {
            if let Ok(path) = join_safe(&paths::instance_game_dir(instance_id), &path) { jobs::remove(&path)?; }
        }
    }

    let mc_version = index.dependencies.get("minecraft").cloned().unwrap_or_else(|| instance.mc_version.clone());
    Ok((mc_version, loader_from_deps(&index.dependencies)))
}

fn remove_existing_detections(game_dir: &Path, detected: &[(String, String)]) -> AppResult<()> {
    use sha1::{Digest, Sha1};

    if detected.is_empty() { return Ok(()); }
    let root = game_dir.canonicalize()?;
    for (path, sha1) in detected {
        let path = join_safe(game_dir, path)?;
        let metadata = match path.symlink_metadata() {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if !metadata.is_file() || !path.canonicalize()?.starts_with(&root) { continue; }
        let mut digest = Sha1::new();
        {
            let mut file = std::fs::File::open(&path)?;
            std::io::copy(&mut file, &mut digest)?;
        }
        if format!("{:x}", digest.finalize()) == *sha1 {
            jobs::remove(&path)?;
        }
    }
    Ok(())
}

async fn modpack_versions(id: String, provider: Option<&str>) -> AppResult<Vec<Version>> {
    if provider == Some("spectra") {
        return spectra_content::spectra_content_versions(id, None, None).await;
    }
    if provider == Some("curseforge") {
        let versions = super::curseforge::curseforge_versions(id, None, None).await?;
        return Ok(serde_json::from_value(serde_json::to_value(versions)?)?);
    }
    modrinth_versions(id, None, None).await
}

/// The files the installed modpack brought, with their projects.
fn pack_paths(instance_id: &str) -> Vec<(String, Option<String>)> {
    std::fs::read_to_string(paths::instance_dir(instance_id).join("modrinth.index.json")).ok()
        .and_then(|raw| serde_json::from_str::<MrIndex>(&raw).ok())
        .map(|index| index.files.into_iter().map(|file| { let project = pack_project(&file); (file.path, project) }).collect())
        .unwrap_or_default()
}

fn pack_project(file: &MrFile) -> Option<String> {
    file.downloads.iter().find_map(|url| modrinth_cdn_ids(url)).map(|(project, _)| project)
}

/// The project and the version a download on Modrinth belongs to.
fn modrinth_cdn_ids(download: &str) -> Option<(String, String)> {
    let url = reqwest::Url::parse(download).ok()?;
    if url.scheme() != "https" || url.host_str() != Some("cdn.modrinth.com") || url.port().is_some()
        || !url.username().is_empty() || url.password().is_some()
    {
        return None;
    }
    let segments = url.path_segments()?.collect::<Vec<_>>();
    let ["data", project, "versions", version, filename] = segments.as_slice() else { return None };
    let public_id = |id: &str| id.len() == 8 && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
    (public_id(project) && public_id(version) && !filename.is_empty()).then(|| ((*project).to_owned(), (*version).to_owned()))
}

async fn index_modpack_content(
    http: &reqwest::Client,
    instance_id: &str,
    files: &[&MrFile],
) -> AppResult<()> {
    // The CDN path carries public IDs. Verify the API's metadata against the
    // manifest locally, keeping file digests out of requests.
    let candidates: Vec<(&MrFile, String)> = files.iter().filter_map(|file| {
        let version = file.downloads.iter().find_map(|url| modrinth_cdn_ids(url))?.1;
        Some((*file, version))
    }).collect();
    if candidates.is_empty() {
        return Ok(());
    }

    let ids: Vec<&str> = candidates.iter().map(|(_, id)| id.as_str())
        .collect::<HashSet<_>>().into_iter().collect();
    let mut versions = HashMap::new();
    for batch in ids.chunks(100) {
        let response = send(http.get(format!("{API}/versions"))
            .query(&[("ids", serde_json::to_string(batch)?)]))
            .await?.error_for_status()?;
        let rows: Vec<Version> = response.json().await?;
        versions.extend(rows.into_iter().map(|row| (row.id.clone(), row)));
    }

    let project_ids: Vec<&str> = versions.values().map(|v| v.project_id.as_str())
        .collect::<HashSet<_>>().into_iter().collect();
    let mut proj_by_id = HashMap::new();
    for batch in project_ids.chunks(100) {
        let response = send(http.get(format!("{API}/projects"))
            .query(&[("ids", serde_json::to_string(batch)?)]))
            .await?.error_for_status()?;
        let projects: Vec<ProjectInfo> = response.json().await?;
        proj_by_id.extend(projects.into_iter().map(|project| (project.id.clone(), project)));
    }

    let mut index = read_content_index(instance_id);
    for (file, id) in candidates {
        let Some(version) = versions.get(&id) else { continue };
        let Ok((sha1, sha512)) = mrpack_checksums(file) else { continue };
        if !version.files.iter().any(|entry| {
            entry.hashes.sha1.as_deref().is_some_and(|hash| hash.eq_ignore_ascii_case(&sha1))
                && entry.hashes.sha512.as_deref().is_some_and(|hash| hash.eq_ignore_ascii_case(&sha512))
        }) {
            continue;
        }
        let filename = safe_name(&file.path);
        let project = proj_by_id.get(&version.project_id);
        let kind = match project {
            Some(p) => kind_and_folder(version, p).0,
            None => "mod",
        };
        let item = InstalledItem {
            project_id: version.project_id.clone(),
            version_id: version.id.clone(),
            kind: kind.to_string(),
            name: project.map(|p| p.title.clone()).unwrap_or_else(|| filename.clone()),
            filename,
            version_number: version.version_number.clone(),
            icon_url: project.and_then(|p| p.icon_url.clone()),
            game_versions: version.game_versions.clone(),
            loaders: version.loaders.clone(),
            dependency: false,
            dependencies: Vec::new(),
            installed_at: chrono::Utc::now().to_rfc3339(),
            provider: "modrinth".to_string(),
            author: None,
            env: None,
        };
        // Also removes the version the player chose in place of the pack's one.
        remove_replaced(instance_id, &mut index, &item.project_id, &item.filename)?;
        index.items.push(item);
    }
    write_content_index(instance_id, &index)?;
    Ok(())
}

#[tauri::command]
pub async fn match_local_mods(instance_id: String) -> AppResult<usize> {
    use sha1::{Digest, Sha1};

    let dir = paths::instance_game_dir(&instance_id).join("mods");
    let known: std::collections::HashSet<String> =
        read_content_index(&instance_id).items.iter().map(|i| i.filename.clone()).collect();

    let mut by_hash: HashMap<String, String> = HashMap::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(_) => return Ok(0),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let raw = entry.file_name().to_string_lossy().into_owned();
        let base = raw.strip_suffix(".disabled").unwrap_or(&raw).to_string();
        if !base.ends_with(".jar") || known.contains(&base) || super::cosmetics_managed::is_mod(&base) {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&path) {
            let mut hasher = Sha1::new();
            hasher.update(&bytes);
            by_hash.insert(format!("{:x}", hasher.finalize()), base);
        }
    }
    if by_hash.is_empty() {
        return Ok(0);
    }

    let http = http();
    let hashes: Vec<&String> = by_hash.keys().collect();
    let resp = send(
        http.post(format!("{API}/version_files"))
            .json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" })),
    )
    .await?;
    if !resp.status().is_success() {
        return Err(AppError::network(format!("version_files: {}", resp.status())));
    }
    let versions: HashMap<String, Version> = resp.json().await.map_err(|e| e.to_string())?;
    if versions.is_empty() {
        return Ok(0);
    }

    let project_ids: Vec<String> = versions
        .values()
        .map(|v| v.project_id.clone())
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let ids_json = serde_json::to_string(&project_ids).map_err(|e| e.to_string())?;
    let projects: Vec<ProjectInfo> = send(
        http.get(format!("{API}/projects")).query(&[("ids", ids_json)]),
    )
    .await?
    .json()
    .await
    .map_err(|e| e.to_string())?;
    let proj_by_id: HashMap<String, ProjectInfo> =
        projects.into_iter().map(|p| (p.id.clone(), p)).collect();

    let mut index = read_content_index(&instance_id);
    let mut count = 0usize;
    for (hash, version) in &versions {
        let Some(filename) = by_hash.get(hash) else { continue };
        let project = proj_by_id.get(&version.project_id);
        let kind = match project {
            Some(p) => kind_and_folder(version, p).0,
            None => "mod",
        };
        let item = InstalledItem {
            project_id: version.project_id.clone(),
            version_id: version.id.clone(),
            kind: kind.to_string(),
            name: project.map(|p| p.title.clone()).unwrap_or_else(|| filename.clone()),
            filename: filename.clone(),
            version_number: version.version_number.clone(),
            icon_url: project.and_then(|p| p.icon_url.clone()),
            game_versions: version.game_versions.clone(),
            loaders: version.loaders.clone(),
            dependency: false,
            dependencies: Vec::new(),
            installed_at: chrono::Utc::now().to_rfc3339(),
            provider: "modrinth".to_string(),
            author: None,
            env: None,
        };
        index.items.retain(|i| i.project_id != item.project_id && i.filename != item.filename);
        index.items.push(item);
        count += 1;
    }
    write_content_index(&instance_id, &index)?;
    Ok(count)
}

fn loader_from_deps(deps: &HashMap<String, String>) -> Loader {
    if let Some(v) = deps.get("fabric-loader") {
        Loader::Fabric(v.clone())
    } else if let Some(v) = deps.get("quilt-loader") {
        Loader::Quilt(v.clone())
    } else if let Some(v) = deps.get("neoforge") {
        Loader::NeoForge(v.clone())
    } else if let Some(v) = deps.get("forge") {
        Loader::Forge(v.clone())
    } else {
        Loader::Vanilla
    }
}

fn extract_overrides(
    archive: &mut zip::ZipArchive<impl Read + Seek>,
    game_dir: &Path,
    excluded: &HashSet<usize>,
) -> AppResult<()> {
    for i in 0..archive.len() {
        if excluded.contains(&i) { continue; }
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let Some(rel) = client_override(&name) else { continue; };

        let mut dest = join_safe(game_dir, rel)?;
        // A mod the player turned off stays off in the next version of the pack.
        let off = PathBuf::from(format!("{}.disabled", dest.display()));
        if off.is_file() && !dest.exists() { dest = off; }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        jobs::write(&dest, &buf)?;
    }
    Ok(())
}

pub fn https_only(url: &str) -> AppResult<()> {
    if url.starts_with("https://") {
        return Ok(());
    }
    Err(AppError::invalid(format!("refusing to download over an unencrypted connection: {url}")))
}

async fn download(client: &reqwest::Client, url: &str) -> AppResult<Vec<u8>> {
    download_with_progress(client, url, None, "", None).await
}

async fn download_with_progress(
    client: &reqwest::Client,
    url: &str,
    progress: Option<&Channel<ContentProgress>>,
    filename: &str,
    size: Option<u64>,
) -> AppResult<Vec<u8>> {
    content_progress::download(client, Fetch { url, filename, size, sha1: None }, progress).await
}

fn safe_name(name: &str) -> String {
    Path::new(name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string())
}

#[cfg(test)]
mod https_tests {
    use super::https_only;

    #[test]
    fn refuses_plain_http_downloads() {
        assert!(https_only("https://cdn.modrinth.com/data/x/mod.jar").is_ok());
        assert!(https_only("http://cdn.modrinth.com/data/x/mod.jar").is_err());
        assert!(https_only("http://127.0.0.1:8080/evil.jar").is_err());
        assert!(https_only("file:///etc/passwd").is_err());
        assert!(https_only("HTTPS://cdn.modrinth.com/x.jar").is_err());
        assert!(https_only("").is_err());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn mrpack_modgrade_checks_archive_downloads_and_client_overrides() {
        use super::{extract_overrides, inspect_pack, installed_pack_index, modgrade, parse_mrpack, remove_existing_detections};
        use sha1::Digest;
        use std::io::{Cursor, Write};

        let hash = |body: &[u8]| format!("{:x}", sha1::Sha1::digest(body));
        let download_sha1 = hash(b"download fixture");
        let bundled = b"bundled fixture";
        let inside = serde_json::json!({
            "name": "Fixture", "versionId": "1.0", "dependencies": {"minecraft": "1.21.1"},
            "files": [
                {"path":"mods/detected.jar","hashes":{"sha1":download_sha1},"downloads":["https://example.test/a"]},
                {"path":"mods/server.jar","hashes":{"sha1":download_sha1},"downloads":["https://example.test/b"],
                 "env":{"client":"unsupported"}},
                {"path":"mods/clean.jar","downloads":["https://example.test/c"]}
            ],
        });
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (path, body) in [
            ("modrinth.index.json", inside.to_string().as_bytes()),
            ("overrides/mods/bundled.jar", bundled.as_slice()),
            ("server-overrides/mods/bundled.jar", bundled.as_slice()),
            ("client-overrides/config/safe.txt", b"safe".as_slice()),
        ] {
            zip.start_file(path, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(body).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let finding = modgrade::Finding {
            title: "Test entry".into(),
            description: None,
            url: "https://modgrade.com/minecraft/mods/example".into(),
        };
        let mut feed: modgrade::Feed = [(download_sha1, finding.clone()), (hash(bundled), finding.clone())].into();
        let (raw, index) = parse_mrpack(&bytes).unwrap();
        let report = inspect_pack("fixture.mrpack", &bytes, &index, &feed).unwrap();
        assert!(!report.whole_pack);
        assert_eq!(report.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(),
            ["mods/detected.jar", "mods/bundled.jar"]);

        let saved = installed_pack_index(&raw, &report.excluded.downloads).unwrap();
        let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(saved["versionId"], inside["versionId"]);
        assert_eq!(saved["files"], serde_json::json!([inside["files"][1], inside["files"][2]]));
        let destination = std::env::temp_dir().join(format!("spectra-mrpack-{}", uuid::Uuid::new_v4()));
        let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        extract_overrides(&mut archive, &destination, &report.excluded.overrides).unwrap();
        assert!(!destination.join("mods/bundled.jar").exists());
        assert_eq!(std::fs::read(destination.join("config/safe.txt")).unwrap(), b"safe");
        std::fs::create_dir_all(destination.join("mods")).unwrap();
        std::fs::write(destination.join("mods/bundled.jar"), bundled).unwrap();
        std::fs::write(destination.join("mods/detected.jar"), b"different contents").unwrap();
        remove_existing_detections(&destination, &report.excluded.detected_paths).unwrap();
        assert!(!destination.join("mods/bundled.jar").exists());
        assert!(destination.join("mods/detected.jar").is_file());
        std::fs::remove_dir_all(&destination).unwrap();

        feed.insert(hash(&bytes), finding);
        let package_match = inspect_pack("fixture.mrpack", &bytes, &index, &feed).unwrap();
        assert!(package_match.whole_pack);
        assert_eq!(package_match.files[0].path, "fixture.mrpack");
    }

    #[test]
    fn mrpack_content_metadata_uses_public_cdn_ids() {
        let get = |url| super::modrinth_cdn_ids(url).map(|(_, version)| version);
        assert_eq!(get("https://cdn.modrinth.com/data/AABBCCDD/versions/EEFFGGHH/example.jar").as_deref(), Some("EEFFGGHH"));
        assert!(get("https://example.test/data/AABBCCDD/versions/EEFFGGHH/example.jar").is_none());
        assert!(get("https://cdn.modrinth.com/data/AABBCCDD/versions/0123456789012345678901234567890123456789/example.jar").is_none());
    }

    #[test]
    fn mrpack_download_needs_both_matching_digests() {
        use sha2::Digest;
        let body = b"benign modpack fixture";
        let sha1 = format!("{:x}", sha1::Sha1::digest(body));
        let sha512 = format!("{:x}", sha2::Sha512::digest(body));
        assert!(super::verify_mrpack_download(body, &sha1.to_uppercase(), &sha512));
        assert!(!super::verify_mrpack_download(body, &"0".repeat(40), &sha512));
        assert!(!super::verify_mrpack_download(body, &sha1, &"0".repeat(128)));
    }

    #[test]
    fn mrpack_index_rejects_missing_or_malformed_checksums() {
        let file: super::MrFile = serde_json::from_value(serde_json::json!({
            "path": "mods/example.jar", "downloads": [], "hashes": {"sha1": "0".repeat(40)}
        })).unwrap();
        assert!(super::mrpack_checksums(&file).unwrap_err().contains("SHA-512"));
    }
    use super::{installed_by_other_provider, ContentIndex, InstalledItem};

    fn item(name: &str, provider: &str) -> InstalledItem {
        InstalledItem {
            project_id: format!("{provider}-{name}"),
            version_id: "v".into(),
            kind: "mod".into(),
            name: name.into(),
            filename: format!("{name}.jar"),
            version_number: "1.0".into(),
            icon_url: None,
            game_versions: vec![],
            loaders: vec![],
            dependency: false,
            dependencies: vec![],
            installed_at: String::new(),
            provider: provider.into(),
            author: None,
            env: None,
        }
    }

    #[test]
    fn cross_provider_duplicates_are_detected() {
        let index = ContentIndex { items: vec![item("Just Enough Items", "modrinth")] };
        let hit = |name: &str, file: &str, provider: &str| {
            installed_by_other_provider(&index, name, file, provider)
        };

        assert!(hit("just enough items ", "Just Enough Items.jar", "curseforge"));
        assert!(hit("JEI", "just enough items.jar", "curseforge"));
        assert!(hit("Just Enough Items", "jei-neoforge-19.21.0.jar", "curseforge"));
        assert!(!hit("Just Enough Items", "Just Enough Items.jar", "modrinth"));
        assert!(!hit("Sodium", "sodium-0.6.jar", "curseforge"));
        assert!(!hit("", "", "curseforge"));
    }
}

fn join_safe(base: &Path, rel: &str) -> AppResult<PathBuf> {
    let mut out = base.to_path_buf();
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(c) => out.push(c),
            Component::CurDir => {}
            _ => return Err(AppError::invalid(format!("unsafe path in modpack: {rel}"))),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod carried_tests {
    use super::*;

    #[test]
    fn the_next_version_of_a_pack_replaces_what_the_last_one_carried() {
        let _lock = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-carried-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        let game = paths::instance_game_dir("one");
        let mods = game.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("mine.jar"), "mine").unwrap();
        let pack = |version: &str, files: &[&str]| {
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            for name in files {
                zip.start_file(format!("overrides/{name}"), zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(version.as_bytes()).unwrap();
            }
            zip.finish().unwrap().into_inner()
        };
        let there = || {
            let mut names: Vec<String> = std::fs::read_dir(&mods).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        };
        unpack_carried("one", &pack("1", &["mods/own-1.jar", "mods/off.jar", "mods/moved.jar", "config/a.toml"]), &HashSet::new(), &HashSet::new()).unwrap();
        assert_eq!(there(), ["mine.jar", "moved.jar", "off.jar", "own-1.jar"]);

        // The player turns one off, and the next version downloads another instead.
        std::fs::rename(mods.join("off.jar"), mods.join("off.jar.disabled")).unwrap();
        unpack_carried("one", &pack("2", &["mods/own-2.jar", "mods/off.jar"]), &HashSet::new(), &["mods/moved.jar".to_owned()].into()).unwrap();
        assert_eq!(there(), ["mine.jar", "moved.jar", "off.jar.disabled", "own-2.jar"]);
        assert_eq!(std::fs::read_to_string(mods.join("off.jar.disabled")).unwrap(), "2");
        assert!(game.join("config/a.toml").exists(), "settings stay");
        std::env::remove_var("SPECTRA_DATA_DIR");
        std::fs::remove_dir_all(root).unwrap();
    }
}
