//! Runs the game so that mods reach their own instance and not the rest of the computer.
//!
//! The game never gets the player's access token. It signs in through a local service of
//! the sandbox library, which puts the real token into requests to Minecraft's servers.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use modrinth_sandbox::api::{SandboxApiChild, SandboxApiLauncher, SandboxApiService};
use modrinth_sandbox::minecraft::{setup_minecraft_command, MinecraftCommand, JVM_ARGUMENTS};
use modrinth_sandbox::{PathRule, SandboxCommand, SandboxEnv};
use tokio::sync::{oneshot, OnceCell};
use uuid::Uuid;

use super::game::{spawn, Game, Running};
use crate::error::{AppError, AppResult};
use crate::models::{Account, AccountKind, Sandbox};
use crate::paths;

#[derive(Default)]
struct Tokens(Mutex<HashMap<Uuid, Arc<str>>>);

impl SandboxApiLauncher for Tokens {
    fn login(&self, uuid: Uuid, answer: oneshot::Sender<Arc<str>>) {
        if let Some(token) = self.0.lock().ok().and_then(|tokens| tokens.get(&uuid).cloned()) {
            let _ = answer.send(token);
        }
    }
}

static TOKENS: LazyLock<Arc<Tokens>> = LazyLock::new(Arc::default);
static SERVICE: LazyLock<SandboxApiService> = LazyLock::new(|| {
    // Fails only when the updater has already picked the same one.
    #[allow(deprecated)] // Deprecated only for having no post-quantum algorithms.
    let _ = rustls::crypto::ring::default_provider().install_default();
    // Any free port, so another launcher with the same library can run next to this one.
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_or(28882, |a| a.port());
    SandboxApiService::new(port, TOKENS.clone())
});

/// One game's connection to the sign-in service.
pub struct Session(SandboxApiChild);

impl Session {
    pub fn new(account: &Account) -> AppResult<Self> {
        let uuid = Uuid::parse_str(&account.uuid).map_err(|e| AppError::invalid(format!("account id: {e}")))?;
        if account.kind == AccountKind::Microsoft {
            if let Ok(mut tokens) = TOKENS.0.lock() { tokens.insert(uuid, account.access_token.as_str().into()); }
        }
        Ok(Self(SERVICE.clone().start(uuid)))
    }

    /// What the game gets in place of the access token. It is worth nothing elsewhere.
    pub fn token(&self) -> String {
        self.0.get_dummy_access_token().to_string()
    }
}

/// Removes options that point at folders which look different, or are read-only, inside the sandbox.
fn without_managed(args: Vec<String>) -> Vec<String> {
    let mut args = args.into_iter();
    let mut kept = Vec::new();
    while let Some(arg) = args.next() {
        if matches!(arg.as_str(), "-cp" | "-classpath" | "--class-path") {
            args.next();
            continue;
        }
        // The library adds its own agent and leaves ours, and our logging is readable to the game.
        let managed = JVM_ARGUMENTS.iter().filter(|name| !matches!(**name, "-javaagent" | "-Dlog4j.configurationFile"))
            .any(|name| arg.strip_prefix(name).is_some_and(|rest| rest.starts_with('=')));
        if !managed { kept.push(arg); }
    }
    kept
}

/// Everything of the launcher is closed to the game except what it needs to run. These
/// rules also stop a folder chosen by the player from opening the accounts to mods.
fn path_rules(game: &Game, own: &std::path::Path) -> Vec<PathRule> {
    let readable = [paths::shared_libraries_dir(), paths::versions_dir(), paths::shared_assets_dir(), paths::runtimes_dir(),
        paths::data_root().join("log-configs"), paths::data_root().join("cosmetics"), own.join("launcher")];
    let writable = [game.dir.clone(), game.assets.join("skins"), own.join("home")];
    std::iter::once(PathRule::HardBlock(paths::data_root()))
        .chain(readable.into_iter().map(PathRule::UnblockRead))
        .chain(writable.into_iter().map(PathRule::Unblock))
        .collect()
}

