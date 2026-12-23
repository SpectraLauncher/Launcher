use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewWindow, WindowEvent};

use crate::commands::settings;
use crate::error::AppResult;
use crate::AppState;

const TRAY: &str = "main";

/// Put away while a game runs, so only then does the end of the game bring it back.
static AWAY_FOR_GAME: AtomicBool = AtomicBool::new(false);

/// Brings the launcher back from the tray, the taskbar or behind other windows.
pub fn show_main(app: &AppHandle) {
    AWAY_FOR_GAME.store(false, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// A sandboxed game ends with the launcher, before it can save the world, and friends playing
/// together lose the connection.
#[tauri::command]
pub fn game_ends_with_launcher(app: AppHandle) -> bool {
    holds_game(&app)
}

fn holds_game(app: &AppHandle) -> bool {
    super::friend_world::in_use()
        || app.try_state::<AppState>().is_some_and(|s| s.sandboxed.lock().is_ok_and(|games| !games.is_empty()))
}

pub fn setup_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    if settings::load().is_ok_and(|s| s.start_maximized) {
        let _ = window.maximize();
    }
    let handle = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            // Without a tray icon there would be no way back and no way to quit.
            let background = settings::load().is_ok_and(|s| s.close_to_background);
            // The window comes back once the game is over.
            if holds_game(handle.app_handle()) {
                api.prevent_close();
                AWAY_FOR_GAME.store(true, Ordering::SeqCst);
                let _ = handle.hide();
            } else if background && handle.app_handle().tray_by_id(TRAY).is_some() {
                api.prevent_close();
                let _ = handle.hide();
            }
        }
    });
}

/// Adds or removes the tray icon to match the settings. The labels come from
/// the interface, which knows the language.
#[tauri::command]
pub async fn update_tray(app: AppHandle, open_label: String, quit_label: String) -> AppResult<()> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Err(e) = sync_tray(&handle, &open_label, &quit_label) {
            log::warn!("could not update the tray icon: {e}");
        }
    })
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn sync_tray(app: &AppHandle, open_label: &str, quit_label: &str) -> tauri::Result<()> {
    let wanted = settings::load().is_ok_and(|s| s.tray_icon || s.close_to_background);
    if !wanted {
        app.remove_tray_by_id(TRAY);
        return Ok(());
    }

    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", open_label, true, None::<&str>)?,
            &MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?,
        ],
    )?;
    if let Some(tray) = app.tray_by_id(TRAY) {
        return tray.set_menu(Some(menu));
    }

    let mut builder = TrayIconBuilder::with_id(TRAY)
        .tooltip("Spectra Launcher")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "quit" if holds_game(app) => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

pub fn game_started(app: &AppHandle, while_playing: &str) {
    let Some(window) = main_window(app) else { return };
    let moved = match while_playing {
        "minimize" => window.minimize(),
        "hide" => window.hide(),
        _ => return,
    };
    if moved.is_ok() {
        AWAY_FOR_GAME.store(true, Ordering::SeqCst);
    }
}

/// The launcher returns once the last game is over.
pub fn game_ended(app: &AppHandle) {
    let playing = app
        .try_state::<AppState>()
        .is_some_and(|s| s.running.lock().is_ok_and(|r| !r.is_empty()));
    if playing || !AWAY_FOR_GAME.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(window) = main_window(app) {
        let _ = window.show();
        let _ = window.unminimize();
    }
}
