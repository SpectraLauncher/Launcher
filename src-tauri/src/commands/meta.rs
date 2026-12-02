use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::paths;
use crate::error::{AppError, AppResult};

#[derive(Debug, Serialize)]
pub struct MinecraftVersion {
    pub id: String,
    pub kind: String,
    pub release_time: String,
}

#[derive(Debug, Serialize)]
pub struct LoaderVersion {
    pub version: String,
    pub stable: bool,
}

const MANIFEST_URL: &str = "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";

const META_TTL: std::time::Duration = std::time::Duration::from_secs(600);

async fn get_bytes(url: &str) -> AppResult<Vec<u8>> {
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<u8>)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Mutex::default);

    if let Ok(map) = cache.lock() {
        if let Some((at, body)) = map.get(url) {
            if at.elapsed() < META_TTL {
                return Ok(body.clone());
            }
        }
    }

    let resp = crate::http()
        .get(url)
        .send()
        .await
        .map_err(|e| AppError::network(e.to_string()))?;
    let status = resp.status();
    // Fabric answers 400 and Quilt 404 for a game version they do not support.
    if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::BAD_REQUEST {
        return Err(AppError::not_found(format!("{url}: {status}")));
    }
    let body = resp
        .error_for_status()
        .map_err(|e| AppError::network(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| e.to_string())?
        .to_vec();

    if let Ok(mut map) = cache.lock() {
        map.insert(url.to_string(), (Instant::now(), body.clone()));
    }
    Ok(body)
}

#[derive(Deserialize)]
struct Manifest {
    versions: Vec<ManifestVersion>,
}

#[derive(Deserialize)]
struct ManifestVersion {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "releaseTime")]
    release_time: String,
}

#[tauri::command]
pub async fn get_minecraft_versions(
    include_snapshots: bool,
) -> AppResult<Vec<MinecraftVersion>> {
    let cache = paths::cache_dir().join("version_manifest_v2.json");

    let bytes = match get_bytes(MANIFEST_URL).await {
        Ok(b) => {
            let _ = std::fs::create_dir_all(paths::cache_dir());
            let _ = std::fs::write(&cache, &b);
            b
        }
        Err(_) => std::fs::read(&cache)
            .map_err(|_| "could not fetch version manifest (offline, no cache)".to_string())?,
    };

    let manifest: Manifest = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok(manifest
        .versions
        .into_iter()
        .filter(|v| include_snapshots || v.kind == "release")
        .map(|v| MinecraftVersion {
            id: v.id,
            kind: v.kind,
            release_time: v.release_time,
        })
        .collect())
}

#[tauri::command]
pub async fn get_loader_versions(
    loader: String,
    mc_version: String,
) -> AppResult<Vec<LoaderVersion>> {
    let found = match loader.as_str() {
        "vanilla" => Ok(Vec::new()),
        "fabric" => fetch_fabric(&mc_version).await,
        "quilt" => fetch_quilt(&mc_version).await,
        "neoforge" => fetch_neoforge(&mc_version).await,
        "forge" => fetch_forge(&mc_version).await,
        other => Err(AppError::invalid(format!("unknown loader: {other}"))),
    };
    match found {
        // Not supported is an answer, not a failure: an empty list.
        Err(e) if e.code == "not_found" => Ok(Vec::new()),
        other => other,
    }
}

