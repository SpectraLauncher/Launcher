use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::error::AppResult;
use crate::models::{Account, AccountKind, Instance, Loader, Settings};
use crate::{paths, store};

struct BundledMod {
    minecraft: &'static str,
    minimum_loader: &'static str,
    vanilla_loader: &'static str,
    file: &'static str,
    bytes: &'static [u8],
}

// Generated and verified by Spectra-Cosmetics/tools/bundle.py. The source
// matrix and the actual bundled jars must agree before a version is enabled.
include!("../../resources/cosmetics/bundled.rs");
include!("../../resources/cosmetics/forge-bundled.rs");
include!("../../resources/cosmetics/neoforge-bundled.rs");

/// What the mod brings, and the place it takes. One can be worn per place.
const KNOWN: &[(&str, &str)] = &[
    ("crystal_crown", "head"),
    ("moth_wings", "back"),
    ("fox_tail", "tail"),
    ("wisp", "companion"),
    ("stardust_aura", "particles"),
    ("stardust_trail", "particles"),
];

const CONFIG: &str = "spectra-cosmetics.json";
const ADD_MODS: &str = "-Dfabric.addMods=";
const QUILT_ADD_MODS: &str = "-Dloader.addMods=";
static CONFIG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Default, Serialize, Deserialize)]
struct Wardrobe {
    #[serde(default)]
    worn: Vec<String>,
}

fn wardrobe_file() -> PathBuf {
    paths::data_root().join("cosmetics.json")
}

fn worn() -> Vec<String> {
    store::read_json::<Wardrobe>(&wardrobe_file())
        .ok()
        .flatten()
        .map(|w| clean(&w.worn))
        .unwrap_or_default()
}

fn slot_of(id: &str) -> Option<&'static str> {
    KNOWN.iter().find(|(known, _)| *known == id).map(|(_, slot)| *slot)
}

/// Known cosmetics only, the first one for each place.
fn clean(ids: &[String]) -> Vec<String> {
    let mut taken = Vec::new();
    ids.iter()
        .filter(|id| match slot_of(id) {
            Some(slot) if !taken.contains(&slot) => {
                taken.push(slot);
                true
            }
            _ => false,
        })
        .cloned()
        .collect()
}

fn bundled_mod(instance: &Instance) -> Option<&'static BundledMod> {
    if let Loader::NeoForge(version) = &instance.loader {
        let artifact = NEOFORGE_BUNDLED_MODS.iter().find(|m| m.minecraft == instance.mc_version)?;
        return forge_version_at_least(version, artifact.minimum_loader, &instance.mc_version).then_some(artifact);
    }
    if let Loader::Forge(version) = &instance.loader {
        let artifact = FORGE_BUNDLED_MODS.iter().find(|m| m.minecraft == instance.mc_version)?;
        return forge_version_at_least(version, artifact.minimum_loader, &instance.mc_version).then_some(artifact);
    }
    let artifact = BUNDLED_MODS.iter().find(|m| m.minecraft == instance.mc_version)?;
    let compatible = match &instance.loader {
        Loader::Vanilla => true,
        Loader::Fabric(version) => semver::Version::parse(version).is_ok_and(|v| {
            semver::Version::parse(artifact.minimum_loader).is_ok_and(|minimum| v >= minimum)
        }),
        // Quilt's compatibility layer supports Fabric mods. Keep its own
        // version check separate from the Fabric Loader version requirement.
        Loader::Quilt(version) => {
            !instance.mc_version.starts_with("26.")
                && !super::legacy_fabric::GAMES.contains(&instance.mc_version.as_str())
                && semver::Version::parse(version).is_ok_and(|v| v >= semver::Version::new(0, 29, 2))
        }
        _ => false,
    };
    compatible.then_some(artifact)
}

