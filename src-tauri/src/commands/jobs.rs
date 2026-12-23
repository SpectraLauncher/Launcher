//! Downloads the player can watch, pause and cancel. A job that fails or is cancelled puts
//! every file it changed back, also when the launcher itself was closed in the middle.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::watch;

use crate::error::{AppError, AppResult};
use crate::models::Instance;
use crate::{paths, store};

const KEPT_JOBS: usize = 30;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum State { Waiting, Running, Paused, Done, Failed, Cancelled }

impl State {
    fn ended(self) -> bool { matches!(self, Self::Done | Self::Failed | Self::Cancelled) }
}

#[derive(Clone, Serialize)]
pub struct JobView {
    id: String,
    /// What the work is, for the interface to name: content, update, modpack, game…
    kind: &'static str,
    name: String,
    instance_id: Option<String>,
    state: State,
    bytes: u64,
    total_bytes: u64,
    files: u64,
    total_files: u64,
    can_pause: bool,
    error: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Order { Go, Pause, Cancel }

pub struct Job {
    view: Mutex<JobView>,
    order: watch::Sender<Order>,
    undo: Mutex<Undo>,
    app: Option<AppHandle>,
    told: Mutex<Option<Instant>>,
    /// The size of everything was known up front, so single files do not add to it.
    whole_size: Mutex<bool>,
}

tokio::task_local! { static CURRENT: Arc<Job>; }

static JOBS: LazyLock<Mutex<Vec<Arc<Job>>>> = LazyLock::new(Mutex::default);
static TURNS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Mutex::default);

/// Whoever holds this may change the instance's content.
pub fn turn(id: &str) -> Arc<tokio::sync::Mutex<()>> { locked(&TURNS).entry(id.into()).or_default().clone() }

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn cancelled() -> AppError { AppError::new("cancelled", "Cancelled") }

/// Does `work` as a job. Work started by another job is part of that job.
pub async fn run<T>(app: &AppHandle, kind: &'static str, name: &str, instance: Option<&str>, work: impl Future<Output = AppResult<T>>) -> AppResult<T> {
    if CURRENT.try_with(|_| ()).is_ok() { return work.await; }
    super::data_folder::check_idle()?;
    let job = Job::new(Some(app.clone()), kind, name, instance);
    {
        let mut jobs = locked(&JOBS);
        jobs.push(job.clone());
        let mut extra = jobs.len().saturating_sub(KEPT_JOBS);
        jobs.retain(|job| {
            let drop = extra > 0 && locked(&job.view).state.ended();
            if drop { extra -= 1; }
            !drop
        });
    }
    let result = job.run(work).await;
    if let (Ok(_), Some(id)) = (&result, locked(&job.view).instance_id.clone()) {
        tauri::async_runtime::spawn_blocking(move || super::shared_files::share(&id));
    }
    result
}

impl Job {
    fn new(app: Option<AppHandle>, kind: &'static str, name: &str, instance: Option<&str>) -> Arc<Self> {
        Arc::new(Self {
            view: Mutex::new(JobView {
                id: uuid::Uuid::new_v4().to_string(), kind, name: name.into(), instance_id: instance.map(str::to_owned),
                state: State::Waiting, bytes: 0, total_bytes: 0, files: 0, total_files: 0, can_pause: kind != "game", error: None,
            }),
            order: watch::channel(Order::Go).0,
            undo: Mutex::new(Undo { root: instance.map(paths::instance_dir), ..Default::default() }),
            app, told: Mutex::default(), whole_size: Mutex::default(),
        })
    }

    async fn run<T>(self: &Arc<Self>, work: impl Future<Output = AppResult<T>>) -> AppResult<T> {
        self.change(true, |_| {});
        let mut order = self.order.subscribe();
        let instance = locked(&self.view).instance_id.clone();
        // Two jobs in one instance would lose each other's entries in its list of content.
        let turn = instance.map(|id| turn(&id)).unwrap_or_default();
        let mut turn_taken = None;
        let result = tokio::select! {
            biased;
            _ = async { let _ = order.wait_for(|order| *order == Order::Cancel).await; } => Err(cancelled()),
            result = CURRENT.scope(self.clone(), async {
                turn_taken = Some(turn.lock().await);
                self.change(true, |view| if view.state == State::Waiting { view.state = State::Running });
                work.await
            }) => result,
        };
        let job = self.clone();
        let keep = result.is_ok();
        let ended = crate::blocking(move || { locked(&job.undo).end(keep); Ok(()) }).await;
        if let Err(e) = ended { log::warn!("could not finish a job: {}", e.message); }
        drop(turn_taken);
        self.change(true, |view| match &result {
            Ok(_) => { view.state = State::Done; view.bytes = view.bytes.max(view.total_bytes); view.files = view.files.max(view.total_files); }
            Err(e) if e.code == "cancelled" => view.state = State::Cancelled,
            Err(e) => { view.state = State::Failed; view.error = Some(e.message.clone()); }
        });
        result
    }

