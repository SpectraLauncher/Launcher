//! Keeps the game's files ready and builds the command that starts it.
//!
//! Versions, libraries, assets and Java live outside the instance. The launcher runs
//! programs listed in a version's metadata, so a mod must never be able to change it.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lyceris::auth::AuthMethod;
use lyceris::json::version::asset_index::AssetIndex;
use lyceris::json::version::meta::vanilla::{Action, Element, File, Library, Name, Rule, Value, VersionMeta};
use lyceris::minecraft::config::{Config, Memory};
use lyceris::minecraft::emitter::Emitter;
use lyceris::minecraft::loader::Loader;
use lyceris::minecraft::{CLASSPATH_SEPARATOR, TARGET_ARCH};
use modrinth_sandbox::{SandboxChild, SandboxCommand, SandboxEnv, SandboxExitStatus, SandboxStdio};

use crate::commands::storage::size_of;
use crate::error::{AppError, AppResult};
use crate::store;

/// How long complete files are used without asking Mojang for a newer Java and checking every hash.
const RECHECK_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

fn os_name() -> Name {
    if cfg!(windows) { Name::Windows } else if cfg!(target_os = "macos") { Name::Osx } else { Name::Linux }
}

/// The last matching rule decides. The launcher has none of the features a rule can ask for.
fn allowed(rules: &[Rule]) -> bool {
    rules.iter().fold(rules.is_empty(), |allowed, rule| {
        let applies = rule.features.is_none()
            && rule.os.as_ref().is_none_or(|os| {
                os.name.as_ref().is_none_or(|name| *name == os_name())
                    && os.arch.as_ref().is_none_or(|arch| arch == TARGET_ARCH)
            });
        if applies { rule.action == Action::Allow } else { allowed }
    })
}

fn used(library: &Library) -> bool {
    library.rules.as_deref().is_none_or(allowed)
}

fn artifact(library: &Library) -> Option<(&File, &str)> {
    let file = library.downloads.as_ref()?.artifact.as_ref()?;
    Some((file, file.path.as_deref()?))
}

/// The jar with this system's native libraries, which old versions unpack before they start.
fn natives_jar(library: &Library) -> Option<(&File, &str)> {
    let classifiers = library.downloads.as_ref()?.classifiers.as_ref()?;
    let file = match os_name() {
        Name::Windows => classifiers.natives_windows.as_ref(),
        Name::Linux => classifiers.natives_linux.as_ref(),
        _ => classifiers.natives_osx.as_ref().or(classifiers.natives_macos.as_ref()),
    }?;
    Some((file, file.path.as_deref()?))
}

fn on_classpath(library: &Library) -> bool {
    !library.skip_args && library.natives.is_none() && used(library)
}

/// A file with the size its metadata gives, where the metadata gives one.
fn intact(path: &Path, size: i64) -> bool {
    path.metadata().is_ok_and(|m| m.is_file() && (size <= 0 || m.len() == size as u64))
}

/// Where the files of one version are. Owned, so checking them can leave the async threads.
#[derive(Clone)]
struct Files {
    mc: String,
    meta: PathBuf,
    jar: PathBuf,
    checked: PathBuf,
    natives: PathBuf,
    /// Lyceris would unpack natives here, shared by loaders that need different ones.
    engine_natives: PathBuf,
    libraries: PathBuf,
    assets: PathBuf,
    runtimes: PathBuf,
    game: PathBuf,
}

impl Files {
    fn of<T: Loader>(config: &Config<T>) -> Self {
        let version = config.get_version_path();
        Self {
            mc: config.version.clone(),
            meta: config.get_version_json_path(),
            jar: config.get_version_jar_path(),
            checked: version.join("checked"),
            natives: version.join("natives"),
            engine_natives: config.get_natives_path().join(&config.version),
            libraries: config.get_libraries_path(),
            assets: config.get_assets_path(),
            runtimes: config.get_runtime_path(),
            game: config.profile.as_ref().map(|p| p.root.join(&p.name)).unwrap_or_else(|| config.game_dir.clone()),
        }
    }