fn forge_version_at_least(version: &str, minimum: &str, minecraft: &str) -> bool {
    let parse = |version: &str| -> Option<Vec<u64>> {
        let version = version.strip_prefix(&format!("{minecraft}-")).unwrap_or(version);
        version.split('-').next()?.split('.').map(str::parse).collect::<Result<Vec<_>, _>>().ok()
    };
    match (parse(version), parse(minimum)) {
        (Some(version), Some(minimum)) => version >= minimum,
        _ => false,
    }
}

pub fn supported(instance: &Instance) -> bool {
    bundled_mod(instance).is_some()
}

pub fn is_enabled(instance: &Instance, settings: &Settings) -> bool {
    settings.cosmetics_enabled && instance.cosmetics_enabled.unwrap_or(true)
}

/// The mod's settings with this choice in them. Cosmetics of the player's own
/// making, and anything else in the file, stay.
fn config_with(existing: Option<&str>, worn: &[String]) -> String {
    let mut config = existing
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({ "everyone": false }));
    let own = config["wear"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|id| slot_of(id).is_none())
        .map(str::to_string);
    let wear: Vec<String> = worn.iter().cloned().chain(own).collect();
    config["wear"] = json!(wear);
    serde_json::to_string_pretty(&config).unwrap_or_default()
}

fn write_config(id: &str, worn: &[String]) -> AppResult<()> {
    let _guard = CONFIG_LOCK.lock().map_err(|_| "wardrobe configuration is busy")?;
    let dir = paths::instance_game_dir(id).join("config");
    let file = dir.join(CONFIG);
    let existing = std::fs::read_to_string(&file).ok();
    let next = config_with(existing.as_deref(), worn);
    if existing.as_deref() != Some(next.as_str()) {
        std::fs::create_dir_all(&dir)?;
        let value: Value = serde_json::from_str(&next)?;
        store::write_json(&file, &value)?;
    }
    Ok(())
}

fn mod_jar(artifact: &BundledMod) -> AppResult<PathBuf> {
    // Keep an older game's open jar intact when the launcher updates its mod.
    let digest = format!("{:x}", Sha256::digest(artifact.bytes));
    let path = paths::data_root().join("cosmetics").join(digest).join(artifact.file);
    if std::fs::read(&path).ok().as_deref() != Some(artifact.bytes) {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Concurrent launches can share this cache. Publish a complete jar in
        // one rename so another game never opens a partially written archive.
        let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        std::fs::write(&temporary, artifact.bytes)?;
        if let Err(error) = std::fs::rename(&temporary, &path) {
            let _ = std::fs::remove_file(&temporary);
            return Err(error.into());
        }
    }
    Ok(path)
}

/// A player wearing nothing still needs the renderer for everyone else's outfit.
pub fn prepare_launch(instance: &Instance, java_args: &mut Vec<String>, enabled: bool) -> AppResult<Loader> {
    prepare_launch_in(instance, java_args, enabled, &paths::instance_game_dir(&instance.id),
        &paths::instance_dir(&instance.id).join("cosmetics-mod.json"))
}

fn prepare_launch_in(instance: &Instance, java_args: &mut Vec<String>, enabled: bool,
    game: &std::path::Path, marker: &std::path::Path) -> AppResult<Loader> {
    let artifact = if enabled { bundled_mod(instance) } else { None };
    let forge = matches!(&instance.loader, Loader::Forge(_) | Loader::NeoForge(_));
    let bytes = if forge { artifact.map(|m| m.bytes) } else { None };
    super::cosmetics_managed::update(game, marker, bytes)?;
    if !enabled {
        let config = game.join("config").join(CONFIG);
        if config.exists() {
            if let Err(error) = update_connection(&config, None) {
                log::warn!("could not clear the disabled cosmetics connection: {}", error.message);
            }
        }
    }
    let Some(artifact) = artifact else { return Ok(instance.loader.clone()) };
    let worn = worn();
    write_config(&instance.id, &worn)?;
    java_args.push("-Dspectra.cosmetics.launcher=true".into());
    if forge { return Ok(instance.loader.clone()); }
    let jar = mod_jar(artifact)?;
    let switch = if matches!(&instance.loader, Loader::Quilt(_)) { QUILT_ADD_MODS } else { ADD_MODS };
    add_mod(java_args, switch, &jar.to_string_lossy());
    Ok(effective_loader(&instance.loader, artifact))
}

