//! On which side each mod of an instance runs, and which mods its server needs. Asked in the
//! order of trust: the player, the mod's own file, the catalogs, and what the file only suggests.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{mods, modrinth, project_details};
use crate::error::{AppError, AppResult};
use crate::{paths, store};

/// What a mod's file says. Remembered for each file, as finding out can mean reading the whole of it.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
struct Facts {
    /// The mod ids it brings, its own first, and the ones its server part needs.
    gives: Vec<String>,
    needs: Vec<String>,
    side: Option<String>,
    /// The author wrote the side down, so it is not a guess.
    sure: bool,
    /// A server leaves this file out by itself, and with it everything that needs it.
    skipped: bool,
}

#[derive(Clone)]
pub(crate) struct ModSide {
    pub filename: String,
    enabled: bool,
    /// `client`, `server` or `both`; None when nobody says.
    pub side: Option<String>,
    /// Who said so: `you`, `file`, `catalog`, `needs` (a mod it cannot do without) or `guess`.
    pub from: Option<&'static str>,
    facts: Facts,
}

impl ModSide {
    fn client(&self) -> bool { self.side.as_deref() == Some("client") }
    fn unsure(&self) -> bool { matches!(self.from, None | Some("guess")) }
}

struct File {
    filename: String,
    enabled: bool,
    path: PathBuf,
    key: String,
}

fn files(instance_id: &str) -> Vec<File> {
    std::fs::read_dir(paths::instance_game_dir(instance_id).join("mods")).into_iter().flatten().flatten().filter_map(|entry| {
        let raw = entry.file_name().to_string_lossy().into_owned();
        let filename = raw.strip_suffix(".disabled").unwrap_or(&raw).to_owned();
        if !filename.ends_with(".jar") || super::cosmetics_managed::is_mod(&raw) { return None; }
        let about = std::fs::metadata(entry.path()).ok().filter(|about| about.is_file())?;
        let changed = about.modified().ok()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |at| at.as_millis());
        Some(File { key: format!("{filename}|{}|{changed}", about.len()), enabled: raw == filename, path: entry.path(), filename })
    }).collect()
}

/// Goes up when `Facts` learns to read something new.
fn facts_file() -> PathBuf {
    paths::cache_dir().join("mod-files-1.json")
}

/// What the player said, by mod id, so it holds in every instance and for every version.
fn choices_file() -> PathBuf {
    paths::data_root().join("mod-sides.json")
}

fn read<T: serde::de::DeserializeOwned>(file: PathBuf) -> HashMap<String, T> {
    store::read_json(&file).ok().flatten().unwrap_or_default()
}

static LOCK: Mutex<()> = Mutex::new(());

/// Reads the files that were never read. True when there were any.
pub(crate) fn learn(instance_id: &str) -> AppResult<bool> {
    let _one_at_a_time = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut known: HashMap<String, Facts> = read(facts_file());
    let new: Vec<File> = files(instance_id).into_iter().filter(|file| !known.contains_key(&file.key)).collect();
    if new.is_empty() { return Ok(false); }
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().div_ceil(2));
    std::thread::scope(|scope| {
        let work: Vec<_> = new.chunks(new.len().div_ceil(threads)).map(|part| scope.spawn(move || {
            part.iter().map(|file| (file.key.clone(), facts(&file.path))).collect::<Vec<_>>()
        })).collect();
        for part in work { known.extend(part.join().unwrap_or_default()); }
    });
    store::write_json(&facts_file(), &known)?;
    Ok(true)
}

/// Every mod of an instance with its side, as far as it is known already.
pub(crate) fn of_instance(instance_id: &str) -> Vec<ModSide> {
    let (facts, choices) = (read::<Facts>(facts_file()), read::<String>(choices_file()));
    let (items, details) = (modrinth::installed_items(instance_id), project_details::read());
    let items: HashMap<&str, _> = items.iter().map(|item| (item.filename.as_str(), item)).collect();
    let mut all: Vec<ModSide> = files(instance_id).into_iter().map(|file| {
        let facts = facts.get(&file.key).cloned().unwrap_or_default();
        let chosen = choices.get(facts.gives.first().unwrap_or(&file.filename)).cloned();
        let catalog = items.get(file.filename.as_str())
            .and_then(|item| details.get(&project_details::key(&item.provider, &item.project_id))?.env.clone());
        let own = |sure: bool| facts.side.clone().filter(|_| facts.sure == sure);
        let (side, from) = [(chosen, "you"), (own(true), "file"), (catalog, "catalog"), (own(false), "guess")]
            .into_iter().find(|(side, _)| side.is_some()).map_or((None, None), |(side, from)| (side, Some(from)));
        ModSide { filename: file.filename, enabled: file.enabled, side, from, facts }
    }).collect();
    follow_needs(&mut all);
    all
}

