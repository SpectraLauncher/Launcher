use serde_json::{json, Value};
use tauri::Manager;
use tauri_plugin_updater::UpdaterExt;

use crate::error::{AppError, AppResult};

/// Where an Ultraviolet launcher looks for updates. The first address always holds
/// the newest version of all, beta or stable (see `release.yml`); the second is the
/// stable one, for when the first cannot be read.
const ULTRAVIOLET: [&str; 2] = [
    "https://github.com/SpectraLauncher/Launcher/releases/download/ultraviolet/latest.json",
    "https://github.com/SpectraLauncher/Launcher/releases/latest/download/latest.json",
];

/// The updater plugin's own `check`, on the channel picked in the settings: from
/// JavaScript the plugin only knows the address in `tauri.conf.json`.
#[tauri::command]
pub async fn check_update(webview: tauri::Webview) -> AppResult<Option<Value>> {
    let failed = |e: tauri_plugin_updater::Error| AppError::new("update", e.to_string());
    let mut updater = webview.updater_builder();
    if super::settings::get_settings().await.is_ok_and(|s| s.update_channel == "ultraviolet") {
        let endpoints = ULTRAVIOLET.iter().map(|url| url.parse().expect("a valid address")).collect();
        updater = updater.endpoints(endpoints).map_err(failed)?;
    }
    let Some(update) = updater.build().map_err(failed)?.check().await.map_err(failed)? else {
        return Ok(None);
    };
    Ok(Some(json!({
        "currentVersion": update.current_version,
        "version": update.version,
        "body": update.body,
        "rawJson": update.raw_json,
        "rid": webview.resources_table().add(update),
    })))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_beta_comes_after_the_last_stable_and_before_its_own() {
        let v = |s: &str| semver::Version::parse(s).unwrap();
        assert!(v("1.3.4") < v("1.4.0-1"));
        assert!(v("1.4.0-9") < v("1.4.0-10"));
        assert!(v("1.4.0-10") < v("1.4.0"));
    }

    #[test]
    fn the_channel_addresses_are_valid() {
        for url in super::ULTRAVIOLET {
            assert_eq!(url.parse::<tauri::Url>().unwrap().scheme(), "https");
        }
    }
}