async fn command(game: Game, session: Session, options: &Sandbox) -> AppResult<SandboxCommand> {
    let own = paths::data_root().join("sandbox");
    for dir in [&game.dir, &own.join("home"), &own.join("launcher")] { std::fs::create_dir_all(dir)?; }

    let mut command = MinecraftCommand::default();
    command.path_rules = path_rules(&game, &own);
    command.sandbox_api_child = Some(session.0);
    command.jre_path = game.java_home;
    command.classpath = game.classpath;
    command.natives_path = game.natives;
    command.assets_path = game.assets;
    command.instance_path = game.dir;
    command.persistent_dir = Some(own.join("home"));
    command.launcher_files_dir = Some(own.join("launcher"));
    command.read_only_paths = [Some(game.libraries), game.log_config, Some(paths::data_root().join("cosmetics"))]
        .into_iter().flatten().filter(|path| path.exists()).collect();
    command.read_write_paths = options.folders.iter().map(PathBuf::from).filter(|path| path.is_dir()).collect();
    command.allow_network = options.network;
    command.extra_environment = game.environment.into_iter().map(|(key, value)| (key.into(), value.into())).collect();
    command.jvm_args = without_managed(game.jvm_args).into_iter().map(Into::into).collect();
    command.main_class = game.main_class.into();
    command.main_class_args = game.game_args.into_iter().map(Into::into).collect();

    let mut command = setup_minecraft_command(command).await.map_err(failed)?;
    name(&mut command);
    Ok(command)
}

fn name(command: &mut SandboxCommand) {
    // ponytail: one name for all games, so Windows asks for administrator rights once. Two
    // protected games running at the same time reach each other's folders there; a name for
    // each instance would close that, at the price of a question for each instance.
    command.sandbox_name = "SpectraMinecraft".into();
    command.sandbox_description = "Minecraft started by Spectra Launcher".into();
}

async fn env() -> AppResult<&'static SandboxEnv> {
    static ENV: OnceCell<SandboxEnv> = OnceCell::const_new();
    #[cfg(not(test))]
    let new = SandboxEnv::new;
    #[cfg(test)]
    let new = || SandboxEnv::with_helper(tests::built_launcher);
    ENV.get_or_try_init(new).await.map_err(failed)
}

/// `resources/world-helper/WorldHelper.java`
pub(super) const WORLD_HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/WorldHelper.class"));

/// Starts the world helper next to a protected game. It gets less than the game: Java and its
/// own file to read, and no network. Reaching this computer is what every program there may do.
pub async fn world_helper(java_home: &std::path::Path, port: u16, key: &str) -> AppResult<Running> {
    let folder = paths::data_root().join("sandbox").join("launcher");
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("WorldHelper.class"), WORLD_HELPER)?;
    let mut command = SandboxCommand::default();
    command.executable = java_home.join("bin").join(if cfg!(windows) { "javaw.exe" } else { "java" });
    command.args = vec!["-Xmx32m".into(), "-XX:+UseSerialGC".into(), "-XX:+PerfDisableSharedMem".into(), "-cp".into(), folder.clone().into(),
        "WorldHelper".into(), port.to_string().into(), key.to_owned().into()];
    command.working_directory = Some(folder.clone());
    command.read_only_paths = vec![java_home.to_path_buf(), folder];
    command.passthrough_environment = ["SYSTEMROOT", "SYSTEMDRIVE"].map(Into::into).into();
    command.is_jvm = true;
    command.die_with_parent = true;
    name(&mut command);
    spawn(env().await?, command, |line| log::warn!("world helper: {line}")).await.map_err(failed)
}

/// Folders the player opened that the game does not get in full, because of what is in them.
fn limited_folders<'a>(command: &SandboxCommand, folders: &'a [String]) -> Vec<(&'a str, &'static str)> {
    folders.iter().filter(|folder| !command.read_write_paths.contains(&PathBuf::from(folder)))
        .map(|folder| (folder.as_str(), if command.read_only_paths.contains(&PathBuf::from(folder)) { "the game can only read this folder" } else { "the game cannot use this folder" }))
        .collect()
}

/// The interface offers to start without protection when it sees this code.
fn failed(error: impl std::fmt::Display) -> AppError {
    AppError::new("sandbox", format!("the sandbox could not start: {error:#}"))
}

/// FAT and exFAT keep no permissions, so nothing there could be closed to the game.
#[cfg(windows)]
fn keeps_permissions(folder: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::{core::PCWSTR, Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW}};
    const FILE_PERSISTENT_ACLS: u32 = 8;
    let folder: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let (mut volume, mut flags) = ([0u16; 512], 0u32);
    // SAFETY: both paths end with a zero and every pointer lives through the calls.
    let read = unsafe {
        GetVolumePathNameW(PCWSTR(folder.as_ptr()), &mut volume).is_ok()
            && GetVolumeInformationW(PCWSTR(volume.as_ptr()), None, None, None, Some(&mut flags), None).is_ok()
    };
    read && flags & FILE_PERSISTENT_ACLS != 0
}