    fn change(&self, now: bool, change: impl FnOnce(&mut JobView)) {
        let view = {
            let mut view = locked(&self.view);
            change(&mut view);
            view.clone()
        };
        let mut told = locked(&self.told);
        if !now && told.is_some_and(|at| at.elapsed() < Duration::from_millis(250)) { return; }
        // Most games have everything already, so starting one is no download.
        if view.kind == "game" && view.total_files == 0 { return; }
        *told = Some(Instant::now());
        if let Some(app) = &self.app { let _ = app.emit_to("main", "jobs://changed", view); }
    }
}

fn current() -> Option<Arc<Job>> { CURRENT.try_with(Arc::clone).ok() }

/// Work given to another task stays in the job.
pub fn inherit<F: Future>(work: F) -> impl Future<Output = F::Output> {
    let job = current();
    async move {
        match job {
            Some(job) => CURRENT.scope(job, work).await,
            None => work.await,
        }
    }
}

pub fn paused() -> bool { current().is_some_and(|job| *job.order.borrow() == Order::Pause) }

/// Waits while the player keeps the job paused.
pub async fn checkpoint() {
    let Some(job) = current() else { return };
    let mut order = job.order.subscribe();
    let _ = order.wait_for(|order| *order != Order::Pause).await;
}

pub fn received(bytes: u64) { if let Some(job) = current() { job.change(false, |view| view.bytes += bytes); } }

/// Takes back bytes that have to be downloaded again.
pub fn lost(bytes: u64) { if let Some(job) = current() { job.change(false, |view| view.bytes = view.bytes.saturating_sub(bytes)); } }

pub fn expect(bytes: u64) {
    if let Some(job) = current() { if !*locked(&job.whole_size) { job.change(false, |view| view.total_bytes += bytes); } }
}

pub fn expect_in_all(bytes: u64) {
    if let Some(job) = current() {
        *locked(&job.whole_size) = true;
        job.change(true, |view| view.total_bytes = view.bytes + bytes);
    }
}

pub fn files(done: u64, total: u64) {
    if let Some(job) = current() { job.change(false, |view| { view.files = done; view.total_files = total; }); }
}

/// For progress that arrives outside the job's own tasks.
pub fn file_counter() -> impl Fn(u64, u64) + Send + Sync + 'static {
    let job = current();
    move |done, total| if let Some(job) = &job { job.change(false, |view| { view.files = done; view.total_files = total; }); }
}

/// Names a job that started without a name.
pub fn call_it(name: &str) {
    if let Some(job) = current() { job.change(true, |view| if view.name.is_empty() { view.name = name.into() }); }
}

/// The job is making this instance: without success, nothing of it stays.
pub fn made_instance(id: &str) -> AppResult<()> {
    let Some(job) = current() else { return Ok(()) };
    locked(&job.undo).start_new(paths::instance_dir(id))?;
    job.change(true, |view| view.instance_id = Some(id.into()));
    Ok(())
}

/// Puts a whole file in place at once. It never writes into the old file, which can be
/// shared with other instances.
pub fn write(path: &Path, bytes: &[u8]) -> AppResult<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    let part = path.with_file_name(name);
    let placed = std::fs::write(&part, bytes).map_err(AppError::from).and_then(|_| match current() {
        Some(job) => {
            let mut undo = locked(&job.undo);
            undo.keep(path, false)?;
            Ok(std::fs::rename(&part, path)?)
        }
        None => Ok(std::fs::rename(&part, path)?),
    });
    if placed.is_err() { let _ = std::fs::remove_file(&part); }
    placed
}