fn givers(mods: &[ModSide]) -> HashMap<String, Vec<usize>> {
    let mut givers: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, one) in mods.iter().enumerate() {
        for id in &one.facts.gives { givers.entry(id.clone()).or_default().push(i); }
    }
    givers
}

/// A mod that cannot do without a client mod is one too: always when a server would leave that
/// other mod out, and otherwise when nobody said anything better about this one.
fn follow_needs(mods: &mut [ModSide]) {
    let givers = givers(mods);
    loop {
        let found: Vec<(usize, bool)> = mods.iter().enumerate().filter(|(_, one)| !one.client() && one.from != Some("you")).filter_map(|(i, one)| {
            let only = |fits: &dyn Fn(&ModSide) -> bool| one.facts.needs.iter().filter_map(|id| givers.get(id))
                .any(|givers| !givers.contains(&i) && givers.iter().all(|&giver| mods[giver].client() && fits(&mods[giver])));
            let skipped = only(&|giver| giver.facts.skipped);
            (skipped || (one.unsure() && only(&|giver| !giver.unsure()))).then_some((i, skipped))
        }).collect();
        if found.is_empty() { return; }
        for (i, skipped) in found {
            mods[i].side = Some("client".into());
            mods[i].from = Some("needs");
            mods[i].facts.skipped = skipped;
        }
    }
}

#[tauri::command]
pub async fn set_mod_side(instance_id: String, filename: String, side: Option<String>) -> AppResult<()> {
    if side.as_deref().is_some_and(|side| !["client", "server", "both"].contains(&side)) {
        return Err(AppError::invalid("unknown side"));
    }
    crate::blocking(move || {
        learn(&instance_id)?;
        let _one_at_a_time = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let id = of_instance(&instance_id).into_iter().find(|one| one.filename == filename)
            .and_then(|one| one.facts.gives.into_iter().next()).unwrap_or(filename);
        let mut choices: HashMap<String, String> = store::read_json(&choices_file())?.unwrap_or_default();
        match side {
            Some(side) => choices.insert(id, side),
            None => choices.remove(&id),
        };
        store::write_json(&choices_file(), &choices)
    }).await
}

/// A mod in use, and whether the server of its instance should have it.
#[derive(Serialize, Debug, PartialEq)]
pub struct ServerMod {
    filename: String,
    /// False only for a mod that surely has nothing to do there.
    keep: bool,
    /// The filename of the mod that made a client mod stay.
    needed_by: Option<String>,
}

#[tauri::command]
pub async fn server_mods(instance_id: String) -> AppResult<Vec<ServerMod>> {
    Ok(server_part(looked_up(&instance_id).await?))
}

async fn looked_up(instance_id: &str) -> AppResult<Vec<ModSide>> {
    if let Err(error) = project_details::look_up_projects(instance_id.to_owned()).await {
        log::info!("sides of mods without new details: {error}");
    }
    let id = instance_id.to_owned();
    crate::blocking(move || Ok(of_instance(&id))).await
}

/// `client`, `server` or `both` for each mod, by filename, for packs that tell where files go.
pub(crate) async fn for_pack(instance_id: &str) -> AppResult<HashMap<String, &'static str>> {
    let mods = looked_up(instance_id).await?;
    let needed: HashSet<String> = server_part(mods.clone()).into_iter().filter(|one| one.needed_by.is_some()).map(|one| one.filename).collect();
    Ok(mods.into_iter().map(|one| {
        let side = match one.side.as_deref() {
            Some("client") if !one.unsure() && !needed.contains(&one.filename) => "client",
            Some("server") if !one.unsure() => "server",
            _ => "both",
        };
        (one.filename, side)
    }).collect())
}

