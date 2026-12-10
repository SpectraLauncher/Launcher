use lyceris::auth::AuthMethod;
use lyceris::minecraft::config::{ConfigBuilder, Memory};
use lyceris::minecraft::emitter::{Emitter, Event};
use lyceris::minecraft::install::install;
use lyceris::minecraft::launch::launch;
use lyceris::minecraft::loader::{
    fabric::Fabric, quilt::Quilt, Loader as LyLoader,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter as _, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::commands::auth::refresh_active_account;
use crate::commands::instances;
use crate::commands::settings::load as load_settings;
use crate::models::{AccountKind, Instance, Loader};
use crate::{paths, store, AppState};
use crate::error::{AppError, AppResult};

#[derive(Debug, Deserialize)]
#[serde(tag = "kind")]
pub enum QuickPlay {
    Singleplayer { world: String },
    Multiplayer { host: String, port: Option<u16> },
}

#[derive(Clone, Serialize)]
struct MultiProgress {
    instance_id: String,
    current: u64,
    total: u64,
}

const CONSOLE_CAPACITY: usize = 5_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Session {
    World,
    Server { host: String, port: Option<u16> },
}

pub fn last_session(log: &str) -> Option<Session> {
    let mut last = None;
    for line in log.lines() {
        if line.contains("Starting integrated minecraft server") {
            last = Some(Session::World);
        } else if let Some(target) = line.split("Connecting to ").nth(1) {
            let Some((host, port)) = target.trim().rsplit_once(", ") else { continue };
            let Ok(port) = port.parse::<u16>() else { continue };
            if host.is_empty() || host.contains(char::is_whitespace) {
                continue;
            }
            last = Some(Session::Server { host: host.to_string(), port: Some(port) });
        }
    }
    last
}

fn remember_last_joined(id: &str) {
    let Ok(bytes) = std::fs::read(paths::instance_game_dir(id).join("logs").join("latest.log")) else { return };
    let joined = match last_session(&String::from_utf8_lossy(&bytes)) {
        Some(Session::Server { host, port }) => Some(crate::models::LastJoined::Multiplayer { host, port }),
        Some(Session::World) => crate::commands::content::latest_world(id)
            .map(|(world, name)| crate::models::LastJoined::Singleplayer { world, name: Some(name) }),
        None => None,
    };
    if let Some(joined) = joined {
        if let Err(e) = instances::set_last_joined(id, joined) {
            log::warn!("could not remember where {id} was played: {}", e.message);
        }
    }
}
const CONSOLE_WINDOW: &str = "console";

pub fn console_window_url(id: Option<&str>) -> String {
    let mut url = reqwest::Url::parse("http://console.local/console").expect("static url");
    if let Some(id) = id {
        url.query_pairs_mut().append_pair("instance", id);
    }
    match url.query() {
        Some(query) => format!("console?{query}"),
        None => "console".to_string(),
    }
}

#[tauri::command]
pub async fn open_console_window(app: AppHandle, id: Option<String>) -> AppResult<()> {
    if let Some(window) = app.get_webview_window(CONSOLE_WINDOW) {
        if let Some(id) = &id {
            let _ = window.emit("console://select", id);
        }
        let _ = window.unminimize();
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }

    let builder = WebviewWindowBuilder::new(&app, CONSOLE_WINDOW, WebviewUrl::App(console_window_url(id.as_deref()).into()))
        .title("Spectra — console")
        .inner_size(960.0, 620.0)
        .min_inner_size(520.0, 320.0);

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

#[tauri::command]
pub fn running_instances(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    let running = state.running.lock().map_err(|e| e.to_string())?;
    Ok(running.iter().cloned().collect())
}

#[derive(Default)]
pub struct ConsoleBuffer {
    lines: std::collections::VecDeque<String>,
    appended: u64,
}

impl ConsoleBuffer {
    fn push(&mut self, line: String) {
        self.lines.push_back(line);
        self.appended += 1;
        while self.lines.len() > CONSOLE_CAPACITY {
            self.lines.pop_front();
        }
    }

    fn since(&self, cursor: u64) -> ConsoleChunk {
        let first_held = self.appended - self.lines.len() as u64;
        let from = cursor.max(first_held);
        let skip = (from - first_held) as usize;
        ConsoleChunk {
            lines: self.lines.iter().skip(skip).cloned().collect(),
            cursor: self.appended,
            reset: cursor < first_held,
        }
    }
}

#[derive(Serialize, Default)]
pub struct ConsoleChunk {
    lines: Vec<String>,
    cursor: u64,
    reset: bool,
}

#[tauri::command]
pub fn read_console(
    state: State<'_, AppState>,
    id: String,
    cursor: u64,
) -> AppResult<ConsoleChunk> {
    let console = state.console.lock().map_err(|e| e.to_string())?;
    Ok(console.get(&id).map(|b| b.since(cursor)).unwrap_or_default())
}

#[tauri::command]
pub fn clear_console(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let mut console = state.console.lock().map_err(|e| e.to_string())?;
    console.remove(&id);
    Ok(())
}

#[derive(Clone, Serialize)]
struct ExitInfo {
    instance_id: String,
    code: Option<i32>,
}

#[derive(Clone, Serialize)]
struct CrashInfo {
    instance_id: String,
    code: Option<i32>,
    crash_report_rel: Option<String>,
}

#[cfg(unix)]
fn symlink_dir(target: &std::path::Path, link: &std::path::Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn symlink_dir(target: &std::path::Path, link: &std::path::Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link).or_else(|_| {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .creation_flags(CREATE_NO_WINDOW)
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::other("mklink /J failed"))
        }
    })
}

