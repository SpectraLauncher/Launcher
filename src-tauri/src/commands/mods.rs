use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use serde::Serialize;

use crate::commands::modrinth::{self, InstalledItem};
use crate::paths;
use crate::error::AppResult;

type Jar = zip::ZipArchive<std::fs::File>;

#[derive(Default)]
struct JarMeta {
    name: Option<String>,
    version: Option<String>,
    /// First a path inside the jar, then the picture taken out of it.
    icon: Option<String>,
    author: Option<String>,
}

fn read_local_mod_meta(jar_path: &Path) -> JarMeta {
    let Ok(file) = std::fs::File::open(jar_path) else { return JarMeta::default() };
    let Ok(mut zip) = zip::ZipArchive::new(file) else { return JarMeta::default() };

    let mut meta = meta_fields(&mut zip);
    meta.icon = meta.icon.and_then(|p| read_zip_image(&mut zip, &p));
    meta
}

/// The first name of "One, Two" or ["One", { "name": "Two" }].
fn first_author<'a>(text: Option<&'a str>, list: Option<&'a str>) -> Option<String> {
    let name = text.and_then(|all| all.split(',').next()).or(list)?.trim();
    (!name.is_empty() && !name.contains("${")).then(|| name.to_owned())
}

fn read_entry_string(zip: &mut Jar, name: &str) -> Option<String> {
    let mut f = zip.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

fn icon_from_json(v: Option<&serde_json::Value>) -> Option<String> {
    match v {
        Some(serde_json::Value::String(s)) => Some(s.clone()),
        Some(serde_json::Value::Object(map)) => map
            .iter()
            .max_by_key(|(k, _)| k.parse::<u32>().unwrap_or(0))
            .and_then(|(_, val)| val.as_str())
            .map(String::from),
        _ => None,
    }
}

fn clean_version(v: Option<&str>) -> Option<String> {
    v.filter(|s| !s.contains("${") && !s.is_empty()).map(String::from)
}

fn meta_fields(zip: &mut Jar) -> JarMeta {
    fabric_meta(zip)
        .or_else(|| quilt_meta(zip))
        .or_else(|| toml_meta(zip, "META-INF/neoforge.mods.toml"))
        .or_else(|| toml_meta(zip, "META-INF/mods.toml"))
        .or_else(|| mcmod_meta(zip))
        .unwrap_or_default()
}

/// What cloud sync remembers a hand-added mod by: the name in its metadata, which
/// stays the same from one build to the next, or the filename when it has none.
pub(crate) fn local_mod_key(jar_path: &Path, filename: &str) -> String {
    std::fs::File::open(jar_path)
        .ok()
        .and_then(|file| zip::ZipArchive::new(file).ok())
        .and_then(|mut zip| meta_fields(&mut zip).name)
        .unwrap_or_else(|| filename.to_string())
}

fn fabric_meta(zip: &mut Jar) -> Option<JarMeta> {
    let s = read_entry_string(zip, "fabric.mod.json")?;
    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
    let name = v.get("name").and_then(|x| x.as_str()).map(String::from);
    let version = clean_version(v.get("version").and_then(|x| x.as_str()));
    let author = v["authors"].get(0).and_then(|a| a.as_str().or_else(|| a["name"].as_str()));
    Some(JarMeta { name, version, icon: icon_from_json(v.get("icon")), author: first_author(None, author) })
}

fn quilt_meta(zip: &mut Jar) -> Option<JarMeta> {
    let s = read_entry_string(zip, "quilt.mod.json")?;
    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
    let ql = v.get("quilt_loader");
    let meta = ql.and_then(|q| q.get("metadata"));
    let name = meta.and_then(|m| m.get("name")).and_then(|x| x.as_str()).map(String::from);
    let version = clean_version(ql.and_then(|q| q.get("version")).and_then(|x| x.as_str()));
    let people = meta.and_then(|m| m["contributors"].as_object());
    let author = people.and_then(|all| all.iter().find(|(_, role)| *role == "Owner").or_else(|| all.iter().next())).map(|(name, _)| name.as_str());
    Some(JarMeta { name, version, icon: icon_from_json(meta.and_then(|m| m.get("icon"))), author: first_author(None, author) })
}

fn toml_meta(zip: &mut Jar, path: &str) -> Option<JarMeta> {
    let s = read_entry_string(zip, path)?;
    let doc: toml::Value = toml::from_str(&s).ok()?;
    let first = doc.get("mods").and_then(|m| m.as_array()).and_then(|a| a.first());
    let name = first.and_then(|m| m.get("displayName")).and_then(|v| v.as_str()).map(String::from);
    let version = clean_version(first.and_then(|m| m.get("version")).and_then(|v| v.as_str()));
    let logo = first
        .and_then(|m| m.get("logoFile"))
        .and_then(|v| v.as_str())
        .or_else(|| doc.get("logoFile").and_then(|v| v.as_str()))
        .map(String::from);
    let authors = first.and_then(|m| m.get("authors"));
    let author = first_author(authors.and_then(|a| a.as_str()), authors.and_then(|a| a.get(0)).and_then(|a| a.as_str()));
    Some(JarMeta { name, version, icon: logo, author })
}

fn mcmod_meta(zip: &mut Jar) -> Option<JarMeta> {
    let s = read_entry_string(zip, "mcmod.info")?;
    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
    let entry = v
        .as_array()
        .and_then(|a| a.first())
        .or_else(|| v.get("modList").and_then(|m| m.as_array()).and_then(|a| a.first()))?;
    let name = entry.get("name").and_then(|x| x.as_str()).map(String::from);
    let version = clean_version(entry.get("version").and_then(|x| x.as_str()));
    let logo = entry.get("logoFile").and_then(|x| x.as_str()).map(String::from);
    let author = first_author(None, entry["authorList"].get(0).and_then(|a| a.as_str()));
    Some(JarMeta { name, version, icon: logo, author })
}

/// The mod ids a jar brings, also inside it, and the ones it cannot do without.
#[derive(Default)]
pub(crate) struct JarNeeds {
    pub gives: Vec<String>,
    pub needs: Vec<String>,
    /// Those of them that only its client part needs.
    pub client_needs: Vec<String>,
    pub name: Option<String>,
}

pub(crate) fn jar_needs(jar_path: &Path) -> JarNeeds {
    let mut out = JarNeeds::default();
    if let Ok(mut zip) = std::fs::File::open(jar_path).map_err(|_| ()).and_then(|file| zip::ZipArchive::new(file).map_err(|_| ())) {
        out.name = meta_fields(&mut zip).name;
        read_needs(&mut zip, &mut out, 2);
    }
    out
}

fn read_needs<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, out: &mut JarNeeds, depth: u8) {
    fn text<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Option<String> {
        let mut text = String::new();
        zip.by_name(name).ok()?.read_to_string(&mut text).ok()?;
        Some(text)
    }
    let own = |id: Option<&str>| id.map(str::to_owned);
    if let Some(json) = text(zip, "fabric.mod.json").and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) {
        out.gives.extend(own(json["id"].as_str()));
        out.gives.extend(json["provides"].as_array().into_iter().flatten().filter_map(|id| own(id.as_str())));
        out.needs.extend(json["depends"].as_object().into_iter().flatten().map(|(id, _)| id.clone()));
    } else if let Some(json) = text(zip, "quilt.mod.json").and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) {
        let id = |value: &serde_json::Value| own(value.as_str().or_else(|| value["id"].as_str())).map(|id| id.rsplit(':').next().unwrap_or_default().to_owned());
        let loader = &json["quilt_loader"];
        out.gives.extend(id(&loader["id"]));
        out.gives.extend(loader["provides"].as_array().into_iter().flatten().filter_map(id));
        out.needs.extend(loader["depends"].as_array().into_iter().flatten().filter(|need| need["optional"] != true).filter_map(id));
    }
    for name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        let Some(toml) = text(zip, name).and_then(|s| toml::from_str::<toml::Value>(&s).ok()) else { continue };
        let id = |table: &toml::Value| own(table.get("modId").and_then(|id| id.as_str()));
        out.gives.extend(toml.get("mods").and_then(|mods| mods.as_array()).into_iter().flatten().filter_map(id));
        let needs: Vec<&toml::Value> = toml.get("dependencies").and_then(|all| all.as_table()).into_iter().flatten().filter_map(|(_, list)| list.as_array()).flatten()
            .filter(|need| need.get("mandatory").and_then(|m| m.as_bool()) == Some(true)
                || (need.get("mandatory").is_none() && need.get("type").and_then(|t| t.as_str()).unwrap_or("required") == "required"))
            .collect();
        out.client_needs.extend(needs.iter().filter(|need| need_side(need) == "CLIENT").filter_map(|need| id(need)));
        out.needs.extend(needs.into_iter().filter_map(id));
    }
    if depth == 0 { return; }
    let inner: Vec<String> = zip.file_names().filter(|name| name.starts_with("META-INF/") && name.ends_with(".jar")).map(str::to_owned).collect();
    for name in inner {
        let mut bytes = Vec::new();
        // A library bigger than this is not worth unpacking only to learn its name.
        let read = zip.by_name(&name).ok().filter(|file| file.size() < 32 * 1024 * 1024).and_then(|mut file| file.read_to_end(&mut bytes).ok());
        if read.is_none() { continue; }
        if let Ok(mut jar) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) {
            let mut inside = JarNeeds::default();
            read_needs(&mut jar, &mut inside, depth - 1);
            out.gives.extend(inside.gives);
        }
    }
}

