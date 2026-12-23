use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::{paths, store};
use crate::error::{AppError, AppResult};

/// The website's origin.
///
/// A macro rather than a plain const because `concat!` only takes literals, and
/// the other modules build their endpoints at compile time from this one place —
/// curseforge.rs and share.rs each used to carry their own copy of the domain.
#[macro_export]
macro_rules! spectra_site {
    () => {
        "https://usespectra.app"
    };
}

pub const SITE: &str = crate::spectra_site!();

pub const ORIGIN: &str = SITE;

#[derive(Default, Serialize, Deserialize)]
struct AccountFile {
    #[serde(default)]
    token: Option<String>,
}

pub fn stored_token() -> Option<String> {
    store::read_json_private(&paths::spectra_account_file(), |file: &AccountFile| file.token.is_some())
        .ok()
        .flatten()
        .and_then(|f| f.token)
        .filter(|t| !t.is_empty())
}

fn save_token(token: Option<String>) -> AppResult<()> {
    let has_token = token.is_some();
    store::write_json_private(&paths::spectra_account_file(), &AccountFile { token }, has_token)
}

fn client() -> &'static reqwest::Client {
    crate::http()
}

/// Every endpoint the launcher is allowed to reach with the stored session.
///
/// `call()` is reachable from the webview through the `spectra_api` command, so
/// without this list any script running in the window — a bypass of the
/// markdown sanitiser in the Modrinth browser, say — could drive the whole
/// account API. Adding a screen means adding its route here on purpose.
pub fn allowed(method: &str, path: &str) -> bool {
    // Only the description of a pack: without `meta` the route counts a download
    // and answers with the archive itself.
    if let Some(code) = path.strip_prefix("/api/share/").and_then(|p| p.strip_suffix("?meta")) {
        return method == "GET" && !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric());
    }

    let path = path.split('?').next().unwrap_or("");
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    // Ids and codes only: a `..` would be resolved into another route on the way.
    if !segments.iter().all(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')) {
        return false;
    }

    matches!(
        (method, segments.as_slice()),
        ("GET" | "POST", ["api", "friends"])
            | ("PATCH" | "DELETE", ["api", "friends", _])
            | ("GET", ["api", "notifications"])
            | ("DELETE", ["api", "notifications", _])
            | ("POST", ["api", "notifications", "read"])
            | ("POST", ["api", "presence" | "translate"])
            | ("GET" | "POST", ["api", "chats"])
            | ("PATCH", ["api", "chats", _])
            | ("GET" | "POST", ["api", "chats", _, "messages"])
            | ("DELETE", ["api", "chats", _, "messages", _])
            | ("POST", ["api", "chats", _, "messages", _, "reactions"])
            | ("POST", ["api", "chats", _, "members" | "read"])
            | ("DELETE", ["api", "chats", _, "members", _])
            | ("GET", ["api", "shares"])
            | ("DELETE", ["api", "share", _])
            | ("POST", ["api", "share", _, "extend"])
            | ("POST" | "PATCH" | "DELETE", ["api", "share", _, "invite"])
            | ("GET", ["api", "users"])
            | ("GET", ["api", "cosmetics", "looks"])
            | ("GET", ["api", "catalog", "decorations"])
            | ("GET" | "PUT", ["api", "catalog", "decorations", "wardrobe"])
            | ("GET", ["api", "catalog", "decorations", "outfits"])
            | ("PUT" | "DELETE", ["api", "catalog", "decorations", "outfits", _])
            | ("POST", ["api", "catalog", "decorations", "checkout"])
            | ("POST", ["api", "me", "activity" | "minecraft"])
            | ("GET", ["api", "auth", "get-session"])
            | ("POST", ["api", "auth", "sign-out"])
            | ("POST", ["api", "launcher", "session"])
    )
}

pub async fn call(method: &str, path: &str, body: Option<Value>) -> AppResult<Value> {
    call_with_agent(method, path, body, None).await
}