pub async fn connect(instance: &Instance, account: &Account, enabled: bool) {
    if !enabled || !supported(instance) { return; }
    let file = paths::instance_game_dir(&instance.id).join("config").join(CONFIG);
    // Drop the previous account's scoped session before trying a new account.
    let clear = file.clone();
    let _ = crate::blocking(move || update_connection(&clear, None)).await;
    if !matches!(account.kind, AccountKind::Microsoft) { return; }
    let mut request = crate::http().post(format!("{}/api/cosmetics/session", super::spectra::SITE))
        .header("origin", super::spectra::ORIGIN)
        .timeout(std::time::Duration::from_secs(12))
        .json(&json!({"minecraftToken": account.access_token, "wear": worn()}));
    if let Some(token) = super::spectra::stored_token() { request = request.bearer_auth(token); }
    let result = async {
        let response = request.send().await.map_err(|_| "connection failed")?;
        if !response.status().is_success() { return Err("service unavailable"); }
        let value: Value = response.json().await.map_err(|_| "invalid response")?;
        let expected = account.uuid.replace('-', "").to_ascii_lowercase();
        let uuid = value["uuid"].as_str().ok_or("missing player UUID")?.replace('-', "").to_ascii_lowercase();
        let token = value["token"].as_str().filter(|t| t.len() == 43 && t.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'))
            .ok_or("invalid scoped session")?;
        if uuid != expected { return Err("different Minecraft profile"); }
        Ok(json!({"endpoint": format!("{}/api/cosmetics", super::spectra::SITE), "token": token}))
    }.await;
    match result {
        Ok(network) => {
            if let Err(error) = crate::blocking(move || update_connection(&file, Some(network))).await {
                log::warn!("could not save the cosmetics connection: {}", error.message);
            }
        }
        Err(reason) => log::warn!("cosmetics stay local for this launch: {reason}"),
    }
}

fn update_connection(file: &std::path::Path, network: Option<Value>) -> AppResult<()> {
    let _guard = CONFIG_LOCK.lock().map_err(|_| "wardrobe configuration is busy")?;
    let mut value: Value = serde_json::from_slice(&std::fs::read(file)?)?;
    let object = value.as_object_mut().ok_or("invalid wardrobe configuration")?;
    match network { Some(network) => { object.insert("network".into(), network); }, None => { object.remove("network"); } }
    store::write_json(file, &value)
}

// This is only a launch-time choice. The saved instance remains Vanilla.
fn effective_loader(loader: &Loader, artifact: &BundledMod) -> Loader {
    match loader {
        Loader::Vanilla => Loader::Fabric(artifact.vanilla_loader.into()),
        _ => loader.clone(),
    }
}

/// The player may already use the same switch; it takes a list.
fn add_mod(java_args: &mut Vec<String>, switch: &str, jar: &str) {
    let separator = if cfg!(windows) { ';' } else { ':' };
    match java_args.iter_mut().rev().find(|a| a.starts_with(switch)) {
        Some(arg) => {
            if !arg[switch.len()..].split(separator).any(|path| path == jar) {
                if arg.len() > switch.len() {
                    arg.push(separator);
                }
                arg.push_str(jar);
            }
        }
        None => java_args.push(format!("{switch}{jar}")),
    }
}

fn supported_instances() -> Vec<Instance> {
    let mut list: Vec<Instance> = std::fs::read_dir(paths::instances_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            store::read_json::<Instance>(&paths::instance_config_file(&id)).ok().flatten()
        })
        .filter(supported)
        .collect();
    list.sort_by(|a, b| b.last_played.cmp(&a.last_played));
    list
}

