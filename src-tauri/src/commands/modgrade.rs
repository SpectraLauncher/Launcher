use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderValue, ETAG, IF_NONE_MATCH};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Webview};
use tokio::sync::oneshot;

use crate::error::{AppError, AppResult};

const FEED_URL: &str = "https://modgrade.com/api/v1/malware.json";
const MAX_FEED_BYTES: usize = 4 * 1024 * 1024;
const REFRESH: Duration = Duration::from_secs(2 * 60 * 60);
const RETRY: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug)]
pub(super) struct Finding {
    pub title: String,
    pub description: Option<String>,
    pub url: String,
}

pub(super) type Feed = HashMap<String, Finding>;

#[derive(Deserialize)]
struct RawFeed {
    version: u32,
    count: usize,
    projects: Vec<RawProject>,
}

#[derive(Deserialize)]
struct RawProject {
    confirmed: bool,
    title: String,
    does: Option<String>,
    url: String,
    affected_files: Vec<RawFile>,
}

#[derive(Deserialize)]
struct RawFile {
    sha1: String,
}

fn parse_feed(bytes: &[u8]) -> AppResult<Feed> {
    let raw: RawFeed = serde_json::from_slice(bytes)?;
    if raw.version != 1 || raw.count != raw.projects.len() {
        return Err(AppError::invalid("unexpected ModGrade feed format"));
    }

    let mut feed = HashMap::new();
    for project in raw.projects.into_iter().filter(|project| project.confirmed) {
        let url = reqwest::Url::parse(&project.url)
            .map_err(|_| AppError::invalid("invalid ModGrade report URL"))?;
        if url.scheme() != "https"
            || url.host_str() != Some("modgrade.com")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
        {
            return Err(AppError::invalid("invalid ModGrade report URL"));
        }
        let finding = Finding {
            title: project.title,
            description: project.does,
            url: url.into(),
        };
        for file in project.affected_files {
            if file.sha1.len() != 40 || !file.sha1.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(AppError::invalid(
                    "invalid file checksum in the ModGrade feed",
                ));
            }
            feed.insert(file.sha1.to_ascii_lowercase(), finding.clone());
        }
    }
    Ok(feed)
}

#[derive(Default)]
struct Cache {
    feed: Option<Arc<Feed>>,
    etag: Option<HeaderValue>,
    refresh_after: Option<Instant>,
}

async fn refresh(cache: &mut Cache) -> AppResult<()> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    let client = CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!(
                "Spectra-Launcher/",
                env!("CARGO_PKG_VERSION"),
                " (+https://usespectra.app)"
            ))
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("build ModGrade HTTP client")
    });
    let mut request = client.get(FEED_URL);
    if let Some(etag) = &cache.etag {
        request = request.header(IF_NONE_MATCH, etag);
    }
    let response = request.send().await?;
    if response.status() == reqwest::StatusCode::NOT_MODIFIED && cache.feed.is_some() {
        return Ok(());
    }
    if !response.status().is_success() {
        return Err(AppError::network(format!(
            "ModGrade feed: HTTP {}",
            response.status()
        )));
    }
    let mut response = response;
    let etag = response.headers().get(ETAG).cloned();
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > MAX_FEED_BYTES {
            return Err(AppError::invalid("ModGrade feed exceeds its size limit"));
        }
        bytes.extend_from_slice(&chunk);
    }
    cache.feed = Some(Arc::new(parse_feed(&bytes)?));
    cache.etag = etag;
    Ok(())
}

pub(super) async fn feed() -> Option<Arc<Feed>> {
    static CACHE: OnceLock<tokio::sync::Mutex<Cache>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().await;
    if !cache
        .refresh_after
        .is_some_and(|until| Instant::now() < until)
    {
        let interval = match refresh(&mut cache).await {
            Ok(()) => REFRESH,
            Err(error) => {
                log::warn!("ModGrade feed unavailable: {error}");
                RETRY
            }
        };
        cache.refresh_after = Some(Instant::now() + interval);
    }
    cache.feed.clone()
}

#[derive(Clone, Serialize)]
pub(super) struct WarningFile {
    pub(crate) path: String,
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) url: String,
}

