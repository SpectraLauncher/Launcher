use std::path::Path;
use std::time::SystemTime;

use lyceris::auth::AuthMethod;
use lyceris::minecraft::config::{Config, ConfigBuilder, Memory, Profile};
use lyceris::minecraft::emitter::{Emitter, Event};
use lyceris::minecraft::loader::{
    fabric::Fabric, Loader as LyLoader,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter as _, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::commands::auth::account_for_launch;
use crate::commands::{game, instances, java, jobs, sandbox, shared_files};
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

/// What the game has printed since it was started.
pub(super) fn console_text(state: &AppState, id: &str) -> String {
    state.console.lock().ok().and_then(|console| console.get(id).map(|b| b.since(0).lines.join("\n"))).unwrap_or_default()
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
pub(super) struct CrashInfo {
    instance_id: String,
    pub(super) code: Option<i32>,
    pub(super) crash_report_rel: Option<String>,
}

/// Older launchers kept version files in the game's own folder, next to links to the shared
/// assets and libraries. The game must not reach them, so they go once the links are found.
/// The files themselves are installed again outside the instance.
fn drop_old_game_files(id: &str) {
    let game_dir = paths::instance_game_dir(id);
    let is_link = |name: &str| game_dir.join(name).symlink_metadata().is_ok_and(|m| m.is_symlink());
    if !is_link("libraries") && !is_link("assets") { return; }
    for name in ["versions", "natives", ".forge"] {
        let dir = game_dir.join(name);
        if dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            if let Err(e) = std::fs::remove_dir_all(&dir) {
                log::warn!("removing old {name} of instance {id}: {e}");
            }
        }
    }
    for name in ["assets", "libraries"].into_iter().filter(|name| is_link(name)) {
        let link = game_dir.join(name);
        // Windows removes a link to a folder as a folder; neither call follows it.
        if let Err(e) = std::fs::remove_file(&link).or_else(|_| std::fs::remove_dir(&link)) {
            log::warn!("removing the {name} link of instance {id}: {e}");
        }
    }
}

pub(super) fn to_lyceris_loader(loader: &Loader, mc: &str) -> Option<Box<dyn LyLoader>> {
    match loader {
        Loader::Vanilla => None,
        Loader::Fabric(v) if super::legacy_fabric::GAMES.contains(&mc) => Some(Box::new(super::legacy_fabric::LegacyFabric(v.clone()))),
        Loader::Fabric(v) => Some(Fabric(v.clone()).into()),
        Loader::Quilt(v) => Some(Box::new(super::quilt_compat::NamedQuilt(v.clone()))),
        Loader::Forge(v) => Some(Box::new(super::forge_compat::CompatibleForge(v.strip_prefix(&format!("{mc}-")).unwrap_or(v).to_string()))),
        Loader::NeoForge(v) => Some(Box::new(super::neo_compat::CompatibleNeoForge(v.clone()))),
    }
}

fn print_to_console(app: &AppHandle, id: &str, line: String) {
    super::friend_world::watch(app, id, &line);
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut console) = state.console.lock() {
            console.entry(id.to_string()).or_default().push(line);
        }
    }
}

