//! Moves everything the launcher keeps to a folder the player chose.
//!
//! The old folder loses nothing until the launcher has started from the new one, so a move
//! that fails, is cancelled or loses power leaves it working.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use serde_json::Value;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use super::{jobs, storage::size_of};
use crate::error::{AppError, AppResult};
use crate::paths::{self, Place};
use crate::{store, AppState};

static MOVING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
const PASSES: usize = 10;

/// Nothing may start that changes the folder while it is being moved.
pub fn check_idle() -> AppResult<()> {
    if MOVING.load(Ordering::SeqCst) { Err(AppError::busy("the launcher folder is being moved")) } else { Ok(()) }
}

fn ready(state: &AppState) -> AppResult<()> {
    if std::env::var_os("SPECTRA_DATA_DIR").is_some() { return Err(AppError::invalid("SPECTRA_DATA_DIR says where the folder is")); }
    if !jobs::idle() || state.running.lock().map_or(true, |running| !running.is_empty()) {
        return Err(AppError::busy("a game or a download is still running"));
    }
    match Place::load(&paths::default_root()).and_then(|place| place.old) {
        Some(old) => Err(AppError::busy(format!("the previous folder is still being removed: {}", old.display()))),
        None => Ok(()),
    }
}

#[derive(Serialize)]
pub struct Target {
    path: PathBuf,
    /// Why the folder cannot be used: inside, onedrive or taken.
    problem: Option<&'static str>,
    /// The launcher already kept its data there, so it can be used as it is.
    used: bool,
    bytes: u64,
    free: Option<u64>,
    /// Nothing has to be copied then.
    same_disk: bool,
}

/// The path without links and in its real spelling, also when its end does not exist yet.
fn real(path: &Path) -> PathBuf {
    path.ancestors().find_map(|parent| Some(parent.canonicalize().ok()?.join(path.strip_prefix(parent).ok()?))).unwrap_or_else(|| path.into())
}

/// Windows writes real paths and the targets of links as `\\?\C:\…`, which nothing else here does.
fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(text) if text.as_bytes().get(1) == Some(&b':') => text.into(),
        _ => path,
    }
}

pub(super) fn disk(path: &Path) -> Option<(PathBuf, u64)> {
    let path = plain(real(path));
    sysinfo::Disks::new_with_refreshed_list().iter().filter(|disk| path.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().components().count())
        .map(|disk| (disk.mount_point().to_path_buf(), disk.available_space()))
}

fn target(from: &Path, chosen: &Path) -> AppResult<Target> {
    if !chosen.is_absolute() { return Err(AppError::invalid("not a full path")); }
    let name = paths::APP_DIR_NAME;
    let to = if chosen.file_name().is_some_and(|n| n == name) { chosen.to_path_buf() } else { chosen.join(name) };
    let (here, there) = (real(from), real(&to));
    let used = to.join("instances").is_dir();
    let free = || std::fs::read_dir(&to).map_or(!to.exists(), |mut entries| entries.all(|e| e.is_ok_and(|e| stays(&e.file_name()))));
    let problem = if here.starts_with(&there) || there.starts_with(&here) { Some("inside") }
        else if paths::in_onedrive(&there) { Some("onedrive") }
        else if !used && !free() { Some("taken") }
        else { None };
    let (disk_from, disk_to) = (disk(from), disk(&to));
    Ok(Target {
        path: to, problem, used, bytes: size_of(from),
        same_disk: disk_from.is_some() && disk_from.as_ref().map(|d| &d.0) == disk_to.as_ref().map(|d| &d.0),
        free: disk_to.map(|disk| disk.1),
    })
}

/// What belongs to the default folder itself and never moves.
fn stays(name: &std::ffi::OsStr) -> bool { name == paths::PLACE_FILE || name == paths::UNAVAILABLE }

#[tauri::command]
pub async fn check_data_folder(folder: PathBuf) -> AppResult<Target> {
    crate::blocking(move || target(&paths::data_root(), &folder)).await
}

#[derive(Clone, Serialize)]
pub struct Progress { bytes: u64, total: u64 }

