//! Legacy Fabric uses the ordinary Fabric Loader, with its own intermediary
//! mappings and LWJGL 2 libraries. Keep those native classifiers intact.
use std::{future::Future, pin::Pin};

use lyceris::{
    json::version::meta::vanilla::{self, Element, VersionMeta},
    minecraft::{config::Config, emitter::Emitter, loader::Loader, parse::parse_lib_path},
};
use serde::Deserialize;
use serde_json::{json, Value};

pub const GAMES: &[&str] = &["1.8.9", "1.12.2"];
pub const META: &str = "https://meta.legacyfabric.net/v2";

pub struct LegacyFabric(pub String);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    inherits_from: String,
    main_class: String,
    libraries: Vec<Value>,
    arguments: Option<ProfileArguments>,
}

#[derive(Deserialize)]
struct ProfileArguments {
    #[serde(default)]
    jvm: Vec<Element>,
    #[serde(default)]
    game: Vec<Element>,
}

pub(crate) fn library(mut value: Value) -> lyceris::Result<vanilla::Library> {
    let name = value["name"].as_str().ok_or_else(|| lyceris::Error::Parse("library name".into()))?.to_string();
    let base = value["url"].as_str().unwrap_or("https://libraries.minecraft.net/").trim_end_matches('/').to_string();
    if value["downloads"].is_null() {
        let file = |coordinate: &str, sha1: &str, size: i64| -> lyceris::Result<Value> {
            let path = parse_lib_path(coordinate)?;
            Ok(json!({"path": path, "url": format!("{base}/{path}"), "sha1": sha1, "size": size}))
        };
        if let Some(natives) = value["natives"].as_object() {
            let mut classifiers = serde_json::Map::new();
            for classifier in natives.values().filter_map(Value::as_str) {
                classifiers.insert(classifier.to_string(), file(&format!("{name}:{classifier}"), "", 0)?);
            }
            value["downloads"] = json!({"classifiers": classifiers});
        } else {
            value["downloads"] = json!({"artifact": file(&name, value["sha1"].as_str().unwrap_or(""), value["size"].as_i64().unwrap_or(0))?});
        }
    }
    Ok(serde_json::from_value(value)?)
}

fn merge_profile(mut meta: VersionMeta, profile: Profile) -> lyceris::Result<VersionMeta> {
    if profile.inherits_from != meta.id || !GAMES.contains(&meta.id.as_str()) {
        return Err(lyceris::Error::UnknownVersion("Legacy Fabric game".into()));
    }
    let additions = profile.libraries.into_iter().map(library).collect::<lyceris::Result<Vec<_>>>()?;
    let key = |name: &str| name.split(':').take(2).collect::<Vec<_>>().join(":");
    meta.libraries.retain(|old| !additions.iter().any(|new| key(&new.name) == key(&old.name)));
    meta.libraries.extend(additions);
    // Lyceris uses an empty substitution for this obsolete argument; old
    // Minecraft expects a JSON object even for an offline profile.
    if let Some(arguments) = &mut meta.minecraft_arguments {
        *arguments = arguments.replace("${user_properties}", "{}");
    }
    if let Some(extra) = profile.arguments {
        let arguments = meta.arguments.get_or_insert_with(|| vanilla::Arguments {
            game: meta.minecraft_arguments.as_deref().unwrap_or_default().split_whitespace().map(|s| Element::String(s.into())).collect(),
            jvm: ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"].iter().map(|s| Element::String((*s).into())).collect(),
        });
        arguments.jvm.extend(extra.jvm);
        arguments.game.extend(extra.game);
    }
    meta.main_class = profile.main_class;
    Ok(meta)
}