    fn metadata(&self) -> AppResult<VersionMeta> {
        store::read_json(&self.meta)?.ok_or_else(|| AppError::not_found(format!("Minecraft {} is not installed", self.mc)))
    }

    fn asset_index(&self, meta: &VersionMeta) -> AppResult<AssetIndex> {
        store::read_json(&self.assets.join("indexes").join(format!("{}.json", meta.asset_index.id)))?
            .ok_or_else(|| AppError::not_found("the list of game assets is missing"))
    }

    fn java_component(meta: &VersionMeta) -> &str {
        meta.java_version.as_ref().map_or("jre-legacy", |java| java.component.as_str())
    }

    /// The size Java had when it was last installed completely; a cut-off update changes it.
    fn java_size_file(&self, component: &str) -> PathBuf {
        self.runtimes.join(format!("{component}.size"))
    }

    /// The first thing that keeps the game from starting with what is on disk.
    fn missing(&self) -> Option<String> {
        let gone = |path: &Path| Some(path.display().to_string());
        let Ok(meta) = self.metadata() else { return gone(&self.meta) };
        if !intact(&self.jar, meta.downloads.client.size) { return gone(&self.jar); }
        for library in meta.libraries.iter().filter(|l| used(l)) {
            // A library without an address is made by the loader's installer, checked below.
            if let Some((file, path)) = artifact(library).filter(|(file, _)| !file.url.is_empty() || on_classpath(library)) {
                let path = self.libraries.join(path);
                if !intact(&path, file.size) { return gone(&path); }
            }
        }
        let unfinished = |p: &lyceris::json::version::meta::custom::Processor|
            !p.success && p.sides.as_ref().is_none_or(|sides| sides.iter().any(|side| side == "client"));
        if meta.processors.iter().flatten().any(unfinished) { return Some("the mod loader's installer".into()); }
        if !self.natives.is_dir() { return gone(&self.natives); }

        let Ok(index) = self.asset_index(&meta) else { return Some("the list of game assets".into()) };
        for (name, asset) in &index.objects {
            let path = self.object(&asset.hash)?;
            if !intact(&path, asset.size as i64) { return gone(&path); }
            if index.r#virtual.unwrap_or_default() && !self.assets.join("virtual/legacy").join(name).is_file() {
                return Some(name.clone());
            }
        }

        let component = Self::java_component(&meta);
        let size = std::fs::read_to_string(self.java_size_file(component)).ok().and_then(|s| s.trim().parse::<u64>().ok());
        if size.is_none_or(|size| size == 0 || size != size_of(&self.runtimes.join(component))) { return Some("Java".into()); }
        None
    }

    fn object(&self, hash: &str) -> Option<PathBuf> {
        Some(self.assets.join("objects").join(hash.get(..2)?).join(hash))
    }

    fn checked_recently(&self) -> bool {
        self.checked.metadata().and_then(|m| m.modified()).ok()
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age < RECHECK_AFTER)
    }

    fn mark_checked(&self) -> AppResult<()> {
        let meta = self.metadata()?;
        let component = Self::java_component(&meta);
        std::fs::write(self.java_size_file(component), size_of(&self.runtimes.join(component)).to_string())?;
        std::fs::write(&self.checked, "")?;
        Ok(())
    }

    /// Minecraft before 1.6 reads its sounds from its own folder.
    fn copy_old_sounds(&self) -> AppResult<()> {
        let index = self.asset_index(&self.metadata()?)?;
        if !index.map_to_resources.unwrap_or_default() { return Ok(()); }
        for (name, asset) in &index.objects {
            let target = self.game.join("resources").join(name);
            if target.exists() { continue; }
            let Some(object) = self.object(&asset.hash) else { continue };
            if let Some(dir) = target.parent() { std::fs::create_dir_all(dir)?; }
            std::fs::copy(object, target)?;
        }
        Ok(())
    }

    async fn unpack_natives(&self, client: Option<&reqwest::Client>) -> AppResult<()> {
        if self.natives.is_dir() { return Ok(()); }
        let meta = self.metadata()?;
        let mut jars = Vec::new();
        for (file, path) in meta.libraries.iter().filter(|l| used(l)).filter_map(natives_jar) {
            let jar = self.libraries.join(path);
            let good = || jar.is_file() && (file.sha1.is_empty()
                || lyceris::util::hash::calculate_sha1(&jar).is_ok_and(|hash| hash == file.sha1));
            if !good() {
                lyceris::http::downloader::download(&file.url, &jar, None, client).await.map_err(engine_error)?;
                if !good() { return Err(AppError::invalid(format!("{} is damaged", jar.display()))); }
            }
            jars.push(jar);
        }
        let natives = self.natives.clone();
        crate::blocking(move || {
            let part = natives.with_extension("part");
            let _ = std::fs::remove_dir_all(&part);
            std::fs::create_dir_all(&part)?;
            for jar in jars {
                zip::ZipArchive::new(std::fs::File::open(&jar)?).and_then(|mut zip| zip.extract(&part))
                    .map_err(|e| format!("unpack {}: {e}", jar.display()))?;
            }
            Ok(std::fs::rename(&part, &natives)?)
        }).await
    }
}