/// On which side a dependency in a `mods.toml` counts.
pub(crate) fn need_side(need: &toml::Value) -> String {
    need.get("side").and_then(|side| side.as_str()).unwrap_or("BOTH").to_uppercase()
}

fn read_zip_image(zip: &mut Jar, path: &str) -> Option<String> {
    let p = path.trim_start_matches('/');
    if p.is_empty() {
        return None;
    }
    let mut buf = Vec::new();
    {
        let mut f = zip.by_name(p).ok()?;
        f.read_to_end(&mut buf).ok()?;
    }
    let lower = p.to_lowercase();
    let ext = if lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "jpg" } else { "png" };
    super::images::cache_icon(&buf, ext)
}

#[derive(Serialize)]
pub struct ModEntry {
    filename: String,
    enabled: bool,
    name: Option<String>,
    version: Option<String>,
    version_id: Option<String>,
    icon_url: Option<String>,
    icon_path: Option<String>,
    project_id: Option<String>,
    provider: String,
    author: Option<String>,
    /// `client`, `server` or `both`; None when nobody says.
    env: Option<String>,
    /// Who said so, see `ModSide`.
    env_from: Option<&'static str>,
    modified: u64,
    /// A hand-added mod the player marked to travel with cloud sync.
    cloud: bool,
}

