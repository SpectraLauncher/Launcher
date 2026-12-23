//! Says in plain terms why a game ended, from what the game, the mod loader and Java wrote,
//! and finds mods whose files are damaged.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::State;

use crate::commands::{launch, modrinth, mods};
use crate::error::AppResult;
use crate::{paths, AppState};

#[derive(Serialize, Debug, PartialEq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Kind { Damaged, Memory, NoMemoryForJava, Java, JavaOption, Disk, Dependencies, Duplicates, Graphics, Mod, Closing, Native }

#[derive(Serialize)]
pub struct Cause {
    kind: Kind,
    /// Lines the loader wrote about it.
    details: Vec<String>,
    mods: Vec<BlamedMod>,
}

#[derive(Serialize)]
pub struct BlamedMod {
    name: String,
    filename: Option<String>,
    project_id: Option<String>,
    version_id: Option<String>,
}

fn has(text: &str, any: &[&str]) -> bool { any.iter().any(|part| text.contains(part)) }

/// The list items right after a heading.
fn list_after(text: &str, heading: &str) -> Vec<String> {
    let Some(at) = text.rfind(heading) else { return Vec::new() };
    text[at..].lines().skip(1).map(str::trim).take_while(|line| line.starts_with('-') || line.starts_with("Mod ID:"))
        .map(|line| plain(line.trim_start_matches(['-', ' ']))).collect()
}

/// Without Minecraft's colour codes.
fn plain(line: &str) -> String {
    let mut chars = line.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() { if c == '§' { chars.next(); } else { out.push(c); } }
    out.trim().to_owned()
}

fn between<'a>(text: &'a str, before: &'a str, after: &'a [char]) -> impl Iterator<Item = &'a str> {
    text.match_indices(before).filter_map(move |(at, _)| {
        let rest = &text[at + before.len()..];
        rest.find(after).map(|end| &rest[..end])
    }).filter(|found| !found.is_empty() && found.len() < 64)
}

