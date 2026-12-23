//! What the player decided about the mods of an instance: which ones stay at their version,
//! and in which groups the list shows them.

use serde::{Deserialize, Serialize};

use crate::commands::modrinth::{read_content_index, InstalledItem};
use crate::error::AppResult;
use crate::{paths, store};

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct ModLists {
    /// Project ids that updates leave alone.
    #[serde(default)]
    pub locked: Vec<String>,
    #[serde(default)]
    pub groups: Vec<ModGroup>,
    /// Which versions updates offer: `release`, `beta` (with releases), or all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
}

impl ModLists {
    /// The types of versions updates may offer; None when any will do.
    pub fn channels(&self) -> Option<&'static [&'static str]> {
        match self.channel.as_deref() {
            Some("release") => Some(&["release"]),
            Some("beta") => Some(&["release", "beta"]),
            _ => None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ModGroup {
    pub name: String,
    /// Project ids, or filenames of the player's own mods.
    pub mods: Vec<String>,
}

pub fn file(instance_id: &str) -> std::path::PathBuf {
    paths::instance_dir(instance_id).join("mod-lists.json")
}

pub fn read(instance_id: &str) -> ModLists {
    store::read_json(&file(instance_id)).ok().flatten().unwrap_or_default()
}

#[tauri::command]
pub async fn get_mod_lists(instance_id: String) -> AppResult<ModLists> {
    crate::blocking(move || Ok(read(&instance_id))).await
}

#[tauri::command]
pub async fn save_mod_lists(instance_id: String, lists: ModLists) -> AppResult<()> {
    crate::blocking(move || store::write_json(&file(&instance_id), &lists)).await
}

#[derive(Serialize)]
pub struct Dependent {
    name: String,
    filename: String,
}

/// The mods in use that will not work without these files.
#[tauri::command]
pub async fn mods_that_need(instance_id: String, filenames: Vec<String>) -> AppResult<Vec<Dependent>> {
    crate::blocking(move || Ok(dependents(&instance_id, &filenames))).await
}

fn dependents(instance_id: &str, filenames: &[String]) -> Vec<Dependent> {
    let dir = paths::instance_game_dir(instance_id).join("mods");
    let items = read_content_index(instance_id).items;
    let item = |filename: &str| items.iter().find(|item| item.filename == filename);
    let jars: Vec<(String, super::mods::JarNeeds)> = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|entry| {
        let filename = entry.file_name().to_string_lossy().into_owned();
        filename.ends_with(".jar").then(|| { let needs = super::mods::jar_needs(&entry.path()); (filename, needs) })
    }).collect();

    let removed = |filename: &String| filenames.contains(filename);
    let left: Vec<_> = jars.iter().filter(|(filename, _)| !removed(filename)).collect();
    // Another mod can bring the same one inside it.
    let gone: Vec<&String> = jars.iter().filter(|(filename, _)| removed(filename)).flat_map(|(_, jar)| &jar.gives)
        .filter(|id| !left.iter().any(|(_, jar)| jar.gives.contains(id))).collect();
    let gone_projects: Vec<&str> = filenames.iter().filter_map(|filename| item(filename)).map(|item: &InstalledItem| item.project_id.as_str()).collect();
    left.into_iter().filter(|(filename, jar)| {
        jar.needs.iter().any(|id| gone.contains(&id))
            || (jar.needs.is_empty() && item(filename).is_some_and(|item| item.dependencies.iter().any(|id| gone_projects.contains(&id.as_str()))))
    }).map(|(filename, jar)| Dependent {
        name: item(filename).map(|item| item.name.clone()).or_else(|| jar.name.clone()).unwrap_or_else(|| filename.clone()),
        filename: filename.clone(),
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_removed_library_names_the_mods_that_need_it() {
        let _lock = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-needs-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        let mods = paths::instance_game_dir("one").join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let jar = |name: &str, file: &str, body: &str| {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(mods.join(name)).unwrap());
            zip.start_file(file, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
            zip.finish().unwrap();
        };
        jar("lib.jar", "fabric.mod.json", r#"{"id":"lib","provides":["old-lib"],"depends":{"minecraft":"*"}}"#);
        jar("uses.jar", "fabric.mod.json", r#"{"id":"uses","name":"Uses","depends":{"old-lib":">=1","java":">=17"}}"#);
        jar("likes.jar", "fabric.mod.json", r#"{"id":"likes","recommends":{"lib":"*"}}"#);
        jar("off.jar.disabled", "fabric.mod.json", r#"{"id":"off","depends":{"lib":"*"}}"#);
        jar("forge.jar", "META-INF/mods.toml", "[[mods]]\nmodId=\"forgemod\"\n[[dependencies.forgemod]]\nmodId=\"lib\"\nmandatory=true\n[[dependencies.forgemod]]\nmodId=\"uses\"\nmandatory=false\n");
        let names = |files: &[&str]| {
            let mut names: Vec<String> = dependents("one", &files.iter().map(|f| f.to_string()).collect::<Vec<_>>()).into_iter().map(|d| d.filename).collect();
            names.sort();
            names
        };
        assert_eq!(names(&["lib.jar"]), ["forge.jar", "uses.jar"]);
        assert_eq!(names(&["lib.jar", "uses.jar"]), ["forge.jar"]);
        assert!(names(&["uses.jar"]).is_empty());
        std::env::remove_var("SPECTRA_DATA_DIR");
        std::fs::remove_dir_all(root).unwrap();
    }
}