impl Loader for LegacyFabric {
    fn merge<'a>(&'a self, config: &'a Config<()>, meta: VersionMeta, _emitter: Option<&'a Emitter>)
        -> Pin<Box<dyn Future<Output = lyceris::Result<VersionMeta>> + Send + 'a>> {
        Box::pin(async move {
            let url = format!("{META}/versions/loader/{}/{}/profile/json", meta.id, self.0);
            let profile: Profile = lyceris::http::fetch::fetch(url, config.client.as_ref()).await?;
            merge_profile(meta, profile)
        })
    }
    fn get_version(&self) -> String { format!("legacy-fabric-{}", self.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_libraries_keep_their_classifiers_and_extraction_rules() {
        let lib = library(json!({"name":"org.lwjgl.lwjgl:lwjgl-platform:2.9.4+legacyfabric.18", "url":"https://maven.legacyfabric.net/",
            "natives":{"windows":"natives-windows", "linux":"natives-linux", "osx":"natives-osx"}, "extract":{"exclude":["META-INF/"]}})).unwrap();
        assert_eq!(lib.natives.unwrap().windows.as_deref(), Some("natives-windows"));
        assert_eq!(lib.extract.unwrap().exclude, vec!["META-INF/"]);
        let downloads = lib.downloads.unwrap();
        assert!(downloads.artifact.is_none());
        let native = downloads.classifiers.unwrap().natives_windows.unwrap();
        assert!(native.url.ends_with("/lwjgl-platform-2.9.4+legacyfabric.18-natives-windows.jar"));
    }

    #[test]
    fn ordinary_libraries_get_a_complete_download_record() {
        let lib = library(json!({"name":"net.legacyfabric:intermediary:1.8.9", "url":"https://maven.legacyfabric.net/"})).unwrap();
        let file = lib.downloads.unwrap().artifact.unwrap();
        assert_eq!(file.path.as_deref(), Some("net/legacyfabric/intermediary/1.8.9/intermediary-1.8.9.jar"));
        assert_eq!(file.url, "https://maven.legacyfabric.net/net/legacyfabric/intermediary/1.8.9/intermediary-1.8.9.jar");
    }

    #[tokio::test]
    #[ignore = "downloads and runs isolated test clients; set SPECTRA_SMOKE_ROOT and build self-test jars first"]
    async fn legacy_profiles_install_and_render_through_the_launcher_engine() {
        use lyceris::{auth::AuthMethod, minecraft::{config::{ConfigBuilder, Memory}, emitter::Event, install::install, launch::launch}};
        use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

        let root = std::path::PathBuf::from(std::env::var_os("SPECTRA_SMOKE_ROOT").expect("set an isolated test root"));
        assert!(root.is_absolute());
        let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().join("Spectra-Cosmetics");
        for mc in GAMES {
            let jar_dir = repository.join(format!("fabric-{mc}/build/libs"));
            let mut jars: Vec<_> = std::fs::read_dir(jar_dir).unwrap().flatten().map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|extension| extension == "jar") && !path.to_string_lossy().contains("sources") && !path.to_string_lossy().contains("-dev"))
                .collect();
            jars.sort_by_key(|path| std::fs::metadata(path).unwrap().modified().unwrap());
            let jar = jars.last().expect("build the production self-test jar");
            println!("Installing isolated Legacy Fabric {mc}");
            let success = Arc::new(AtomicBool::new(false));
            let seen = success.clone();
            let emitter = Emitter::default();
            emitter.on(Event::Console, move |line: String| {
                if line.contains("SPECTRA_SELFTEST_PASS") { seen.store(true, Ordering::Relaxed); }
                println!("{line}");
            }).await;
            let config = ConfigBuilder::new(root.join(mc), (*mc).to_string(), AuthMethod::Offline { username: "SpectraTest".into(), uuid: None })
                .runtime_dir(root.join("runtimes"))
                .memory(Memory::Megabyte(1536))
                .custom_java_args(vec!["-Dspectra.cosmetics.selftest=true".into(), format!("-Dfabric.addMods={}", jar.display())])
                .loader(Box::new(LegacyFabric("0.18.4".into())))
                .build();
            install(&config, Some(&emitter)).await.unwrap();
            let mut child = launch(&config, Some(&emitter)).await.unwrap();
            let status = match tokio::time::timeout(std::time::Duration::from_secs(180), child.wait()).await {
                Ok(result) => result.unwrap(),
                Err(_) => { let _ = child.kill().await; panic!("Legacy Fabric {mc} timed out"); }
            };
            assert!(status.success(), "Legacy Fabric {mc} exited with {status}");
            assert!(success.load(Ordering::Relaxed), "Legacy Fabric {mc} did not complete its rendering test");
        }
    }
}