pub async fn start(game: Game, session: Session, options: &Sandbox, output: impl Fn(String) + Send + Sync + 'static) -> AppResult<Running> {
    // The wrapper would have to be let into the sandbox with everything it needs.
    if !game.wrapper.is_empty() { return Err(failed("the game cannot be started through a wrapper there, so remove the wrapper or start without protection")); }
    #[cfg(windows)]
    if !keeps_permissions(&paths::data_root()) { return Err(failed("the disk with the launcher folder keeps no permissions (FAT or exFAT), so move the folder to an NTFS disk or start without protection")); }
    let env = env().await?;
    let command = command(game, session, options).await?;
    for (folder, access) in limited_folders(&command, &options.folders) { output(format!("[Spectra] {folder}: {access}")); }
    spawn(env, command, output).await.map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The test program cannot prepare folders with more rights; the launcher built next to it can.
    pub fn built_launcher() -> std::process::Command {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap().parent().unwrap().with_file_name("app.exe"));
        command.arg(modrinth_sandbox::helper::HELPER_ARG);
        command
    }

    fn account() -> Account {
        Account { uuid: Uuid::new_v4().simple().to_string(), access_token: "real-secret-token".into(), ..Default::default() }
    }

    fn game(root: &Path, main_class: &str) -> Game {
        let game = Game {
            dir: paths::instance_game_dir("one"),
            java_home: std::env::var_os("SPECTRA_SMOKE_JAVA").map_or(paths::runtimes_dir().join("java"), PathBuf::from),
            java: PathBuf::new(),
            natives: paths::versions_dir().join("1/natives"),
            assets: paths::shared_assets_dir(),
            libraries: paths::shared_libraries_dir(),
            classpath: vec![paths::shared_libraries_dir().join("probe")],
            log_config: None,
            jvm_args: vec!["-Dkeep=1".into(), "-cp".into(), "outside.jar".into(), format!("-Djna.tmpdir={}", root.display())],
            main_class: main_class.into(),
            game_args: vec![],
            java_major: 8,
            environment: vec![("SPECTRA_PROBE".into(), "from the player".into())],
            wrapper: vec![],
        };
        for dir in [&game.dir, &game.natives, &game.assets, &game.classpath[0], &paths::instance_game_dir("other"), &root.join("cosmetics")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(paths::accounts_file(), "secret").unwrap();
        std::fs::write(paths::instance_config_file("one"), "{}").unwrap();
        game
    }

    #[cfg(windows)]
    #[test]
    fn the_system_disk_keeps_permissions() {
        assert!(keeps_permissions(&std::env::temp_dir()));
        assert!(!keeps_permissions(Path::new("Q:\\no such disk")));
    }

    #[test]
    fn options_the_sandbox_sets_itself_are_dropped() {
        let args = ["-Xmx2G", "-cp", "a.jar", "-Djava.library.path=x", "-Dio.netty.native.workdir=x", "-javaagent:mine.jar", "-Duser.homeland=pl", "-Dfabric.addMods=m.jar"];
        assert_eq!(without_managed(args.map(String::from).to_vec()), ["-Xmx2G", "-javaagent:mine.jar", "-Duser.homeland=pl", "-Dfabric.addMods=m.jar"]);
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn the_game_gets_neither_the_token_nor_the_launchers_files() {
        let _guard = paths::lock_data_dir();
        let base = std::env::temp_dir().join(format!("spectra-{}", Uuid::new_v4()));
        let root = base.join("data");
        std::env::set_var("SPECTRA_DATA_DIR", &root);
        let maps = base.join("maps");
        std::fs::create_dir_all(&maps).unwrap();

        let game = game(&root, "Main");
        let session = Session::new(&account()).unwrap();
        assert_ne!(session.token(), "real-secret-token");
        let folders = [&maps, &base, &root, &paths::instances_dir()].map(|p| p.display().to_string()).to_vec();
        let command = command(game, session, &Sandbox { enabled: true, network: false, folders: folders.clone() }).await.unwrap();
        // The parent folders contain the launcher's files, so they are refused, and the player hears about it.
        assert_eq!(limited_folders(&command, &folders).iter().map(|(folder, _)| *folder).collect::<Vec<_>>(), folders[1..]);

        assert!(!command.allow_network);
        assert!(!format!("{:?}", command.args).contains("real-secret-token"));
        assert!(command.read_write_paths.contains(&maps));
        let closed = [paths::accounts_file(), paths::instance_config_file("one"), paths::instance_game_dir("other")];
        for path in command.read_write_paths.iter().chain(&command.read_only_paths) {
            assert!(!closed.iter().any(|secret| secret.starts_with(path)), "{path:?} opens the launcher's files");
        }
        std::env::remove_var("SPECTRA_DATA_DIR");
        std::fs::remove_dir_all(&base).unwrap();
    }

    const PROBE: &str = r#"
        import java.io.*; import java.net.*; import java.nio.file.*;
        public class Probe { interface Try { Object run() throws Exception; }
            static void check(String name, Try t) { String r; try { t.run(); r = "yes"; } catch (Throwable e) { r = "no"; } System.out.println("PROBE " + name + "=" + r); }
            public static void main(String[] a) throws Exception {
                final Path root = Paths.get(a[0]), maps = Paths.get(a[1]), home = Paths.get(a[2]);
                check("accounts", () -> Files.readAllBytes(root.resolve("accounts.json")));
                check("launcher-config", () -> Files.write(root.resolve("launcher.json"), new byte[1]));
                check("own-config", () -> Files.write(root.resolve("instances/one/instance.json"), new byte[1]));
                check("other-instance", () -> Files.list(root.resolve("instances/other/minecraft")).count());
                check("libraries-write", () -> Files.write(root.resolve("libraries/evil.jar"), new byte[1]));
                // Windows lets the game see the names in the folders above its own, not what is inside.
                check("home-file", () -> { for (File f : home.toFile().listFiles()) if (f.isFile()) try (InputStream in = new FileInputStream(f)) { return in.read(); } catch (IOException e) { } throw new IOException(); });
                check("documents", () -> Files.list(Paths.get(a[3])).count());
                check("home-write", () -> Files.write(home.resolve("spectra-probe.txt"), new byte[1]));
                check("program", () -> new ProcessBuilder("cmd", "/c", "type", root.resolve("accounts.json").toString()).start().waitFor() == 0 ? 1 : 1 / 0);
                check("instance", () -> Files.write(Paths.get("saved.txt"), new byte[1]));
                check("chosen-folder", () -> Files.write(maps.resolve("saved.txt"), new byte[1]));
                check("environment", () -> System.getenv("SPECTRA_PROBE").equals("from the player") ? 1 : 1 / 0);
                check("temp", () -> File.createTempFile("probe", null));
                check("network", () -> { Socket s = new Socket(); s.connect(new InetSocketAddress("api.mojang.com", 443), 5000); return s; });
                check("sign-in", () -> { Socket s = new Socket(); s.connect(new InetSocketAddress("127.0.0.1", Integer.getInteger("modrinth.sandboxagent.port")), 5000); return s; });
            }
        }"#;

    /// Windows asks for administrator rights the first time; a person has to answer it.
    #[tokio::test(flavor = "multi_thread")]
    #[allow(clippy::await_holding_lock)]
    #[ignore = "starts a real sandbox and changes folder permissions; set SPECTRA_DATA_DIR and SPECTRA_SMOKE_JAVA, needs javac and target/debug/app.exe"]
    async fn mods_reach_only_their_instance_and_chosen_folders() {
        assert!(std::env::var_os("SPECTRA_DATA_DIR").is_some(), "never run this on the player's own data");
        let root = paths::data_root();
        let maps = root.with_extension("maps");
        std::fs::create_dir_all(&maps).unwrap();
        assert!(std::fs::read_dir(dirs::document_dir().unwrap()).is_ok(), "the check below needs a folder that is there");
        for network in [true, false] {
            let mut game = game(&root, "Probe");
            game.game_args = [&root, &maps, &dirs::home_dir().unwrap(), &dirs::document_dir().unwrap()].map(|p| p.display().to_string()).to_vec();
            let source = root.join("Probe.java");
            std::fs::write(&source, PROBE).unwrap();
            assert!(std::process::Command::new("javac").args(["--release", "8", "-d"]).arg(&game.classpath[0]).arg(&source).status().unwrap().success());

            let (lines, printed) = std::sync::mpsc::channel();
            let options = Sandbox { enabled: true, network, folders: vec![maps.display().to_string()] };
            let mut child = start(game, Session::new(&account()).unwrap(), &options, move |line| { println!("{line}"); let _ = lines.send(line); }).await.unwrap();
            assert!(child.wait().await.unwrap().success());
            let printed: Vec<String> = printed.iter().collect();
            let answer = |name: &str| printed.iter().find_map(|l| l.strip_prefix(&format!("PROBE {name}="))).unwrap_or_else(|| panic!("no answer for {name}"));
            for closed in ["accounts", "launcher-config", "own-config", "other-instance", "libraries-write", "home-file", "documents", "home-write", "program"] {
                assert_eq!(answer(closed), "no", "{closed}");
            }
            for open in ["instance", "chosen-folder", "temp", "environment"] { assert_eq!(answer(open), "yes", "{open}"); }
            assert_eq!(answer("network"), if network { "yes" } else { "no" });
            if network { assert_eq!(answer("sign-in"), "yes"); }
        }
    }
}