fn merge_move(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            merge_move(&entry.path(), &dest)?;
        } else if !dest.exists() {
            if std::fs::rename(entry.path(), &dest).is_err() {
                std::fs::copy(entry.path(), &dest)?;
            }
        }
    }
    Ok(())
}

fn link_shared_dirs(id: &str) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock();
    let game_dir = paths::instance_game_dir(id);
    for (name, shared) in [
        ("assets", paths::shared_assets_dir()),
        ("libraries", paths::shared_libraries_dir()),
    ] {
        let link = game_dir.join(name);
        let is_link = link.symlink_metadata().map(|m| m.is_symlink()).unwrap_or(false);
        if is_link {
            if let Err(e) = std::fs::create_dir_all(&shared) {
                log::warn!("shared {name} dir: {e}");
            }
            continue;
        }
        if link.is_dir() {
            if let Err(e) = merge_move(&link, &shared) {
                log::warn!("migrating {name} of instance {id}: {e}");
                continue;
            }
            if let Err(e) = std::fs::remove_dir_all(&link) {
                log::warn!("removing migrated {name} of instance {id}: {e}");
                continue;
            }
        } else if let Err(e) = std::fs::create_dir_all(&shared).and_then(|_| std::fs::create_dir_all(&game_dir)) {
            log::warn!("shared {name} dir: {e}");
            continue;
        }
        if let Err(e) = symlink_dir(&shared, &link) {
            log::warn!("linking shared {name} into instance {id}: {e}");
        }
    }
}

#[tauri::command]
pub async fn migrate_shared_dirs() {
    let _ = crate::blocking(|| {
        migrate_shared_dirs_blocking();
        Ok(())
    })
    .await;
}

fn migrate_shared_dirs_blocking() {
    let Ok(entries) = std::fs::read_dir(paths::instances_dir()) else { return };
    for entry in entries.flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        if paths::instance_config_file(&id).is_file() {
            link_shared_dirs(&id);
        }
    }
}

fn to_lyceris_loader(loader: &Loader, mc: &str) -> Option<Box<dyn LyLoader>> {
    match loader {
        Loader::Vanilla => None,
        Loader::Fabric(v) if super::legacy_fabric::GAMES.contains(&mc) => Some(Box::new(super::legacy_fabric::LegacyFabric(v.clone()))),
        Loader::Fabric(v) => Some(Fabric(v.clone()).into()),
        Loader::Quilt(v) => Some(Quilt(v.clone()).into()),
        Loader::Forge(v) => Some(Box::new(super::forge_compat::CompatibleForge(v.strip_prefix(&format!("{mc}-")).unwrap_or(v).to_string()))),
        Loader::NeoForge(v) => Some(Box::new(super::neo_compat::CompatibleNeoForge(v.clone()))),
    }
}