/// Moves the folder and starts the launcher again, so this returns only when it fails.
#[tauri::command]
pub async fn move_data_folder(app: AppHandle, state: State<'_, AppState>, folder: PathBuf, progress: Channel<Progress>) -> AppResult<()> {
    if MOVING.swap(true, Ordering::SeqCst) { return check_idle(); }
    STOP.store(false, Ordering::SeqCst);
    let result = match ready(&state) {
        Ok(()) => crate::blocking(move || {
            let from = paths::data_root();
            let target = target(&from, &folder)?;
            if target.used || target.problem.is_some() { return Err(AppError::invalid("choose an empty folder")); }
            if !target.same_disk && target.free.is_some_and(|free| free < target.bytes) {
                return Err(AppError::new("disk_full", target.path.display().to_string()));
            }
            let (mut told, total) = (Instant::now(), target.bytes);
            copy_all(&from, &target.path, &mut |bytes| if told.elapsed() > Duration::from_millis(100) {
                told = Instant::now();
                let _ = progress.send(Progress { bytes, total });
            })?;
            Place { root: target.path, old: Some(from) }.save(&paths::default_root())
        }).await,
        Err(e) => Err(e),
    };
    if result.is_ok() { app.restart(); }
    MOVING.store(false, Ordering::SeqCst);
    result
}

#[tauri::command]
pub fn cancel_data_move() { STOP.store(true, Ordering::SeqCst); }

/// Starts the launcher again from a folder it already used, or from the default one.
#[tauri::command]
pub async fn use_data_folder(app: AppHandle, state: State<'_, AppState>, folder: Option<PathBuf>) -> AppResult<()> {
    check_idle()?;
    // The folder that cannot be reached may be the one a move has not finished with.
    if paths::missing().is_none() { ready(&state)?; }
    crate::blocking(move || {
        let default = paths::default_root();
        let Some(folder) = folder else { return Ok(std::fs::remove_file(default.join(paths::PLACE_FILE))?) };
        let target = target(&paths::data_root(), &folder)?;
        if !target.used || target.problem.is_some() { return Err(AppError::not_found("the launcher was not used in this folder")); }
        Place { root: target.path, old: None }.save(&default)
    }).await?;
    app.restart()
}

/// Removes what a move left in the old folder, now that the launcher works from the new one.
pub fn finish() {
    if std::env::var_os("SPECTRA_DATA_DIR").is_some() || paths::missing().is_some() { return; }
    let default = paths::default_root();
    let _ = std::fs::remove_dir_all(default.join(paths::UNAVAILABLE));
    if Place::load(&default).is_none_or(|place| place.old.is_none()) { return; }
    // A power cut right after the move could still lose files the system has not written down.
    std::thread::sleep(Duration::from_secs(60));
    if let Err(e) = remove_old(&default) { log::warn!("the previous folder could not be removed: {}", e.message); }
}

fn remove_old(default: &Path) -> AppResult<()> {
    let Some(Place { root, old: Some(old) }) = Place::load(default) else { return Ok(()) };
    if real(&old) == real(&root) || !root.join("instances").is_dir() { return Err(AppError::invalid("the new folder is not ready")); }
    if old.exists() {
        for file in [paths::accounts_file(), paths::spectra_account_file()] {
            store::forget_private(&old.join(file.file_name().unwrap_or_default()));
        }
        clear(&old)?;
    }
    Place { root, old: None }.save(default)
}

/// Links are removed, never what they point at.
fn clear(dir: &Path) -> AppResult<()> {
    for entry in std::fs::read_dir(dir)? {
        let (entry, path) = entry.map(|e| (e.file_type(), e.path()))?;
        if path.file_name().is_some_and(stays) { continue; }
        let removed = if entry?.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir(&path)) };
        removed.map_err(|e| at(&path, e))?;
    }
    // The default folder stays, with the note that says where everything is.
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

fn at(path: &Path, error: std::io::Error) -> AppError {
    let error = AppError::from(error);
    AppError { message: format!("{}: {}", path.display(), error.message), ..error }
}

fn copy_all(from: &Path, to: &Path, report: &mut dyn FnMut(u64)) -> AppResult<()> {
    let result = (|| {
        std::fs::create_dir_all(to).map_err(|e| at(to, e))?;
        let mut copy = Copy { from, to, seen: HashMap::new(), bytes: 0, report };
        // The launcher still works while this runs, so what changed is copied again.
        for pass in 0.. {
            if copy.folder(Path::new(""))? == 0 { break; }
            if pass == PASSES { return Err(AppError::busy("files in the folder keep changing")); }
            std::thread::sleep(Duration::from_millis(300));
        }
        repoint_java(from, to)?;
        for file in [paths::accounts_file(), paths::spectra_account_file()] {
            let name = file.file_name().unwrap_or_default();
            store::copy_private(&from.join(name), &to.join(name))?;
        }
        Ok(())
    })();
    if result.is_err() {
        if let Err(e) = clear(to) { log::warn!("a part of the copy stayed: {}", e.message); }
    }
    result
}

