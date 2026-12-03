use std::{future::Future, pin::Pin, io::Read};
use lyceris::{minecraft::{config::Config, emitter::Emitter, loader::{Loader, forge::Forge}},
    json::version::meta::vanilla::{self, VersionMeta, Element}};
use serde_json::{json, Value};

/// Handles the two historical Forge installer/profile formats before handing
/// modern processor-based installers to Lyceris.
pub struct CompatibleForge(pub String);

fn vanilla_arguments(meta: &mut VersionMeta) {
    if meta.arguments.is_none() {
        meta.arguments = Some(vanilla::Arguments {
            game: meta.minecraft_arguments.as_deref().unwrap_or_default().replace("${user_properties}", "{}")
                .split_whitespace().map(|s| Element::String(s.into())).collect(),
            jvm: ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"].iter()
                .map(|s| Element::String((*s).into())).collect(),
        });
    }
}

fn read_entry(path: &std::path::Path, entry: &str) -> lyceris::Result<Value> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let mut text = String::new();
    zip.by_name(entry)?.read_to_string(&mut text)?;
    Ok(serde_json::from_str(&text)?)
}

impl Loader for CompatibleForge {
    fn merge<'a>(&'a self, config: &'a Config<()>, mut meta: VersionMeta, emitter: Option<&'a Emitter>)
        -> Pin<Box<dyn Future<Output = lyceris::Result<VersionMeta>> + Send + 'a>> {
        Box::pin(async move {
            let version = config.version_name.clone().unwrap_or_else(|| format!("{}-{}", config.version, self.0));
            let installer = std::env::temp_dir().join(format!("forge-{version}.jar"));
            if !installer.is_file() {
                lyceris::http::downloader::download(format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{version}/forge-{version}-installer.jar"),
                    &installer, emitter, config.client.as_ref()).await?;
            }
            let profile = read_entry(&installer, "install_profile.json")?;
            vanilla_arguments(&mut meta);
            if let Some(old) = profile.get("versionInfo") {
                let mut additions = Vec::new();
                for value in old["libraries"].as_array().into_iter().flatten() {
                    if value["clientreq"] == false { continue; }
                    let mut library = super::legacy_fabric::library(value.clone())?;
                    if library.name.starts_with("net.minecraftforge:forge:") {
                        if let Some(artifact) = library.downloads.as_mut().and_then(|d| d.artifact.as_mut()) {
                            artifact.url = format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{version}/forge-{version}-universal.jar");
                        }
                    }
                    additions.push(library);
                }
                let key = |name: &str| name.split(':').take(2).collect::<Vec<_>>().join(":");
                meta.libraries.retain(|old| !additions.iter().any(|new| key(&old.name) == key(&new.name)));
                meta.libraries.extend(additions);
                meta.arguments.as_mut().unwrap().game = old["minecraftArguments"].as_str().unwrap_or_default()
                    .replace("${user_properties}", "{}").split_whitespace().map(|s| Element::String(s.into())).collect();
                meta.main_class = old["mainClass"].as_str().unwrap_or_default().into();
                return Ok(meta);
            }
            // 1.12.2's updated installer uses processors but still stores its
            // full game command in minecraftArguments, unlike later Forge.
            let mut custom = read_entry(&installer, "version.json")?;
            if custom.get("arguments").is_none() {
                let game: Vec<_> = custom["minecraftArguments"].as_str().unwrap_or_default()
                    .replace("${user_properties}", "{}").split_whitespace().map(str::to_string).collect();
                custom["arguments"] = json!({"jvm": [], "game": game});
                meta.arguments.as_mut().unwrap().game.clear();
            }
            let directory = config.game_dir.join(".forge/profiles").join(&version);
            std::fs::create_dir_all(&directory)?;
            std::fs::write(directory.join(format!("version-{version}.json")), serde_json::to_vec(&custom)?)?;
            Forge(self.0.clone()).merge(config, meta, emitter).await
        })
    }
    // Forge's processor paths use this same version suffix internally.
    fn get_version(&self) -> String { self.0.clone() }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    #[ignore = "runs real isolated Forge clients; set SPECTRA_SMOKE_ROOT and SPECTRA_SMOKE_GAMES"]
    async fn forge_production_jars_render_through_the_launcher_engine() { run("forge").await; }

    #[tokio::test]
    #[ignore = "runs real isolated NeoForge clients; set SPECTRA_SMOKE_ROOT and SPECTRA_SMOKE_GAMES"]
    async fn neoforge_production_jars_render_through_the_launcher_engine() { run("neoforge").await; }

    #[tokio::test]
    #[ignore = "two real clients and a separate wardrobe API; set SPECTRA_SMOKE_ROOT and SPECTRA_WARDROBE_ENDPOINT"]
    async fn two_clients_synchronize_distinct_outfits_and_name_badges() {
        use super::*;
        use lyceris::{auth::AuthMethod, minecraft::{config::{ConfigBuilder, Memory}, emitter::Event, install::install, launch::launch}};
        use std::{path::PathBuf, time::Duration};
        let root = PathBuf::from(std::env::var_os("SPECTRA_SMOKE_ROOT").expect("set the isolated multiplayer root"));
        assert!(root.is_absolute());
        let endpoint = std::env::var("SPECTRA_WARDROBE_ENDPOINT").expect("start the isolated wardrobe API fixture");
        assert!(endpoint.starts_with("http://127.0.0.1:"));
        let mc = std::env::var("SPECTRA_WARDROBE_MC").unwrap_or_else(|_| "1.21.1".into());
        let flavor = std::env::var("SPECTRA_WARDROBE_LOADER").unwrap_or_else(|_| "neoforge".into());
        // Host and guest outfits of each phase, as the wardrobe API fixture changes them.
        let expect = std::env::var("SPECTRA_WARDROBE_EXPECT").unwrap_or_else(|_| "crystal_crown|moth_wings|wisp|fox_tail|wisp|".into());
        let outfits: Vec<Value> = expect.split('|').map(|id| if id.is_empty() { json!([]) } else { json!([id]) }).collect();
        assert_eq!(outfits.len(), 6, "SPECTRA_WARDROBE_EXPECT names host|guest for three phases");
        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().join("Spectra-Cosmetics");
        let module = repository.join(format!("{flavor}-{mc}/build"));
        let (artifact, jar) = if flavor == "fabric" {
            let targets: Vec<Value> = serde_json::from_slice(&std::fs::read(repository.join("versions.json")).unwrap()).unwrap();
            let target = targets.into_iter().find(|target| target["minecraft"] == mc).unwrap();
            let properties = std::fs::read_to_string(repository.join("gradle.properties")).unwrap();
            let version = properties.lines().find_map(|line| line.strip_prefix("mod_version=")).unwrap();
            let jar = module.join("libs").join(format!("spectra-cosmetics-fabric-{mc}-{version}.jar"));
            (target, jar)
        } else {
            let artifact: Value = serde_json::from_slice(&std::fs::read(module.join("selftest-artifact.json")).unwrap()).unwrap();
            let jar = module.join("test-libs").join(artifact["file"].as_str().unwrap());
            (artifact, jar)
        };
        let mut port = {
            let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            socket.local_addr().unwrap().port()
        };
        struct TestChild(tokio::process::Child);
        impl Drop for TestChild { fn drop(&mut self) { let _ = self.0.start_kill(); } }
        let mut children = Vec::new(); let mut proofs = Vec::new(); let mut configurations = Vec::new();
        for (role, username, wear) in [("host", "SpectraHost", "crystal_crown"), ("guest", "SpectraGuest", "moth_wings")] {
            let game = root.join(role);
            std::fs::create_dir_all(game.join("mods")).unwrap(); std::fs::create_dir_all(game.join("config")).unwrap();
            std::fs::copy(&jar, game.join("mods/spectra-cosmetics.jar")).unwrap();
            let token = if role == "host" { "h".repeat(43) } else { "g".repeat(43) };
            std::fs::write(game.join("config/spectra-cosmetics.json"), json!({"wear":[wear],"everyone":false,
                "network":{"endpoint": endpoint,"token":token}}).to_string()).unwrap();
            let nonce = uuid::Uuid::new_v4().to_string();
            let emitter = Emitter::default();
            emitter.on(Event::Console, move |line: String| { println!("MULTIPLAYER_{role} {line}"); }).await;
            let loader: Box<dyn Loader> = if flavor == "forge" {
                Box::new(CompatibleForge(artifact["forge"].as_str().unwrap().into()))
            } else if flavor == "fabric" {
                let version = artifact["loader"].as_str().unwrap().to_string();
                if super::super::legacy_fabric::GAMES.contains(&mc.as_str()) {
                    Box::new(super::super::legacy_fabric::LegacyFabric(version))
                } else { Box::new(lyceris::minecraft::loader::fabric::Fabric(version)) }
            } else { Box::new(super::super::neo_compat::CompatibleNeoForge(artifact["neoforge"].as_str().unwrap().into())) };
            let config = ConfigBuilder::new(game.clone(), mc.clone(), AuthMethod::Offline { username: username.into(),
                    uuid: Some(if role == "host" { "3c5ae9e347974f36a037b32f7977cf02" } else { "c157afbfd3ae3ee2a8edc832d4745939" }.into()) })
                .runtime_dir(root.join("runtimes")).memory(Memory::Megabyte(1536))
                .loader(loader)
                .custom_java_args(vec!["-Dspectra.cosmetics.selftest=true".into(), "-Dspectra.cosmetics.selftest.multiplayer=true".into(), "-Dspectra.cosmetics.launcher=true".into(),
                    format!("-Dspectra.cosmetics.selftest.role={role}"), format!("-Dspectra.cosmetics.selftest.port={port}"),
                    format!("-Dspectra.cosmetics.selftest.nonce={nonce}"), format!("-Dspectra.cosmetics.selftest.expect={expect}")]).build();
            install(&config, Some(&emitter)).await.unwrap();
            proofs.push((game.clone(), nonce, username, role));
            configurations.push((role, game, config, emitter));
        }
        // A running Windows client locks shared processor outputs. Prepare
        // both installations before either client opens those jars.
        for (role, game, mut config, emitter) in configurations {
            for argument in &mut config.custom_java_args {
                if argument.starts_with("-Dspectra.cosmetics.selftest.port=") {
                    *argument = format!("-Dspectra.cosmetics.selftest.port={port}");
                }
            }
            children.push(TestChild(launch(&config, Some(&emitter)).await.unwrap()));
            if role == "host" {
                tokio::time::timeout(Duration::from_secs(150), async {
                    while !game.join("multiplayer-ready").is_file() {
                        if let Some(status) = children.last_mut().unwrap().0.try_wait().unwrap() { panic!("host exited before publishing the test world: {status}"); }
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }).await.expect("host did not publish its isolated LAN world");
                if let Ok(actual) = std::fs::read_to_string(game.join("multiplayer-ready")).unwrap().parse::<u16>() { port = actual; }
            }
        }
        tokio::time::timeout(Duration::from_secs(180), async {
            while proofs.iter().any(|(game, _, _, _)| !game.join("multiplayer-proof.json").is_file()) {
                for child in &mut children {
                    if let Some(status) = child.0.try_wait().unwrap() { panic!("client exited before writing the multiplayer proof: {status}"); }
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }).await.expect("both clients must observe each other");
        for (game, nonce, username, role) in proofs {
          for (phase, suffix) in [(0, "initial"), (1, "live"), (2, "proof")] {
            let path = game.join(format!("multiplayer-{suffix}.json"));
            let proof: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            assert_eq!(proof["nonce"], nonce); assert_eq!(proof["observer"], username);
            assert_eq!(proof["players"], 2); assert!(proof["renderedCosmeticPasses"].as_u64().unwrap() > 0);
            assert_eq!(proof["firstPerson"], true);
            assert!(proof["nameBadges"].as_u64().unwrap() > 0);
            let players = proof["observed"].as_array().unwrap();
            let (host_wear, guest_wear) = (&outfits[phase * 2], &outfits[phase * 2 + 1]);
            assert!(players.iter().all(|p| p["badge"] == true));
            assert!(players.iter().any(|p| p["name"] == "SpectraHost" && p["visibleCosmetics"] == *host_wear));
            assert!(players.iter().any(|p| p["name"] == "SpectraGuest" && p["visibleCosmetics"] == *guest_wear));
            println!("MULTIPLAYER_SYNCHRONIZED {role} {proof}");
          }
        }
        for child in children.iter_mut().rev() { let _ = child.0.kill().await; let _ = child.0.wait().await; }
    }

    #[tokio::test]
    #[ignore = "launches an installed isolated NeoForge 1.21.4 without the mod to compare GL diagnostics"]
    async fn neoforge_graphics_baseline_without_cosmetics() {
        use super::*;
        use lyceris::{auth::AuthMethod, minecraft::{config::{ConfigBuilder, Memory}, emitter::Event, launch::launch}};
        use std::sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}};
        let root = std::path::PathBuf::from(std::env::var_os("SPECTRA_SMOKE_ROOT").expect("set the isolated NeoForge test root"));
        assert!(root.is_absolute());
        let game = root.join("1.21.4");
        let original = game.join("mods/spectra-cosmetics.jar");
        let disabled = game.join("mods/spectra-cosmetics.jar.baseline-disabled");
        std::fs::rename(&original, &disabled).unwrap();
        struct Restore(std::path::PathBuf, std::path::PathBuf);
        impl Drop for Restore { fn drop(&mut self) { let _ = std::fs::rename(&self.1, &self.0); } }
        let _restore = Restore(original, disabled);
        let errors = Arc::new(AtomicUsize::new(0)); let counted = errors.clone();
        let ready = Arc::new(AtomicBool::new(false)); let seen = ready.clone();
        let mod_seen = Arc::new(AtomicBool::new(false)); let unexpected = mod_seen.clone();
        let emitter = Emitter::default();
        emitter.on(Event::Console, move |line: String| {
            if line.contains("OpenGL debug message") && line.contains("type=ERROR") { counted.fetch_add(1, Ordering::Relaxed); }
            if line.contains("Sound engine started") || line.contains("OpenAL initialized") { seen.store(true, Ordering::Relaxed); }
            if line.contains("spectra_cosmetics") { unexpected.store(true, Ordering::Relaxed); }
            println!("{line}");
        }).await;
        let config = ConfigBuilder::new(game, "1.21.4".into(), AuthMethod::Offline { username: "SpectraBaseline".into(), uuid: None })
            .runtime_dir(root.join("runtimes")).memory(Memory::Megabyte(1536))
            .loader(Box::new(super::super::neo_compat::CompatibleNeoForge("21.4.161".into()))).build();
        let mut child = launch(&config, Some(&emitter)).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(35)).await;
        let _ = child.kill().await; let _ = child.wait().await;
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        // Modern NeoForge can buffer stdout; the game's durable log is the
        // authoritative evidence once our child has exited.
        let log = std::fs::read_to_string(config.game_dir.join("logs/latest.log")).unwrap();
        assert!(ready.load(Ordering::Relaxed) || log.contains("minecraft:textures/atlas/gui.png-atlas"),
            "baseline did not reach resource initialization");
        assert!(!mod_seen.load(Ordering::Relaxed) && !log.contains("spectra_cosmetics"),
            "baseline unexpectedly loaded Spectra Cosmetics");
        let durable_errors = log.lines().filter(|l| l.contains("OpenGL debug message") && l.contains("type=ERROR")).count();
        println!("NEOFORGE_GL_BASELINE errors={durable_errors} console_errors={} cosmetics_loaded=false", errors.load(Ordering::Relaxed));
    }

    async fn run(flavor: &str) {
        let label = flavor.to_ascii_uppercase();
        use super::*;
        use lyceris::{auth::AuthMethod, minecraft::{config::{ConfigBuilder, Memory}, emitter::Event, install::install, launch::launch}};
        use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
        let root = std::path::PathBuf::from(std::env::var_os("SPECTRA_SMOKE_ROOT").expect("set an isolated test root"));
        assert!(root.is_absolute());
        let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().join("Spectra-Cosmetics");
        for mc in std::env::var("SPECTRA_SMOKE_GAMES").expect("set exact games").split(',') {
            let module = repository.join(format!("{flavor}-{mc}/build"));
            let artifact_path = module.join("selftest-artifact.json");
            let artifact: Value = serde_json::from_slice(&std::fs::read(if artifact_path.exists() { artifact_path } else { module.join("artifact.json") }).unwrap()).unwrap();
            let game = root.join(mc);
            let mods = game.join("mods"); std::fs::create_dir_all(&mods).unwrap();
            std::fs::copy(module.join(artifact["directory"].as_str().unwrap_or("libs")).join(artifact["file"].as_str().unwrap()), mods.join("spectra-cosmetics.jar")).unwrap();
            let success = Arc::new(AtomicBool::new(false)); let seen = success.clone();
            let fatal = Arc::new(tokio::sync::Notify::new()); let failed = fatal.clone();
            let emitter = Emitter::default();
            emitter.on(Event::Console, move |line: String| {
                if line.contains("SPECTRA_SELFTEST_PASS") { seen.store(true, Ordering::Relaxed); }
                if (line.contains("ERROR") && (line.contains("mixin") || line.contains("spectra_cosmetics")))
                    || line.contains("Missing data pack mod:spectra_cosmetics")
                    || line.contains("Cosmetics are off until the next restart") {
                    failed.notify_one();
                }
                println!("{line}");
            }).await;
            let loader: Box<dyn Loader> = if flavor == "forge" {
                Box::new(CompatibleForge(artifact[flavor].as_str().unwrap().into()))
            } else { Box::new(super::super::neo_compat::CompatibleNeoForge(artifact[flavor].as_str().unwrap().into())) };
            let config = ConfigBuilder::new(game, mc.into(), AuthMethod::Offline { username: "SpectraTest".into(), uuid: None })
                .runtime_dir(root.join("runtimes")).memory(Memory::Megabyte(1536))
                .custom_java_args(vec!["-Dspectra.cosmetics.selftest=true".into(), format!("-Dspectra.cosmetics.selftest.nonce={nonce}", nonce=uuid::Uuid::new_v4())])
                .loader(loader).build();
            println!("{label}_INSTALL {mc}");
            install(&config, Some(&emitter)).await.unwrap();
            let mut child = launch(&config, Some(&emitter)).await.unwrap();
            let status = tokio::select! {
                result = tokio::time::timeout(std::time::Duration::from_secs(240), child.wait()) => match result {
                    Ok(result) => result.unwrap(), Err(_) => { let _ = child.kill().await; panic!("{label} {mc} timed out"); }
                },
                _ = fatal.notified() => { let _ = child.kill().await; panic!("{label} {mc} reported a cosmetics/Mixin error; inspect its log"); }
            };
            assert!(status.success(), "{label} {mc}: {status}");
            let proof: Value = serde_json::from_slice(&std::fs::read(config.game_dir.join("spectra-selftest-result.json")).expect("the game must write its rendering proof")).unwrap();
            let nonce = config.custom_java_args.iter().find_map(|arg| arg.strip_prefix("-Dspectra.cosmetics.selftest.nonce=")).unwrap();
            assert_eq!(proof["nonce"].as_str(), Some(nonce), "{label} {mc} has a stale test result");
            assert!(proof["rendered"].as_u64().unwrap_or(0) > 0 && proof["reload"] == true, "{label} {mc} did not render/reload");
            if std::env::var("SPECTRA_PARTICLE_TEST").as_deref() == Ok("true") {
                assert!(proof["particleQuads"].as_u64().unwrap_or(0) > 0, "{label} {mc} did not draw particles");
            }
            let emissive = std::process::Command::new("python").arg(repository.join("tools/check_emissive.py"))
                .arg(config.game_dir.join("screenshots/9-night.png")).output().unwrap();
            assert!(emissive.status.success(), "{label} {mc} emissive failed: {}{}", String::from_utf8_lossy(&emissive.stdout), String::from_utf8_lossy(&emissive.stderr));
            println!("{label}_RENDER_PROOF {mc}: {proof}; console_marker={}; emissive={}", success.load(Ordering::Relaxed), String::from_utf8_lossy(&emissive.stdout));
            println!("{label}_GAME_PASS {mc}");
        }
    }
}