async fn build_emitter(app: &AppHandle, id: &str) -> Emitter {
    let emitter = Emitter::default();

    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut console) = state.console.lock() {
            console.remove(id);
        }
    }

    let app_multi = app.clone();
    let id_multi = id.to_string();
    emitter
        .on(
            Event::MultipleDownloadProgress,
            move |(_, current, total, _): (String, u64, u64, String)| {
                let _ = app_multi.emit(
                    "mc://multi-progress",
                    MultiProgress {
                        instance_id: id_multi.clone(),
                        current,
                        total,
                    },
                );
            },
        )
        .await;

    let app_console = app.clone();
    let id_console = id.to_string();
    emitter
        .on(Event::Console, move |line: String| {
            if let Some(state) = app_console.try_state::<AppState>() {
                if let Ok(mut console) = state.console.lock() {
                    console.entry(id_console.clone()).or_default().push(line);
                }
            }
        })
        .await;

    emitter
}

#[tauri::command]
pub async fn launch_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    quick_play: Option<QuickPlay>,
) -> AppResult<()> {
    {
        let mut running = state.running.lock().map_err(|e| e.to_string())?;
        if !running.insert(id.clone()) {
            return Err(AppError::busy("instance is already running"));
        }
    }

    if let Some(pid) = read_lock_pid(&id) {
        if is_game_pid_alive(pid) {
            if let Ok(mut pids) = state.pids.lock() {
                pids.insert(id.clone(), pid);
            }
            if let Ok(mut adopted) = state.adopted.lock() {
                adopted.insert(id.clone());
            }
            return Err(AppError::busy("instance is already running"));
        }
        remove_lock(&id);
    }

    let result = launch_inner(&app, &id, quick_play).await;
    if result.is_err() {
        if let Ok(mut running) = state.running.lock() {
            running.remove(&id);
        }
    }
    result
}