impl WarningFile {
    pub(super) fn new(path: impl Into<String>, finding: &Finding) -> Self {
        Self {
            path: path.into(),
            title: finding.title.clone(),
            description: finding.description.clone(),
            url: finding.url.clone(),
        }
    }
}

#[derive(Clone, Serialize)]
struct Warning {
    id: String,
    whole_pack: bool,
    /// Not reported by ModGrade: the files are in no catalog, so nobody checked them.
    unknown: bool,
    files: Vec<WarningFile>,
}

type Pending = HashMap<String, (String, oneshot::Sender<bool>)>;

fn decisions() -> &'static Mutex<Pending> {
    static DECISIONS: OnceLock<Mutex<Pending>> = OnceLock::new();
    DECISIONS.get_or_init(Default::default)
}

/// True means the player chose to leave the detected files out.
pub(super) async fn ask(
    app: &AppHandle,
    window: &str,
    whole_pack: bool,
    files: Vec<WarningFile>,
) -> AppResult<bool> {
    show(app, window, whole_pack, false, files).await
}

/// True means the player does not want the pack.
pub(super) async fn ask_about_unknown(app: &AppHandle, window: &str, paths: Vec<String>) -> AppResult<bool> {
    let files = paths.into_iter().map(|path| WarningFile { path, title: String::new(), description: None, url: String::new() }).collect();
    show(app, window, true, true, files).await
}

async fn show(app: &AppHandle, window: &str, whole_pack: bool, unknown: bool, files: Vec<WarningFile>) -> AppResult<bool> {
    let id = uuid::Uuid::new_v4().to_string();
    let (send, receive) = oneshot::channel();
    let warning = Warning {
        id: id.clone(),
        whole_pack,
        unknown,
        files,
    };
    decisions()
        .lock()
        .map_err(|_| AppError::busy("ModGrade dialog unavailable"))?
        .insert(id.clone(), (window.to_owned(), send));

    let result = match app.emit_to(window, "modgrade://pack-warning", warning) {
        Ok(()) => tokio::time::timeout(Duration::from_secs(300), receive)
            .await
            .map_err(|_| {
                AppError::new(
                    "modgrade_warning_expired",
                    "The ModGrade warning expired. Try the installation again.",
                )
            })
            .and_then(|result| {
                result.map_err(|_| AppError::new("cancelled", "Modpack installation cancelled"))
            }),
        Err(_) => Err(AppError::busy(
            "The ModGrade warning could not be displayed",
        )),
    };
    if let Ok(mut pending) = decisions().lock() {
        pending.remove(&id);
    }
    result
}

#[tauri::command]
pub fn modgrade_pack_decision(webview: Webview, id: String, remove: bool) -> AppResult<()> {
    let mut pending = decisions()
        .lock()
        .map_err(|_| AppError::busy("ModGrade dialog unavailable"))?;
    if !pending
        .get(&id)
        .is_some_and(|(window, _)| window == webview.label())
    {
        return Err(AppError::not_found(
            "This ModGrade warning is no longer active",
        ));
    }
    if let Some((_, sender)) = pending.remove(&id) {
        sender
            .send(remove)
            .map_err(|_| AppError::not_found("This ModGrade warning is no longer active"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_exact_confirmed_files_and_retains_the_report() {
        let hash = "A".repeat(40);
        let report = "https://modgrade.com/minecraft/mods/example";
        let body = serde_json::json!({
            "version": 1, "count": 2, "projects": [
                {"confirmed": true, "title": "Example", "url": report, "does": "Test description",
                 "affected_files": [{"sha1": hash}]},
                {"confirmed": false, "title": "Unconfirmed", "url": report,
                 "affected_files": [{"sha1": "b".repeat(40)}]}
            ]
        });
        let feed = parse_feed(body.to_string().as_bytes()).unwrap();
        assert_eq!(feed.len(), 1);
        let found = feed.get(&"a".repeat(40)).unwrap();
        assert_eq!(found.url, report);
        assert_eq!(found.description.as_deref(), Some("Test description"));
        assert!(parse_feed(br#"{"version":1,"count":3,"projects":[]}"#).is_err());
    }
}