fn server_part(mods: Vec<ModSide>) -> Vec<ServerMod> {
    let mods: Vec<ModSide> = mods.into_iter().filter(|one| one.enabled).collect();
    let givers = givers(&mods);
    let mut keep: Vec<bool> = mods.iter().map(|one| !one.client() || one.unsure()).collect();
    let mut needed_by: Vec<Option<String>> = vec![None; mods.len()];
    let mut look_at: Vec<usize> = (0..mods.len()).filter(|&i| keep[i]).collect();
    while let Some(i) = look_at.pop() {
        for givers in mods[i].facts.needs.iter().filter_map(|id| givers.get(id)) {
            if givers.iter().any(|&giver| keep[giver]) { continue; }
            // The player's word stands, and a file the server leaves out would not help.
            let Some(&giver) = givers.iter().find(|&&giver| mods[giver].from != Some("you") && !mods[giver].facts.skipped) else { continue };
            keep[giver] = true;
            needed_by[giver] = Some(mods[i].filename.clone());
            look_at.push(giver);
        }
    }
    mods.into_iter().zip(keep).zip(needed_by).map(|((one, keep), needed_by)| ServerMod { filename: one.filename, keep, needed_by }).collect()
}

fn facts(path: &Path) -> Facts {
    let jar = mods::jar_needs(path);
    let mut facts = Facts { gives: jar.gives, needs: jar.needs, ..Default::default() };
    facts.needs.retain(|id| !jar.client_needs.contains(id));
    let Some(mut zip) = std::fs::File::open(path).ok().and_then(|file| zip::ZipArchive::new(file).ok()) else { return facts };
    let has_data = zip.file_names().any(|name| name.starts_with("data/") && !name.ends_with('/'));
    let guess = |facts: &mut Facts, side: Option<&str>| facts.side = side.or(has_data.then_some("both")).map(str::to_owned);

    if let Some(json) = json(&mut zip, "fabric.mod.json").or_else(|| json(&mut zip, "quilt.mod.json")) {
        let environment = json["environment"].as_str().or(json["minecraft"]["environment"].as_str());
        let said = match environment { Some("client") => Some("client"), Some("server" | "dedicated_server") => Some("server"), _ => None };
        if said.is_some() {
            return Facts { side: said.map(str::to_owned), sure: true, skipped: said == Some("client"), ..facts };
        }
        let starts = |at: &str| json["entrypoints"][at].as_array().is_some_and(|list| !list.is_empty());
        let side = match (starts("main"), starts("client"), starts("server")) {
            (true, ..) | (_, true, true) => Some("both"),
            (_, true, _) if !common_mixins(&mut zip, &json) => Some("client"),
            (_, _, true) => Some("server"),
            _ => None,
        };
        guess(&mut facts, side);
        return facts;
    }

    let toml = ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"].iter()
        .find_map(|name| Some((*name, toml::from_str::<toml::Value>(&text(&mut zip, name)?).ok()?)));
    // Forge 1.13 to 1.20 has the side in the toml only; before and after, a class can say it.
    if !matches!(toml, Some(("META-INF/mods.toml", _))) {
        let said = annotated_side(&mut zip, &mut facts);
        if said.is_some() {
            // NeoForge still counts such a mod as present on a server, old Forge does not.
            return Facts { side: said, sure: true, skipped: toml.is_none(), ..facts };
        }
    }
    let mut side = None;
    if let Some((_, toml)) = &toml {
        let first = toml.get("mods").and_then(|mods| mods.get(0));
        let field = |name: &str| toml.get(name).or_else(|| first?.get(name));
        if field("clientSideOnly").and_then(|only| only.as_bool()) == Some(true) {
            return Facts { side: Some("client".into()), sure: true, skipped: true, ..facts };
        }
        // A mod that needs the loader or the game on the client only has nothing to do elsewhere.
        let mut platform = toml.get("dependencies").and_then(|all| all.as_table()).into_iter().flatten()
            .filter_map(|(_, list)| list.as_array()).flatten()
            .filter(|need| need.get("modId").and_then(|id| id.as_str()).is_some_and(|id| ["minecraft", "forge", "neoforge"].contains(&id)))
            .map(mods::need_side).peekable();
        side = match field("displayTest").and_then(|test| test.as_str()) {
            _ if platform.peek().is_some() && platform.all(|side| side == "CLIENT") => Some("client"),
            Some("IGNORE_ALL_VERSION") if !has_data => Some("client"),
            Some("IGNORE_SERVER_VERSION") => Some("server"),
            Some("MATCH_VERSION") => Some("both"),
            _ => None,
        };
    }
    guess(&mut facts, side);
    facts
}

type Jar = zip::ZipArchive<std::fs::File>;