async fn launch_inner(app: &AppHandle, id: &str, quick_play: Option<QuickPlay>) -> AppResult<()> {
    let instance: Instance =
        store::read_json(&paths::instance_config_file(id))?.ok_or("instance not found")?;
    let _ = instances::touch_last_played(id);
    let settings = load_settings()?;
    let account = refresh_active_account().await?;
    let cosmetics_account = account.clone();
    let cosmetics_enabled = crate::commands::cosmetics::is_enabled(&instance, &settings);

    let auth = match account.kind {
        AccountKind::Offline => AuthMethod::Offline {
            username: account.username,
            uuid: Some(account.uuid),
        },
        AccountKind::Microsoft => AuthMethod::Microsoft {
            username: account.username,
            xuid: account.xuid,
            uuid: account.uuid,
            access_token: account.access_token,
            refresh_token: account.refresh_token,
        },
    };

    let memory_mb = (if instance.override_memory { instance.memory_mb } else { None })
        .unwrap_or(settings.default_memory_mb) as u64;
    let mut java_args = if instance.override_java_args {
        instance.java_args.clone()
    } else {
        settings.default_java_args.clone()
    };
    let launch_loader = match crate::commands::cosmetics::prepare_launch(&instance, &mut java_args, cosmetics_enabled) {
        Ok(loader) => loader,
        Err(e) if !cosmetics_enabled => return Err(e),
        Err(e) => {
            log::warn!("starting {id} without cosmetics: {}", e.message);
            instance.loader.clone()
        }
    };
    let restore_window = crate::commands::game_window::remembered(id, &settings, &instance);
    let (fullscreen, width, height) = if instance.override_window {
        (instance.fullscreen, instance.width, instance.height)
    } else if restore_window.is_some() {
        // The remembered window replaces the default size; the launcher sets it once the window opens.
        (false, None, None)
    } else {
        (settings.default_fullscreen, settings.default_width, settings.default_height)
    };
    let (pre_launch, post_exit) = if instance.override_hooks {
        (instance.pre_launch.clone(), instance.post_exit.clone())
    } else {
        (settings.default_pre_launch.clone(), settings.default_post_exit.clone())
    };

    let mut game_args: Vec<String> = Vec::new();
    if fullscreen {
        game_args.push("--fullscreen".into());
    }
    if let Some(w) = width {
        game_args.push("--width".into());
        game_args.push(w.to_string());
    }
    if let Some(h) = height {
        game_args.push("--height".into());
        game_args.push(h.to_string());
    }
    game_args.extend(settings.default_game_args.iter().cloned());
    match quick_play {
        Some(QuickPlay::Singleplayer { world }) => {
            game_args.push("--quickPlaySingleplayer".into());
            game_args.push(world);
        }
        Some(QuickPlay::Multiplayer { host, port }) => {
            game_args.push("--quickPlayMultiplayer".into());
            let addr = match port {
                Some(p) if p != 25565 => format!("{host}:{p}"),
                _ => host,
            };
            game_args.push(addr);
        }
        None => {}
    }

    if let Some(cmd) = pre_launch.as_deref().filter(|s| !s.trim().is_empty()) {
        run_hook(cmd, true);
    }

    link_shared_dirs(id);
    if let Err(e) = crate::commands::sync::pull(id, &instance.mc_version) {
        log::warn!("could not apply synced options to {id}: {e}");
    }
    if restore_window.is_some_and(|w| w.fullscreen.is_some()) {
        crate::commands::game_window::start_windowed(id);
    }
    let builder = ConfigBuilder::new(paths::instance_game_dir(id), instance.mc_version.clone(), auth)
        .memory(Memory::Megabyte(memory_mb))
        .runtime_dir(paths::runtimes_dir())
        .client(crate::http().clone())
        .custom_java_args(java_args)
        .custom_args(game_args);

    let emitter = build_emitter(app, id).await;
    let app_state = app.state::<AppState>();

    let mut child = match to_lyceris_loader(&launch_loader, &instance.mc_version) {
        None => {
            let config = builder.build();
            {
                let _install_guard = app_state.install_lock.lock().await;
                install(&config, Some(&emitter))
                    .await
                    .map_err(|e| format!("install failed: {e}"))?;
            }
            crate::commands::cosmetics::connect(&instance, &cosmetics_account, cosmetics_enabled).await;
            launch(&config, Some(&emitter))
                .await
                .map_err(|e| format!("launch failed: {e}"))?
        }
        Some(loader) => {
            let config = builder.loader(loader).build();
            {
                let _install_guard = app_state.install_lock.lock().await;
                install(&config, Some(&emitter))
                    .await
                    .map_err(|e| format!("install failed: {e}"))?;
            }
            crate::commands::cosmetics::connect(&instance, &cosmetics_account, cosmetics_enabled).await;
            launch(&config, Some(&emitter))
                .await
                .map_err(|e| format!("launch failed: {e}"))?
        }
    };

    crate::commands::window::game_started(app, &settings.while_playing);
    if settings.open_console_on_launch {
        if let Err(e) = open_console_window(app.clone(), Some(id.to_string())).await {
            log::warn!("could not open the console window: {}", e.message);
        }
    }

    let track_playtime = settings.track_playtime;
    let discord_rpc = settings.discord_rpc;
    let share_activity = settings.share_activity;
    let started = std::time::Instant::now();

    if let Some(pid) = child.id() {
        if let Ok(mut pids) = app_state.pids.lock() {
            pids.insert(id.to_string(), pid);
        }
        write_lock(id, pid);
        let remember = settings.remember_game_window && !instance.override_window;
        crate::commands::game_window::track(id.to_string(), pid, restore_window, remember);
    }

    if discord_rpc {
        if let Ok(mut map) = app_state.discord_playing.lock() {
            map.insert(id.to_string(), (instance.name.clone(), instance.mc_version.clone()));
        }
        crate::discord::update_presence(&app_state);
    }

    if share_activity {
        let app_hb = app.clone();
        let id_hb = id.to_string();
        tauri::async_runtime::spawn(async move {
            crate::commands::spectra::report_activity(true, 0).await;

            let mut reported = 0u64;
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;

                let running = app_hb
                    .try_state::<AppState>()
                    .and_then(|state| state.running.lock().ok().map(|set| set.contains(&id_hb)))
                    .unwrap_or(false);

                if running {
                    let due = started.elapsed().as_secs().saturating_sub(reported);
                    if due >= 300 {
                        crate::commands::spectra::report_activity(false, due).await;
                        reported += due.min(crate::commands::spectra::ACTIVITY_MAX_SECONDS);
                    }
                    continue;
                }

                for chunk in crate::commands::spectra::activity_chunks(started.elapsed().as_secs(), reported) {
                    crate::commands::spectra::report_activity(false, chunk).await;
                }
                break;
            }
        });
    }

    let app_bg = app.clone();
    let id_bg = id.to_string();
    let sync_version = instance.mc_version.clone();
    let game_start = std::time::SystemTime::now();
    tauri::async_runtime::spawn(async move {
        let _keep_emitter = emitter;
        let code = match child.wait().await {
            Ok(status) => status.code(),
            Err(_) => None,
        };
        let mut stopped_by_user = false;
        if let Some(state) = app_bg.try_state::<AppState>() {
            if let Ok(mut stopping) = state.stopping.lock() {
                stopped_by_user = stopping.remove(&id_bg);
            }
            if let Ok(mut running) = state.running.lock() {
                running.remove(&id_bg);
            }
            if let Ok(mut pids) = state.pids.lock() {
                pids.remove(&id_bg);
            }
            if discord_rpc {
                if let Ok(mut map) = state.discord_playing.lock() {
                    map.remove(&id_bg);
                }
                crate::discord::update_presence(&state);
            }
        }
        crate::commands::window::game_ended(&app_bg);
        remove_lock(&id_bg);
        if let Err(e) = crate::commands::sync::push(&id_bg, &sync_version) {
            log::warn!("could not collect synced options from {id_bg}: {e}");
        }
        if track_playtime {
            let _ = instances::add_playtime(&id_bg, started.elapsed().as_secs());
        }
        remember_last_joined(&id_bg);
        if let Some(cmd) = post_exit.as_deref().filter(|s| !s.trim().is_empty()) {
            run_hook(cmd, false);
        }

        let is_crash = !stopped_by_user && code.map(|c| c != 0).unwrap_or(false);
        if is_crash {
            let crash_rel = find_latest_crash_report(&id_bg, game_start);
            let _ = app_bg.emit_to(
                "main",
                "mc://crashed",
                CrashInfo {
                    instance_id: id_bg.clone(),
                    code,
                    crash_report_rel: crash_rel,
                },
            );
        }
        let _ = app_bg.emit(
            "mc://exited",
            ExitInfo {
                instance_id: id_bg,
                code,
            },
        );
    });

    Ok(())
}