/// The causes, the most certain first, with what the loader said or the ids of the mods.
fn read_causes(text: &str) -> Vec<(Kind, Vec<String>)> {
    let mut causes = Vec::new();
    if has(text, &["Could not reserve enough space for", "insufficient memory for the Java Runtime", "Native memory allocation"]) {
        causes.push((Kind::NoMemoryForJava, vec![]));
    } else if has(text, &["java.lang.OutOfMemoryError"]) {
        causes.push((Kind::Memory, vec![]));
    }
    if has(text, &["UnsupportedClassVersionError", "Unsupported class file major version"]) { causes.push((Kind::Java, vec![])); }
    let options: Vec<String> = text.lines().map(str::trim).filter(|line| ["Unrecognized VM option", "Unrecognized option:", "Invalid maximum heap size", "Invalid initial heap size", "Improperly specified VM option", "Conflicting collector combinations"].iter().any(|start| line.starts_with(start)))
        .map(str::to_owned).collect();
    if !options.is_empty() { causes.push((Kind::JavaOption, options)); }
    if has(text, &["No space left on device", "There is not enough space on the disk"]) { causes.push((Kind::Disk, vec![])); }

    let mut wrong = list_after(text, "potential solution has been determined");
    if wrong.is_empty() { wrong = list_after(text, "Missing or unsupported mandatory dependencies"); }
    if wrong.is_empty() {
        wrong = text.lines().filter_map(|line| {
            let line = plain(line.trim().trim_start_matches(['-', ' ']));
            (line.starts_with("Mod ") && line.contains(" requires ")).then_some(line)
        }).collect();
    }
    wrong.dedup();
    wrong.truncate(8);
    if !wrong.is_empty() || has(text, &["Incompatible mods found", "Some of your mods are incompatible"]) { causes.push((Kind::Dependencies, wrong)); }
    if has(text, &["Found duplicate mods", "Found a duplicate mod", "DuplicateModsFoundException"]) { causes.push((Kind::Duplicates, vec![])); }

    // The game itself falls in the graphics driver, or gets no window from it.
    let frame = text.split("# Problematic frame:").nth(1).map(|rest| rest.lines().take(2).collect::<String>().to_lowercase()).unwrap_or_default();
    if has(&frame, &["atio", "atig", "amdvlk", "nvoglv", "nvd3d", "ig4", "ig7", "ig8", "ig9", "igd", "igxe", "radeonsi", "libglx", "iris_dri"])
        || has(text, &["Pixel format not accelerated", "GLFW error 65542", "GLFW error 65543", "does not appear to support OpenGL", "Failed to create the GLFW window"]) {
        causes.push((Kind::Graphics, vec![]));
    } else if let Some(library) = frame.split_once('[').and_then(|(_, rest)| rest.split(['+', ']']).next()).filter(|_| causes.is_empty()) {
        causes.push((Kind::Native, vec![library.to_owned()]));
    }

    // Minecraft gives itself 15 seconds to close.
    if has(text, &["Watchdog (Client shutdown", "Description: Game shutdown"]) { causes.push((Kind::Closing, vec![])); }

    let mut blamed: Vec<String> = Vec::new();
    for (before, after) in [("Mixin apply for mod ", &[' '][..]), ("due to errors, provided by '", &['\''])] {
        blamed.extend(between(text, before, after).map(str::to_owned));
    }
    // `x.mixins.json:Class from mod x->…` appears in warnings too, so only a failure counts.
    for line in text.lines().filter(|line| line.contains(".json:") && !line.contains("/WARN]") && has(line, &["ERROR", "FATAL", "Exception", "InjectionError", "failed"])) {
        blamed.extend(line.split(" from mod ").nth(1).and_then(|rest| rest.split("->").next()?.split([' ', ']', ',', ':']).next()).map(str::to_owned));
    }
    for line in text.lines().filter(|line| line.trim_start().starts_with("Suspected Mod")) {
        blamed.extend(line.split(',').filter_map(|part| part.rsplit_once('(').and_then(|(_, id)| id.split(')').next()).map(|id| id.trim().to_owned())));
    }
    for line in text.lines().filter(|line| line.contains("has failed to load correctly")) {
        blamed.extend(line.rsplit_once('(').and_then(|(_, id)| id.split(')').next()).map(str::to_owned));
    }
    if blamed.is_empty() { blamed.extend(mixed_in(text)); }
    let mut seen = std::collections::HashSet::new();
    blamed.retain(|id| !["minecraft", "java", "fabricloader", "forge", "neoforge", "unknown", ""].contains(&id.as_str()) && seen.insert(id.clone()));
    if !blamed.is_empty() { causes.push((Kind::Mod, blamed)); }
    causes
}

/// The mod whose change to the game's own code stands nearest to where it fell. Mixin names
/// such a function `handler$abc123$mod-id$name`.
fn mixed_in(text: &str) -> Option<String> {
    let report = &text[text.rfind("\nDescription: ")?..];
    let trace = report.split("A detailed walkthrough").next()?;
    trace.lines().map(str::trim).filter(|line| line.starts_with("at ")).take(12).enumerate().find_map(|(depth, frame)| {
        let parts: Vec<&str> = frame.split('$').collect();
        parts.windows(3).find_map(|part| {
            let code = part[1].as_bytes();
            let is_code = code.len() == 6 && code[..3].iter().all(u8::is_ascii_lowercase) && code[3..].iter().all(u8::is_ascii_digit);
            // A wrapper holds everything that runs inside it, so far from the fall it says nothing.
            let is_near = depth < 4 || !part[0].rsplit('.').next().is_some_and(|name| name.starts_with("wrap"));
            (is_code && is_near && !part[2].starts_with("fabric-")).then(|| part[2].to_owned())
        })
    })
}