fn engine_error(error: lyceris::error::Error) -> AppError {
    match error {
        lyceris::error::Error::Reqwest(e) if e.is_connect() || e.is_timeout() =>
            AppError::network(format!("could not download the game files: {e}")),
        lyceris::error::Error::Timeout(_) => AppError::network("the download of the game files timed out"),
        other => format!("install failed: {other}").into(),
    }
}

/// Installs or updates the game's files. Complete files start the game right away and
/// without a connection; once a day everything is checked again.
///
/// `in_use` skips that check, since a running game keeps its Java and libraries open.
pub async fn install<T: Loader>(config: &Config<T>, emitter: Option<&Emitter>, in_use: bool) -> AppResult<()> {
    let files = Files::of(config);
    let check = files.clone();
    let (missing, recent) = crate::blocking(move || Ok((check.missing(), check.checked_recently()))).await?;
    if missing.is_some() || !(recent || in_use) {
        if let Some(missing) = &missing { log::info!("installing Minecraft {}, missing: {missing}", files.mc); }
        if let Err(error) = install_all(config, &files, emitter).await {
            let check = files.clone();
            if missing.is_some() || crate::blocking(move || Ok(check.missing())).await?.is_some() { return Err(error); }
            log::warn!("starting with the files already here: {}", error.message);
        }
    }
    crate::blocking(move || files.copy_old_sounds()).await
}

/// Fetches the version's metadata again and checks every hash.
pub async fn repair<T: Loader>(config: &Config<T>, emitter: Option<&Emitter>) -> AppResult<()> {
    let files = Files::of(config);
    // Moved aside, so a repair without a connection leaves a game that still starts.
    // A running game keeps its natives open; then the move fails and they stay.
    let old = |path: &Path| path.with_extension("old");
    let _ = std::fs::remove_dir_all(old(&files.natives));
    let moved = [&files.meta, &files.natives].map(|path| std::fs::rename(path, old(path)).is_ok());
    let result = install_all(config, &files, emitter).await;
    if result.is_err() {
        for (path, moved) in [&files.meta, &files.natives].into_iter().zip(moved) {
            if moved && !path.exists() { let _ = std::fs::rename(old(path), path); }
        }
    }
    let _ = std::fs::remove_file(old(&files.meta));
    let _ = std::fs::remove_dir_all(old(&files.natives));
    result
}

async fn install_all<T: Loader>(config: &Config<T>, files: &Files, emitter: Option<&Emitter>) -> AppResult<()> {
    // Lyceris leaves natives alone once their folder holds something.
    std::fs::create_dir_all(&files.engine_natives)?;
    std::fs::write(files.engine_natives.join("unused"), "")?;
    lyceris::minecraft::install::install(config, emitter).await.map_err(engine_error)?;
    files.unpack_natives(config.client.as_ref()).await?;
    let files = files.clone();
    crate::blocking(move || files.mark_checked()).await
}

