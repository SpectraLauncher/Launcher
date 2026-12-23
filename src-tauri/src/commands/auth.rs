use std::sync::{Arc, Mutex};

use lyceris::auth::microsoft;
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::models::{Account, AccountKind, AccountsFile, PublicAccount, PublicAccountsFile};
use crate::{paths, store};
use crate::error::{AppError, AppResult};

const REDIRECT_PREFIX: &str = "https://login.live.com/oauth20_desktop.srf";

impl From<microsoft::MinecraftAccount> for Account {
    fn from(a: microsoft::MinecraftAccount) -> Self {
        Account {
            kind: AccountKind::Microsoft,
            uuid: a.uuid,
            username: a.username,
            xuid: a.xuid,
            access_token: a.access_token,
            refresh_token: a.refresh_token,
            exp: a.exp,
            client_id: a.client_id,
        }
    }
}

pub(super) fn load_accounts() -> AppResult<AccountsFile> {
    Ok(store::read_json_private(&paths::accounts_file(), has_credentials)?.unwrap_or_default())
}

fn has_credentials(file: &AccountsFile) -> bool {
    file.accounts.iter().any(|a| !a.access_token.is_empty() || !a.refresh_token.is_empty())
}

fn save_accounts(file: &AccountsFile) -> AppResult<()> {
    store::write_json_private(&paths::accounts_file(), file, has_credentials(file))
}

fn upsert_account(file: &mut AccountsFile, account: Account) {
    if let Some(existing) = file.accounts.iter_mut().find(|a| a.uuid == account.uuid) {
        *existing = account.clone();
    } else {
        file.accounts.push(account.clone());
    }
    file.active_uuid = Some(account.uuid);
}

#[tauri::command]
pub fn auth_get_login_url() -> AppResult<String> {
    (microsoft::create_link().map_err(|e| e.to_string())).map_err(Into::into)
}

#[tauri::command]
pub async fn auth_login(app: AppHandle) -> AppResult<PublicAccount> {
    let url = microsoft::create_link().map_err(|e| e.to_string())?;
    let parsed: tauri::Url = url.parse().map_err(|e| format!("invalid auth url: {e}"))?;

    let (tx, rx) = tokio::sync::oneshot::channel::<AppResult<String>>();
    let sender = Arc::new(Mutex::new(Some(tx)));

    let take_send = {
        let sender = sender.clone();
        move |result: AppResult<String>| {
            if let Ok(mut guard) = sender.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(result);
                }
            }
        }
    };

    let nav_send = take_send.clone();
    let window = WebviewWindowBuilder::new(&app, "msa-login", WebviewUrl::External(parsed))
        .title("Sign in with Microsoft")
        .inner_size(520.0, 720.0)
        .center()
        .on_navigation(move |u| {
            if u.as_str().starts_with(REDIRECT_PREFIX) {
                let mut code = None;
                let mut error = None;
                for (k, v) in u.query_pairs() {
                    match k.as_ref() {
                        "code" => code = Some(v.into_owned()),
                        "error" => error = Some(v.into_owned()),
                        _ => {}
                    }
                }
                if let Some(code) = code {
                    nav_send(Ok(code));
                    return false;
                }
                if let Some(error) = error {
                    nav_send(Err((error).into()));
                    return false;
                }
            }
            true
        })
        .build()
        .map_err(|e| format!("failed to open login window: {e}"))?;

    let close_send = take_send.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            close_send(Err(("login cancelled".to_string()).into()));
        }
    });

    let code = rx.await.map_err(|_| "login cancelled".to_string())??;
    let _ = window.close();

    let client = crate::http();
    let account: Account = microsoft::authenticate(code, &client)
        .await
        .map_err(|e| e.to_string())?
        .into();

    save_login(account).await
}

#[tauri::command]
pub async fn auth_login_with_code(code: String) -> AppResult<PublicAccount> {
    let client = crate::http();
    let account: Account = microsoft::authenticate(code, &client)
        .await
        .map_err(|e| e.to_string())?
        .into();

    save_login(account).await
}