/// Whether every file inside the jar can be read and matches its checksum.
fn is_whole(jar: &Path) -> bool {
    let Ok(file) = std::fs::File::open(jar) else { return true };
    let Ok(mut zip) = zip::ZipArchive::new(std::io::BufReader::new(file)) else { return false };
    (0..zip.len()).all(|i| match zip.by_index(i) {
        Ok(mut entry) => std::io::copy(&mut entry, &mut std::io::sink()).is_ok(),
        // Packed in a way only Java knows is not damage.
        Err(e) => matches!(e, zip::result::ZipError::UnsupportedArchive(_)),
    })
}

fn damaged(jars: &[PathBuf]) -> Vec<PathBuf> {
    let share = jars.len().div_ceil(4).max(1);
    std::thread::scope(|scope| {
        let parts: Vec<_> = jars.chunks(share).map(|part| scope.spawn(|| part.iter().filter(|jar| !is_whole(jar)).cloned().collect::<Vec<_>>())).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap_or_default()).collect()
    })
}

fn recent(path: &Path) -> bool {
    path.metadata().and_then(|m| m.modified()).is_ok_and(|at| SystemTime::now().duration_since(at).unwrap_or_default() < Duration::from_secs(600))
}

fn explain(id: &str, report: Option<&str>, console: String) -> AppResult<Vec<Cause>> {
    let game = paths::instance_game_dir(id);
    let mut text = console;
    let read = |path: &Path| std::fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    let java_reports = std::fs::read_dir(&game).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("hs_err_pid")));
    for path in java_reports.chain([game.join("logs/latest.log")]).filter(|path| recent(path)) {
        text.push('\n');
        text.push_str(&read(&path));
    }
    if let Some(report) = report.filter(|report| *report != launch::CONSOLE_LOG) { text.push('\n'); text.push_str(&super::content::read_log_text(id, report)?); }

    let jars: Vec<PathBuf> = std::fs::read_dir(game.join("mods")).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|path| path.extension().is_some_and(|e| e == "jar")).collect();
    let items = modrinth::read_content_index(id).items;
    let blame = |jar: &Path| {
        let filename = jar.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let item = items.iter().find(|item| item.filename == filename);
        let of = |value: &str| (!value.is_empty()).then(|| value.to_owned());
        BlamedMod {
            name: item.map_or_else(|| filename.clone(), |item| item.name.clone()),
            project_id: item.and_then(|item| of(&item.project_id)), version_id: item.and_then(|item| of(&item.version_id)), filename: Some(filename),
        }
    };

    let mut causes = Vec::new();
    let broken = damaged(&jars);
    if !broken.is_empty() { causes.push(Cause { kind: Kind::Damaged, details: vec![], mods: broken.iter().map(|jar| blame(jar)).collect() }); }
    for (kind, lines) in read_causes(&text) {
        // Fabric calls a file it cannot open an incompatible mod.
        if kind == Kind::Dependencies && lines.is_empty() && !broken.is_empty() { continue; }
        if kind != Kind::Mod {
            causes.push(Cause { kind, details: lines, mods: vec![] });
            continue;
        }
        let known: Vec<_> = jars.iter().map(|jar| (jar, mods::jar_needs(jar))).collect();
        let mods = lines.into_iter().map(|id| {
            // The mod's own id comes first; after it, the ones it carries inside.
            let jar = known.iter().find(|(_, jar)| jar.gives.first() == Some(&id)).or_else(|| known.iter().find(|(_, jar)| jar.gives.contains(&id)));
            jar.map_or(BlamedMod { name: id, filename: None, project_id: None, version_id: None }, |(jar, _)| blame(jar))
        }).collect();
        causes.push(Cause { kind, details: vec![], mods });
    }
    Ok(causes)
}