/// Log4j before 2.15 runs code from a chat message (CVE-2021-44228). Loaders that ship a
/// repaired Log4j keep their own logging.
fn log_config(libraries: &[Library]) -> Option<(&'static str, &'static str)> {
    libraries.iter().filter(|l| on_classpath(l))
        .filter_map(|l| l.name.strip_prefix("org.apache.logging.log4j:log4j-core:"))
        .filter_map(|version| {
            let mut numbers = version.split(|c: char| !c.is_ascii_digit()).map(|n| n.parse::<u32>().unwrap_or(0));
            let version = (numbers.next()?, numbers.next().unwrap_or(0));
            (version < (2, 15)).then_some(version)
        })
        .min()
        .map(|version| if version < (2, 7) {
            ("drop-lookups.xml", include_str!("../../resources/log4j/drop-lookups.xml"))
        } else {
            ("no-lookups.xml", include_str!("../../resources/log4j/no-lookups.xml"))
        })
}

/// Everything needed to start one installed game.
#[derive(Debug)]
pub struct Game {
    pub dir: PathBuf,
    pub java_home: PathBuf,
    pub java: PathBuf,
    pub natives: PathBuf,
    pub assets: PathBuf,
    pub libraries: PathBuf,
    pub classpath: Vec<PathBuf>,
    pub log_config: Option<PathBuf>,
    pub jvm_args: Vec<String>,
    pub main_class: String,
    pub game_args: Vec<String>,
    /// The Java version this game was made for.
    pub java_major: u32,
    pub environment: Vec<(String, String)>,
    /// A program and its arguments that start the game, such as `gamescope -f --`.
    pub wrapper: Vec<String>,
}

