//! Servers listed on the Spectra website: finding one and making an instance that can join it.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;
use tauri::{ipc::JavaScriptChannelId, AppHandle, Emitter, Manager, State, Webview};

use super::{addons::valid_id, content, instances, meta, modrinth, settings, spectra, spectra_content};
use crate::error::{AppError, AppResult};
use crate::models::{Instance, Loader};
use crate::{paths, store, AppState};

const FILTERS: [&str; 12] = [
    "q", "sort", "offset", "limit", "anyCategories", "notCategories", "gameVersions", "regions", "notRegions",
    "languages", "serverKinds", "serverStatus",
];

#[derive(Debug, Deserialize)]
struct Found {
    project: ServerProject,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerProject {
    title: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    server: Server,
}

#[derive(Debug, Deserialize)]
struct Server {
    address: String,
    #[serde(default)]
    recommended: Option<String>,
    #[serde(default)]
    pack: Option<Pack>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pack {
    slug: String,
    version_id: String,
}

fn catalog(method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
    crate::http().request(method, format!("{}/api/catalog/{path}", spectra::SITE)).header("origin", spectra::ORIGIN)
}

/// `None` when the catalog is closed to this player or has no such entry.
async fn read(mut request: reqwest::RequestBuilder) -> AppResult<Option<Value>> {
    if let Some(token) = spectra::stored_token() {
        request = request.bearer_auth(token);
    }
    let response = request.send().await.map_err(|e| AppError::network(format!("network error: {e}")))?;
    if matches!(response.status().as_u16(), 401 | 404) {
        return Ok(None);
    }
    let response = response.error_for_status().map_err(|e| AppError::network(e.to_string()))?;
    let mut body = response.json().await.map_err(|e| AppError::network(format!("bad server reply: {e}")))?;
    full_addresses(&mut body);
    Ok(Some(body))
}

/// The website names its own pictures by path alone.
fn full_addresses(value: &mut Value) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(full_addresses),
        Value::Object(map) => {
            for (key, entry) in map.iter_mut() {
                match entry.as_str() {
                    Some(path) if matches!(key.as_str(), "icon" | "banner") && path.starts_with('/') && !path.starts_with("//") => {
                        *entry = Value::String(format!("{}{path}", spectra::SITE));
                    }
                    _ => full_addresses(entry),
                }
            }
        }
        _ => {}
    }
}

fn not_here() -> AppError {
    AppError::not_found("this server is not on Spectra any more")
}

async fn project(slug: &str) -> AppResult<Value> {
    if !valid_id(slug) {
        return Err(AppError::invalid("not a server address"));
    }
    let body = read(catalog(reqwest::Method::GET, &format!("project/{slug}"))).await?.ok_or_else(not_here)?;
    if body["project"]["type"].as_str() != Some("server") || !body["project"]["server"].is_object() {
        return Err(not_here());
    }
    Ok(body)
}

#[tauri::command]
pub async fn servers_search(filters: HashMap<String, String>) -> AppResult<Value> {
    let query: Vec<_> = filters.iter().filter(|(key, value)| FILTERS.contains(&key.as_str()) && !value.is_empty()).collect();
    let found = read(catalog(reqwest::Method::GET, "search").query(&[("type", "server")]).query(&query)).await?;
    Ok(found.unwrap_or_else(|| serde_json::json!({ "hits": [], "total": 0, "closed": true })))
}

#[tauri::command]
pub async fn servers_facets() -> AppResult<Value> {
    Ok(read(catalog(reqwest::Method::GET, "facets").query(&[("type", "server")])).await?.unwrap_or_default())
}

#[tauri::command]
pub async fn servers_project(slug: String) -> AppResult<Value> {
    Ok(project(&slug).await?["project"].take())
}

/// Adds a player to the count on the website, with no account attached and only for
/// players who agreed to statistics.
#[tauri::command]
pub async fn servers_played(slug: String) -> AppResult<()> {
    if !valid_id(&slug) || !settings::load()?.anonymous_stats {
        return Ok(());
    }
    let sent = catalog(reqwest::Method::POST, &format!("project/{slug}/play")).send().await;
    sent.map(|_| ()).map_err(|e| AppError::network(e.to_string()))
}