struct Copy<'a> {
    from: &'a Path,
    to: &'a Path,
    /// Size and time of each file when it was copied.
    seen: HashMap<PathBuf, (u64, Option<SystemTime>)>,
    bytes: u64,
    report: &'a mut dyn FnMut(u64),
}

impl Copy<'_> {
    /// Copies what is new since the last time and says how much that was.
    fn folder(&mut self, folder: &Path) -> AppResult<usize> {
        let mut changed = 0;
        let source = self.from.join(folder);
        for entry in std::fs::read_dir(&source).map_err(|e| at(&source, e))? {
            if STOP.load(Ordering::SeqCst) { return Err(AppError::new("cancelled", "Cancelled")); }
            let entry = entry.map_err(|e| at(&source, e))?;
            let path = folder.join(entry.file_name());
            if folder.as_os_str().is_empty() && stays(&entry.file_name()) { continue; }
            let one = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                let new = self.to.join(&path);
                std::fs::create_dir_all(&new).map_err(|e| at(&new, e)).and_then(|()| self.folder(&path))
            } else {
                self.file(&path)
            };
            changed += match one {
                // Temporary files come and go.
                Err(_) if entry.path().symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) => 1,
                // The launcher writes its log all the time.
                Ok(_) if path.starts_with("logs") => 0,
                one => one?,
            };
        }
        Ok(changed)
    }

    fn file(&mut self, path: &Path) -> AppResult<usize> {
        let (old, new) = (self.from.join(path), self.to.join(path));
        let meta = old.symlink_metadata().map_err(|e| at(&old, e))?;
        let now = (meta.len(), meta.modified().ok());
        let before = self.seen.insert(path.into(), now);
        if before == Some(now) { return Ok(0); }
        if before.is_some() { std::fs::remove_file(&new).map_err(|e| at(&new, e))?; }
        if meta.is_symlink() {
            self.link(&old, &new).map_err(|e| at(&old, e))?;
            return Ok(1);
        }
        if std::fs::hard_link(&old, &new).is_err() {
            // ponytail: files shared by instances become separate here; `shared_files::tidy`
            // joins them again when the launcher starts.
            let copied = std::fs::copy(&old, &new).map_err(|e| at(&new, e))?;
            if copied != now.0 && old.symlink_metadata().is_ok_and(|meta| meta.len() == now.0) { return Err(AppError::new("io", format!("{}: copied {copied} of {} bytes", new.display(), now.0))); }
            // Lists of worlds and screenshots go by the time, which only Windows copies.
            #[cfg(unix)]
            if let (Some(time), Ok(file)) = (now.1, std::fs::File::options().write(true).open(&new)) { let _ = file.set_modified(time); }
        }
        if before.is_none() { self.bytes += now.0; }
        (self.report)(self.bytes);
        Ok(1)
    }

    fn link(&self, old: &Path, new: &Path) -> std::io::Result<()> {
        let target = plain(std::fs::read_link(old)?);
        let target = target.strip_prefix(self.from).map(|inside| self.to.join(inside)).unwrap_or(target);
        #[cfg(unix)]
        return std::os::unix::fs::symlink(target, new);
        #[cfg(windows)]
        {
            use std::os::windows::fs::{symlink_dir, symlink_file, FileTypeExt};
            // Windows lets only some players make these, but everyone can make a junction.
            if old.symlink_metadata()?.file_type().is_symlink_dir() { symlink_dir(&target, new).or_else(|_| junction(&target, new)) }
            else { symlink_file(target, new).or_else(|_| std::fs::copy(old, new).map(drop)) }
        }
    }
}

#[cfg(windows)]
fn junction(target: &Path, link: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // `mklink` takes what follows a forward slash for an option.
    let [link, target] = [link, target].map(|path| path.components().collect::<PathBuf>());
    let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).creation_flags(CREATE_NO_WINDOW).output()?;
    if made.status.success() { Ok(()) } else { Err(std::io::Error::other(String::from_utf8_lossy(&made.stderr).trim().to_owned())) }
}