pub async fn command<T: Loader>(config: &Config<T>) -> AppResult<Game> {
    let files = Files::of(config);
    let mut meta = files.metadata()?;

    let mut classpath: Vec<PathBuf> = meta.libraries.iter().filter(|l| on_classpath(l))
        .filter_map(|l| Some(files.libraries.join(artifact(l)?.1)))
        .collect();
    classpath.push(files.jar.clone());

    let (name, uuid, xuid, token, user_type) = match &config.authentication {
        AuthMethod::Microsoft { username, xuid, uuid, access_token, .. } =>
            (username.clone(), uuid.clone(), xuid.clone(), access_token.clone(), "msa"),
        AuthMethod::Offline { username, uuid } => {
            let uuid = uuid.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            (username.clone(), uuid.clone(), uuid, "token".to_string(), "mojang")
        }
    };
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let joined = classpath.iter().map(|p| text(p)).collect::<Vec<_>>().join(CLASSPATH_SEPARATOR);
    let variables = [
        ("${auth_player_name}", name),
        ("${auth_session}", format!("token:{token}:{uuid}")),
        ("${auth_access_token}", token),
        ("${auth_uuid}", uuid),
        ("${auth_xuid}", xuid),
        ("${user_type}", user_type.into()),
        ("${user_properties}", "{}".into()),
        // The official launcher's id, as the sign-in uses it too.
        ("${clientid}", "00000000402b5328".into()),
        ("${launcher_name}", "Spectra-Launcher".into()),
        ("${launcher_version}", env!("CARGO_PKG_VERSION").into()),
        ("${version_name}", config.get_version_name()),
        ("${version_type}", meta.r#type.clone()),
        ("${game_directory}", text(&files.game)),
        ("${assets_root}", text(&files.assets)),
        ("${game_assets}", text(&files.assets.join("virtual").join("legacy"))),
        ("${assets_index_name}", meta.asset_index.id.clone()),
        ("${natives_directory}", text(&files.natives)),
        ("${library_directory}", text(&files.libraries)),
        ("${classpath_separator}", CLASSPATH_SEPARATOR.into()),
        ("${classpath}", joined),
    ];
    let fill = |arg: &str| variables.iter().fold(arg.to_string(), |arg, (key, value)| arg.replace(key, value));

    let mut jvm_args = vec![match config.memory {
        Some(Memory::Gigabyte(gb)) => format!("-Xmx{gb}G"),
        Some(Memory::Megabyte(mb)) => format!("-Xmx{mb}M"),
        None => "-Xmx2G".into(),
    }];
    let mut game_args = Vec::new();
    match meta.arguments.take() {
        Some(arguments) => {
            for (from, to) in [(&arguments.jvm, &mut jvm_args), (&arguments.game, &mut game_args)] {
                for element in from {
                    match element {
                        Element::String(arg) => to.push(fill(arg)),
                        Element::Class(class) if allowed(&class.rules) => match &class.value {
                            Value::Single(arg) => to.push(fill(arg)),
                            Value::Multiple(args) => to.extend(args.iter().map(|arg| fill(arg))),
                        },
                        Element::Class(_) => {}
                    }
                }
            }
        }
        None => {
            jvm_args.extend(["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"].map(fill));
            game_args.extend(meta.minecraft_arguments.as_deref().unwrap_or_default().split_whitespace().map(fill));
        }
    }
    jvm_args.extend(config.custom_java_args.iter().cloned());
    game_args.extend(config.custom_args.iter().cloned());

    let log_config = match log_config(&meta.libraries) {
        Some((name, body)) => {
            let file = config.game_dir.join("log-configs").join(name);
            if std::fs::read_to_string(&file).ok().as_deref() != Some(body) {
                std::fs::create_dir_all(file.parent().unwrap_or(&config.game_dir))?;
                std::fs::write(&file, body)?;
            }
            jvm_args.push(format!("-Dlog4j.configurationFile={}", text(&file)));
            Some(file)
        }
        None => None,
    };

    let java_version = meta.java_version.unwrap_or_else(|| lyceris::json::version::meta::vanilla::JavaVersion {
        component: "jre-legacy".into(), major_version: 8,
    });
    let java = config.get_java_path(&java_version).await.map_err(|e| format!("Java is missing: {e}"))?;
    let java = if cfg!(windows) { java.with_extension("exe") } else { java };
    Ok(Game {
        java_home: java.ancestors().nth(2).unwrap_or(&java).to_path_buf(),
        java, dir: files.game, natives: files.natives, assets: files.assets, libraries: files.libraries,
        classpath, log_config, jvm_args, main_class: meta.main_class, game_args,
        java_major: java_version.major_version as u32, environment: Vec::new(), wrapper: Vec::new(),
    })
}

impl Game {
    /// Starts the game with the player's own rights, as it always worked.
    pub async fn start(self, output: impl Fn(String) + Send + Sync + 'static) -> AppResult<Running> {
        let mut command = SandboxCommand::default();
        command.args = self.jvm_args.into_iter().chain([self.main_class]).chain(self.game_args).map(Into::into).collect();
        command.executable = match self.wrapper.split_first() {
            Some((program, args)) => {
                command.args.splice(0..0, args.iter().map(|arg| arg.clone().into()).chain([self.java.into_os_string().into()]));
                find_program(program).ok_or_else(|| AppError::new("not_found", format!("the wrapper program {program}")))?
            }
            None => self.java,
        };
        command.working_directory = Some(self.dir.clone());
        command.ensure_dirs_exist = vec![self.dir];
        // Windows treats `Path` and `PATH` as one variable, and the player's has to win.
        let replaced = |key: &std::ffi::OsStr| self.environment.iter().any(|(own, _)| if cfg!(windows) { key.eq_ignore_ascii_case(own) } else { key == own.as_str() });
        command.extra_environment = std::env::vars_os().filter(|(key, _)| !replaced(key)).map(|(key, value)| (key.into(), value.into()))
            .chain(self.environment.clone().into_iter().map(|(key, value)| (key.into(), value.into()))).collect();
        spawn(&SandboxEnv::noop(), command, output).await
    }
}

/// Finds a program the way a terminal does. The sandbox library wants its full path.
fn find_program(name: &str) -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = if Path::new(name).components().count() > 1 { vec![name.into()] } else {
        std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(name)).collect()
    };
    if cfg!(windows) { places = places.into_iter().flat_map(|path| [path.clone(), path.with_added_extension("exe")]).collect(); }
    places.into_iter().find(|path| path.is_file())
}