async fn call_with_agent(method: &str, path: &str, body: Option<Value>, agent: Option<String>) -> AppResult<Value> {
    if !allowed(method, path) {
        return Err(AppError::invalid(format!("refusing to call {method} {path}")));
    }
    let mut req = match method {
        "GET" => client().get(format!("{SITE}{path}")),
        "POST" => client().post(format!("{SITE}{path}")),
        "PATCH" => client().patch(format!("{SITE}{path}")),
        "PUT" => client().put(format!("{SITE}{path}")),
        "DELETE" => client().delete(format!("{SITE}{path}")),
        other => return Err(AppError::invalid(format!("unsupported method {other}"))),
    }
    .header("origin", ORIGIN);

    if let Some(agent) = agent {
        req = req.header(reqwest::header::USER_AGENT, agent);
    }

    if let Some(token) = stored_token() {
        req = req.bearer_auth(token);
    }
    if let Some(body) = body {
        req = req.json(&body);
    }
    if path == "/api/catalog/decorations/checkout" || path == "/api/catalog/decorations/wardrobe" {
        req = req.timeout(std::time::Duration::from_secs(30));
    }

    if path == "/api/translate" {
        req = req.timeout(std::time::Duration::from_secs(60));
    }

    let resp = req.send().await.map_err(|e| AppError::network(format!("network error: {e}")))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();

    if !status.is_success() {
        if status == reqwest::StatusCode::UNAUTHORIZED && judges_session(path) {
            let _ = save_token(None);
        }
        let message = message_of(&text).unwrap_or_else(|| format!("request failed ({status})"));
        if path == "/api/catalog/decorations/checkout" {
            match status {
                reqwest::StatusCode::UNAUTHORIZED => return Err(AppError::auth(message)),
                reqwest::StatusCode::FORBIDDEN => return Err(AppError::new("premium", message)),
                reqwest::StatusCode::TOO_MANY_REQUESTS => return Err(AppError::busy(message)),
                _ => {}
            }
        }
        // Saved elsewhere since it was read: the caller reloads instead of retrying.
        if status == reqwest::StatusCode::CONFLICT { return Err(AppError::new("conflict", message)); }
        if status == reqwest::StatusCode::NOT_FOUND { return Err(AppError::not_found(message)); }
        return Err(message.into());
    }
    if text.is_empty() {
        return Ok(Value::Null);
    }
    (serde_json::from_str(&text).map_err(|e| format!("bad server reply: {e}"))).map_err(Into::into)
}

/// A 401 from these two is about the token in the request body — a spent sign-in
/// link, or a Minecraft session Mojang refused — not the stored Spectra session.
fn judges_session(path: &str) -> bool {
    !matches!(path, "/api/launcher/session" | "/api/me/minecraft")
}

fn message_of(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    v.get("statusMessage")
        .or_else(|| v.get("message"))
        .and_then(|m| m.as_str())
        .map(|s| s.to_string())
}

pub const ACTIVITY_MAX_SECONDS: u64 = 3600;

pub fn activity_chunks(elapsed: u64, reported: u64) -> Vec<u64> {
    let mut left = elapsed.saturating_sub(reported);
    let mut out = Vec::new();
    while left > 0 {
        let chunk = left.min(ACTIVITY_MAX_SECONDS);
        out.push(chunk);
        left -= chunk;
    }
    out
}

pub async fn report_activity(launched: bool, seconds: u64) {
    if stored_token().is_none() {
        return;
    }

    let mut body = serde_json::Map::new();
    if launched {
        body.insert("launched".into(), Value::Bool(true));
    }
    if seconds > 0 {
        body.insert("seconds".into(), Value::from(seconds.min(ACTIVITY_MAX_SECONDS)));
    }
    if body.is_empty() {
        return;
    }

    if let Err(e) = call("POST", "/api/me/activity", Some(Value::Object(body))).await {
        log::warn!("could not report activity: {e}");
    }
}

#[tauri::command]
pub fn spectra_login_url() -> String {
    format!("{SITE}/launcher/auth")
}

#[tauri::command]
pub fn spectra_account_settings_url() -> String {
    format!("{SITE}/dashboard/settings")
}

#[tauri::command]
pub fn spectra_profile_url(username: String) -> String {
    let clean: String = username
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    format!("{SITE}/u/{clean}")
}

