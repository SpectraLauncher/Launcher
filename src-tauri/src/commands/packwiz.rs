//! Exports an instance as a packwiz pack: every mod is a small text file saying where it comes
//! from, so a pack can live in git. https://packwiz.infra.link/reference/pack-format/

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::import::ExportFilter;
use super::modrinth::{self, ExportedFile, InstalledItem};
use super::project_details::{self, Details};
use crate::error::AppResult;
use crate::models::{Instance, Loader};
use crate::{paths, store};

#[tauri::command]
pub async fn export_packwiz(
    id: String,
    dest: String,
    version: Option<String>,
    author: Option<String>,
    exclude: Vec<String>,
    include: Vec<String>,
    optional_disabled: bool,
) -> AppResult<()> {
    let instance: Instance = store::read_json(&paths::instance_config_file(&id))?.ok_or("instance not found")?;
    let filter = ExportFilter::new(include, exclude);
    let files = modrinth::exported_files(&id, &filter, optional_disabled).await?;
    crate::blocking(move || {
        let items = modrinth::installed_items(&id);
        let known = project_details::read();
        let (metafiles, matched) = metafiles(&files, &items, &known);

        let zip_error = |e: zip::result::ZipError| e.to_string();
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&dest).map_err(|e| format!("create {dest}: {e}"))?);
        let mut index: BTreeMap<String, Value> = BTreeMap::new();
        modrinth::add_overrides(&mut zip, &paths::instance_game_dir(&id), "", "", &filter, &matched, optional_disabled, options,
            &mut |rel, bytes| { index.insert(rel.to_owned(), json!({ "file": rel, "hash": sha256(bytes) })); })?;
        let mut add = |name: &str, text: &str| -> AppResult<()> {
            zip.start_file(name, options).map_err(zip_error)?;
            Ok(zip.write_all(text.as_bytes())?)
        };
        for (path, text) in &metafiles {
            add(path, text)?;
            index.insert(path.clone(), json!({ "file": path, "hash": sha256(text.as_bytes()), "metafile": true }));
        }
        let index = toml(&json!({ "hash-format": "sha256", "files": index.into_values().collect::<Vec<_>>() }))?;
        add("index.toml", &index)?;
        add("pack.toml", &pack(&instance, version.as_deref(), author.as_deref(), &index)?)?;
        zip.finish().map_err(zip_error)?;
        Ok(())
    }).await
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn toml(value: &Value) -> AppResult<String> {
    toml::to_string(value).map_err(|e| e.to_string().into())
}

fn pack(instance: &Instance, version: Option<&str>, author: Option<&str>, index: &str) -> AppResult<String> {
    let given = |text: Option<&str>| text.map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned);
    let mut versions = json!({ "minecraft": instance.mc_version });
    if let Some((name, version)) = match &instance.loader {
        Loader::Vanilla => None,
        Loader::Fabric(v) => Some(("fabric", v)),
        Loader::Quilt(v) => Some(("quilt", v)),
        Loader::Forge(v) => Some(("forge", v)),
        Loader::NeoForge(v) => Some(("neoforge", v)),
    } {
        versions[name] = json!(version.strip_prefix(&format!("{}-", instance.mc_version)).unwrap_or(version));
    }
    toml(&json!({
        "name": instance.name,
        "author": given(author).unwrap_or_default(),
        "version": given(version).unwrap_or_else(|| "1.0.0".into()),
        "pack-format": "packwiz:1.1.0",
        "index": { "file": "index.toml", "hash-format": "sha256", "hash": sha256(index.as_bytes()) },
        "versions": versions,
    }))
}

/// The `.pw.toml` files, by path, and the files of the instance they stand for. What neither
/// Modrinth nor CurseForge has goes into the pack as it is.
fn metafiles(files: &[ExportedFile], items: &[InstalledItem], known: &HashMap<String, Details>) -> (Vec<(String, String)>, HashSet<String>) {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut matched = HashSet::new();
    for file in files {
        let Some((folder, name)) = file.rel.split_once('/') else { continue };
        let filename = name.strip_suffix(".disabled").unwrap_or(name);
        let item = items.iter().find(|item| item.filename == filename);
        let (download, update, key) = if let Some((version, found)) = &file.on_modrinth {
            let Some(sha512) = &found.hashes.sha512 else { continue };
            (json!({ "url": found.url, "hash-format": "sha512", "hash": sha512 }),
                json!({ "modrinth": { "mod-id": version.project_id, "version": version.id } }),
                project_details::key("modrinth", &version.project_id))
        } else if let Some((item, project, id)) = item.filter(|item| item.provider == "curseforge")
            .and_then(|item| Some((item, item.project_id.parse::<i64>().ok()?, item.version_id.parse::<i64>().ok()?))) {
            (json!({ "hash-format": "sha1", "hash": file.sha1, "mode": "metadata:curseforge" }),
                json!({ "curseforge": { "project-id": project, "file-id": id } }),
                project_details::key("curseforge", &item.project_id))
        } else {
            continue
        };
        let title = item.map_or_else(|| filename.rsplit_once('.').map_or(filename, |(stem, _)| stem), |item| item.name.as_str());
        let side = if folder == "mods" { known.get(&key).and_then(|details| details.env.as_deref()).unwrap_or("both") } else { "client" };
        let mut meta = json!({ "name": title, "filename": filename, "side": side, "download": download, "update": update });
        if file.disabled { meta["option"] = json!({ "optional": true, "default": false }); }
        let Ok(text) = toml(&meta) else { continue };

        let slug = slug(title);
        let path = (1..).map(|n| if n == 1 { format!("{folder}/{slug}.pw.toml") } else { format!("{folder}/{slug}-{n}.pw.toml") })
            .find(|path| !out.iter().any(|(taken, _)| taken == path)).unwrap_or_default();
        out.push((path, text));
        matched.insert(file.rel.clone());
    }
    (out, matched)
}