/// Removes a file if it is there.
pub fn remove(path: &Path) -> AppResult<()> {
    if let Some(job) = current() { locked(&job.undo).keep(path, false)?; }
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Remembers a file that is about to be written some other way.
pub fn keep_copy(path: &Path) -> AppResult<()> {
    match current() {
        Some(job) => locked(&job.undo).keep(path, true),
        None => Ok(()),
    }
}

/// What a job changed in one instance: `undo/log` names the files, and the old ones lie next
/// to it. `undo/new` marks an instance that did not exist before.
#[derive(Default)]
struct Undo {
    root: Option<PathBuf>,
    log: Option<std::fs::File>,
    seen: HashSet<PathBuf>,
    new: bool,
    /// Tasks that were still running when the job ended must not change anything more.
    ended: bool,
}

const FOLDER: &str = "undo";

impl Undo {
    fn start_new(&mut self, root: PathBuf) -> AppResult<()> {
        std::fs::create_dir_all(root.join(FOLDER))?;
        std::fs::write(root.join(FOLDER).join("new"), "")?;
        self.new = true;
        self.root = Some(root);
        Ok(())
    }

    fn keep(&mut self, path: &Path, copy: bool) -> AppResult<()> {
        if self.ended { return Err(cancelled()); }
        let Some(root) = self.root.as_ref().filter(|_| !self.new) else { return Ok(()) };
        let Ok(rel) = path.strip_prefix(root) else { return Ok(()) };
        if self.seen.contains(rel) { return Ok(()); }
        let folder = root.join(FOLDER);
        let log = match &mut self.log {
            Some(log) => log,
            None => {
                if folder.exists() { roll_back(root)?; }
                std::fs::create_dir_all(&folder)?;
                self.log.insert(std::fs::File::create(folder.join("log"))?)
            }
        };
        let (number, existed) = (self.seen.len(), path.exists());
        writeln!(log, "{}", serde_json::to_string(&(number, existed, rel))?)?;
        let saved = folder.join(number.to_string());
        if existed && copy {
            let part = folder.join("part");
            std::fs::copy(path, &part)?;
            std::fs::rename(part, saved)?;
        } else if existed {
            std::fs::rename(path, saved)?;
        }
        self.seen.insert(rel.to_path_buf());
        Ok(())
    }

    fn end(&mut self, keep: bool) {
        self.ended = true;
        self.log = None;
        let Some(root) = self.root.as_ref().filter(|root| root.join(FOLDER).exists()) else { return };
        let result = if keep { forget(root) } else if self.new { std::fs::remove_dir_all(root).map_err(Into::into) } else { roll_back(root) };
        if let Err(e) = result { log::warn!("could not {} the changes in {}: {}", if keep { "settle" } else { "take back" }, root.display(), e.message); }
    }
}

/// The list goes first: files without it mean nothing.
fn forget(root: &Path) -> AppResult<()> {
    let folder = root.join(FOLDER);
    for name in ["log", "new"] {
        match std::fs::remove_file(folder.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(std::fs::remove_dir_all(folder)?)
}

fn roll_back(root: &Path) -> AppResult<()> {
    let folder = root.join(FOLDER);
    let log = std::fs::read_to_string(folder.join("log")).unwrap_or_default();
    let entries: Vec<(usize, bool, String)> = log.lines().filter_map(|line| serde_json::from_str(line).ok()).collect();
    for (number, existed, rel) in entries.into_iter().rev() {
        let path = super::import::join_safe(root, &rel)?;
        let saved = folder.join(number.to_string());
        if saved.exists() {
            std::fs::rename(saved, path)?;
        } else if !existed && path.exists() {
            std::fs::remove_file(path)?;
        }
    }
    forget(root)
}

/// Takes back what a launcher closed in the middle of a job has left.
pub fn recover() {
    for entry in std::fs::read_dir(paths::instances_dir()).into_iter().flatten().flatten() {
        let root = entry.path();
        if !root.join(FOLDER).is_dir() { continue; }
        let new = root.join(FOLDER).join("new").exists();
        // Played, so it was finished after all and only the mark stayed.
        let played = store::read_json::<Instance>(&root.join("instance.json")).ok().flatten().is_some_and(|i| i.last_played.is_some());
        let result = match (new, played) {
            (true, false) => std::fs::remove_dir_all(&root).map_err(Into::into),
            (true, true) => forget(&root),
            (false, _) => roll_back(&root),
        };
        match result {
            Ok(()) => log::info!("took back an unfinished installation in {}", root.display()),
            Err(e) => log::warn!("could not take back an unfinished installation in {}: {}", root.display(), e.message),
        }
    }
}

pub fn idle() -> bool { locked(&JOBS).iter().all(|job| locked(&job.view).state.ended()) }

#[tauri::command]
pub fn list_jobs() -> Vec<JobView> {
    locked(&JOBS).iter().map(|job| locked(&job.view).clone()).filter(|view| view.kind != "game" || view.total_files > 0).collect()
}

#[tauri::command]
pub fn control_job(id: String, action: String) -> AppResult<()> {
    let job = locked(&JOBS).iter().find(|job| locked(&job.view).id == id).cloned().ok_or_else(|| AppError::not_found("this download has ended"))?;
    if locked(&job.view).state.ended() { return Ok(()); }
    let (order, state) = match action.as_str() {
        "pause" => (Order::Pause, Some(State::Paused)),
        "resume" => (Order::Go, Some(State::Running)),
        "cancel" => (Order::Cancel, None),
        _ => return Err(AppError::invalid(action)),
    };
    job.order.send_replace(order);
    if let Some(state) = state { job.change(true, |view| view.state = state); }
    Ok(())
}

#[tauri::command]
pub fn clear_jobs() {
    locked(&JOBS).retain(|job| !locked(&job.view).state.ended());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance() -> PathBuf {
        let root = std::env::temp_dir().join(format!("spectra-job-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/old.jar"), "old").unwrap();
        std::fs::write(root.join("mods/same.jar"), "before").unwrap();
        std::fs::write(root.join("content.json"), "list").unwrap();
        root
    }

    fn job(root: &Path) -> Arc<Job> {
        let job = Job::new(None, "content", "", None);
        locked(&job.undo).root = Some(root.into());
        job
    }

    fn change_everything(root: &Path) -> AppResult<()> {
        write(&root.join("mods/new.jar"), b"new")?;
        write(&root.join("mods/same.jar"), b"after")?;
        write(&root.join("mods/same.jar"), b"after again")?;
        remove(&root.join("mods/old.jar"))?;
        keep_copy(&root.join("content.json"))?;
        Ok(std::fs::write(root.join("content.json"), "changed")?)
    }

    fn files(root: &Path) -> Vec<(String, String)> {
        let mut files: Vec<_> = std::fs::read_dir(root.join("mods")).unwrap().flatten().map(|e| e.path()).chain([root.join("content.json")])
            .map(|path| (path.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(path).unwrap())).collect();
        files.sort();
        files
    }

    #[tokio::test]
    async fn a_failed_job_puts_everything_back() {
        let root = instance();
        let before = files(&root);
        let result: AppResult<()> = job(&root).run(async { change_everything(&root)?; Err("no".into()) }).await;
        assert!(result.is_err());
        assert_eq!(files(&root), before);
        assert!(!root.join(FOLDER).exists());

        job(&root).run(async { change_everything(&root) }).await.unwrap();
        let after = files(&root);
        assert_eq!(after.iter().map(|(name, body)| format!("{name}={body}")).collect::<Vec<_>>(), ["content.json=changed", "new.jar=new", "same.jar=after again"]);
        assert!(!root.join(FOLDER).exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_closed_launcher_leaves_enough_to_put_everything_back() {
        let root = instance();
        let before = files(&root);
        let job = job(&root);
        CURRENT.scope(job.clone(), async { change_everything(&root).unwrap() }).await;
        locked(&job.undo).log = None;
        assert_ne!(files(&root), before);
        roll_back(&root).unwrap();
        assert_eq!(files(&root), before);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_new_instance_goes_away_with_its_job() {
        let root = instance();
        let result: AppResult<()> = Job::new(None, "modpack", "", None).run(async {
            locked(&current().unwrap().undo).start_new(root.clone())?;
            write(&root.join("mods/new.jar"), b"new")?;
            Err("no".into())
        }).await;
        assert!(result.is_err() && !root.exists());
    }

    #[tokio::test]
    async fn a_paused_job_waits_and_a_cancelled_one_stops() {
        let root = instance();
        let before = files(&root);
        let job = job(&root);
        job.order.send_replace(Order::Pause);
        let (running, path) = (job.clone(), root.join("mods/new.jar"));
        let task = tokio::spawn(async move {
            running.run(async {
                write(&path, b"new")?;
                checkpoint().await;
                std::future::pending::<AppResult<()>>().await
            }).await
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!task.is_finished() && root.join("mods/new.jar").exists());
        job.order.send_replace(Order::Cancel);
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert_eq!(files(&root), before);
        assert_eq!(CURRENT.scope(job, async { write(&root.join("mods/late.jar"), b"late") }).await.unwrap_err().code, "cancelled");
        assert_eq!(files(&root), before);
        std::fs::remove_dir_all(root).unwrap();
    }
}