/// Which game versions each loader can run, and whether it has a stable build
/// there. A loader whose list could not be fetched is left out, so "unknown"
/// is never mistaken for "unsupported".
#[tauri::command]
pub async fn get_loader_support() -> AppResult<HashMap<String, HashMap<String, bool>>> {
    let (fabric, quilt, neoforge, forge) = tokio::join!(
        fabric_support(),
        game_versions("https://meta.quiltmc.org/v3/versions/game"),
        neoforge_support(),
        forge_support(),
    );
    let mut out = HashMap::new();
    for (loader, found) in [("fabric", fabric), ("quilt", quilt), ("neoforge", neoforge), ("forge", forge)] {
        match found {
            Ok(map) => {
                out.insert(loader.to_string(), map);
            }
            Err(e) => log::warn!("could not list the game versions {loader} supports: {e}"),
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
struct SupportedGame {
    version: String,
}

// Fabric and Quilt release one loader for every game version they support.
async fn game_versions(url: &str) -> AppResult<HashMap<String, bool>> {
    let list: Vec<SupportedGame> =
        serde_json::from_slice(&get_bytes(url).await?).map_err(|e| e.to_string())?;
    Ok(list.into_iter().map(|v| (v.version, true)).collect())
}

async fn fabric_support() -> AppResult<HashMap<String, bool>> {
    let mut games = game_versions("https://meta.fabricmc.net/v2/versions/game").await?;
    let legacy = match game_versions(&format!("{}/versions/game", super::legacy_fabric::META)).await {
        Ok(games) => games,
        Err(error) => {
            log::warn!("could not list Legacy Fabric versions: {error}");
            return Ok(games);
        }
    };
    for game in super::legacy_fabric::GAMES {
        if legacy.contains_key(*game) { games.insert((*game).to_string(), true); }
    }
    Ok(games)
}

async fn neoforge_support() -> AppResult<HashMap<String, bool>> {
    let mut out = HashMap::new();
    for v in neoforge_versions().await? {
        if let Some(mc) = neoforge_game_version(&v) {
            *out.entry(mc).or_insert(false) |= neoforge_stable(&v);
        }
    }
    if legacy_neoforge_versions().await.is_ok_and(|versions| !versions.is_empty()) {
        out.insert("1.20.1".into(), true);
    }
    Ok(out)
}

async fn forge_support() -> AppResult<HashMap<String, bool>> {
    Ok(forge_versions()
        .await?
        .iter()
        .filter_map(|v| v.split_once('-'))
        .map(|(mc, _)| (mc.to_string(), true))
        .collect())
}

#[derive(Deserialize)]
struct FabricEntry {
    loader: FabricLoader,
}
#[derive(Deserialize)]
struct FabricLoader {
    version: String,
    stable: bool,
}

async fn fetch_fabric(mc: &str) -> AppResult<Vec<LoaderVersion>> {
    let base = if super::legacy_fabric::GAMES.contains(&mc) { super::legacy_fabric::META } else { "https://meta.fabricmc.net/v2" };
    let url = format!("{base}/versions/loader/{mc}");
    let entries: Vec<FabricEntry> =
        serde_json::from_slice(&get_bytes(&url).await?).map_err(|e| e.to_string())?;
    Ok(entries
        .into_iter()
        .map(|e| LoaderVersion {
            version: e.loader.version,
            stable: e.loader.stable,
        })
        .collect())
}

#[derive(Deserialize)]
struct QuiltEntry {
    loader: QuiltLoader,
}
#[derive(Deserialize)]
struct QuiltLoader {
    version: String,
}

async fn fetch_quilt(mc: &str) -> AppResult<Vec<LoaderVersion>> {
    let url = format!("https://meta.quiltmc.org/v3/versions/loader/{mc}");
    let entries: Vec<QuiltEntry> =
        serde_json::from_slice(&get_bytes(&url).await?).map_err(|e| e.to_string())?;
    Ok(entries
        .into_iter()
        .map(|e| {
            let stable = !e.loader.version.contains("beta");
            LoaderVersion {
                version: e.loader.version,
                stable,
            }
        })
        .collect())
}

#[derive(Deserialize)]
struct NeoForgeResponse {
    versions: Vec<String>,
}

/// The game version a NeoForge build is for. Up to Minecraft 1.21 the leading
/// "1." is dropped (21.1.5 is for 1.21.1); since the yearly numbering the whole
/// version is there (26.1.2.130 is for 26.1.2, 26.3.0.118 for 26.3). Builds for
/// snapshots carry a "+" and belong to no release.
fn neoforge_game_version(build: &str) -> Option<String> {
    if build.contains('+') {
        return None;
    }
    let numbers: Vec<u32> = build.split('-').next()?.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    match numbers[..] {
        [minor, patch, _] if (1..26).contains(&minor) => {
            Some(if patch == 0 { format!("1.{minor}") } else { format!("1.{minor}.{patch}") })
        }
        [year, drop, patch, _] if year >= 26 => {
            Some(if patch == 0 { format!("{year}.{drop}") } else { format!("{year}.{drop}.{patch}") })
        }
        _ => None,
    }
}

fn neoforge_stable(build: &str) -> bool {
    !build.contains("beta") && !build.contains("alpha")
}

async fn neoforge_versions() -> AppResult<Vec<String>> {
    let url = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
    let resp: NeoForgeResponse =
        serde_json::from_slice(&get_bytes(url).await?).map_err(|e| e.to_string())?;
    Ok(resp.versions)
}

async fn fetch_neoforge(mc: &str) -> AppResult<Vec<LoaderVersion>> {
    if mc == "1.20.1" { return legacy_neoforge_versions().await; }
    let mut list: Vec<LoaderVersion> = neoforge_versions()
        .await?
        .into_iter()
        .filter(|v| neoforge_game_version(v).as_deref() == Some(mc))
        .map(|v| {
            let stable = neoforge_stable(&v);
            LoaderVersion { version: v, stable }
        })
        .collect();
    list.reverse();
    Ok(list)
}

async fn legacy_neoforge_versions() -> AppResult<Vec<LoaderVersion>> {
    let response: NeoForgeResponse = serde_json::from_slice(&get_bytes("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/forge").await?)
        .map_err(|error| error.to_string())?;
    let mut versions: Vec<_> = response.versions.into_iter().filter_map(|version| {
        version.strip_prefix("1.20.1-").map(|build| LoaderVersion { version: build.into(), stable: neoforge_stable(build) })
    }).collect();
    versions.reverse();
    Ok(versions)
}

async fn forge_versions() -> AppResult<Vec<String>> {
    let url = "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
    let xml = String::from_utf8_lossy(&get_bytes(url).await?).into_owned();
    Ok(xml
        .split("<version>")
        .skip(1)
        .filter_map(|seg| seg.split("</version>").next())
        .map(|s| s.trim().to_string())
        .collect())
}

async fn fetch_forge(mc: &str) -> AppResult<Vec<LoaderVersion>> {
    let prefix = format!("{mc}-");
    let mut list: Vec<LoaderVersion> = forge_versions()
        .await?
        .into_iter()
        .filter(|v| v.starts_with(&prefix))
        .map(|version| LoaderVersion {
            version,
            stable: true,
        })
        .collect();
    list.reverse();
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::{fetch_neoforge, get_loader_support, get_loader_versions, neoforge_game_version};

    #[test]
    fn neoforge_builds_name_their_game_version() {
        let of = |b| neoforge_game_version(b);
        assert_eq!(of("21.1.222").as_deref(), Some("1.21.1"));
        assert_eq!(of("21.0.167").as_deref(), Some("1.21"));
        assert_eq!(of("21.11.6-beta").as_deref(), Some("1.21.11"));
        assert_eq!(of("26.1.2.130").as_deref(), Some("26.1.2"));
        assert_eq!(of("26.1.0.19-beta").as_deref(), Some("26.1"));
        assert_eq!(of("26.3.0.118").as_deref(), Some("26.3"));
        assert_eq!(of("26.1.0.0-alpha.9+snapshot-6"), None);
        assert_eq!(of("0.25w14craftmine.5-beta"), None);
    }

    #[tokio::test]
    #[ignore = "asks the loader APIs"]
    async fn support_matches_the_version_lists() {
        assert!(!fetch_neoforge("26.1.2").await.unwrap().is_empty());
        for loader in ["quilt", "neoforge"] {
            assert!(get_loader_versions(loader.into(), "1.8.9".into()).await.unwrap().is_empty(), "{loader}");
        }
        let support = get_loader_support().await.unwrap();
        assert_eq!(support.len(), 4);
        for (loader, games) in &support {
            assert!(!games.contains_key("1.8.9") || loader == "forge" || loader == "fabric", "{loader}");
            for mc in ["26.1.2", "1.21.1"] {
                let listed = !get_loader_versions(loader.clone(), mc.into()).await.unwrap().is_empty();
                assert_eq!(games.contains_key(mc), listed, "{loader} {mc}");
            }
        }
    }
}