fn slug(title: &str) -> String {
    let words: String = title.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { ' ' }).collect();
    let slug = words.split_whitespace().collect::<Vec<_>>().join("-");
    if slug.is_empty() { "mod".into() } else { slug }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(rel: &str, on_modrinth: Option<&str>) -> ExportedFile {
        let on_modrinth = on_modrinth.map(|sha512| {
            let file = json!({ "url": "https://cdn.modrinth.com/data/AANobbMI/versions/v1/sodium%2B1.jar", "filename": "sodium+1.jar", "primary": true, "size": 1, "hashes": { "sha1": "a", "sha512": sha512 } });
            let version = json!({ "id": "v1", "project_id": "AANobbMI", "name": "", "version_number": "1", "version_type": "release", "loaders": [], "game_versions": [], "downloads": 0, "date_published": "", "files": [file] });
            (serde_json::from_value(version).unwrap(), serde_json::from_value(file).unwrap())
        });
        ExportedFile { rel: rel.into(), sha1: "abc".into(), disabled: rel.ends_with(".disabled"), on_modrinth }
    }

    #[test]
    fn every_mod_says_where_it_comes_from() {
        let item = |provider: &str, name: &str, filename: &str, project: &str, version: &str| InstalledItem {
            provider: provider.into(), name: name.into(), filename: filename.into(), project_id: project.into(), version_id: version.into(), ..Default::default()
        };
        let items = [item("modrinth", "Sodium", "sodium+1.jar", "AANobbMI", "v1"), item("curseforge", "Just Enough Items (JEI)", "jei.jar", "238222", "4712868"), item("curseforge", "JEI", "jei2.jar", "5", "6")];
        let known = HashMap::from([("modrinth:AANobbMI".to_owned(), Details { author: None, env: Some("client".into()) })]);
        let files = [file("mods/sodium+1.jar", Some("f00")), file("mods/jei.jar.disabled", None), file("mods/jei2.jar", None), file("mods/own.jar", None), file("shaderpacks/bsl.zip", Some("f00"))];
        let (metafiles, matched) = metafiles(&files, &items, &known);
        let paths: Vec<&str> = metafiles.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(paths, ["mods/sodium.pw.toml", "mods/just-enough-items-jei.pw.toml", "mods/jei.pw.toml", "shaderpacks/bsl.pw.toml"]);
        assert!(!matched.contains("mods/own.jar") && matched.contains("mods/jei.jar.disabled"));

        let read = |i: usize| toml::from_str::<toml::Value>(&metafiles[i].1).unwrap();
        let sodium = read(0);
        assert_eq!((sodium["side"].as_str(), sodium["download"]["hash-format"].as_str(), sodium["update"]["modrinth"]["mod-id"].as_str()), (Some("client"), Some("sha512"), Some("AANobbMI")));
        let jei = read(1);
        assert_eq!((jei["filename"].as_str(), jei["download"]["mode"].as_str(), jei["update"]["curseforge"]["file-id"].as_integer()), (Some("jei.jar"), Some("metadata:curseforge"), Some(4712868)));
        assert_eq!((jei["option"]["optional"].as_bool(), jei["side"].as_str()), (Some(true), Some("both")));
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn the_hashes_fit_the_files_in_the_pack() {
        let _lock = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-packwiz-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        let game = paths::instance_game_dir("one");
        std::fs::create_dir_all(game.join("config/deep")).unwrap();
        std::fs::write(game.join("config/deep/a.toml"), "x = 1").unwrap();
        store::write_json(&paths::instance_config_file("one"), &Instance { id: "one".into(), name: "One".into(), mc_version: "1.21.1".into(), loader: Loader::Vanilla, ..Default::default() }).unwrap();
        let dest = root.join("pack.zip");
        export_packwiz("one".into(), dest.to_string_lossy().into_owned(), None, None, vec![], vec![], false).await.unwrap();

        let mut zip = zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap();
        let mut read = |name: &str| {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut zip.by_name(name).unwrap(), &mut text).unwrap();
            text
        };
        let index = read("index.toml");
        assert_eq!(toml::from_str::<toml::Value>(&read("pack.toml")).unwrap()["index"]["hash"].as_str(), Some(sha256(index.as_bytes()).as_str()));
        let index: toml::Value = toml::from_str(&index).unwrap();
        let files = index["files"].as_array().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!((files[0]["file"].as_str(), files[0]["hash"].as_str()), (Some("config/deep/a.toml"), Some(sha256(read("config/deep/a.toml").as_bytes()).as_str())));
        drop(zip);
        std::env::remove_var("SPECTRA_DATA_DIR");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_pack_names_its_game_and_its_index() {
        let instance = Instance { name: "My \"pack\"".into(), mc_version: "1.20.1".into(), loader: Loader::Forge("1.20.1-47.2.0".into()), ..Default::default() };
        let pack: toml::Value = toml::from_str(&pack(&instance, Some(" "), Some("me"), "files").unwrap()).unwrap();
        assert_eq!((pack["name"].as_str(), pack["version"].as_str(), pack["author"].as_str()), (Some("My \"pack\""), Some("1.0.0"), Some("me")));
        assert_eq!((pack["versions"]["minecraft"].as_str(), pack["versions"]["forge"].as_str()), (Some("1.20.1"), Some("47.2.0")));
        assert_eq!(pack["index"]["hash"].as_str(), Some(sha256(b"files").as_str()));
    }
}