/// A Java from the launcher's own folder is chosen by its full path.
fn repoint_java(from: &Path, to: &Path) -> AppResult<()> {
    let instances = std::fs::read_dir(to.join("instances")).into_iter().flatten().flatten().map(|entry| entry.path().join("instance.json"));
    for file in std::iter::once(to.join("launcher.json")).chain(instances) {
        // A file that cannot be read now could not be read before either.
        let Ok(Some(mut json)) = store::read_json::<Value>(&file) else { continue };
        if repoint(&mut json, from, to) { store::write_json(&file, &json)?; }
    }
    Ok(())
}

fn repoint(value: &mut Value, from: &Path, to: &Path) -> bool {
    match value {
        Value::String(text) => {
            let Some(new) = Path::new(text).strip_prefix(from).ok().map(|inside| to.join(inside).to_string_lossy().into_owned()) else { return false };
            *text = new;
            true
        }
        Value::Array(items) => items.iter_mut().fold(false, |changed, item| repoint(item, from, to) | changed),
        Value::Object(items) => items.values_mut().fold(false, |changed, item| repoint(item, from, to) | changed),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("spectra-move-{name}-{}", uuid::Uuid::new_v4())).join(paths::APP_DIR_NAME);
        std::fs::create_dir_all(dir.join("instances/one/minecraft/saves/world")).unwrap();
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        std::fs::write(dir.join("instances/one/minecraft/saves/world/level.dat"), "my world").unwrap();
        std::fs::write(dir.join("logs/launcher.log"), "started").unwrap();
        std::fs::write(dir.join("accounts.json"), "{}").unwrap();
        let java = dir.join("runtimes/delta/bin/java");
        store::write_json(&dir.join("instances/one/instance.json"), &serde_json::json!({ "java_path": java, "name": "One" })).unwrap();
        store::write_json(&dir.join("launcher.json"), &serde_json::json!({ "default_java_path": "/usr/bin/java" })).unwrap();
        dir
    }

    fn world(root: &Path) -> String { std::fs::read_to_string(root.join("instances/one/minecraft/saves/world/level.dat")).unwrap_or_default() }

    #[test]
    fn a_move_keeps_the_old_folder_until_the_new_one_works() {
        let default = scratch("from");
        let to = default.with_file_name("elsewhere").join(paths::APP_DIR_NAME);
        let mut moved = 0;
        copy_all(&default, &to, &mut |bytes| moved = bytes).unwrap();
        assert_eq!(moved, size_of(&default));
        assert_eq!((world(&default), world(&to)), ("my world".into(), "my world".into()));
        let java = |root: &Path| store::read_json::<Value>(&root.join("instances/one/instance.json")).unwrap().unwrap()["java_path"].as_str().map(PathBuf::from);
        assert_eq!(java(&to), Some(to.join("runtimes/delta/bin/java")));
        assert_eq!(java(&default), Some(default.join("runtimes/delta/bin/java")), "the old folder still works");

        Place { root: to.clone(), old: Some(default.clone()) }.save(&default).unwrap();
        assert_eq!(paths::place(&default), (to.clone(), None));
        remove_old(&default).unwrap();
        assert_eq!(std::fs::read_dir(&default).unwrap().count(), 1, "only the note about the new place stays");
        assert_eq!(world(&to), "my world");
        assert_eq!(paths::place(&default), (to.clone(), None));

        // And back again, over the note.
        assert!(target(&to, &default).unwrap().problem.is_none());
        copy_all(&to, &default, &mut |_| {}).unwrap();
        Place { root: default.clone(), old: Some(to.clone()) }.save(&default).unwrap();
        remove_old(&default).unwrap();
        assert!(!to.exists());
        assert_eq!((world(&default), paths::place(&default)), ("my world".into(), (default.clone(), None)));
        std::fs::remove_dir_all(default.parent().unwrap()).unwrap();
    }

    /// Launchers up to 1.3.4 put such links in every instance, and players make their own.
    #[test]
    fn links_lead_to_the_same_things_after_a_move() {
        #[cfg(unix)]
        use std::os::unix::fs::symlink as junction;
        let from = scratch("links");
        let (to, own) = (from.with_file_name("new folder").join(paths::APP_DIR_NAME), from.with_file_name("my worlds"));
        let game = |root: &Path| root.join("instances/one/minecraft");
        for (folder, link) in [(from.join("assets"), "assets"), (own.clone(), "own")] {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("file"), link).unwrap();
            junction(&folder, &game(&from).join(link)).unwrap();
        }
        copy_all(&from, &to, &mut |_| {}).unwrap();
        Place { root: to.clone(), old: Some(from.clone()) }.save(&from).unwrap();
        remove_old(&from).unwrap();
        for link in ["assets", "own"] {
            assert!(game(&to).join(link).symlink_metadata().unwrap().is_symlink());
            assert_eq!(std::fs::read_to_string(game(&to).join(link).join("file")).unwrap(), link);
        }
        assert_eq!(plain(std::fs::read_link(game(&to).join("assets")).unwrap()), to.join("assets"));
        assert!(own.join("file").is_file(), "what a link points at is never removed");
        std::fs::remove_dir_all(from.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_folder_that_is_away_is_not_replaced_by_an_empty_one() {
        let default = scratch("away");
        let gone = default.with_file_name("usb").join(paths::APP_DIR_NAME);
        Place { root: gone.clone(), old: Some(default.clone()) }.save(&default).unwrap();
        assert_eq!(paths::place(&default), (default.join(paths::UNAVAILABLE), Some(gone)));
        assert!(remove_old(&default).is_err());
        assert_eq!(world(&default), "my world", "nothing is removed before the new folder is there");
        std::fs::remove_dir_all(default.parent().unwrap()).unwrap();
    }

    #[test]
    fn files_that_change_during_the_move_are_copied_again() {
        let from = scratch("changing");
        let to = from.with_file_name("new").join(paths::APP_DIR_NAME);
        let (mut told, level) = (false, from.join("instances/one/minecraft/saves/world/level.dat"));
        copy_all(&from, &to, &mut |_| if !std::mem::replace(&mut told, true) {
            jobs::write(&level, b"played on").unwrap();
            std::fs::write(from.join("late.json"), "{}").unwrap();
        }).unwrap();
        assert_eq!(world(&to), "played on");
        assert!(to.join("late.json").is_file());
        std::fs::remove_dir_all(from.parent().unwrap()).unwrap();
    }

    #[test]
    #[ignore = "copies a real folder to another disk; set SPECTRA_MOVE_FROM to an isolated folder and SPECTRA_MOVE_TO"]
    fn a_real_folder_moves_to_another_disk() {
        let folder = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
        let from = folder("SPECTRA_MOVE_FROM");
        let target = target(&from, &folder("SPECTRA_MOVE_TO")).unwrap();
        assert!(target.problem.is_none() && !target.used && !target.same_disk && target.free.unwrap() > target.bytes);
        let (started, mut last) = (Instant::now(), 0);
        copy_all(&from, &target.path, &mut |bytes| last = bytes).unwrap();
        println!("MOVED {last} of {} bytes in {:?}", target.bytes, started.elapsed());
        assert_eq!(last, target.bytes);
    }

    #[test]
    fn only_a_free_folder_outside_the_old_one_is_taken() {
        let from = scratch("target");
        let parent = from.parent().unwrap().to_path_buf();
        let problem = |chosen: &Path| target(&from, chosen).unwrap().problem;
        assert_eq!(problem(&from), Some("inside"));
        assert_eq!(problem(&from.join("instances")), Some("inside"));
        assert_eq!(problem(&parent.join("games")), None);
        assert_eq!(problem(&parent.join("OneDrive")), Some("onedrive"));
        assert!(target(&from, Path::new("games")).is_err());

        let games = parent.join("games").join(paths::APP_DIR_NAME);
        std::fs::create_dir_all(&games).unwrap();
        let empty = target(&from, &parent.join("games")).unwrap();
        assert_eq!((empty.problem, empty.used, empty.same_disk, &empty.path), (None, false, true, &games));
        assert!(empty.free.is_some());
        std::fs::write(games.join("photo.png"), "mine").unwrap();
        assert_eq!(problem(&games), Some("taken"));
        std::fs::create_dir_all(games.join("instances")).unwrap();
        assert!(target(&from, &games).unwrap().used);
        std::fs::remove_dir_all(parent).unwrap();
    }
}