#[derive(Serialize)]
pub struct WorksIn {
    pub id: String,
    pub name: String,
}

#[derive(Serialize)]
pub struct CosmeticsState {
    pub worn: Vec<String>,
    /// The instances that show them.
    pub instances: Vec<WorksIn>,
}

#[tauri::command]
pub async fn get_cosmetics() -> AppResult<CosmeticsState> {
    crate::blocking(|| {
        Ok(CosmeticsState {
            worn: worn(),
            instances: supported_instances().into_iter().map(|i| WorksIn { id: i.id, name: i.name }).collect(),
        })
    })
    .await
}

#[tauri::command]
pub async fn set_cosmetics(worn: Vec<String>) -> AppResult<Vec<String>> {
    crate::blocking(move || {
        let settings = super::settings::load()?;
        let worn = clean(&worn);
        store::write_json(&wardrobe_file(), &Wardrobe { worn: worn.clone() })?;
        // A running game reads the file again by itself.
        for instance in supported_instances() {
            if !is_enabled(&instance, &settings) { continue; }
            if paths::instance_game_dir(&instance.id).join("config").join(CONFIG).exists() {
                if let Err(e) = write_config(&instance.id, &worn) {
                    log::warn!("could not update the cosmetics of {}: {}", instance.id, e.message);
                }
            }
        }
        Ok(worn)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_and_new_settings_enable_cosmetics_by_default() {
        let defaults = Settings::default();
        let saved: Settings = serde_json::from_value(json!({})).unwrap();
        let old_instance = instance(Loader::Vanilla, "1.21.1");
        assert!(defaults.cosmetics_enabled && saved.cosmetics_enabled);
        assert!(is_enabled(&old_instance, &saved));
        assert!(is_enabled(&Instance::default(), &defaults));
        for global in [true, false] {
            for individual in [None, Some(true), Some(false)] {
                let mut settings = Settings::default();
                settings.cosmetics_enabled = global;
                let mut current = old_instance.clone();
                current.cosmetics_enabled = individual;
                assert_eq!(is_enabled(&current, &settings), global && individual.unwrap_or(true));
                let restored: Instance = serde_json::from_value(serde_json::to_value(&current).unwrap()).unwrap();
                assert_eq!(restored.cosmetics_enabled, individual);
            }
        }
    }

    #[test]
    fn opting_out_keeps_the_saved_loader_args_outfit_and_user_mods() {
        for loader in [Loader::Vanilla, Loader::Fabric("0.19.3".into()), Loader::Quilt("0.29.2".into()),
            Loader::Forge("52.1.0".into()), Loader::NeoForge("21.1.268".into())] {
            let root = std::env::temp_dir().join(format!("spectra-cosmetics-opt-out-{}", uuid::Uuid::new_v4()));
            let game = root.join("game");
            let marker = root.join("owned.json");
            super::super::cosmetics_managed::update(&game, &marker, Some(b"previous launcher mod")).unwrap();
            std::fs::write(game.join("mods/user.jar"), b"user mod").unwrap();
            std::fs::create_dir_all(game.join("config")).unwrap();
            let config = game.join("config").join(CONFIG);
            std::fs::write(&config, r#"{"wear":["fox_tail"],"everyone":false,"network":{"token":"old"}}"#).unwrap();
            let current = instance(loader.clone(), "1.21.1");
            let mut args = vec!["-Xmx4G".into(), "-Dfabric.addMods=user-mod.jar".into()];
            let before = args.clone();
            assert_eq!(prepare_launch_in(&current, &mut args, false, &game, &marker).unwrap(), loader);
            assert_eq!(args, before);
            assert!(!game.join("mods").join(super::super::cosmetics_managed::FILE).exists());
            assert!(!marker.exists());
            assert_eq!(std::fs::read(game.join("mods/user.jar")).unwrap(), b"user mod");
            let value: Value = serde_json::from_slice(&std::fs::read(&config).unwrap()).unwrap();
            assert!(value.get("network").is_none());
            assert_eq!(value["wear"], json!(["fox_tail"]));
            std::fs::remove_file(game.join("mods/user.jar")).unwrap();
            std::fs::remove_file(config).unwrap();
            std::fs::remove_dir(game.join("mods")).unwrap();
            std::fs::remove_dir(game.join("config")).unwrap();
            std::fs::remove_dir(game).unwrap();
            std::fs::remove_dir(root).unwrap();
        }
    }

    #[test]
    fn opting_out_never_removes_an_unowned_mod_or_ignores_a_cleanup_failure() {
        let root = std::env::temp_dir().join(format!("spectra-cosmetics-unowned-{}", uuid::Uuid::new_v4()));
        let game = root.join("game");
        std::fs::create_dir_all(game.join("mods")).unwrap();
        let file = game.join("mods").join(super::super::cosmetics_managed::FILE);
        std::fs::write(&file, b"user replacement").unwrap();
        let mut args = Vec::new();
        assert!(prepare_launch_in(&instance(Loader::Forge("52.1.0".into()), "1.21.1"), &mut args,
            false, &game, &root.join("owned.json")).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"user replacement");
        assert!(args.is_empty());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(game.join("mods")).unwrap();
        std::fs::remove_dir(game).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    fn assert_cosmetic_assets<R: std::io::Read + std::io::Seek>(jar: &mut zip::ZipArchive<R>) {
        assert!(jar.by_name("cosmetics/wisp/particle.json").is_err(), "Wisp must not add an implicit particle effect");
        for (id, slot) in KNOWN {
            let files = if *slot == "particles" { ["particle.json", "particle.png"] } else { ["geometry.json", "texture.png"] };
            for file in files { assert!(jar.by_name(&format!("cosmetics/{id}/{file}")).is_ok(), "{id}/{file}"); }
            if *slot == "particles" {
                let effect: Value = serde_json::from_reader(jar.by_name(&format!("cosmetics/{id}/particle.json")).unwrap()).unwrap();
                assert_eq!(effect["format_version"], "1.10.0");
                assert!(effect["particle_effect"]["components"]["minecraft:particle_appearance_billboard"].is_object());
            }
        }
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn instance(loader: Loader, mc: &str) -> Instance {
        let mut instance: Instance = serde_json::from_value(json!({
            "id": "i", "name": "i", "mc_version": mc, "loader": { "type": "vanilla" }, "created_at": ""
        }))
        .unwrap();
        instance.loader = loader;
        instance
    }

    #[test]
    fn one_known_cosmetic_per_place() {
        assert_eq!(clean(&ids(&["wisp", "fox_tail", "wisp", "nope", "../x"])), ids(&["wisp", "fox_tail"]));
        assert!(clean(&[]).is_empty());
        assert_eq!(clean(&ids(&["crystal_crown", "stardust_aura", "stardust_trail", "wisp"])), ids(&["crystal_crown", "stardust_aura", "wisp"]));
        assert_eq!(clean(&ids(&["stardust_trail", "stardust_aura"])), ids(&["stardust_trail"]));
    }

    #[test]
    fn forge_build_numbers_are_compared_without_semver_or_minecraft_suffixes() {
        assert!(forge_version_at_least("1.8.9-11.15.1.2318-1.8.9", "11.15.1.2318-1.8.9", "1.8.9"));
        assert!(forge_version_at_least("47.4.29", "47.4.9", "1.20.1"));
        assert!(!forge_version_at_least("47.4.2", "47.4.29", "1.20.1"));
        assert!(!forge_version_at_least("latest", "47.4.29", "1.20.1"));
    }

    #[test]
    fn only_games_the_mod_is_made_for() {
        assert!(supported(&instance(Loader::Fabric("0.16.14".into()), "1.21.1")));
        assert!(supported(&instance(Loader::Fabric("0.17.0".into()), "1.21")));
        assert!(!supported(&instance(Loader::Fabric("0.15.11".into()), "1.21.1")));
        assert!(supported(&instance(Loader::Fabric("0.18.4".into()), "1.21.4")));
        assert!(!supported(&instance(Loader::Quilt("0.26.0".into()), "1.21.1")));
        assert!(supported(&instance(Loader::Quilt("0.29.2".into()), "1.21.1")));
        assert!(supported(&instance(Loader::Vanilla, "1.21.1")));
        assert!(!supported(&instance(Loader::Fabric("latest".into()), "1.21.1")));
        assert!(!supported(&instance(Loader::Fabric("0.19.3".into()), "1.21.12")));
        assert!(!supported(&instance(Loader::Forge("47.1.43".into()), "1.20.1")));
        assert!(!supported(&instance(Loader::NeoForge("21.1.95".into()), "1.21.1")));
        assert!(!supported(&instance(Loader::Fabric("0.18.4".into()), "26.2")));
        assert!(supported(&instance(Loader::Fabric("0.19.3".into()), "26.2")));
        assert!(!supported(&instance(Loader::Quilt("0.29.2".into()), "26.2")));
        for mc in ["1.8.9", "1.12.2", "1.16.5", "1.17", "1.17.1"] {
            assert!(supported(&instance(Loader::Vanilla, mc)), "Vanilla {mc}");
            assert!(supported(&instance(Loader::Fabric("0.18.4".into()), mc)), "Fabric {mc}");
        }
        for mc in ["1.8.9", "1.12.2"] {
            assert!(!supported(&instance(Loader::Quilt("0.29.2".into()), mc)));
        }
        for mc in ["1.16.5", "1.17", "1.17.1"] {
            assert!(supported(&instance(Loader::Quilt("0.29.2".into()), mc)));
        }
    }

    #[test]
    fn every_version_selects_its_own_artifact_and_vanilla_loader() {
        let mut versions = std::collections::HashSet::new();
        for artifact in BUNDLED_MODS {
            assert!(versions.insert(artifact.minecraft), "duplicate game version");
            let vanilla = instance(Loader::Vanilla, artifact.minecraft);
            assert_eq!(bundled_mod(&vanilla).unwrap().file, artifact.file);
            assert_eq!(effective_loader(&Loader::Vanilla, artifact), Loader::Fabric(artifact.vanilla_loader.into()));
            assert_eq!(vanilla.loader, Loader::Vanilla);
            let fabric = Loader::Fabric(artifact.vanilla_loader.into());
            assert_eq!(effective_loader(&fabric, artifact), fabric);
        }
    }

    #[test]
    fn keeps_what_the_player_put_in_the_file() {
        let old = r#"{ "wear": ["my_hat", "wisp"], "everyone": true, "note": 1 }"#;
        let new: Value = serde_json::from_str(&config_with(Some(old), &ids(&["fox_tail"]))).unwrap();
        assert_eq!(new, json!({ "wear": ["fox_tail", "my_hat"], "everyone": true, "note": 1 }));

        for broken in [None, Some("{ oops"), Some("[]")] {
            let fresh: Value = serde_json::from_str(&config_with(broken, &ids(&["wisp"]))).unwrap();
            assert_eq!(fresh, json!({ "wear": ["wisp"], "everyone": false }));
        }
    }

    #[test]
    fn account_switch_removes_only_the_scoped_cosmetics_connection() {
        let directory = std::env::temp_dir().join(format!("spectra-wardrobe-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("spectra-cosmetics.json");
        store::write_json(&file, &json!({"wear":["wisp"], "everyone":false, "note":"keep"})).unwrap();
        let network = json!({"endpoint":"https://usespectra.app/api/cosmetics", "token":"a".repeat(43)});
        update_connection(&file, Some(network.clone())).unwrap();
        let configured: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(configured["network"], network);
        update_connection(&file, None).unwrap();
        let cleared: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(cleared, json!({"wear":["wisp"], "everyone":false, "note":"keep"}));
        std::fs::remove_file(file).unwrap(); std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn joins_a_switch_the_player_already_uses() {
        let separator = if cfg!(windows) { ";" } else { ":" };
        let mut args = ids(&["-Xmx4G", "-Dfabric.addMods=/a.jar"]);
        add_mod(&mut args, ADD_MODS, "/c d.jar");
        assert_eq!(args, vec!["-Xmx4G".to_string(), format!("-Dfabric.addMods=/a.jar{separator}/c d.jar")]);

        let mut none = ids(&["-Xmx4G"]);
        add_mod(&mut none, ADD_MODS, "/c.jar");
        assert_eq!(none, ids(&["-Xmx4G", "-Dfabric.addMods=/c.jar"]));

        add_mod(&mut none, ADD_MODS, "/c.jar");
        assert_eq!(none, ids(&["-Xmx4G", "-Dfabric.addMods=/c.jar"]));

        let mut quilt = ids(&["-Dfabric.addMods=/unrelated.jar", "-Dloader.addMods="]);
        add_mod(&mut quilt, QUILT_ADD_MODS, "/quilt mod.jar");
        assert_eq!(quilt, ids(&["-Dfabric.addMods=/unrelated.jar", "-Dloader.addMods=/quilt mod.jar"]));
    }

    #[test]
    fn every_bundled_mod_declares_the_exact_game_and_contains_all_cosmetics() {
        for artifact in BUNDLED_MODS {
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(artifact.bytes)).unwrap();
            let metadata: Value = serde_json::from_reader(zip.by_name("fabric.mod.json").unwrap()).unwrap();
            assert_eq!(metadata["id"], "spectra_cosmetics");
            assert_eq!(metadata["environment"], "client");
            assert_eq!(metadata["depends"]["minecraft"], artifact.minecraft);
            assert_eq!(metadata["depends"]["fabricloader"], format!(">={}", artifact.minimum_loader));
            assert!(!zip.file_names().any(|name| name.contains("SelfTest") || name.contains("TestPlatform")));
            assert_cosmetic_assets(&mut zip);
        }
    }

    #[test]
    fn forge_selects_its_own_exact_game_artifact_and_requires_the_verified_loader() {
        assert_eq!(FORGE_BUNDLED_MODS.len(), 19);
        let mut versions = std::collections::HashSet::new();
        for artifact in FORGE_BUNDLED_MODS {
            assert!(versions.insert(artifact.minecraft));
            let loader = Loader::Forge(artifact.minimum_loader.into());
            let game = instance(loader.clone(), artifact.minecraft);
            assert_eq!(bundled_mod(&game).unwrap().file, artifact.file);
            assert_eq!(effective_loader(&loader, artifact), loader);
            assert!(!supported(&instance(Loader::Forge("0.0.0".into()), artifact.minecraft)));
        }
        assert!(!supported(&instance(Loader::Forge("37.1.1".into()), "1.17")));
        assert!(!supported(&instance(Loader::Forge("latest".into()), "1.20.1")));
    }

    #[test]
    fn every_forge_jar_is_client_only_and_contains_release_assets_and_pack_metadata() {
        use std::io::Read;
        for artifact in FORGE_BUNDLED_MODS {
            let mut jar = zip::ZipArchive::new(std::io::Cursor::new(artifact.bytes)).unwrap();
            assert!(!jar.file_names().any(|name| name.contains("SelfTest") || name.contains("TestPlatform") || name == "fabric.mod.json"));
            let pack: Value = serde_json::from_reader(jar.by_name("pack.mcmeta").unwrap()).unwrap();
            assert!(pack["pack"]["pack_format"].is_number() || (!pack["pack"]["min_format"].is_null() && !pack["pack"]["max_format"].is_null()));
            if ["1.8.9", "1.12.2"].contains(&artifact.minecraft) {
                let info: Value = serde_json::from_reader(jar.by_name("mcmod.info").unwrap()).unwrap();
                assert_eq!(info[0]["mcversion"], artifact.minecraft);
                assert_eq!(info[0]["clientSideOnly"], true);
                assert!(!jar.file_names().any(|name| name.ends_with(".mixins.json")));
            } else {
                let mut text = String::new(); jar.by_name("META-INF/mods.toml").unwrap().read_to_string(&mut text).unwrap();
                let info: toml::Value = toml::from_str(&text).unwrap();
                assert_eq!(info["clientSideOnly"].as_bool(), Some(true));
                assert_eq!(info["mods"][0]["displayTest"].as_str(), Some("IGNORE_ALL_VERSION"));
                let dependencies = info["dependencies"]["spectra_cosmetics"].as_array().unwrap();
                assert!(dependencies.iter().any(|d| d["modId"].as_str() == Some("minecraft") && d["versionRange"].as_str() == Some(format!("[{}]", artifact.minecraft).as_str())));
                let mixins: Value = serde_json::from_reader(jar.by_name("spectra_cosmetics.mixins.json").unwrap()).unwrap();
                assert_eq!(mixins["minVersion"], "0.8.4");
                assert_eq!(mixins["required"], true);
            }
            assert_cosmetic_assets(&mut jar);
        }
    }

    #[test]
    fn neoforge_selects_a_verified_exact_game_without_changing_the_loader() {
        assert_eq!(NEOFORGE_BUNDLED_MODS.len(), 13);
        let mut versions = std::collections::HashSet::new();
        for artifact in NEOFORGE_BUNDLED_MODS {
            assert!(versions.insert(artifact.minecraft));
            let loader = Loader::NeoForge(artifact.minimum_loader.into());
            let game = instance(loader.clone(), artifact.minecraft);
            assert_eq!(bundled_mod(&game).unwrap().file, artifact.file);
            assert_eq!(effective_loader(&loader, artifact), loader);
            assert!(!supported(&instance(Loader::NeoForge("0.0.0".into()), artifact.minecraft)));
        }
        for mc in ["1.8.9", "1.12.2", "1.16.5", "1.17", "1.17.1", "1.18.2", "1.19.2"] {
            assert!(!supported(&instance(Loader::NeoForge("21.1.268".into()), mc)));
        }
    }

    #[test]
    fn neoforge_release_jars_register_client_injections_and_exact_minecraft_dependencies() {
        use std::io::Read;
        for artifact in NEOFORGE_BUNDLED_MODS {
            let mut jar = zip::ZipArchive::new(std::io::Cursor::new(artifact.bytes)).unwrap();
            assert!(!jar.file_names().any(|name| name.contains("SelfTest") || name.contains("TestPlatform") || name == "fabric.mod.json"));
            let metadata_path = if ["1.20.1", "1.20.4"].contains(&artifact.minecraft) { "META-INF/mods.toml" } else { "META-INF/neoforge.mods.toml" };
            let mut text = String::new(); jar.by_name(metadata_path).unwrap().read_to_string(&mut text).unwrap();
            let info: toml::Value = toml::from_str(&text).unwrap();
            assert_eq!(info["mods"][0]["modId"].as_str(), Some("spectra_cosmetics"));
            assert!(info["dependencies"]["spectra_cosmetics"].as_array().unwrap().iter()
                .any(|d| d["modId"].as_str() == Some("minecraft") && d["versionRange"].as_str() == Some(format!("[{}]", artifact.minecraft).as_str())));
            let mixins: Value = serde_json::from_reader(jar.by_name("spectra_cosmetics.mixins.json").unwrap()).unwrap();
            assert_eq!(mixins["required"], true);
            assert!(mixins["client"].as_array().is_some_and(|classes| classes.len() >= 2));
            assert!(jar.by_name("pack.mcmeta").is_ok());
            assert_cosmetic_assets(&mut jar);
        }
    }
}