fn run_hook(cmd: &str, wait: bool) {
    let mut command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command = std::process::Command::new("cmd");
        command.arg("/C").arg(cmd).creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        command = std::process::Command::new("sh");
        command.arg("-c").arg(cmd);
    }
    let result = if wait { command.status().map(|_| ()) } else { command.spawn().map(|_| ()) };
    if let Err(e) = result {
        log::warn!("launch hook failed: {e}");
    }
}

#[tauri::command]
pub async fn repair_instance(app: AppHandle, id: String) -> AppResult<()> {
    let instance: Instance =
        store::read_json(&paths::instance_config_file(&id))?.ok_or("instance not found")?;
    let settings = load_settings()?;
    let auth = AuthMethod::Offline { username: "Player".into(), uuid: None };
    let memory_mb = instance.memory_mb.unwrap_or(settings.default_memory_mb) as u64;

    link_shared_dirs(&id);
    let builder = ConfigBuilder::new(paths::instance_game_dir(&id), instance.mc_version.clone(), auth)
        .memory(Memory::Megabyte(memory_mb))
        .runtime_dir(paths::runtimes_dir())
        .client(crate::http().clone());
    let emitter = build_emitter(&app, &id).await;

    let result = match to_lyceris_loader(&instance.loader, &instance.mc_version) {
        None => install(&builder.build(), Some(&emitter)).await,
        Some(loader) => install(&builder.loader(loader).build(), Some(&emitter)).await,
    };
    let _ = app.emit("mc://exited", ExitInfo { instance_id: id, code: Some(0) });
    (result.map_err(|e| format!("repair failed: {e}"))).map_err(Into::into)
}

