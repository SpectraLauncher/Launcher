mod commands;
mod discord;
mod error;
mod models;
mod paths;
mod store;

pub use error::{AppError, AppResult};

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

pub fn http() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("Spectra-Launcher/", env!("CARGO_PKG_VERSION")))
            .pool_max_idle_per_host(64)
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
            .expect("build http client")
    })
}

pub async fn blocking<T, F>(work: F) -> AppResult<T>
where
    F: FnOnce() -> AppResult<T> + Send + 'static,
    T: Send + 'static,
{
    match tauri::async_runtime::spawn_blocking(work).await {
        Ok(result) => result,
        Err(e) => Err(AppError::new("panic", format!("background task failed: {e}"))),
    }
}

#[derive(Default)]
pub struct AppState {
    pub running: Mutex<HashSet<String>>,
    pub pids: Mutex<HashMap<String, u32>>,
    pub adopted: Mutex<HashSet<String>>,
    pub stopping: Mutex<HashSet<String>>,
    /// Games in the sandbox, which end when the launcher does, and the Java each of them runs on.
    pub sandboxed: Mutex<HashMap<String, std::path::PathBuf>>,
    pub discord: Mutex<Option<discord_rich_presence::DiscordIpcClient>>,
    pub discord_playing: Mutex<HashMap<String, (String, String)>>,
    pub console: Mutex<HashMap<String, commands::launch::ConsoleBuffer>>,
    pub announce_cloud_sync: Mutex<bool>,
    pub pending_addon: Mutex<Option<String>>,
    pub pending_server: Mutex<Option<String>>,
    pub staged_addons: Mutex<HashMap<String, commands::addons::Staged>>,
    pub install_lock: tokio::sync::Mutex<()>,
    pub cloud_sync_lock: tokio::sync::Mutex<()>,
    pub pending_share: Mutex<Option<String>>,
    pub pending_launch: Mutex<Option<String>>,
}

