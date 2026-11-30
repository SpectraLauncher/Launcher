use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::AppResult;
use crate::models::{Instance, Loader};
use crate::{paths, store};

/// Built from the Spectra-Cosmetics repository; carries the cosmetics below.
const MOD: &[u8] = include_bytes!("../../resources/spectra-cosmetics-fabric-1.21.1.jar");
const MOD_FILE: &str = "spectra-cosmetics-fabric-1.21.1.jar";
/// The versions and the loader that build of the mod declares.
const GAME_VERSIONS: &[&str] = &["1.21", "1.21.1"];
const MIN_LOADER: semver::Version = semver::Version::new(0, 16, 0);

/// What the mod brings, and the place it takes. One can be worn per place.
const KNOWN: &[(&str, &str)] = &[
    ("crystal_crown", "head"),
    ("moth_wings", "back"),
    ("fox_tail", "tail"),
    ("wisp", "companion"),
];

const CONFIG: &str = "spectra-cosmetics.json";
const ADD_MODS: &str = "-Dfabric.addMods=";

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

pub fn supported(instance: &Instance) -> bool {
    let Loader::Fabric(version) = &instance.loader else { return false };
    GAME_VERSIONS.contains(&instance.mc_version.as_str())
        && semver::Version::parse(version).is_ok_and(|v| v >= MIN_LOADER)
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
    let dir = paths::instance_game_dir(id).join("config");
    let file = dir.join(CONFIG);
    let existing = std::fs::read_to_string(&file).ok();
    let next = config_with(existing.as_deref(), worn);
    if existing.as_deref() != Some(next.as_str()) {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&file, next)?;
    }
    Ok(())
}

fn mod_jar() -> AppResult<PathBuf> {
    let path = paths::data_root().join("cosmetics").join(MOD_FILE);
    if std::fs::read(&path).ok().as_deref() != Some(MOD) {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, MOD)?;
    }
    Ok(path)
}

/// Adds the mod to one launch. Nothing worn, or a game it is not made for:
/// nothing is added and the instance stays as it is.
pub fn prepare_launch(instance: &Instance, java_args: &mut Vec<String>) -> AppResult<()> {
    let worn = worn();
    if worn.is_empty() || !supported(instance) {
        return Ok(());
    }
    let jar = mod_jar()?;
    write_config(&instance.id, &worn)?;
    add_mod(java_args, &jar.to_string_lossy());
    Ok(())
}

/// The player may already use the same switch; it takes a list.
fn add_mod(java_args: &mut Vec<String>, jar: &str) {
    let separator = if cfg!(windows) { ';' } else { ':' };
    match java_args.iter_mut().rev().find(|a| a.starts_with(ADD_MODS)) {
        Some(arg) => {
            arg.push(separator);
            arg.push_str(jar);
        }
        None => java_args.push(format!("{ADD_MODS}{jar}")),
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
        let worn = clean(&worn);
        store::write_json(&wardrobe_file(), &Wardrobe { worn: worn.clone() })?;
        // A running game reads the file again by itself.
        for instance in supported_instances() {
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
    }

    #[test]
    fn only_games_the_mod_is_made_for() {
        assert!(supported(&instance(Loader::Fabric("0.16.14".into()), "1.21.1")));
        assert!(supported(&instance(Loader::Fabric("0.17.0".into()), "1.21")));
        assert!(!supported(&instance(Loader::Fabric("0.15.11".into()), "1.21.1")));
        assert!(!supported(&instance(Loader::Fabric("0.16.14".into()), "1.21.4")));
        assert!(!supported(&instance(Loader::Quilt("0.26.0".into()), "1.21.1")));
        assert!(!supported(&instance(Loader::Vanilla, "1.21.1")));
        assert!(!supported(&instance(Loader::Fabric("latest".into()), "1.21.1")));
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
    fn joins_a_switch_the_player_already_uses() {
        let separator = if cfg!(windows) { ";" } else { ":" };
        let mut args = ids(&["-Xmx4G", "-Dfabric.addMods=/a.jar"]);
        add_mod(&mut args, "/c d.jar");
        assert_eq!(args, vec!["-Xmx4G".to_string(), format!("-Dfabric.addMods=/a.jar{separator}/c d.jar")]);

        let mut none = ids(&["-Xmx4G"]);
        add_mod(&mut none, "/c.jar");
        assert_eq!(none, ids(&["-Xmx4G", "-Dfabric.addMods=/c.jar"]));
    }

    #[test]
    fn the_bundled_mod_is_a_jar_with_every_cosmetic() {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(MOD)).unwrap();
        assert!(zip.by_name("fabric.mod.json").is_ok());
        for (id, _) in KNOWN {
            assert!(zip.by_name(&format!("cosmetics/{id}/geometry.json")).is_ok(), "{id}");
        }
    }
}