#[tauri::command]
pub fn is_instance_running(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let running = state.running.lock().map_err(|e| e.to_string())?;
    Ok(running.contains(&id))
}

#[tauri::command]
pub async fn stop_instance(
    state: State<'_, AppState>,
    id: String,
    force: bool,
) -> AppResult<()> {
    let pid = {
        let pids = state.pids.lock().map_err(|e| e.to_string())?;
        pids.get(&id).copied().ok_or_else(|| AppError::invalid("instance is not running"))?
    };
    if let Ok(mut stopping) = state.stopping.lock() {
        stopping.insert(id.clone());
    }
    crate::blocking(move || kill_process_tree(pid, force)).await?;

    let is_adopted = state.adopted.lock().map(|a| a.contains(&id)).unwrap_or(false);
    if is_adopted {
        if let Ok(mut running) = state.running.lock() {
            running.remove(&id);
        }
        if let Ok(mut pids) = state.pids.lock() {
            pids.remove(&id);
        }
        if let Ok(mut adopted) = state.adopted.lock() {
            adopted.remove(&id);
        }
        if let Ok(mut stopping) = state.stopping.lock() {
            stopping.remove(&id);
        }
        remove_lock(&id);
    }
    Ok(())
}

fn find_latest_crash_report(id: &str, since: std::time::SystemTime) -> Option<String> {
    let dir = paths::instance_game_dir(id).join("crash-reports");
    let entries = std::fs::read_dir(&dir).ok()?;
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ext != "txt" && ext != "log" {
            continue;
        }
        let Some(modified) = entry.metadata().ok().and_then(|m| m.modified().ok()) else {
            continue;
        };
        if modified < since {
            continue;
        }
        if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            best = Some((modified, format!("crash-reports/{name}")));
        }
    }
    best.map(|(_, rel)| rel)
}

fn write_lock(id: &str, pid: u32) {
    let _ = std::fs::write(paths::instance_lock_file(id), pid.to_string());
}

fn read_lock_pid(id: &str) -> Option<u32> {
    std::fs::read_to_string(paths::instance_lock_file(id))
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn remove_lock(id: &str) {
    let _ = std::fs::remove_file(paths::instance_lock_file(id));
}

fn is_game_pid_alive(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let p = Pid::from_u32(pid);
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::Some(&[p]), true);
    match sys.process(p) {
        Some(proc_) => proc_.name().to_string_lossy().to_lowercase().contains("java"),
        None => false,
    }
}

pub fn reconcile_running(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(entries) = std::fs::read_dir(paths::instances_dir()) else { return };
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().into_owned();
        let Some(pid) = read_lock_pid(&id) else { continue };
        if is_game_pid_alive(pid) {
            if let Ok(mut running) = state.running.lock() {
                running.insert(id.clone());
            }
            if let Ok(mut pids) = state.pids.lock() {
                pids.insert(id.clone(), pid);
            }
            if let Ok(mut adopted) = state.adopted.lock() {
                adopted.insert(id.clone());
            }
            spawn_adopted_watcher(app.clone(), id, pid);
        } else {
            remove_lock(&id);
        }
    }
}

fn spawn_adopted_watcher(app: AppHandle, id: String, pid: u32) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
            if !is_game_pid_alive(pid) {
                if let Some(state) = app.try_state::<AppState>() {
                    if let Ok(mut r) = state.running.lock() { r.remove(&id); }
                    if let Ok(mut p) = state.pids.lock()    { p.remove(&id); }
                    if let Ok(mut a) = state.adopted.lock() { a.remove(&id); }
                    if let Ok(mut map) = state.discord_playing.lock() { map.remove(&id); }
                    crate::discord::update_presence(&state);
                }
                crate::commands::window::game_ended(&app);
                remove_lock(&id);
                let _ = app.emit("mc://exited", ExitInfo { instance_id: id, code: None });
                break;
            }
        }
    });
}