#[cfg(desktop)]
fn handle_deep_link(app: &tauri::AppHandle, url: &str) {
    use tauri::{Emitter, Manager};

    if let Some(token) = commands::spectra::login_token_from_url(url) {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            commands::spectra::redeem_login(handle, token).await;
        });
        commands::window::show_main(app);
        return;
    }

    if let Some(slug) = commands::addons::slug_from_url(url) {
        commands::addons::open_from_link(app, slug);
        commands::window::show_main(app);
        return;
    }

    if let Some(slug) = commands::servers::slug_from_url(url) {
        commands::servers::open_from_link(app, slug);
        commands::window::show_main(app);
        return;
    }

    if let Some(id) = commands::launch::instance_id_from_url(url) {
        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(mut pending) = state.pending_launch.lock() {
                *pending = Some(id.clone());
            }
        }
        let _ = app.emit("launch://open", &id);
        commands::window::show_main(app);
        return;
    }

    let Some(code) = commands::share::code_from_url(url) else { return };
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut pending) = state.pending_share.lock() {
            *pending = Some(code.clone());
        }
    }
    let _ = app.emit("share://open", &code);
    commands::window::show_main(app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // WebKit's DMA-BUF renderer gives a blank window or a crash on NVIDIA's driver.
    // Set here because a launcher started from a `spectra://` link in the browser
    // gets none of the variables a terminal or a custom shortcut would pass.
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
            && std::path::Path::new("/sys/module/nvidia").exists()
        {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }

    // Before Tauri starts: the webview and the single-instance check open the new folder.
    let context = tauri::generate_context!();
    paths::move_webview_data(&context.config().identifier);

    let builder = tauri::Builder::default();

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
        commands::window::show_main(app);
    }));

    builder
        .manage(AppState::default())
        .plugin(tauri_plugin_deep_link::init())
        .setup(|app| {
            if let Err(e) = paths::ensure_base_dirs() {
                log::error!("failed to create data directories: {e}");
            }

            commands::jobs::recover();
            commands::addon_host::remember_app(app.handle());
            if let Err(e) = commands::addon_host::start_server() {
                log::error!("addon file server could not start: {e}");
            }

            {
                use tauri::Manager;
                let announce = commands::sync::resolve_cloud_announcement();
                if let Ok(mut flag) = app.state::<AppState>().announce_cloud_sync.lock() {
                    *flag = announce;
                }
            }

            commands::launch::reconcile_running(app.handle());
            commands::window::setup_main(app.handle());

            let debug_log = commands::settings::load().is_ok_and(|s| s.debug_log);
            app.handle().plugin(
                tauri_plugin_log::Builder::default()
                    .level(if debug_log {
                        log::LevelFilter::Debug
                    } else if cfg!(debug_assertions) {
                        log::LevelFilter::Info
                    } else {
                        log::LevelFilter::Warn
                    })
                    // A crash report carries this log, so it has to say what the launcher was doing.
                    .level_for(env!("CARGO_CRATE_NAME"), if debug_log { log::LevelFilter::Debug } else { log::LevelFilter::Info })
                    // A full log is thrown away and started again.
                    .max_file_size(1024 * 1024)
                    .targets([
                        tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                        tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Folder {
                            path: paths::logs_dir(),
                            file_name: Some("launcher".into()),
                        }),
                    ])
                    .build(),
            )?;
            std::thread::spawn(|| {
                commands::shared_files::tidy();
                commands::data_folder::finish();
            });
            if let Err(e) = tauri::Manager::asset_protocol_scope(app).allow_directory(paths::data_root(), true) {
                log::error!("pictures from the launcher folder cannot be shown: {e}");
            }
            log::info!("Spectra Launcher {} on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);

            #[cfg(desktop)]
            {
                let _ = app.handle().plugin(tauri_plugin_updater::Builder::new().build());
            }

            #[cfg(desktop)]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                // macOS takes the scheme from the app bundle, so there is nothing to register.
                #[cfg(not(target_os = "macos"))]
                {
                    if let Err(e) = app.deep_link().register_all() {
                        log::warn!("could not register the spectra:// link handler: {e}");
                    }
                }

                #[cfg(windows)]
                if let Ok(key) = windows_registry::CURRENT_USER.create("Software\\Classes\\spectra") {
                    let _ = key.set_string("", "URL:Spectra Launcher protocol");
                }

                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    for url in event.urls() {
                        handle_deep_link(&handle, url.as_str());
                    }
                });
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    for url in urls {
                        handle_deep_link(app.handle(), url.as_str());
                    }
                }
            }
            Ok(())
        })
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .invoke_handler(tauri::generate_handler![
            paths::get_launcher_paths,
            commands::addon_host::addon_call,
            commands::addon_host::addons_open_window,
            commands::addon_host::addon_origin,
            commands::addons::addons_available,
            commands::addons::addons_list,
            commands::addons::addons_catalog,
            commands::addons::addons_catalog_project,
            commands::addons::addons_stage_catalog,
            commands::addons::addons_stage_file,
            commands::addons::addons_stage_folder,
            commands::addons::addons_commit,
            commands::addons::addons_discard,
            commands::addons::addons_reload,
            commands::addons::addons_set_enabled,
            commands::addons::addons_uninstall,
            commands::addons::addons_open_folder,
            commands::addons::addons_check_updates,
            commands::addons::addons_check_revoked,
            commands::addons::take_pending_addon,
            commands::images::get_image_thumbnail,
            commands::settings::get_settings,
            commands::update::check_update,
            commands::settings::save_settings,
            commands::settings::get_system_memory_mb,
            commands::instances::list_instances,
            commands::instances::get_instance,
            commands::instances::create_instance,
            commands::instances::update_instance,
            commands::instances::set_instance_icon,
            commands::instances::set_instance_icon_data,
            commands::instances::list_custom_symbols,
            commands::instances::add_custom_symbol,
            commands::instances::delete_custom_symbol,
            commands::instances::create_desktop_shortcut,
            commands::launch::take_pending_launch,
            commands::instances::delete_instance,
            commands::instances::read_image_data_url,
            commands::instances::get_instance_icon_path,
            commands::instances::get_instance_path,
            commands::instances::open_instance_folder,
            commands::instances::open_instance_game_folder,
            commands::instances::reveal_in_explorer,
            commands::instances::open_external,
            commands::instances::copy_file,
            commands::instances::duplicate_instance,
            commands::content::list_screenshots,
            commands::content::list_worlds,
            commands::content::list_resource_packs,
            commands::content::list_data_packs,
            commands::content::list_shaders,
            commands::content::list_servers,
            commands::content::add_server,
            commands::content::delete_server,
            commands::content::delete_content,
            commands::content::set_content_enabled,
            commands::content::delete_world,
            commands::content::backup_world,
            commands::content::delete_screenshot,
            commands::content::list_log_files,
            commands::content::read_log_file,
            commands::content::upload_log_to_mclogs,
            commands::content::send_crash_report,
            commands::auth::auth_login,
            commands::auth::auth_login_offline,
            commands::auth::auth_get_login_url,
            commands::auth::auth_login_with_code,
            commands::auth::auth_refresh_active,
            commands::auth::list_accounts,
            commands::auth::set_active_account,
            commands::auth::remove_account,
            commands::launch::launch_instance,
            commands::launch::repair_instance,
            commands::launch::is_instance_running,
            commands::launch::read_console,
            commands::launch::clear_console,
            commands::launch::open_console_window,
            commands::configs::list_configs,
            commands::configs::read_config,
            commands::configs::write_config,
            commands::launch::running_instances,
            commands::sync::take_cloud_sync_announcement,
            commands::sync::mark_cloud_sync_announcement_seen,
            commands::sync::sync_get_state,
            commands::sync::sync_sources,
            commands::sync::sync_join_preview,
            commands::sync::sync_set_global,
            commands::sync::sync_set_instance,
            commands::sync::sync_list_packs,
            commands::sync::sync_set_pack_enabled,
            commands::sync::sync_remove_pack,
            commands::sync::sync_open_folder,
            commands::cloud_sync::cloud_sync_state,
            commands::cloud_sync::cloud_sync_backup_folder,
            commands::cloud_sync::cloud_sync_set_enabled,
            commands::cloud_sync::cloud_sync_tick,
            commands::cloud_sync::cloud_sync_resolve,
            commands::cloud_sync::cloud_sync_set_mod_file,
            commands::launch::stop_instance,
            commands::ping::ping_server,
            commands::friend_world::open_worlds,
            commands::friend_world::invite_to_world,
            commands::friend_world::stop_sharing_world,
            commands::friend_world::join_world,
            commands::servers::servers_search,
            commands::servers::servers_facets,
            commands::servers::servers_project,
            commands::servers::servers_played,
            commands::servers::server_instance,
            commands::servers::take_pending_server,
            commands::meta::get_minecraft_versions,
            commands::meta::get_loader_versions,
            commands::meta::get_loader_support,
            commands::java::detect_java_installations,
            commands::java::validate_java_path,
            commands::modrinth::modrinth_search,
            commands::modrinth::modrinth_versions,
            commands::modrinth::check_mod_updates,
            commands::modrinth::update_mods,
            commands::files::files_list,
            commands::files::files_read,
            commands::files::files_write,
            commands::files::files_create,
            commands::files::files_rename,
            commands::files::files_delete,
            commands::files::files_add,
            commands::content::save_edited_screenshot,
            commands::crash::explain_crash,
            commands::content::export_diagnostics,
            commands::storage::in_onedrive,
            commands::jobs::list_jobs,
            commands::jobs::control_job,
            commands::jobs::clear_jobs,
            commands::mod_lists::get_mod_lists,
            commands::mod_lists::save_mod_lists,
            commands::mod_lists::mods_that_need,
            commands::project_details::look_up_projects,
            commands::modrinth::match_local_mods,
            commands::modrinth::modrinth_match_file,
            commands::modrinth::modrinth_project,
            commands::modrinth::modrinth_categories,
            commands::modrinth::modrinth_install_with_deps,
            commands::modrinth::get_installed_content,
            commands::modrinth::get_removable_dependencies,
            commands::modrinth::check_conflicts,
            commands::modrinth::modrinth_install_modpack,
            commands::modgrade::modgrade_pack_decision,
            commands::modrinth::import_file,
            commands::modrinth::export_mrpack,
            commands::packwiz::export_packwiz,
            commands::server_pack::export_server_pack,
            commands::mod_sides::server_mods,
            commands::mod_sides::set_mod_side,
            commands::modrinth::check_modpack_update,
            commands::modrinth::update_modpack,
            commands::modrinth::list_modpack_versions,
            commands::spectra_content::spectra_content_search,
            commands::spectra_content::spectra_content_project,
            commands::spectra_content::spectra_content_categories,
            commands::spectra_content::spectra_content_versions,
            commands::spectra_content::spectra_content_install,
            commands::spectra_content::spectra_content_install_modpack,
            commands::curseforge::cf_enabled,
            commands::curseforge::curseforge_search,
            commands::curseforge::curseforge_versions,
            commands::curseforge::curseforge_project,
            commands::curseforge::curseforge_categories,
            commands::curseforge::curseforge_install_with_deps,
            commands::curseforge::curseforge_match_local,
            commands::curseforge::curseforge_match_file,
            commands::curseforge::curseforge_install_modpack,
            commands::curseforge::curseforge_import_modpack_file,
            commands::curseforge::export_curseforge,
            commands::curseforge::get_blocked_mods,
            commands::curseforge::resolve_blocked_mods,
            commands::curseforge::default_downloads_dir,
            commands::import::detect_external_instances,
            commands::import::import_external_instance,
            commands::import::list_dir,
            commands::import::export_instance,
            commands::import::import_dropped,
            commands::import::write_text_file,
            commands::share::share_preview,
            commands::share::share_instance,
            commands::share::import_share,
            commands::share::sync_share,
            commands::share::share_revision,
            commands::share::share_changes,
            commands::share::share_resolve,
            commands::snapshots::list_snapshots,
            commands::snapshots::create_snapshot,
            commands::snapshots::restore_snapshot,
            commands::snapshots::delete_snapshot,
            commands::share::take_pending_share,
            commands::settings::get_default_settings,
            commands::data_folder::check_data_folder,
            commands::data_folder::move_data_folder,
            commands::data_folder::cancel_data_move,
            commands::data_folder::use_data_folder,
            commands::storage::storage_usage,
            commands::storage::clean_storage,
            commands::storage::open_storage_folder,
            commands::storage::remove_java_runtime,
            commands::storage::get_system_info,
            commands::window::update_tray,
            commands::window::game_ends_with_launcher,
            commands::chat::chat_start,
            commands::chat::open_chat_window,
            commands::chat::take_chat_target,
            commands::content_window::open_content_window,
            commands::content_window::open_create_window,
            commands::content_window::open_server_pack_window,
            commands::content_window::take_create_code,
            commands::content_window::close_create_window,
            commands::content_window::content_window_config,
            commands::content_window::close_content_window,
            commands::content_window::content_installed,
            commands::spectra::spectra_login_url,
            commands::spectra::spectra_account_settings_url,
            commands::spectra::spectra_profile_url,
            commands::spectra::spectra_session,
            commands::spectra::spectra_logout,
            commands::spectra::spectra_api,
            commands::spectra::spectra_link_minecraft,
            commands::mods::list_mods,
            commands::mods::list_content,
            commands::mods::set_mod_enabled,
            commands::mods::delete_mod,
            commands::skins::list_skins,
            commands::skins::list_default_skins,
            commands::skins::save_skin,
            commands::skins::save_skin_png,
            commands::cosmetics::get_cosmetics,
            commands::cosmetics::set_cosmetics,
            commands::cosmetic_checkout::open_cosmetic_checkout,
            commands::cosmetic_checkout::close_cosmetic_checkout,
            commands::cosmetics::cosmetic_bundle,
            commands::cosmetics::cosmetic_render,
            commands::skins::set_skin_model,
            commands::skins::delete_skin,
            commands::skins::get_skin_path,
            commands::skins::get_skin_data_url,
            commands::skins::fetch_skin_data_url,
            commands::skins::open_skin_editor,
            commands::skins::get_player_skin,
            commands::skins::import_player_skin,
            commands::skins::apply_skin,
            commands::skins::get_player_capes,
            commands::skins::set_active_cape,
        ])
        .run(context)
        .expect("error while running tauri application");
}