#[tauri::command]
pub async fn explain_crash(state: State<'_, AppState>, id: String, rel: Option<String>) -> AppResult<Vec<Cause>> {
    let console = launch::console_text(&state, &id);
    crate::blocking(move || explain(&id, rel.as_deref(), console)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn crashes_get_their_cause() {
        let one = |text: &str| { let causes = read_causes(text); assert_eq!(causes.len(), 1, "{text}: {causes:?}"); causes.into_iter().next().unwrap() };
        assert_eq!(one("Exception in thread \"main\" java.lang.OutOfMemoryError: Java heap space").0, Kind::Memory);
        assert_eq!(one("Error occurred during initialization of VM\nCould not reserve enough space for 33554432KB object heap").0, Kind::NoMemoryForJava);
        assert_eq!(one("java.lang.UnsupportedClassVersionError: a/B has been compiled by a more recent version").0, Kind::Java);
        assert_eq!(one("# Problematic frame:\n# C  [lwjgl_vma.dll+0xd2f5]\n#"), (Kind::Native, vec!["lwjgl_vma.dll".into()]));
        assert_eq!(one("Unrecognized VM option 'UseMagic'\nError: Could not create the Java Virtual Machine."), (Kind::JavaOption, vec!["Unrecognized VM option 'UseMagic'".into()]));
        assert_eq!(one("Description: Client shutdown from post-main\n\njava.lang.Error: Watchdog (Client shutdown from post-main)").0, Kind::Closing);
        assert_eq!(one("# A fatal error\n# Problematic frame:\n# C  [atio6axx.dll+0x1a2b]\n").0, Kind::Graphics);
        assert_eq!(one("[main/ERROR]: Incompatible mods found!\nA potential solution has been determined:\n\t - Install fabric-api, any version.\n\t - Remove mod 'Old' (old) 1.0.\nMore details:\n\t - Mod 'X' (x) 1 requires any version of fabric-api, which is missing!").1,
            ["Install fabric-api, any version.", "Remove mod 'Old' (old) 1.0."]);
        assert_eq!(one("Missing or unsupported mandatory dependencies:\n\tMod ID: 'geckolib', Requested by: 'mobs', Expected range: '[4,)', Actual version: '[MISSING]'\n").1.len(), 1);
        assert_eq!(one("- Mod §ecreate§r requires §6flywheel§r §o1.0 or above§r\nCurrently, §6flywheel§r is not installed").1, ["Mod create requires flywheel 1.0 or above"]);
        assert_eq!(one("RuntimeException: Mixin apply for mod sodium failed sodium.mixins.json").1, ["sodium"]);
        assert_eq!(one("Could not execute entrypoint stage 'main' due to errors, provided by 'lithium'!").1, ["lithium"]);
        assert_eq!(one("Suspected Mods: Create (create), Minecraft (minecraft)\n").1, ["create"]);
        assert_eq!(one("Caused by: x.InjectionError: Critical injection failure: Redirector a$b(FFF)F in the_sift.client.mixins.json:FogMixin from mod the_sift failed injection check").1, ["the_sift"]);
        assert_eq!(one("[main/ERROR]: Mixin failed: a.mixins.json:B from mod iris-extra->@Inject::c").1, ["iris-extra"]);
        let trace = |frames: &[&str]| format!("\nDescription: Render Frame\n\nx.Error: no\n\tat {}\n\nA detailed walkthrough of the error", frames.join("\n\tat "));
        assert_eq!(one(&trace(&["a.B.c(B.java:1)", "a.B.handler$cdg001$c2me-opts$postInit(B.java:2)"])).1, ["c2me-opts"]);
        assert!(read_causes(&trace(&["a", "b", "c", "d", "a.B.wrapMethod$ejn000$dynamic_fps$render(B.java:2)", "a.B.lambda$tick$0(B.java)"])).is_empty());
        assert!(read_causes("[main/WARN]: @Mixin target a.b not found x.mixins.json:C from mod iris-extra\n[main/INFO]: Stopping!").is_empty());
    }

    #[test]
    fn a_cut_or_changed_jar_is_damaged() {
        let root = std::env::temp_dir().join(format!("spectra-damaged-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let good = root.join("good.jar");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&good).unwrap());
        zip.start_file("a.class", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
        zip.write_all(b"these bytes have a checksum").unwrap();
        zip.finish().unwrap();
        let mut bytes = std::fs::read(&good).unwrap();
        std::fs::write(root.join("cut.jar"), &bytes[..bytes.len() / 2]).unwrap();
        let at = bytes.windows(5).position(|part| part == b"bytes").unwrap();
        bytes[at] ^= 1;
        std::fs::write(root.join("changed.jar"), &bytes).unwrap();
        assert_eq!(damaged(&[good, root.join("cut.jar"), root.join("changed.jar")]), [root.join("cut.jar"), root.join("changed.jar")]);
        std::fs::remove_dir_all(root).unwrap();
    }

    fn jar(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    /// Ends the game from the inside a moment after it started.
    const AGENT: &str = r#"
        package kit;
        public class Fall {
            public static void premain(String how) {
                Thread thread = new Thread(() -> {
                    try {
                        Thread.sleep(6000);
                        java.lang.reflect.Field field = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
                        field.setAccessible(true);
                        if (how.equals("native")) ((sun.misc.Unsafe) field.get(null)).putAddress(8, 1);
                        if (how.equals("report") || how.equals("slow")) {
                            new java.io.File("crash-reports").mkdirs();
                            String why = how.equals("slow") ? "java.lang.Error: Watchdog (Client shutdown from post-main)" : "Suspected Mods: Own (own)";
                            java.nio.file.Files.write(java.nio.file.Paths.get("crash-reports/crash-1-client.txt"), why.getBytes());
                        }
                        if (how.equals("last words")) System.err.println("java.lang.OutOfMemoryError: the very last line");
                        Runtime.getRuntime().halt(how.equals("last words") ? 1 : 0);
                    } catch (Throwable e) { e.printStackTrace(); }
                });
                thread.setDaemon(true);
                thread.start();
            }
        }"#;

    /// One way to fall: the game, what to break, then what the player should be told and shown.
    struct Fall {
        name: &'static str,
        mc: &'static str,
        loader: serde_json::Value,
        memory_mb: u64,
        java_args: Vec<String>,
        mods: Vec<(&'static str, Vec<(&'static str, &'static str)>)>,
        /// Close the window, or end the process, once the game wrote this.
        end_after: Option<(&'static str, bool)>,
        old_java: bool,
        causes: Option<Vec<Kind>>,
        shown: &'static str,
    }

    async fn fall(fall: Fall) -> Result<String, String> {
        use crate::commands::{game, launch::{crash_info, game_config, kill_process_tree, to_lyceris_loader}};
        use lyceris::auth::AuthMethod;
        let id = format!("fall-{}", fall.name);
        let dir = paths::instance_game_dir(&id);
        let _ = std::fs::remove_dir_all(paths::instance_dir(&id));
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        for (name, files) in &fall.mods { jar(&dir.join("mods").join(name), files); }
        if fall.name == "damaged" { std::fs::write(dir.join("mods/cut.jar"), b"PK\x03\x04 half of a file").unwrap(); }

        let builder = game_config(&id, fall.mc, AuthMethod::Offline { username: "SpectraTest".into(), uuid: None }, fall.memory_mb).custom_java_args(fall.java_args);
        let mut started = match to_lyceris_loader(&serde_json::from_value(fall.loader).unwrap(), fall.mc) {
            None => { let config = builder.build(); game::install(&config, None, true).await.unwrap(); game::command(&config).await.unwrap() }
            Some(loader) => { let config = builder.loader(loader).build(); game::install(&config, None, true).await.unwrap(); game::command(&config).await.unwrap() }
        };
        if fall.old_java { started.java = crate::commands::java::java_in(&paths::runtimes_dir().join("jre-legacy")); }

        let console = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let printed = console.clone();
        let since = SystemTime::now();
        let mut game = started.start(move |line| { let mut text = printed.lock().unwrap(); text.push_str(&line); text.push('\n'); }).await.unwrap();
        let pid = game.child.id().unwrap();
        let mut ended = false;
        let status = loop {
            tokio::select! {
                status = game.wait() => break status.unwrap(),
                _ = tokio::time::sleep(Duration::from_millis(500)) => {}
            }
            let wrote = |text: &str| console.lock().unwrap().contains(text);
            if let Some((text, force)) = fall.end_after.filter(|(text, _)| !ended && wrote(text)) {
                tokio::time::sleep(Duration::from_secs(4)).await;
                println!("FALL {}: ending after {text:?}", fall.name);
                kill_process_tree(pid, force).unwrap();
                ended = true;
            }
            if since.elapsed().unwrap() > Duration::from_secs(100) {
                kill_process_tree(pid, true).unwrap();
                std::fs::write(dir.join("console.txt"), console.lock().unwrap().as_str()).unwrap();
                return Err(format!("{}: still running after 100 s", fall.name));
            }
        };
        let console = console.lock().unwrap().clone();
        std::fs::write(dir.join("console.txt"), &console).unwrap();
        let info = crash_info(&id, status.code(), !status.success(), since, &console);
        let Some(info) = info else {
            let line = format!("{}: code {:?}, not a crash", fall.name, status.code());
            return if fall.causes.is_none() { Ok(line) } else { Err(line) };
        };
        let rel = info.crash_report_rel.unwrap_or_default();
        let shown = crate::commands::content::read_log_text(&id, &rel).unwrap_or_default();
        let causes = explain(&id, Some(&rel), console).unwrap();
        let line = format!("{}: code {:?}, shows {rel} ({} lines), causes {:?}", fall.name, info.code, shown.lines().count(),
            causes.iter().map(|cause| (cause.kind, &cause.details, cause.mods.iter().map(|m| &m.name).collect::<Vec<_>>())).collect::<Vec<_>>());
        let right = fall.causes.is_some_and(|expected| expected == causes.iter().map(|cause| cause.kind).collect::<Vec<_>>());
        if right && rel.starts_with(fall.shown) && !shown.trim().is_empty() { Ok(line) } else { Err(line) }
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "crashes real games and needs javac; set SPECTRA_DATA_DIR to an isolated folder"]
    async fn every_kind_of_crash_is_noticed_and_explained() {
        assert!(std::env::var_os("SPECTRA_DATA_DIR").is_some(), "never run this on the player's own data");
        let kit = paths::data_root().join("fall-kit");
        std::fs::create_dir_all(&kit).unwrap();
        std::fs::write(kit.join("Fall.java"), AGENT).unwrap();
        std::fs::write(kit.join("manifest.txt"), "Premain-Class: kit.Fall\n").unwrap();
        for (program, args) in [("javac", vec!["-nowarn", "-source", "8", "-target", "8", "-d", "out", "Fall.java"]), ("jar", vec!["cfm", "fall.jar", "manifest.txt", "-C", "out", "."])] {
            assert!(std::process::Command::new(program).args(args).current_dir(&kit).status().unwrap().success());
        }
        let agent = |how: &str| vec![format!("-javaagent:{}={how}", kit.join("fall.jar").display())];
        let vanilla = || serde_json::json!({ "type": "vanilla" });
        let fabric = || serde_json::json!({ "type": "fabric", "version": "0.20.1" });
        let neoforge = || serde_json::json!({ "type": "neoforge", "version": "21.1.268" });
        let new = |name, loader, causes: Option<Vec<Kind>>, shown| Fall { name, mc: "1.21.1", loader, memory_mb: 1536, java_args: vec![], mods: vec![], end_after: None, old_java: false, causes, shown };
        let console = "logs/spectra-console.log";
        let falls = vec![
            Fall { java_args: vec!["-Xms4000G".into(), "-Xmx4000G".into()], ..new("too-much-memory", vanilla(), Some(vec![Kind::NoMemoryForJava]), "hs_err_pid") },
            Fall { memory_mb: 110, ..new("too-little-memory", vanilla(), Some(vec![Kind::Memory]), "") },
            Fall { java_args: vec!["-XX:+UseMagic".into()], ..new("java-option", vanilla(), Some(vec![Kind::JavaOption]), console) },
            Fall { old_java: true, ..new("old-java", vanilla(), Some(vec![Kind::Java]), console) },
            Fall { java_args: agent("native"), ..new("java-itself", vanilla(), Some(vec![Kind::Native]), "hs_err_pid") },
            Fall { java_args: agent("report"), ..new("quiet", vanilla(), Some(vec![Kind::Mod]), "crash-reports/") },
            Fall { java_args: agent("last words"), ..new("last-words", vanilla(), Some(vec![Kind::Memory]), console) },
            Fall { java_args: agent("slow"), ..new("slow-to-close", vanilla(), None, "") },
            Fall { java_args: agent("nothing"), ..new("closed", vanilla(), None, "") },
            Fall { end_after: Some(("Setting user", true)), ..new("killed", vanilla(), Some(vec![]), console) },
            Fall { java_args: vec!["-Djava.awt.headless=true".into()], mods: vec![("needs.jar", vec![("fabric.mod.json", r#"{"schemaVersion":1,"id":"needs","version":"1","name":"Needs","depends":{"nothere":">=2"}}"#)])],
                ..new("missing-mod", fabric(), Some(vec![Kind::Dependencies]), console) },
            Fall { mods: vec![("broken.jar", vec![("fabric.mod.json", r#"{"schemaVersion":1,"id":"broken","version":"1","name":"Broken","entrypoints":{"main":["no.such.Mod"]}}"#)])],
                ..new("broken-mod", fabric(), Some(vec![Kind::Mod]), "crash-reports/") },
            Fall { java_args: vec!["-Djava.awt.headless=true".into()], ..new("damaged", fabric(), Some(vec![Kind::Damaged]), console) },
            Fall { mods: vec![("needs.jar", vec![("META-INF/neoforge.mods.toml", "modLoader=\"lowcodefml\"\nloaderVersion=\"[1,)\"\nlicense=\"MIT\"\n[[mods]]\nmodId=\"needs\"\nversion=\"1\"\ndisplayName=\"Needs\"\n[[dependencies.needs]]\nmodId=\"nothere\"\ntype=\"required\"\nversionRange=\"[2,)\"\nordering=\"NONE\"\nside=\"BOTH\"\n")])],
                end_after: Some(("to a broken mod state", false)), ..new("missing-mod-neoforge", neoforge(), Some(vec![Kind::Dependencies]), "crash-reports/") },
            Fall { mc: "1.20.1", mods: vec![("needs.jar", vec![("META-INF/mods.toml", "modLoader=\"lowcodefml\"\nloaderVersion=\"[1,)\"\nlicense=\"MIT\"\n[[mods]]\nmodId=\"needs\"\nversion=\"1\"\ndisplayName=\"Needs\"\n[[dependencies.needs]]\nmodId=\"nothere\"\nmandatory=true\nversionRange=\"[2,)\"\nordering=\"NONE\"\nside=\"BOTH\"\n")])],
                end_after: Some(("to a broken mod state", false)), ..new("missing-mod-forge", serde_json::json!({ "type": "forge", "version": "47.4.32" }), Some(vec![Kind::Dependencies]), "") },
        ];
        let only = std::env::var("SPECTRA_FALL_ONLY").ok();
        let at_once = std::sync::Arc::new(tokio::sync::Semaphore::new(4));
        let mut running = tokio::task::JoinSet::new();
        for one in falls.into_iter().filter(|one| only.as_deref().is_none_or(|only| only.split(',').any(|name| name == one.name))) {
            let at_once = at_once.clone();
            running.spawn(async move { let _turn = at_once.acquire_owned().await.unwrap(); fall(one).await });
        }
        let mut wrong = Vec::new();
        while let Some(result) = running.join_next().await {
            match result.unwrap() { Ok(line) => println!("FALL ok    {line}"), Err(line) => { println!("FALL WRONG {line}"); wrong.push(line); } }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