fn kill_process_tree(pid: u32, force: bool) -> AppResult<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let mut cmd = std::process::Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T"]);
        if force {
            cmd.arg("/F");
        }
        (cmd.creation_flags(CREATE_NO_WINDOW)
            .status()
            .map(|_| ())
            .map_err(|e| format!("taskkill: {e}"))).map_err(Into::into)
    }
    #[cfg(not(windows))]
    {
        let sig = if force { "-KILL" } else { "-TERM" };
        let pgid = unsafe { libc::getpgid(pid as libc::pid_t) };
        let own = unsafe { libc::getpgid(0) };
        let target = if pgid > 0 && pgid != own {
            format!("-{pgid}")
        } else {
            pid.to_string()
        };
        std::process::Command::new("kill")
            .args([sig, &target])
            .status()
            .map(|_| ())
            .map_err(|e| AppError::new("io", format!("kill: {e}")))
    }
}

pub fn instance_id_from_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("spectra://")?.trim_start_matches('/');
    let id = rest.strip_prefix("launch/")?.trim_end_matches('/');
    let plain = !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    plain.then(|| id.to_string())
}

#[tauri::command]
pub fn take_pending_launch(state: tauri::State<'_, crate::AppState>) -> Option<String> {
    state.pending_launch.lock().ok()?.take()
}

#[cfg(test)]
mod console_tests {
    use super::{ConsoleBuffer, CONSOLE_CAPACITY};

    #[test]
    fn a_cursor_reads_only_what_arrived_since_it_was_taken() {
        let mut buffer = ConsoleBuffer::default();
        for i in 0..3 {
            buffer.push(format!("line {i}"));
        }

        let first = buffer.since(0);
        assert_eq!(first.lines, ["line 0", "line 1", "line 2"]);
        assert_eq!(first.cursor, 3);
        assert!(!first.reset);

        assert!(buffer.since(first.cursor).lines.is_empty());

        buffer.push("line 3".into());
        let next = buffer.since(first.cursor);
        assert_eq!(next.lines, ["line 3"]);
        assert_eq!(next.cursor, 4);
    }

    #[test]
    fn overflowing_the_buffer_reports_a_reset_instead_of_lying() {
        let mut buffer = ConsoleBuffer::default();
        for i in 0..CONSOLE_CAPACITY + 10 {
            buffer.push(format!("line {i}"));
        }

        let chunk = buffer.since(0);
        assert!(chunk.reset, "a caller that fell behind must be told it lost lines");
        assert_eq!(chunk.lines.len(), CONSOLE_CAPACITY);
        assert_eq!(chunk.lines[0], "line 10");
        assert_eq!(chunk.cursor, CONSOLE_CAPACITY as u64 + 10);

        let tail = buffer.since(chunk.cursor - 2);
        assert!(!tail.reset);
        assert_eq!(tail.lines.len(), 2);
    }
}

#[cfg(test)]
mod deep_link_tests {
    use super::instance_id_from_url;

    #[test]
    fn parses_launch_links() {
        let id = "2f2a1ad4-0bb4-4e03-8251-ecfc8a5b8fd7";
        assert_eq!(instance_id_from_url(&format!("spectra://launch/{id}")), Some(id.into()));
        assert_eq!(instance_id_from_url(&format!("spectra://launch/{id}/")), Some(id.into()));
        assert_eq!(instance_id_from_url("spectra://share/ABC123"), None);
        assert_eq!(instance_id_from_url("spectra://launch/"), None);
        assert_eq!(instance_id_from_url("spectra://launch/../../etc/passwd"), None);
        assert_eq!(instance_id_from_url("spectra://launch/a b"), None);
    }
}

#[cfg(test)]
mod shared_dir_tests {
    use super::{link_shared_dirs, migrate_shared_dirs_blocking};
    use crate::paths;
    use std::fs;