fn bytes(zip: &mut Jar, name: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    zip.by_name(name).ok()?.take(4 * 1024 * 1024).read_to_end(&mut out).ok()?;
    Some(out)
}

fn text(zip: &mut Jar, name: &str) -> Option<String> {
    String::from_utf8(bytes(zip, name)?).ok()
}

fn json(zip: &mut Jar, name: &str) -> Option<Value> {
    serde_json::from_str(&text(zip, name)?).ok()
}

/// Whether a Fabric mod changes code that a server runs too.
fn common_mixins(zip: &mut Jar, mod_json: &Value) -> bool {
    mod_json["mixins"].as_array().into_iter().flatten()
        .filter(|config| config["environment"] != "client")
        .filter_map(|config| config.as_str().or(config["config"].as_str()))
        .any(|name| json(zip, name).is_none_or(|config| config["mixins"].as_array().is_some_and(|list| !list.is_empty())))
}

/// The side in the `@Mod` annotations of a jar, when all of them name the same one. Also adds
/// what they say about the mod's id and needs, as before Minecraft 1.13 it was written there.
fn annotated_side(zip: &mut Jar, facts: &mut Facts) -> Option<String> {
    let classes: Vec<String> = zip.file_names().filter(|name| name.ends_with(".class") && !name.starts_with("META-INF/")).map(str::to_owned).collect();
    let mut sides = HashSet::new();
    for name in classes {
        let Some(said) = bytes(zip, &name).and_then(|class| mod_annotation(&class)) else { continue };
        let is = |name: &str, value: &str| said.get(name).is_some_and(|given| given == &[value]);
        if let Some(id) = said.get("modid").and_then(|id| id.first()).filter(|id| !facts.gives.contains(id)) {
            facts.gives.push(id.clone());
        }
        let needs = said.get("dependencies").and_then(|all| all.first()).map_or("", |all| all);
        facts.needs.extend(needs.split(';').filter_map(|need| need.trim().split_once(':'))
            .filter(|(kind, _)| kind.starts_with("required") && !kind.ends_with("-client"))
            .map(|(_, id)| id.split('@').next().unwrap_or(id).to_owned()));
        sides.insert(if is("dist", "CLIENT") || is("clientSideOnly", "true") { "client" }
            else if is("dist", "DEDICATED_SERVER") || is("serverSideOnly", "true") { "server" }
            else { "" });
        // Newer mods have nothing else to say here.
        if sides.contains("") && !said.contains_key("modid") { break; }
    }
    sides.iter().next().filter(|side| sides.len() == 1 && !side.is_empty()).map(|side| side.to_string())
}

/// What a class says in its `@Mod` annotation, by the name of the value.
/// https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-4.html
fn mod_annotation(class: &[u8]) -> Option<HashMap<String, Vec<String>>> {
    let mut class = Class { rest: class.get(8..)?, pool: vec![&[]] };
    let count = class.u16()?;
    while class.pool.len() < count {
        let (size, slots) = match class.take(1)?[0] {
            1 => (class.u16()?, 1),
            5 | 6 => (8, 2),
            7 | 8 | 16 | 19 | 20 => (2, 1),
            15 => (3, 1),
            3 | 4 | 9..=12 | 17 | 18 => (4, 1),
            _ => return None,
        };
        let value = class.take(size)?;
        class.pool.push(value);
        if slots == 2 { class.pool.push(&[]); }
    }
    if !class.pool.iter().any(|text| MOD.contains(text)) { return None; }
    class.take(6)?;
    let interfaces = class.u16()?;
    class.take(interfaces * 2)?;
    for _fields_then_methods in 0..2 {
        for _ in 0..class.u16()? {
            class.take(6)?;
            for _ in 0..class.u16()? { class.attribute()?; }
        }
    }
    for _ in 0..class.u16()? {
        let (name, body) = class.attribute()?;
        if !matches!(name, b"RuntimeVisibleAnnotations" | b"RuntimeInvisibleAnnotations") { continue; }
        let mut inside = Class { rest: body, pool: std::mem::take(&mut class.pool) };
        for _ in 0..inside.u16()? {
            let (kind, values) = inside.annotation(0)?;
            if MOD.contains(&kind) { return Some(values); }
        }
        class.pool = inside.pool;
    }
    None
}

const MOD: [&[u8]; 3] = [b"Lnet/neoforged/fml/common/Mod;", b"Lnet/minecraftforge/fml/common/Mod;", b"Lcpw/mods/fml/common/Mod;"];