/// A new instance the server lets in: its modpack, or plain Minecraft in its version.
#[tauri::command]
pub async fn server_instance(app: AppHandle, webview: Webview, slug: String, progress: Option<JavaScriptChannelId>) -> AppResult<Instance> {
    let found: Found = serde_json::from_value(project(&slug).await?)?;
    let ServerProject { title, icon, game_versions, server } = found.project;
    let window = webview.label().to_owned();

    let mut instance = if let Some(pack) = &server.pack {
        let progress = progress.map(|id| id.channel_on(webview));
        spectra_content::install_pack(&app, &window, &pack.slug, &pack.version_id, Some(title.clone()), progress.as_ref()).await?
    } else {
        let version = server.recommended.or_else(|| game_versions.last().cloned()).unwrap_or_default();
        // The version becomes part of folder names, so only one Mojang lists will do.
        if !meta::get_minecraft_versions(true).await?.iter().any(|known| known.id == version) {
            return Err(AppError::new("unsupported", format!("this server asks for an unknown Minecraft version: {version}")));
        }
        let name = title.clone();
        crate::blocking(move || {
            let instance = instances::make_instance(name, version, Loader::default(), None, None)?;
            instances::use_template(&instance.id, false)?;
            Ok(instance)
        })
        .await?
    };

    if let Some(bytes) = match icon {
        Some(url) => modrinth::download_file(&url).await.ok(),
        None => None,
    } {
        if std::fs::write(paths::instance_icon_file(&instance.id), bytes).is_ok() {
            instance.icon = Some("icon.png".to_string());
        }
    }
    instance.server = Some(slug);
    let made = instance.clone();
    crate::blocking(move || {
        store::write_json(&paths::instance_config_file(&made.id), &made)?;
        // On the game's own list too, for the times the player starts it without the launcher's help.
        if let Err(e) = content::push_server(&made.id, title, server.address) {
            log::warn!("could not add the server to the game's list: {}", e.message);
        }
        Ok(())
    })
    .await?;
    Ok(instance)
}

pub fn slug_from_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("spectra://")?.trim_start_matches('/');
    let slug = rest.strip_prefix("server/")?.trim_end_matches('/');
    valid_id(slug).then(|| slug.to_string())
}

/// Any website can send such a link, so it only shows the server and waits for the player.
pub fn open_from_link(app: &AppHandle, slug: String) {
    if let Ok(mut pending) = app.state::<AppState>().pending_server.lock() {
        *pending = Some(slug.clone());
    }
    let _ = app.emit("server://open", &slug);
}

#[tauri::command]
pub fn take_pending_server(state: State<'_, AppState>) -> Option<String> {
    state.pending_server.lock().ok()?.take()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_link_names_one_server_and_nothing_else() {
        assert_eq!(slug_from_url("spectra://server/my-smp").as_deref(), Some("my-smp"));
        assert_eq!(slug_from_url("spectra://server/my-smp/").as_deref(), Some("my-smp"));
        for bad in ["spectra://server/", "spectra://server/../x", "spectra://server/a b", "spectra://addon/my-smp", "https://server/my-smp"] {
            assert_eq!(slug_from_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn pictures_get_their_full_address() {
        let mut body = json!({ "hits": [{ "icon": "/files/a.png", "title": "/not a picture", "banner": null,
            "server": { "pack": { "icon": "https://cdn.example/b.png" } } }, { "icon": "//elsewhere/c.png" }] });
        full_addresses(&mut body);
        assert_eq!(body["hits"][0]["icon"], format!("{}/files/a.png", spectra::SITE));
        assert_eq!(body["hits"][0]["title"], "/not a picture");
        assert_eq!(body["hits"][0]["server"]["pack"]["icon"], "https://cdn.example/b.png");
        assert_eq!(body["hits"][1]["icon"], "//elsewhere/c.png");
    }

    #[test]
    fn the_reply_of_the_website_is_understood() {
        let found: Found = serde_json::from_value(json!({ "project": {
            "slug": "my-smp", "type": "server", "title": "My SMP", "icon": null, "gameVersions": ["1.20.1"],
            "server": { "address": "play.example.com", "bedrock": null, "region": "europe", "languages": ["pl"], "recommended": null,
                "packVersion": "v1", "status": null, "plays": 3,
                "pack": { "versionId": "v1", "number": "1.2", "slug": "pack", "title": "Pack", "icon": null, "gameVersions": ["1.20.1"], "loaders": ["fabric"], "fileId": "f" } },
        } })).unwrap();
        let pack = found.project.server.pack.unwrap();
        assert_eq!((pack.slug.as_str(), pack.version_id.as_str()), ("pack", "v1"));
        assert_eq!(found.project.server.address, "play.example.com");
    }
}