    fn seed(id: &str, name: &str, file: &str, body: &str) {
        let dir = paths::instance_game_dir(id).join(name).join("sub");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(file), body).unwrap();
    }

    #[test]
    fn migrates_existing_instances_and_links_new_ones() {
        let _guard = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);

        seed("old", "assets", "a.bin", "one");
        seed("old", "libraries", "l.jar", "lib");
        link_shared_dirs("old");

        let link = paths::instance_game_dir("old").join("assets");
        assert!(link.symlink_metadata().unwrap().is_symlink());
        assert_eq!(fs::read_to_string(link.join("sub/a.bin")).unwrap(), "one");
        assert_eq!(fs::read_to_string(paths::shared_assets_dir().join("sub/a.bin")).unwrap(), "one");
        assert!(paths::shared_libraries_dir().join("sub/l.jar").is_file());

        seed("second", "assets", "a.bin", "clobbered");
        seed("second", "assets", "b.bin", "two");
        link_shared_dirs("second");

        let shared = paths::shared_assets_dir();
        assert_eq!(fs::read_to_string(shared.join("sub/a.bin")).unwrap(), "one");
        assert_eq!(fs::read_to_string(shared.join("sub/b.bin")).unwrap(), "two");
        assert!(paths::instance_game_dir("second").join("assets").symlink_metadata().unwrap().is_symlink());

        link_shared_dirs("second");
        assert_eq!(fs::read_to_string(shared.join("sub/b.bin")).unwrap(), "two");

        seed("fresh", "mods", "m.jar", "mod");
        link_shared_dirs("fresh");
        assert_eq!(
            fs::read_to_string(paths::instance_game_dir("fresh").join("assets/sub/a.bin")).unwrap(),
            "one"
        );

        seed("third", "assets", "c.bin", "three");
        fs::write(paths::instance_config_file("third"), "{}").unwrap();
        seed("stray", "assets", "d.bin", "four");
        migrate_shared_dirs_blocking();

        assert_eq!(fs::read_to_string(shared.join("sub/c.bin")).unwrap(), "three");
        assert!(paths::instance_game_dir("third").join("assets").symlink_metadata().unwrap().is_symlink());
        assert!(!shared.join("sub/d.bin").exists());
        assert!(!paths::instance_game_dir("stray").join("assets").symlink_metadata().unwrap().is_symlink());

        fs::remove_dir_all(&root).unwrap();
        std::env::remove_var("SPECTRA_DATA_DIR");
    }
}

#[cfg(all(test, unix))]
mod kill_tests {
    use super::kill_process_tree;
    use std::time::{Duration, Instant};

    #[test]
    fn kills_the_game_and_not_the_launcher() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();

        assert_eq!(
            unsafe { libc::getpgid(pid as libc::pid_t) },
            unsafe { libc::getpgid(0) },
            "child is expected to share our process group, as the JVM does"
        );

        kill_process_tree(pid, true).unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            assert!(Instant::now() < deadline, "child survived the kill");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(test)]
mod console_window_tests {
    #[test]
    fn the_console_window_gets_its_instance_in_the_address() {
        assert_eq!(super::console_window_url(None), "console");
        assert_eq!(super::console_window_url(Some("abc-123")), "console?instance=abc-123");
        assert_eq!(super::console_window_url(Some("My pack & more")), "console?instance=My+pack+%26+more");
    }
}

#[cfg(test)]
mod last_session_tests {
    use super::{last_session, Session};

    #[test]
    fn the_last_world_or_server_in_the_log_wins() {
        let log = "\
[12:00:01] [Render thread/INFO]: Setting user: Steve
[12:00:05] [Server thread/INFO]: Starting integrated minecraft server version 1.21.1
[12:10:00] [Render thread/INFO]: Stopping!
[12:11:00] [Render thread/INFO]: Connecting to play.example.net, 25565
[12:20:00] [Render thread/INFO]: Connecting to mc.test.org, 25570
";
        assert_eq!(
            last_session(log),
            Some(Session::Server { host: "mc.test.org".into(), port: Some(25570) })
        );
    }

    #[test]
    fn a_world_after_a_server_is_the_world() {
        let log = "[x] Connecting to play.example.net, 25565\n[y] [Server thread/INFO]: Starting integrated minecraft server version 1.20.4\n";
        assert_eq!(last_session(log), Some(Session::World));
    }

    #[test]
    fn other_lines_that_mention_connecting_do_not_count() {
        let log = "[x] [modloader/INFO]: Connecting to database at localhost\n[y] Connecting to realms server\n";
        assert_eq!(last_session(log), None);
    }

    #[test]
    fn an_empty_session_leaves_nothing() {
        assert_eq!(last_session(""), None);
    }
}
