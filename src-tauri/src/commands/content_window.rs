use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use crate::error::AppResult;

pub const LABEL: &str = "content-browser";
pub const CREATE_LABEL: &str = "create-instance";
const SERVER_LABEL: &str = "server-pack";

fn pending() -> &'static std::sync::Mutex<Option<Value>> {
    static PENDING: std::sync::OnceLock<std::sync::Mutex<Option<Value>>> = std::sync::OnceLock::new();
    PENDING.get_or_init(|| std::sync::Mutex::new(None))
}

fn remember(config: Value) {
    if let Ok(mut slot) = pending().lock() {
        *slot = Some(config);
    }
}

#[tauri::command]
pub async fn open_content_window(app: AppHandle, config: Value) -> AppResult<()> {
    remember(config.clone());

    if let Some(window) = app.get_webview_window(LABEL) {
        window.emit("content://config", config).map_err(|e| e.to_string())?;
        let _ = window.unminimize();
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }

    build_window(&app, LABEL, "browser", (1320.0, 860.0), (960.0, 600.0))
}

pub fn build_window(app: &AppHandle, label: &str, url: &str, size: (f64, f64), min: (f64, f64)) -> AppResult<()> {
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title("Spectra")
        .inner_size(size.0, size.1)
        .min_inner_size(min.0, min.1)
        .center();

    #[cfg(target_os = "macos")]
    let builder = builder
        .decorations(true)
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(tauri::LogicalPosition::new(12.0, 18.0));

    #[cfg(not(target_os = "macos"))]
    let builder = builder.decorations(false);

    builder.build().map_err(|e| e.to_string())?;

    Ok(())
}

fn pending_code() -> &'static std::sync::Mutex<Option<String>> {
    static CODE: std::sync::OnceLock<std::sync::Mutex<Option<String>>> = std::sync::OnceLock::new();
    CODE.get_or_init(Default::default)
}

/// Opens the window that creates an instance, on the import tab when a share
/// code is given. The window takes the code once, when it is ready for it.
#[tauri::command]
pub async fn open_create_window(app: AppHandle, code: Option<String>) -> AppResult<()> {
    if code.is_some() {
        if let Ok(mut slot) = pending_code().lock() {
            *slot = code;
        }
    }
    if let Some(window) = app.get_webview_window(CREATE_LABEL) {
        window.emit("create://code", ()).map_err(|e| e.to_string())?;
        let _ = window.unminimize();
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    build_window(&app, CREATE_LABEL, "create", (1120.0, 760.0), (960.0, 640.0))?;

    // Closed halfway through an import, the instance is still being made.
    if let Some(window) = app.get_webview_window(CREATE_LABEL) {
        let main = app.clone();
        window.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                let _ = main.emit_to("main", "content://installed", serde_json::json!({}));
                // A code that arrived while the window was busy gets a window of its own.
                if let Some(code) = take_create_code() {
                    let _ = main.emit_to("main", "share://open", code);
                }
            }
        });
    }
    Ok(())
}

/// Where the player picks what goes into the server pack of an instance.
#[tauri::command]
pub async fn open_server_pack_window(app: AppHandle, instance_id: String) -> AppResult<()> {
    if let Some(window) = app.get_webview_window(SERVER_LABEL) {
        window.emit("server-pack://instance", instance_id).map_err(|e| e.to_string())?;
        let _ = window.unminimize();
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    build_window(&app, SERVER_LABEL, &format!("server-pack?id={instance_id}"), (1100.0, 780.0), (860.0, 560.0))
}

#[tauri::command]
pub fn take_create_code() -> Option<String> {
    pending_code().lock().ok().and_then(|mut slot| slot.take())
}

#[tauri::command]
pub fn close_create_window(app: AppHandle) -> AppResult<()> {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.set_focus();
    }
    if let Some(window) = app.get_webview_window(CREATE_LABEL) {
        window.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn content_window_config() -> Option<Value> {
    pending().lock().ok().and_then(|slot| slot.clone())
}

#[tauri::command]
pub fn close_content_window(app: AppHandle) -> AppResult<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn content_installed(app: AppHandle, payload: Value) -> AppResult<()> {
    (app.emit_to("main", "content://installed", payload)
        .map_err(|e| e.to_string())).map_err(Into::into)
}