/// A started game.
pub struct Running {
    pub child: SandboxChild,
    /// Closes when everything the game printed was passed on.
    printed: tokio::sync::mpsc::Receiver<()>,
}

impl Running {
    /// Waits for the end of the game and of what it prints: the reason for a crash comes last.
    pub async fn wait(&mut self) -> anyhow::Result<SandboxExitStatus> {
        let status = self.child.wait().await;
        // A program the game started and left behind keeps the pipes open.
        let _ = tokio::time::timeout(Duration::from_secs(3), self.printed.recv()).await;
        status
    }
}

/// Starts a prepared command and passes on every line it prints.
pub async fn spawn(env: &SandboxEnv, mut command: SandboxCommand, output: impl Fn(String) + Send + Sync + 'static) -> AppResult<Running> {
    command.stdin = SandboxStdio::Null;
    command.stdout = SandboxStdio::Pipe;
    command.stderr = SandboxStdio::Pipe;
    let mut child = env.spawn(command).await.map_err(|e| format!("launch failed: {e:#}"))?;
    let output = Arc::new(output);
    let (open, printed) = tokio::sync::mpsc::channel(1);
    for pipe in [child.stdout.take(), child.stderr.take()].into_iter().flatten() {
        let (output, _open) = (output.clone(), open.clone());
        std::thread::spawn(move || {
            let _open = _open;
            let mut reader = BufReader::new(pipe);
            let mut line = Vec::new();
            // Mods print in any encoding. Stopping at a broken character would block the game once the pipe is full.
            while reader.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
                output(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_string());
                line.clear();
            }
        });
    }
    Ok(Running { child, printed })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::launch::{game_config, to_lyceris_loader};
    use crate::paths;
    use serde_json::json;
    use std::time::Instant;

    fn libraries(names: &[&str]) -> Vec<Library> {
        names.iter().map(|name| serde_json::from_value(json!({ "name": name })).unwrap()).collect()
    }

    #[test]
    fn only_a_log4j_that_expands_messages_gets_our_logging() {
        let config = |version: &str| log_config(&libraries(&["com.mojang:x:1", &format!("org.apache.logging.log4j:log4j-core:{version}")])).map(|c| c.0);
        assert_eq!(config("2.0-beta9"), Some("drop-lookups.xml"));
        assert_eq!(config("2.0-beta9-fixed"), Some("drop-lookups.xml"));
        assert_eq!(config("2.8.1"), Some("no-lookups.xml"));
        assert_eq!(config("2.14.1"), Some("no-lookups.xml"));
        assert_eq!(config("2.15.0"), None);
        assert_eq!(config("2.17.0"), None);
        assert_eq!(log_config(&libraries(&["net.minecraft:launchwrapper:1.5"])), None);
    }

    #[tokio::test]
    async fn the_wrapper_gets_the_whole_command_and_the_players_variables() {
        let wrapper: &[&str] = if cfg!(windows) { &["cmd", "/C", "echo", "%SPECTRA_PROBE%", "%path%"] } else { &["sh", "-c", "echo \"$SPECTRA_PROBE $PATH $0 $*\""] };
        let game = Game {
            dir: std::env::temp_dir(), java_home: "home".into(), java: "home/java".into(), natives: "n".into(), assets: "a".into(), libraries: "l".into(),
            classpath: vec![], log_config: None, jvm_args: vec!["-Xmx1G".into()], main_class: "Main".into(), game_args: vec!["--demo".into()], java_major: 8,
            environment: [("SPECTRA_PROBE", "mine"), ("PATH", if cfg!(windows) { r"C:\Windows\System32" } else { "/usr/bin:/bin" })].map(|(k, v)| (k.into(), v.into())).to_vec(),
            wrapper: wrapper.iter().map(ToString::to_string).collect(),
        };
        let path = game.environment[1].1.clone();
        let (lines, printed) = std::sync::mpsc::channel();
        let mut child = game.start(move |line| { let _ = lines.send(line); }).await.unwrap();
        assert!(child.wait().await.unwrap().success());
        assert_eq!(printed.iter().collect::<Vec<_>>(), [format!("mine {path} home/java -Xmx1G Main --demo")]);
    }

    #[test]
    fn the_last_matching_rule_decides() {
        let rules = |value| serde_json::from_value::<Vec<Rule>>(value).unwrap();
        let (here, elsewhere) = if cfg!(windows) { ("windows", "osx") } else if cfg!(target_os = "macos") { ("osx", "windows") } else { ("linux", "windows") };
        assert!(allowed(&[]));
        assert!(allowed(&rules(json!([{ "action": "allow" }, { "action": "disallow", "os": { "name": elsewhere } }]))));
        assert!(!allowed(&rules(json!([{ "action": "allow" }, { "action": "disallow", "os": { "name": here } }]))));
        assert!(!allowed(&rules(json!([{ "action": "allow", "os": { "name": elsewhere } }]))));
        assert!(!allowed(&rules(json!([{ "action": "allow", "features": { "is_demo_user": true } }]))));
    }

    fn smoke_port() -> Option<u16> { std::env::var("SPECTRA_SMOKE_JOIN").ok()?.parse().ok() }

    /// Waits until a game comes to play (login) and not only to ask how the server is.
    async fn player_comes(server: tokio::net::TcpListener) {
        use tokio::io::AsyncReadExt;
        loop {
            let (mut game, _) = server.accept().await.unwrap();
            let mut length = [0];
            let read = game.read_exact(&mut length).await;
            let mut packet = vec![0; length[0].into()];
            if read.is_err() || game.read_exact(&mut packet).await.is_err() { continue; }
            println!("SMOKE the game says {}", String::from_utf8_lossy(&packet).escape_debug());
            let port = server.local_addr().unwrap().port().to_be_bytes();
            if packet.ends_with(&[port[0], port[1], 2]) { return; }
        }
    }

    /// Runs until the title screen loads its sounds, then closes the game.
    async fn play(mut game: Game) -> Duration {
        use crate::commands::{java, launch::family};
        // The player's own Java behind a wrapper found on PATH. Git for Windows has `env` too, and `cmd` refuses commands this long.
        let own_java = std::env::var_os("SPECTRA_SMOKE_OWN_JAVA").map(|path| {
            let (major, home) = java::version_and_home(Path::new(&path)).unwrap();
            assert_eq!(major, game.java_major, "this Java is for another game");
            (game.java, game.java_home) = (java::java_in(&home), home);
            game.wrapper = vec!["env".into()];
            game.java.clone()
        });
        let server = match smoke_port() {
            Some(port) => Some(tokio::net::TcpListener::bind(("127.0.0.1", port)).await.unwrap()),
            None => None,
        };
        let started = Instant::now();
        let (ready, mut is_ready) = tokio::sync::mpsc::unbounded_channel();
        let output = move |line: String| {
            println!("{line}");
            if line.contains("Sound engine started") || line.contains("OpenAL initialized") { let _ = ready.send(()); }
        };
        let mut child = if std::env::var_os("SPECTRA_SMOKE_SANDBOX").is_some() {
            use crate::{commands::sandbox, models::{Account, AccountKind, Sandbox}};
            let account = Account { kind: AccountKind::Offline, uuid: uuid::Uuid::new_v4().to_string(), ..Default::default() };
            sandbox::start(game, sandbox::Session::new(&account).unwrap(), &Sandbox { enabled: true, ..Default::default() }, output).await.unwrap()
        } else { game.start(output).await.unwrap() };
        let outcome = tokio::select! {
            ready = tokio::time::timeout(Duration::from_secs(150), is_ready.recv()) => ready.ok().flatten(),
            _ = child.wait() => None,
        };
        let took = started.elapsed();
        if let Some(server) = server {
            tokio::time::timeout(Duration::from_secs(90), player_comes(server)).await.expect("the game did not join the server");
            println!("SMOKE joined the server after {:?}", started.elapsed());
        }
        if let Some(java) = own_java {
            let mut system = sysinfo::System::new_all();
            system.refresh_all();
            let javas: Vec<_> = family(child.child.id().unwrap()).into_iter().filter_map(|pid| system.process(sysinfo::Pid::from_u32(pid)))
                .filter(|process| process.exe().is_some_and(|exe| exe.file_name() == java.file_name())).collect();
            assert!(!javas.is_empty() && javas.iter().all(|process| process.exe() == Some(&java)), "the game does not run on {}", java.display());
            println!("SMOKE runs on {} behind a wrapper", java.display());
            for process in javas { process.kill(); }
        }
        let _ = child.child.kill().await;
        outcome.expect("the game did not reach its title screen");
        took
    }

    async fn check<T: Loader>(mut config: Config<T>, thorough: bool) {
        let start = Instant::now();
        install(&config, None, false).await.unwrap();
        let installed = start.elapsed();
        let played = play(command(&config).await.unwrap()).await;

        // From here on nothing can be downloaded.
        let online = config.client.replace(reqwest::Client::builder().proxy(reqwest::Proxy::all("http://127.0.0.1:9").unwrap()).build().unwrap());
        let start = Instant::now();
        install(&config, None, false).await.unwrap();
        println!("SMOKE {} installed {installed:?}, title after {played:?}, second check {:?}", config.get_version_name(), start.elapsed());
        if !thorough { return; }

        let files = Files::of(&config);
        let old = std::time::SystemTime::now() - RECHECK_AFTER * 2;
        let expire = || std::fs::File::options().write(true).open(&files.checked).unwrap().set_modified(old).unwrap();
        expire();
        install(&config, None, false).await.expect("complete files start without a connection");
        play(command(&config).await.unwrap()).await;

        assert!(repair(&config, None).await.is_err());
        assert_eq!(files.missing(), None, "a failed repair keeps the game");

        let full = std::fs::read(&files.jar).unwrap();
        std::fs::write(&files.jar, &full[..1000]).unwrap();
        assert_eq!(install(&config, None, false).await.unwrap_err().code, "network");
        config.client = online;
        install(&config, None, false).await.unwrap();
        assert_eq!(std::fs::read(&files.jar).unwrap(), full, "a damaged jar is downloaded again");
        repair(&config, None).await.unwrap();
        play(command(&config).await.unwrap()).await;
        println!("SMOKE {} offline, damage and repair passed", config.get_version_name());
    }

    /// `SPECTRA_SMOKE_GAMES` lists `version` or `version/loader/loader version`, split by commas.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "downloads and runs real games; set SPECTRA_DATA_DIR to an isolated folder and SPECTRA_SMOKE_GAMES"]
    async fn games_reach_the_title_screen() {
        assert!(std::env::var_os("SPECTRA_DATA_DIR").is_some(), "never run this on the player's own data");
        for case in std::env::var("SPECTRA_SMOKE_GAMES").expect("name the games").split(',') {
            let mut parts = case.split('/');
            let mc = parts.next().unwrap();
            let loader = parts.next().map_or(json!({ "type": "vanilla" }), |kind| json!({ "type": kind, "version": parts.next().unwrap() }));
            let loader = serde_json::from_value(loader).unwrap();
            let id = case.replace('/', "-");
            std::fs::create_dir_all(paths::instance_game_dir(&id)).unwrap();
            let auth = AuthMethod::Offline { username: "SpectraTest".into(), uuid: None };
            let mut builder = game_config(&id, mc, auth, 1536);
            if let Some(port) = smoke_port() { builder = builder.custom_args(crate::commands::launch::join_args(mc, "127.0.0.1".into(), Some(port))); }
            let thorough = std::env::var_os("SPECTRA_SMOKE_THOROUGH").is_some();
            match to_lyceris_loader(&loader, mc) {
                None => check(builder.build(), thorough).await,
                Some(loader) => check(builder.loader(loader).build(), thorough).await,
            }
            for stray in ["versions", "libraries", "natives", ".forge"] {
                assert!(!paths::instance_game_dir(&id).join(stray).exists(), "{stray} is in the game's folder");
            }
        }
    }
}