#[tauri::command]
pub async fn spectra_session() -> AppResult<Option<Value>> {
    if stored_token().is_none() {
        return Ok(None);
    }
    match call("GET", "/api/auth/get-session", None).await {
        Ok(Value::Null) => Ok(None),
        Ok(v) => Ok(v.get("user").cloned()),
        // `call` removes an invalid token on 401. A temporary network failure
        // must not make the launcher forget an account (or its warning banner).
        Err(_) if stored_token().is_none() => Ok(None),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub async fn spectra_logout() -> AppResult<()> {
    let _ = call("POST", "/api/auth/sign-out", Some(serde_json::json!({}))).await;
    let saved = save_token(None);
    crate::commands::chat::account_changed();
    saved
}

#[tauri::command]
pub async fn spectra_api(method: String, path: String, body: Option<Value>) -> AppResult<Value> {
    call(&method, &path, body).await
}

#[tauri::command]
pub async fn spectra_link_minecraft() -> AppResult<Option<Value>> {
    if stored_token().is_none() {
        return Ok(None);
    }
    let account = match crate::commands::auth::refresh_active_account().await {
        Ok(account) => account,
        Err(_) => return Ok(None),
    };
    if account.kind == crate::models::AccountKind::Offline || account.access_token.is_empty() {
        return Ok(None);
    }

    call(
        "POST",
        "/api/me/minecraft",
        Some(serde_json::json!({ "token": account.access_token })),
    )
    .await
    .map(Some)
}

pub async fn redeem_login(app: AppHandle, token: String) {
    let result = call_with_agent(
        "POST",
        "/api/launcher/session",
        Some(serde_json::json!({ "token": token })),
        Some(launcher_agent()),
    )
    .await
    .and_then(|v| {
        (v.get("session")
            .and_then(|s| s.get("token"))
            .and_then(|t| t.as_str())
            .map(|t| t.to_string())
            .ok_or_else(|| "the site did not return a session".to_string())).map_err(Into::into)
    });

    let result = match result {
        Ok(session_token) => crate::blocking(move || save_token(Some(session_token))).await,
        Err(e) => Err(e),
    };
    match result {
        Ok(()) => {
            crate::commands::chat::account_changed();
            let _ = app.emit("spectra://account", ());
        }
        Err(e) => {
            log::error!("Spectra sign-in failed: {e}");
            let _ = app.emit("spectra://auth-failed", e);
        }
    }
}

fn launcher_agent() -> String {
    let os = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    format!("Spectra-Launcher/{} ({os})", env!("CARGO_PKG_VERSION"))
}

pub fn login_token_from_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("spectra://")?.trim_start_matches('/');
    let token = rest.strip_prefix("auth/")?.trim_matches('/');
    let ok = !token.is_empty()
        && token.len() <= 128
        && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    ok.then(|| token.to_string())
}

#[cfg(test)]
mod tests {
    use super::{activity_chunks, allowed, judges_session, login_token_from_url, ACTIVITY_MAX_SECONDS};

    #[test]
    fn a_refused_body_token_keeps_the_session() {
        assert!(!judges_session("/api/launcher/session"));
        assert!(!judges_session("/api/me/minecraft"));
        assert!(judges_session("/api/friends"));
        assert!(judges_session("/api/me/activity"));
    }

    #[test]
    fn only_the_routes_the_launcher_uses_are_reachable() {
        for (method, path) in [
            ("GET", "/api/friends"),
            ("POST", "/api/friends"),
            ("PATCH", "/api/friends/12"),
            ("DELETE", "/api/friends/12"),
            ("GET", "/api/notifications?playing=1"),
            ("POST", "/api/notifications/read"),
            ("DELETE", "/api/notifications/9"),
            ("POST", "/api/presence"),
            ("POST", "/api/translate"),
            ("GET", "/api/chats"),
            ("POST", "/api/chats"),
            ("PATCH", "/api/chats/aB3"),
            ("GET", "/api/chats/aB3/messages?before=12"),
            ("POST", "/api/chats/aB3/messages"),
            ("DELETE", "/api/chats/aB3/messages/12"),
            ("POST", "/api/chats/aB3/messages/12/reactions"),
            ("POST", "/api/chats/aB3/members"),
            ("DELETE", "/api/chats/aB3/members/u1"),
            ("POST", "/api/chats/aB3/read"),
            ("GET", "/api/shares"),
            ("DELETE", "/api/share/ABC123"),
            ("POST", "/api/share/ABC123/extend"),
            ("POST", "/api/share/ABC123/invite"),
            ("PATCH", "/api/share/ABC123/invite"),
            ("DELETE", "/api/share/ABC123/invite"),
            ("GET", "/api/share/ABC123?meta"),
            ("GET", "/api/users?q=mako"),
            ("GET", "/api/cosmetics/looks"),
            ("GET", "/api/catalog/decorations"),
            ("GET", "/api/catalog/decorations/wardrobe"),
            ("PUT", "/api/catalog/decorations/wardrobe"),
            ("GET", "/api/catalog/decorations/outfits"),
            ("PUT", "/api/catalog/decorations/outfits/2f1c-9a"),
            ("DELETE", "/api/catalog/decorations/outfits/2f1c-9a"),
            ("POST", "/api/catalog/decorations/checkout"),
            ("POST", "/api/me/activity"),
            ("POST", "/api/me/minecraft"),
            ("GET", "/api/auth/get-session"),
            ("POST", "/api/auth/sign-out"),
            ("POST", "/api/launcher/session"),
        ] {
            assert!(allowed(method, path), "should be allowed: {method} {path}");
        }
    }

    #[test]
    fn everything_else_is_refused() {
        for (method, path) in [
            // the admin surface is not the launcher's business
            ("GET", "/api/admin/users"),
            ("POST", "/api/admin/discord/send"),
            ("GET", "/api/admin/stats"),
            // account-altering better-auth routes
            ("POST", "/api/auth/sign-in/email"),
            ("POST", "/api/auth/update-user"),
            ("POST", "/api/auth/change-password"),
            ("POST", "/api/auth/one-time-token/generate"),
            ("POST", "/api/auth/one-time-token/verify"),
            // right shape, wrong method
            ("DELETE", "/api/presence"),
            ("GET", "/api/me/activity"),
            ("POST", "/api/cosmetics/looks"),
            ("GET", "/api/cosmetics/session"),
            ("POST", "/api/catalog/decorations/publish"),
            ("GET", "/api/catalog/decorations/checkout"),
            ("PUT", "/api/catalog/decorations/checkout"),
            ("POST", "/api/catalog/decorations/checkout/confirm"),
            ("POST", "/api/payments/paddle"),
            ("DELETE", "/api/catalog/decorations/wardrobe"),
            ("DELETE", "/api/catalog/decorations/outfits"),
            ("GET", "/api/catalog/decorations/files/aa/bundle.spectra-cosmetic"),
            // traversal and near misses
            ("GET", "/api/friends/../admin/users"),
            ("GET", "/api/friendsx"),
            ("DELETE", "/api/chats/../members/u1"),
            ("DELETE", "/api/friends/%2e%2e"),
            ("DELETE", "/api/chats/aB3"),
            ("GET", "/api/chats/stream"),
            ("GET", "/api/share/ABC123/complete"),
            ("GET", "/api/share/ABC123"),
            ("GET", "/api/share/../admin/users?meta"),
            ("POST", "/api/share/ABC123?meta"),
            ("GET", "/"),
            ("GET", "/render/full/mako/full.png"),
        ] {
            assert!(!allowed(method, path), "should be refused: {method} {path}");
        }
    }

    #[test]
    fn splits_activity_into_chunks_the_server_accepts() {
        assert_eq!(activity_chunks(0, 0), Vec::<u64>::new());
        assert_eq!(activity_chunks(120, 120), Vec::<u64>::new());
        assert_eq!(activity_chunks(300, 0), vec![300]);
        assert_eq!(activity_chunks(900, 600), vec![300]);
        assert_eq!(activity_chunks(3600, 0), vec![3600]);
        assert_eq!(activity_chunks(3601, 0), vec![3600, 1]);
        assert_eq!(activity_chunks(10_000, 0), vec![3600, 3600, 2800]);


        assert_eq!(activity_chunks(100, 500), Vec::<u64>::new());

        for chunk in activity_chunks(10_000, 0) {
            assert!(chunk <= ACTIVITY_MAX_SECONDS);
        }
        assert_eq!(activity_chunks(10_000, 0).iter().sum::<u64>(), 10_000);
    }

    #[test]
    fn parses_login_links() {
        assert_eq!(login_token_from_url("spectra://auth/abc123"), Some("abc123".into()));
        assert_eq!(login_token_from_url("spectra://auth/abc-123_x/"), Some("abc-123_x".into()));
        assert_eq!(login_token_from_url("spectra://share/ABC123"), None);
        assert_eq!(login_token_from_url("spectra://auth/"), None);
        assert_eq!(login_token_from_url("spectra://auth/tok en"), None);
    }
}