#[tauri::command]
pub async fn list_mods(instance_id: String) -> AppResult<Vec<ModEntry>> {
    crate::blocking(move || content(&instance_id, "mod")).await
}

fn extensions(kind: &str) -> &'static [&'static str] {
    match kind {
        "resourcepack" | "shader" | "datapack" => &[".zip"],
        "schematic" => SCHEMATICS,
        _ => &[".jar"],
    }
}

/// Litematica, WorldEdit, MCEdit and Create.
pub const SCHEMATICS: &[&str] = &[".litematic", ".schem", ".schematic", ".nbt"];

#[tauri::command]
pub async fn list_content(instance_id: String, kind: String) -> AppResult<Vec<ModEntry>> {
    crate::blocking(move || content(&instance_id, &kind)).await
}

fn content(instance_id: &str, kind: &str) -> AppResult<Vec<ModEntry>> {
    let dir = paths::instance_game_dir(instance_id).join(super::share::folder_for_kind(kind));
    let jars = extensions(kind) == [".jar"];
    let index = modrinth::installed_items(instance_id);
    let by_file: HashMap<&str, &InstalledItem> = index.iter().map(|i| (i.filename.as_str(), i)).collect();
    let known = super::project_details::read();
    let sides: HashMap<String, super::mod_sides::ModSide> = if jars {
        super::mod_sides::of_instance(instance_id).into_iter().map(|one| (one.filename.clone(), one)).collect()
    } else {
        HashMap::new()
    };
    let cloud_keys = if jars { super::cloud_sync::cloud_mod_keys(instance_id) } else { Vec::new() };

    let mut out = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(_) => return Ok(out),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_dir = path.is_dir();
        if !is_dir && !path.is_file() {
            continue;
        }
        let raw = entry.file_name().to_string_lossy().into_owned();
        if jars && super::cosmetics_managed::is_mod(&raw) { continue; }
        let (filename, enabled) = match raw.strip_suffix(".disabled") {
            Some(base) => (base.to_string(), false),
            None => (raw.clone(), true),
        };
        if is_dir {
            if jars || kind == "schematic" {
                continue;
            }
        } else if !extensions(kind).iter().any(|ext| filename.ends_with(ext)) {
            continue;
        }
        let meta = by_file.get(filename.as_str());
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let local = if meta.is_none() && !is_dir && jars {
            read_local_mod_meta(&path)
        } else {
            JarMeta::default()
        };
        let cloud = meta.is_none() && !is_dir && jars
            && cloud_keys.contains(local.name.as_ref().unwrap_or(&filename));

        let details = meta.and_then(|m| known.get(&super::project_details::key(&m.provider, &m.project_id)));

        let side = sides.get(&filename);

        out.push(ModEntry {
            author: details.and_then(|d| d.author.clone()).or(local.author),
            env: if jars { side.and_then(|one| one.side.clone()) } else { details.and_then(|d| d.env.clone()) },
            env_from: side.and_then(|one| one.from),
            name: meta.map(|m| m.name.clone()).or(local.name),
            version: meta.map(|m| m.version_number.clone()).or(local.version),
            version_id: meta.map(|m| m.version_id.clone()),
            icon_url: meta.and_then(|m| m.icon_url.clone()),
            icon_path: local.icon,
            provider: meta.map(|m| m.provider.clone()).unwrap_or_else(|| "local".into()),
            project_id: meta.map(|m| m.project_id.clone()),
            enabled,
            filename,
            // A shared file keeps the date of its first download.
            modified: meta.and_then(|m| chrono::DateTime::parse_from_rfc3339(&m.installed_at).ok())
                .map_or(modified, |at| at.timestamp_millis().max(0) as u64),
            cloud,
        });
    }
    out.sort_by(|a, b| {
        let an = a.name.as_deref().unwrap_or(&a.filename).to_lowercase();
        let bn = b.name.as_deref().unwrap_or(&b.filename).to_lowercase();
        an.cmp(&bn)
    });
    Ok(out)
}