/// Version files, libraries, assets and Java are shared; only `minecraft/` belongs to the instance.
pub(super) fn game_config(id: &str, mc_version: &str, auth: AuthMethod, memory_mb: u64) -> ConfigBuilder<()> {
    ConfigBuilder::new(paths::data_root(), mc_version.to_string(), auth)
        .profile(Profile::new("minecraft".into(), paths::instance_dir(id)))
        .memory(Memory::Megabyte(memory_mb))
        .runtime_dir(paths::runtimes_dir())
        .client(crate::http().clone())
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
    let counter = jobs::file_counter();
    emitter
        .on(
            Event::MultipleDownloadProgress,
            move |(_, current, total, _): (String, u64, u64, String)| {
                counter(current, total);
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

    emitter
}

#[tauri::command]
pub async fn launch_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    quick_play: Option<QuickPlay>,
    without_sandbox: Option<bool>,
    account: Option<String>,
) -> AppResult<()> {
    super::data_folder::check_idle()?;
    {
        let mut running = state.running.lock().map_err(|e| e.to_string())?;
        if !running.insert(id.clone()) {
            return Err(AppError::busy("instance is already running"));
        }
    }

    if let Some(game) = read_lock(&id) {
        if is_game_alive(game) {
            if let Ok(mut pids) = state.pids.lock() {
                pids.insert(id.clone(), game.pid);
            }
            if let Ok(mut adopted) = state.adopted.lock() {
                adopted.insert(id.clone());
            }
            return Err(AppError::busy("instance is already running"));
        }
        remove_lock(&id);
    }

    let result = launch_inner(&app, &id, quick_play, without_sandbox == Some(true), account).await;
    if let Err(e) = &result {
        // The player may still start it without the sandbox, to play in the same world.
        if e.code != "sandbox" { super::friend_world::leave(&id); }
        if let Ok(mut running) = state.running.lock() {
            running.remove(&id);
        }
    }
    result
}

async fn prepare_game<T: LyLoader>(config: &Config<T>, app: &AppHandle, id: &str) -> AppResult<game::Game> {
    let own = id.to_string();
    crate::blocking(move || shared_files::separate(&own)).await?;
    let emitter = build_emitter(app, id).await;
    let state = app.state::<AppState>();
    let _install_guard = state.install_lock.lock().await;
    // This game is in the set too.
    let in_use = state.running.lock().is_ok_and(|running| running.len() > 1);
    game::install(config, Some(&emitter), in_use).await?;
    game::command(config).await
}

async fn launch_inner(app: &AppHandle, id: &str, quick_play: Option<QuickPlay>, without_sandbox: bool, account: Option<String>) -> AppResult<()> {
    let instance: Instance =
        store::read_json(&paths::instance_config_file(id))?.ok_or("instance not found")?;
    let _ = instances::touch_last_played(id);
    let settings = load_settings()?;
    let account = account_for_launch(account.as_deref().or(instance.account_uuid.as_deref())).await?;
    let cosmetics_account = account.clone();
    let cosmetics_enabled = crate::commands::cosmetics::is_enabled(&instance, &settings);

    let protection = instance.sandbox.as_ref().unwrap_or(&settings.sandbox);
    let session = if protection.enabled && !without_sandbox { Some(sandbox::Session::new(&account)?) } else { None };

    let auth = match account.kind {
        AccountKind::Offline => AuthMethod::Offline {
            username: account.username,
            uuid: Some(account.uuid),
        },
        AccountKind::Microsoft => AuthMethod::Microsoft {
            username: account.username,
            xuid: account.xuid,
            uuid: account.uuid,
            access_token: session.as_ref().map_or(account.access_token, sandbox::Session::token),
            refresh_token: String::new(),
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
    let (pre_launch, wrapper, post_exit) = if instance.override_hooks {
        (instance.pre_launch.clone(), instance.wrapper.clone(), instance.post_exit.clone())
    } else {
        (settings.default_pre_launch.clone(), settings.default_wrapper.clone(), settings.default_post_exit.clone())
    };
    let environment = if instance.override_env { &instance.env_vars } else { &settings.default_env_vars };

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
            game_args.extend(join_args(&instance.mc_version, host, port));
        }
        None => {}
    }

    if let Some(cmd) = pre_launch.as_deref().filter(|s| !s.trim().is_empty()) {
        run_hook(cmd, true);
    }

    drop_old_game_files(id);
    if let Err(e) = crate::commands::sync::pull(id, &instance.mc_version) {
        log::warn!("could not apply synced options to {id}: {e}");
    }
    if restore_window.is_some_and(|w| w.fullscreen.is_some()) {
        crate::commands::game_window::start_windowed(id);
    }
    let builder = game_config(id, &instance.mc_version, auth, memory_mb)
        .custom_java_args(java_args)
        .custom_args(game_args);

    let app_state = app.state::<AppState>();

    let mut game = jobs::run(app, "game", &instance.name, Some(id), async {
        match to_lyceris_loader(&launch_loader, &instance.mc_version) {
            None => prepare_game(&builder.build(), app, id).await,
            Some(loader) => prepare_game(&builder.loader(loader).build(), app, id).await,
        }
    }).await?;
    game.wrapper = split_command(wrapper.as_deref().unwrap_or_default());
    // The system refuses to start a program with any other name.
    game.environment = environment.iter().map(|var| (var.key.trim().to_string(), var.value.clone()))
        .filter(|(key, value)| !key.is_empty() && !key.contains(['=', '\0']) && !value.contains('\0')).collect();
    match chosen_java(&instance, &settings, game.java_major).await? {
        ChosenJava::Launchers => {}
        ChosenJava::Players(major, home) => {
            game.java = java::java_in(&home);
            game.java_home = home;
            game.java_major = major;
        }
        ChosenJava::DoesNotFit(why) => print_to_console(app, id, format!("[Spectra] The default Java is not used: {why}")),
    }
    game.jvm_args.extend(java4shell_guard(game.java_major));
    log::info!("starting {id}: Minecraft {}, loader {:?}, {} (Java {}), protection: {}, wrapper: {}",
        instance.mc_version, instance.loader, game.java.display(), game.java_major, session.is_some(), !game.wrapper.is_empty());
    crate::commands::cosmetics::connect(&instance, &cosmetics_account, cosmetics_enabled).await;
    let (app_console, id_console) = (app.clone(), id.to_string());
    let output = move |line| print_to_console(&app_console, &id_console, line);
    let game_start = SystemTime::now();
    let mut child = match session {
        Some(session) => {
            print_to_console(app, id, "[Spectra] Starting in the sandbox".into());
            let java_home = game.java_home.clone();
            let child = sandbox::start(game, session, protection, output).await?;
            if let Ok(mut sandboxed) = app_state.sandboxed.lock() { sandboxed.insert(id.to_string(), java_home); }
            child
        }
        None => game.start(output).await?,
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

    if let Some(pid) = child.child.id() {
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
    tauri::async_runtime::spawn(async move {
        let status = child.wait().await.ok();
        let code = status.and_then(|status| status.code());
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
            if let Ok(mut sandboxed) = state.sandboxed.lock() {
                sandboxed.remove(&id_bg);
            }
            if discord_rpc {
                if let Ok(mut map) = state.discord_playing.lock() {
                    map.remove(&id_bg);
                }
                crate::discord::update_presence(&state);
            }
        }
        super::friend_world::game_ended(&app_bg, &id_bg);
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

        log::info!("{id_bg} ended after {} s with code {code:?}{}", started.elapsed().as_secs(), if stopped_by_user { ", stopped by the player" } else { "" });
        print_to_console(&app_bg, &id_bg, format!("[Spectra] The game ended after {} s, {}", started.elapsed().as_secs(),
            code.map_or("stopped by the system".into(), |code| format!("exit code {code}"))));
        if !stopped_by_user {
            // The system can end a game without any code, for example when memory runs out.
            report_crash(&app_bg, &id_bg, code, status.is_some_and(|status| !status.success()), game_start);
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

#[derive(Debug, PartialEq)]
enum ChosenJava {
    Launchers,
    Players(u32, std::path::PathBuf),
    DoesNotFit(String),
}

/// CVE-2026-114938: a Java older than the November 2026 fixes can run code sent by a server.
/// Last on the list, so no other option turns the broken part back on.
fn java4shell_guard(major: u32) -> Option<String> {
    (major >= 17).then(|| "-XX:-UseBASE64Intrinsics".into())
}

/// The Java picked for an instance is used as it is. The default one serves only the games
/// made for its version, because no single Java starts every Minecraft.
async fn chosen_java(instance: &Instance, settings: &crate::models::Settings, needed: u32) -> AppResult<ChosenJava> {
    let set = |path: &Option<String>| path.as_deref().map(str::trim).filter(|path| !path.is_empty()).map(std::path::PathBuf::from);
    if let Some(path) = set(&instance.java_path).filter(|_| instance.override_java) {
        let shown = path.display().to_string();
        return match crate::blocking(move || java::version_and_home(&path)).await {
            Ok((major, home)) => Ok(ChosenJava::Players(major, home)),
            Err(e) => Err(AppError::invalid(format!("the Java chosen for this instance does not start ({shown}): {}", e.message))),
        };
    }
    let Some(path) = set(&settings.default_java_path) else { return Ok(ChosenJava::Launchers) };
    Ok(match crate::blocking(move || java::version_and_home(&path)).await {
        Ok((major, home)) if major == needed => ChosenJava::Players(major, home),
        Ok((major, _)) => ChosenJava::DoesNotFit(format!("it is Java {major} and this game needs Java {needed}")),
        Err(e) => ChosenJava::DoesNotFit(e.message),
    })
}

/// Splits a command into words. Quotes keep spaces together, and a backslash is an ordinary
/// character, as in Windows paths.
fn split_command(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for c in command.chars() {
        match c {
            '"' | '\'' if quote.is_none() => { quote = Some(c); word.get_or_insert_default(); }
            c if quote == Some(c) => quote = None,
            c if quote.is_none() && c.is_whitespace() => words.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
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

    drop_old_game_files(&id);
    let builder = game_config(&id, &instance.mc_version, auth, memory_mb);
    let emitter = build_emitter(&app, &id).await;

    let state = app.state::<AppState>();
    let _install_guard = state.install_lock.lock().await;
    let result = match to_lyceris_loader(&instance.loader, &instance.mc_version) {
        None => game::repair(&builder.build(), Some(&emitter)).await,
        Some(loader) => game::repair(&builder.loader(loader).build(), Some(&emitter)).await,
    };
    let _ = app.emit("mc://exited", ExitInfo { instance_id: id, code: Some(0) });
    result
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

/// The newest report written since then: Minecraft's own or, when Java itself fell, the one Java leaves.
fn find_crash_report(game: &Path, since: SystemTime) -> Option<(SystemTime, String)> {
    let newest = |dir: &str, is_report: fn(&str) -> bool| {
        std::fs::read_dir(game.join(dir)).into_iter().flatten().flatten().filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let written = entry.metadata().ok().filter(|m| m.is_file())?.modified().ok()?;
            (is_report(&name) && written >= since).then(|| (written, format!("{dir}{name}")))
        }).max()
    };
    newest("crash-reports/", |name| name.ends_with(".txt") || name.ends_with(".log"))
        .or_else(|| newest("", |name| name.starts_with("hs_err_pid") && name.ends_with(".log")))
}

/// Forge and NeoForge show their own screen when mods cannot be loaded, and closing it ends the
/// game with code 0. This is what they write while it is open.
const BROKEN_MODS: &str = "to a broken mod state";

/// A mod or a wrapper can end with code 0 too although the game fell. The report it left says so,
/// unless the player went on playing after it or the game was only slow to close.
fn fell_quietly(game: &Path, written: SystemTime, report: &str) -> bool {
    let at_the_end = written.elapsed().unwrap_or_default() < std::time::Duration::from_secs(60);
    at_the_end && !std::fs::read(game.join(report)).is_ok_and(|text| String::from_utf8_lossy(&text).contains("Watchdog (Client shutdown"))
}

/// What the game printed, kept where the other logs are. A game that falls before Minecraft
/// starts leaves nothing else.
pub(super) const CONSOLE_LOG: &str = "logs/spectra-console.log";

pub(super) fn crash_info(id: &str, code: Option<i32>, failed: bool, since: SystemTime, console: &str) -> Option<CrashInfo> {
    let game = paths::instance_game_dir(id);
    let report = find_crash_report(&game, since);
    if !failed && !console.contains(BROKEN_MODS) && !report.as_ref().is_some_and(|(written, rel)| fell_quietly(&game, *written, rel)) { return None; }
    let rel = report.map(|(_, rel)| rel).or_else(|| {
        if console.is_empty() { return None; }
        let saved = std::fs::create_dir_all(game.join("logs")).and_then(|()| std::fs::write(game.join(CONSOLE_LOG), console));
        if let Err(e) = &saved { log::warn!("could not save the output of {id}: {e}"); }
        saved.is_ok().then(|| CONSOLE_LOG.into())
    });
    Some(CrashInfo { instance_id: id.into(), code: code.filter(|code| *code != 0), crash_report_rel: rel })
}

fn report_crash(app: &AppHandle, id: &str, code: Option<i32>, failed: bool, since: SystemTime) {
    let console = console_text(&app.state::<AppState>(), id);
    if let Some(crash) = crash_info(id, code, failed, since, &console) {
        let _ = app.emit_to("main", "mc://crashed", crash);
    }
}

/// The process and when it started: a system gives the same number to another program later.
#[derive(Debug, Clone, Copy, PartialEq)]
struct GameProcess {
    pid: u32,
    /// Missing in locks written by launchers before 1.4.
    started: Option<u64>,
}

fn write_lock(id: &str, pid: u32) {
    let started = process_start(pid).map(|(_, started)| format!(" {started}")).unwrap_or_default();
    let _ = std::fs::write(paths::instance_lock_file(id), format!("{pid}{started}"));
}

fn read_lock(id: &str) -> Option<GameProcess> {
    let text = std::fs::read_to_string(paths::instance_lock_file(id)).ok()?;
    let mut parts = text.split_whitespace();
    Some(GameProcess { pid: parts.next()?.parse().ok()?, started: parts.next().and_then(|s| s.parse().ok()) })
}

fn remove_lock(id: &str) {
    let _ = std::fs::remove_file(paths::instance_lock_file(id));
}

fn process_start(pid: u32) -> Option<(String, u64)> {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let pid = Pid::from_u32(pid);
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    sys.process(pid).map(|p| (p.name().to_string_lossy().to_lowercase(), p.start_time()))
}

fn is_game_alive(game: GameProcess) -> bool {
    process_start(game.pid).is_some_and(|(name, now)| match game.started {
        // Linux derives this from the boot time, which can move by a second.
        Some(then) => now.abs_diff(then) <= 2,
        None => name.contains("java"),
    })
}

pub fn reconcile_running(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(entries) = std::fs::read_dir(paths::instances_dir()) else { return };
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().into_owned();
        let Some(game) = read_lock(&id) else { continue };
        if is_game_alive(game) {
            if let Ok(mut running) = state.running.lock() {
                running.insert(id.clone());
            }
            if let Ok(mut pids) = state.pids.lock() {
                pids.insert(id.clone(), game.pid);
            }
            if let Ok(mut adopted) = state.adopted.lock() {
                adopted.insert(id.clone());
            }
            spawn_adopted_watcher(app.clone(), id, game);
        } else {
            remove_lock(&id);
        }
    }
}

fn spawn_adopted_watcher(app: AppHandle, id: String, game: GameProcess) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
            if !is_game_alive(game) {
                if let Some(state) = app.try_state::<AppState>() {
                    if let Ok(mut r) = state.running.lock() { r.remove(&id); }
                    if let Ok(mut p) = state.pids.lock()    { p.remove(&id); }
                    if let Ok(mut a) = state.adopted.lock() { a.remove(&id); }
                    if let Ok(mut map) = state.discord_playing.lock() { map.remove(&id); }
                    crate::discord::update_presence(&state);
                }
                crate::commands::window::game_ended(&app);
                remove_lock(&id);
                // Only a report can tell how a game ended that another run of the launcher started.
                if let Some(started) = game.started {
                    report_crash(&app, &id, None, false, SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(started));
                }
                let _ = app.emit("mc://exited", ExitInfo { instance_id: id, code: None });
                break;
            }
        }
    });
}

/// A process and everything it started, so a wrapper command still leads to the game.
pub(super) fn family(root: u32) -> Vec<u32> {
    use sysinfo::{ProcessesToUpdate, System};
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    let mut found = vec![root];
    let mut grew = true;
    while grew {
        grew = false;
        for (pid, process) in system.processes() {
            let pid = pid.as_u32();
            if !found.contains(&pid) && process.parent().is_some_and(|parent| found.contains(&parent.as_u32())) {
                found.push(pid);
                grew = true;
            }
        }
    }
    found
}

pub(super) fn kill_process_tree(pid: u32, force: bool) -> AppResult<()> {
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
        let targets = if pgid > 0 && pgid != own {
            vec![format!("-{pgid}")]
        } else {
            // With a wrapper, the game is a child of what we started.
            family(pid).iter().map(u32::to_string).collect()
        };
        std::process::Command::new("kill")
            .arg(sig)
            .args(&targets)
            .status()
            .map(|_| ())
            .map_err(|e| AppError::new("io", format!("kill: {e}")))
    }
}

/// Minecraft before 1.20 takes the address of a server in two older arguments.
pub(super) fn join_args(version: &str, host: String, port: Option<u16>) -> Vec<String> {
    let mut parts = version.split(['.', '-']).map(|part| part.parse::<u32>().unwrap_or(0));
    let old = parts.next() == Some(1) && parts.next().is_some_and(|minor| minor < 20);
    if old {
        return vec!["--server".into(), host, "--port".into(), port.unwrap_or(25565).to_string()];
    }
    let address = match port {
        Some(port) if port != 25565 => format!("{host}:{port}"),
        _ => host,
    };
    vec!["--quickPlayMultiplayer".into(), address]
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
    use super::{instance_id_from_url, join_args};

    #[test]
    fn old_versions_get_the_older_arguments() {
        let host = || "play.example.com".to_string();
        assert_eq!(join_args("1.21.4", host(), None), ["--quickPlayMultiplayer", "play.example.com"]);
        assert_eq!(join_args("1.20", host(), Some(25570)), ["--quickPlayMultiplayer", "play.example.com:25570"]);
        assert_eq!(join_args("26.1", host(), Some(25565)), ["--quickPlayMultiplayer", "play.example.com"]);
        assert_eq!(join_args("1.8.9", host(), None), ["--server", "play.example.com", "--port", "25565"]);
        assert_eq!(join_args("1.19.4", host(), Some(25570)), ["--server", "play.example.com", "--port", "25570"]);
    }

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
mod old_layout_tests {
    use super::drop_old_game_files;
    use crate::paths;
    use std::{fs, path::Path};

    fn link(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().unwrap().status.success());
    }

    #[test]
    fn old_version_files_leave_the_game_folder_and_shared_ones_stay() {
        let _guard = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);

        fs::create_dir_all(paths::shared_libraries_dir()).unwrap();
        fs::write(paths::shared_libraries_dir().join("l.jar"), "lib").unwrap();
        fs::create_dir_all(paths::shared_assets_dir()).unwrap();
        fs::write(paths::shared_assets_dir().join("a.bin"), "one").unwrap();

        let old = paths::instance_game_dir("old");
        for dir in ["versions/1.21.1", "natives/1.21.1", ".forge/profiles", "mods"] {
            fs::create_dir_all(old.join(dir)).unwrap();
            fs::write(old.join(dir).join("file"), "x").unwrap();
        }
        link(&paths::shared_libraries_dir(), &old.join("libraries"));
        link(&paths::shared_assets_dir(), &old.join("assets"));
        drop_old_game_files("old");

        for gone in ["versions", "natives", ".forge", "libraries", "assets"] {
            assert!(old.join(gone).symlink_metadata().is_err(), "{gone} stayed");
        }
        assert!(old.join("mods/file").is_file());
        assert_eq!(fs::read_to_string(paths::shared_libraries_dir().join("l.jar")).unwrap(), "lib");
        assert_eq!(fs::read_to_string(paths::shared_assets_dir().join("a.bin")).unwrap(), "one");

        // A mod's own folders with these names are not ours to delete.
        fs::create_dir_all(old.join("versions")).unwrap();
        fs::create_dir_all(old.join("assets")).unwrap();
        drop_old_game_files("old");
        assert!(old.join("versions").is_dir() && old.join("assets").is_dir());

        fs::remove_dir_all(&root).unwrap();
        std::env::remove_var("SPECTRA_DATA_DIR");
    }
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    #[test]
    fn a_lock_only_matches_the_process_that_wrote_it() {
        let pid = std::process::id();
        let (_, started) = process_start(pid).unwrap();
        assert!(is_game_alive(GameProcess { pid, started: Some(started) }));
        assert!(!is_game_alive(GameProcess { pid, started: Some(started - 60) }), "a reused number is another program");
        assert!(!is_game_alive(GameProcess { pid, started: None }), "an old lock still needs a Java process");
    }

    #[test]
    fn locks_of_older_launchers_are_still_read() {
        let _guard = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        std::fs::create_dir_all(paths::instance_dir("a")).unwrap();
        std::fs::write(paths::instance_lock_file("a"), "1234").unwrap();
        assert_eq!(read_lock("a"), Some(GameProcess { pid: 1234, started: None }));
        write_lock("a", std::process::id());
        assert!(is_game_alive(read_lock("a").unwrap()));
        std::fs::remove_dir_all(&root).unwrap();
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

#[cfg(test)]
mod start_option_tests {
    use super::*;
    use crate::models::Settings;

    #[test]
    fn java_from_17_up_gets_the_java4shell_guard() {
        assert_eq!([8, 16, 17, 21, 25].map(|major| java4shell_guard(major).is_some()), [false, false, true, true, true]);
    }

    #[test]
    fn a_wrapper_is_split_into_words() {
        assert_eq!(split_command("  gamescope -f  -- "), ["gamescope", "-f", "--"]);
        assert_eq!(split_command(r#""C:\Program Files\Tool\run.exe" --name='my game' "" "#), [r"C:\Program Files\Tool\run.exe", "--name=my game", ""]);
        assert!(split_command("  ").is_empty());
    }

    #[tokio::test]
    async fn the_default_java_serves_only_games_made_for_it() {
        let java = if cfg!(windows) { "java.exe" } else { "java" };
        let Some(path) = std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|dir| dir.join(java)).find(|java| java.is_file())) else { return };
        let (major, home) = java::version_and_home(&path).unwrap();
        assert!(java::java_in(&home).is_file());

        let mut instance = Instance::default();
        let mut settings = Settings::default();
        assert_eq!(chosen_java(&instance, &settings, major).await.unwrap(), ChosenJava::Launchers);
        settings.default_java_path = Some(path.display().to_string());
        assert_eq!(chosen_java(&instance, &settings, major).await.unwrap(), ChosenJava::Players(major, home.clone()));
        assert!(matches!(chosen_java(&instance, &settings, major + 1).await.unwrap(), ChosenJava::DoesNotFit(_)));

        instance.java_path = settings.default_java_path.take();
        assert_eq!(chosen_java(&instance, &settings, major + 1).await.unwrap(), ChosenJava::Launchers, "the switch is off");
        instance.override_java = true;
        assert_eq!(chosen_java(&instance, &settings, major + 1).await.unwrap(), ChosenJava::Players(major, home));
        instance.java_path = Some("nowhere/java".into());
        assert!(chosen_java(&instance, &settings, major).await.is_err());
    }
}