struct Class<'a> {
    rest: &'a [u8],
    pool: Vec<&'a [u8]>,
}

impl<'a> Class<'a> {
    fn take(&mut self, size: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.rest.split_at_checked(size)?;
        self.rest = rest;
        Some(taken)
    }

    fn u16(&mut self) -> Option<usize> {
        self.take(2).map(|two| usize::from(two[0]) << 8 | usize::from(two[1]))
    }

    fn constant(&mut self) -> Option<&'a [u8]> {
        let at = self.u16()?;
        self.pool.get(at).copied()
    }

    fn attribute(&mut self) -> Option<(&'a [u8], &'a [u8])> {
        let name = self.constant()?;
        let size = self.u16()? << 16 | self.u16()?;
        Some((name, self.take(size)?))
    }

    fn annotation(&mut self, depth: u8) -> Option<(&'a [u8], HashMap<String, Vec<String>>)> {
        let kind = self.constant()?;
        let mut values = HashMap::new();
        for _ in 0..self.u16()? {
            let name = String::from_utf8_lossy(self.constant()?).into_owned();
            let mut said = Vec::new();
            self.value(depth, &mut said)?;
            values.insert(name, said);
        }
        Some((kind, values))
    }

    fn value(&mut self, depth: u8, out: &mut Vec<String>) -> Option<()> {
        // Nobody nests annotations this deep, but a broken file could.
        if depth > 8 { return None; }
        match self.take(1)?[0] {
            b'e' => { self.u16()?; out.push(String::from_utf8_lossy(self.constant()?).into_owned()); }
            b'c' => { self.u16()?; }
            b'@' => { self.annotation(depth + 1)?; }
            b'[' => for _ in 0..self.u16()? { self.value(depth + 1, out)?; },
            b'Z' => out.push((self.constant()?.last() == Some(&1)).to_string()),
            _ => out.push(String::from_utf8_lossy(self.constant()?).into_owned()),
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn jar(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, body) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
    }

    /// The smallest class with `@Mod(name = value)` on it, the value being a text or an enum.
    fn class(kind: &str, name: &str, tag: u8, value: &str) -> Vec<u8> {
        let mut out = b"\xCA\xFE\xBA\xBE\0\0\0\x3D\0\x06".to_vec();
        for text in ["RuntimeVisibleAnnotations", kind, name, "Ldist;", value] {
            out.push(1);
            out.extend((text.len() as u16).to_be_bytes());
            out.extend(text.as_bytes());
        }
        out.extend([0; 6 + 2 + 2 + 2]); // access, names, no interfaces, fields or methods
        let mut body = vec![0, 1, 0, 2, 0, 1, 0, 3, b'[', 0, 1, tag];
        if tag == b'e' { body.extend([0, 4]); }
        body.extend([0, 5]);
        out.extend([0, 1, 0, 1]);
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(body);
        out
    }

    #[test]
    fn a_file_says_where_it_runs() {
        let path = std::env::temp_dir().join(format!("spectra-side-{}.jar", uuid::Uuid::new_v4()));
        let said = |files: &[(&str, &[u8])]| {
            jar(&path, files);
            let facts = facts(&path);
            (facts.side.unwrap_or_default(), facts.sure)
        };
        let is = |side: &str, sure: bool| (side.to_owned(), sure);
        assert_eq!(said(&[("fabric.mod.json", br#"{"id":"a","environment":"client"}"#)]), is("client", true));
        assert_eq!(said(&[("quilt.mod.json", br#"{"quilt_loader":{"id":"a"},"minecraft":{"environment":"dedicated_server"}}"#)]), is("server", true));
        assert_eq!(said(&[("fabric.mod.json", br#"{"id":"a","entrypoints":{"client":["x"],"modmenu":["y"]}}"#)]), is("client", false));
        assert_eq!(said(&[("fabric.mod.json", br#"{"id":"a","entrypoints":{"client":["x"]},"mixins":["m.json"]}"#), ("m.json", br#"{"mixins":["Common"]}"#)]), is("", false));
        assert_eq!(said(&[("fabric.mod.json", br#"{"id":"a","entrypoints":{"main":["x"],"client":["y"]}}"#)]), is("both", false));
        assert_eq!(said(&[("META-INF/mods.toml", b"clientSideOnly=true\n[[mods]]\nmodId=\"a\"\n")]), is("client", true));
        assert_eq!(said(&[("META-INF/mods.toml", b"[[mods]]\nmodId=\"a\"\n[[dependencies.a]]\nmodId=\"forge\"\nmandatory=true\nside=\"CLIENT\"\n")]), is("client", false));
        assert_eq!(said(&[("META-INF/mods.toml", b"[[mods]]\nmodId=\"a\"\n"), ("data/a/recipe/x.json", b"{}")]), is("both", false));
        let neo: (&str, &[u8]) = ("META-INF/neoforge.mods.toml", b"[[mods]]\nmodId=\"a\"\n");
        let (client, common) = (class("Lnet/neoforged/fml/common/Mod;", "dist", b'e', "CLIENT"), class("Lnet/neoforged/fml/common/Mod;", "value", b's', "a"));
        assert_eq!(said(&[neo, ("A.class", &client)]), is("client", true));
        assert_eq!(said(&[neo, ("A.class", &client), ("B.class", &common)]), is("", false));
        assert_eq!(said(&[neo, ("A.class", &client[..client.len() - 3])]), is("", false));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_server_gets_what_its_mods_need_and_no_more() {
        let one = |filename: &str, side: &str, from: &'static str, skipped: bool, needs: &[&str]| ModSide {
            filename: filename.into(), enabled: true, side: Some(side.to_owned()).filter(|side| !side.is_empty()), from: Some(from).filter(|from| !from.is_empty()),
            facts: Facts { gives: vec![filename.into()], needs: needs.iter().map(|id| id.to_string()).collect(), skipped, ..Default::default() },
        };
        let mut mods = vec![
            one("content", "both", "catalog", false, &["lib", "minecraft"]),
            one("lib", "client", "catalog", false, &["deep"]),
            one("deep", "client", "catalog", false, &[]),
            one("shaders", "client", "file", true, &[]),
            one("addon", "both", "catalog", false, &["shaders"]),
            one("addon-of-addon", "", "", false, &["addon"]),
            one("minimap", "client", "catalog", false, &[]),
            one("silent", "", "", false, &["minimap"]),
            one("maybe", "client", "guess", false, &[]),
            one("mine", "both", "you", false, &["shaders"]),
        ];
        follow_needs(&mut mods);
        let from = |name: &str| mods.iter().find(|one| one.filename == name).unwrap().from;
        assert_eq!((from("addon"), from("addon-of-addon"), from("silent"), from("mine")), (Some("needs"), Some("needs"), Some("needs"), Some("you")));
        let kept: Vec<(String, Option<String>)> = server_part(mods).into_iter().filter(|one| one.keep).map(|one| (one.filename, one.needed_by)).collect();
        let by = |name: &str, by: Option<&str>| (name.to_owned(), by.map(str::to_owned));
        assert_eq!(kept, [by("content", None), by("lib", Some("content")), by("deep", Some("lib")), by("maybe", None), by("mine", None)]);
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn what_the_player_says_stays() {
        let _lock = paths::lock_data_dir();
        let root = std::env::temp_dir().join(format!("spectra-sides-{}", uuid::Uuid::new_v4()));
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        for id in ["one", "two"] { std::fs::create_dir_all(paths::instance_game_dir(id).join("mods")).unwrap(); }
        let mod_json: &[(&str, &[u8])] = &[("fabric.mod.json", br#"{"id":"a","environment":"client"}"#)];
        jar(&paths::instance_game_dir("one").join("mods/a-1.jar"), mod_json);
        jar(&paths::instance_game_dir("two").join("mods/a-2.jar.disabled"), mod_json);
        assert!(learn("one").unwrap() && !learn("one").unwrap());
        let side = |id: &str| { learn(id).unwrap(); let one = of_instance(id).remove(0); (one.side, one.from) };
        assert_eq!(side("one"), (Some("client".into()), Some("file")));
        set_mod_side("one".into(), "a-1.jar".into(), Some("both".into())).await.unwrap();
        assert_eq!(side("two"), (Some("both".into()), Some("you")));
        assert!(set_mod_side("one".into(), "a-1.jar".into(), Some("nowhere".into())).await.is_err());
        set_mod_side("two".into(), "a-2.jar".into(), None).await.unwrap();
        assert_eq!(side("one").1, Some("file"));
        std::env::remove_var("SPECTRA_DATA_DIR");
        std::fs::remove_dir_all(root).unwrap();
    }
}