#[tauri::command]
pub fn set_mod_enabled(instance_id: String, filename: String, enabled: bool) -> AppResult<()> {
    let dir = paths::instance_game_dir(&instance_id).join("mods");
    let on = dir.join(&filename);
    let off = dir.join(format!("{filename}.disabled"));
    if enabled {
        if off.exists() {
            std::fs::rename(&off, &on).map_err(|e| e.to_string())?;
        }
    } else if on.exists() {
        std::fs::rename(&on, &off).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_mod(instance_id: String, filename: String) -> AppResult<()> {
    crate::blocking(move || {
        let dir = paths::instance_game_dir(&instance_id).join("mods");
        for p in [dir.join(&filename), dir.join(format!("{filename}.disabled"))] {
            if p.exists() {
                std::fs::remove_file(&p).map_err(|e| e.to_string())?;
            }
        }
        modrinth::remove_index_entry(&instance_id, &filename);
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_jar_says_who_made_it() {
        let root = std::env::temp_dir().join(format!("spectra-jar-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let read = |file: &str, body: &str| {
            let path = root.join("mod.jar");
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            zip.start_file(file, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
            zip.finish().unwrap();
            read_local_mod_meta(&path).author.unwrap_or_default()
        };
        assert_eq!(read("fabric.mod.json", r#"{"id":"a","environment":"client","authors":[{"name":"Ann"},"Bob"]}"#), "Ann");
        assert_eq!(read("fabric.mod.json", r#"{"id":"a"}"#), "");
        assert_eq!(read("quilt.mod.json", r#"{"quilt_loader":{"id":"a","metadata":{"contributors":{"Ann":"Artist","Bob":"Owner"}}},"minecraft":{"environment":"dedicated_server"}}"#), "Bob");
        assert_eq!(read("META-INF/mods.toml", "clientSideOnly=true\n[[mods]]\nmodId=\"a\"\nauthors=\"Ann, Bob\"\n"), "Ann");
        assert_eq!(read("META-INF/mods.toml", "[[mods]]\nmodId=\"a\"\nauthors=\"${mod_authors}\"\n"), "");
        assert_eq!(read("mcmod.info", r#"[{"modid":"a","authorList":["Ann"]}]"#), "Ann");
        std::fs::remove_dir_all(root).unwrap();
    }
}