async fn save_login(account: Account) -> AppResult<PublicAccount> {
    let _guard = account_lock().lock().await;
    crate::blocking(move || {
        let mut file = load_accounts()?;
        upsert_account(&mut file, account.clone());
        save_accounts(&file)?;
        Ok(account.into())
    }).await
}

fn validate_username(name: &str) -> AppResult<()> {
    let len = name.chars().count();
    if !(3..=16).contains(&len) {
        return Err("username must be 3–16 characters".into());
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("username may only contain letters, digits and underscore".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn auth_login_offline(username: String) -> AppResult<PublicAccount> {
    let _guard = account_lock().lock().await;
    crate::blocking(move || offline_account(username).map(Into::into)).await
}

fn offline_account(username: String) -> AppResult<Account> {
    validate_username(&username)?;

    let mut file = load_accounts()?;

    let account = match file
        .accounts
        .iter()
        .find(|a| a.kind == AccountKind::Offline && a.username == username)
    {
        Some(existing) => existing.clone(),
        None => Account {
            kind: AccountKind::Offline,
            uuid: uuid::Uuid::new_v4().to_string(),
            username,
            ..Default::default()
        },
    };

    upsert_account(&mut file, account.clone());
    save_accounts(&file)?;
    Ok(account)
}

#[tauri::command]
pub async fn list_accounts() -> AppResult<PublicAccountsFile> {
    let _guard = account_lock().lock().await;
    let file = crate::blocking(load_accounts).await?;
    Ok(PublicAccountsFile {
        accounts: file.accounts.into_iter().map(Into::into).collect(),
        active_uuid: file.active_uuid,
    })
}

#[tauri::command]
pub async fn set_active_account(uuid: String) -> AppResult<()> {
    let _guard = account_lock().lock().await;
    crate::blocking(move || {
        let mut file = load_accounts()?;
        if !file.accounts.iter().any(|a| a.uuid == uuid) {
            return Err(AppError::not_found(format!("account '{uuid}' not found")));
        }
        file.active_uuid = Some(uuid);
        save_accounts(&file)
    })
    .await
}

#[tauri::command]
pub async fn remove_account(uuid: String) -> AppResult<()> {
    let _guard = account_lock().lock().await;
    crate::blocking(move || {
        let mut file = load_accounts()?;
        file.accounts.retain(|a| a.uuid != uuid);
        if file.active_uuid.as_deref() == Some(uuid.as_str()) {
            file.active_uuid = file.accounts.first().map(|a| a.uuid.clone());
        }
        save_accounts(&file)
    })
    .await
}

fn account_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(Default::default)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn token_still_valid(exp: u64, now: u64) -> bool {
    exp > now.saturating_add(TOKEN_MARGIN_SECS)
}

const TOKEN_MARGIN_SECS: u64 = 900;

pub async fn refresh_active_account() -> AppResult<Account> { refresh_account(None).await }

/// The account asked for, or the active one. Also when the one asked for was removed.
fn chosen<'a>(file: &'a AccountsFile, uuid: Option<&str>) -> Option<&'a Account> {
    let find = |uuid: &str| file.accounts.iter().find(|a| a.uuid == uuid);
    uuid.and_then(find).or_else(|| file.active_uuid.as_deref().and_then(find))
}

async fn refresh_account(uuid: Option<&str>) -> AppResult<Account> {
    let _guard = account_lock().lock().await;

    let mut file = crate::blocking(load_accounts).await?;
    let current = chosen(&file, uuid).cloned().ok_or("no active account")?;

    if current.kind == AccountKind::Offline {
        return Ok(current);
    }

    if token_still_valid(current.exp, unix_now()) {
        return Ok(current);
    }

    let client = crate::http();

    let mut attempt = microsoft::refresh(current.refresh_token.clone(), &client).await;
    if matches!(&attempt, Err(e) if is_transient(e)) {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        attempt = microsoft::refresh(current.refresh_token.clone(), &client).await;
    }

    let refreshed: Account = attempt.map_err(|e| explain_refresh_failure(&current, e))?.into();

    let active = file.active_uuid.take();
    upsert_account(&mut file, refreshed.clone());
    file.active_uuid = active;
    crate::blocking(move || save_accounts(&file)).await?;
    Ok(refreshed)
}

/// Without a connection the saved account still plays single-player worlds.
pub async fn account_for_launch(uuid: Option<&str>) -> AppResult<Account> {
    match refresh_account(uuid).await {
        Err(e) if e.code == "network" => {
            log::warn!("starting with the saved session: {}", e.message);
            let file = crate::blocking(load_accounts).await?;
            chosen(&file, uuid).cloned().ok_or(e)
        }
        result => result,
    }
}

#[tauri::command]
pub async fn auth_refresh_active() -> AppResult<PublicAccount> {
    refresh_active_account().await.map(Into::into)
}

fn is_transient(e: &lyceris::error::Error) -> bool {
    match e {
        lyceris::error::Error::Reqwest(re) => re.is_connect() || re.is_timeout(),
        lyceris::error::Error::Timeout(_) => true,
        _ => false,
    }
}

fn explain_refresh_failure(account: &Account, e: lyceris::error::Error) -> AppError {
    let who = &account.username;
    if is_transient(&e) {
        return AppError::network(format!("Could not reach Microsoft to renew the session for {who}. Check your connection and try again."));
    }
    AppError::auth(match &e {
        lyceris::error::Error::Reqwest(re) if re.is_decode() || re.is_status() => {
            format!(
                "Microsoft would not renew the session for {who} — usually because it \
has been too long since the last sign-in, or the password changed. \
Remove the account and add it again."
            )
        }
        lyceris::error::Error::Authentication(msg) => {
            format!("Microsoft refused the session for {who}: {msg}")
        }
        other => format!("Could not renew the session for {who}: {other}"),
    })
}

#[cfg(test)]
mod token_tests {
    #[test]
    fn an_instance_plays_on_its_account_or_the_active_one() {
        let account = |uuid: &str| super::Account { uuid: uuid.into(), ..serde_json::from_str(r#"{"uuid":"","username":""}"#).unwrap() };
        let file = super::AccountsFile { accounts: vec![account("a"), account("b")], active_uuid: Some("a".into()) };
        let picked = |uuid| super::chosen(&file, uuid).map(|a| a.uuid.as_str());
        assert_eq!([picked(None), picked(Some("b")), picked(Some("removed"))], [Some("a"), Some("b"), Some("a")]);
    }

    use super::{token_still_valid, TOKEN_MARGIN_SECS};
    use crate::models::{Account, PublicAccount, PublicAccountsFile};

    #[test]
    fn public_accounts_serialize_only_profile_fields() {
        let account = Account {
            uuid: "demo".into(),
            username: "Player".into(),
            access_token: "private-access".into(),
            refresh_token: "private-refresh".into(),
            ..Default::default()
        };
        let file = PublicAccountsFile {
            accounts: vec![PublicAccount::from(account)],
            active_uuid: Some("demo".into()),
        };
        assert_eq!(serde_json::to_value(file).unwrap(), serde_json::json!({
            "accounts": [{ "kind": "microsoft", "uuid": "demo", "username": "Player" }],
            "active_uuid": "demo",
        }));
    }

    #[test]
    fn only_a_comfortably_live_token_skips_the_refresh() {
        let now = 1_000_000u64;
        assert!(token_still_valid(now + TOKEN_MARGIN_SECS + 1, now));
        assert!(!token_still_valid(now + TOKEN_MARGIN_SECS, now));
        assert!(!token_still_valid(now + 60, now));
        assert!(!token_still_valid(now - 1, now));
        assert!(!token_still_valid(0, now));
    }
}
