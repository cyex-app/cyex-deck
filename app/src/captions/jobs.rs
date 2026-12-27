//! Captions pass 7: the queue of model downloads, one for the whole app.
//!
//! One download runs at a time, file by file, so tiles and windows that need the same files share
//! them. Nothing here runs, and nothing is asked of the host, before a click on Download.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use cyex_captions::plan::{self, FileSpec, Plan};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::watch;

use super::fetch::{FetchError, Fetcher, Step, part_path, size};
use super::store::{self, LEFTOVER, Root};

/// Where the models are: `<HOST>/<sha256>` for every file in `crates/captions/host-manifest.json`,
/// https only. These releases are never changed or deleted: older versions of the app keep asking for
/// theirs (`captions-1`: 0.1.17).
/// Empty: no host, and the app says that captions can’t be downloaded.
pub const HOST: &str = "https://github.com/cyex-app/deck-models/releases/download/captions-2";

/// Sent to every window when a download moves or the models change.
pub const EVENT: &str = "captions:downloads";
/// Least time between two of them while bytes come in.
const BEAT: Duration = Duration::from_millis(200);
/// Room to leave on the drive.
const SPARE: u64 = 100 << 20;

/// The host's address and whether it is the mock on this computer.
fn host() -> Option<(String, bool)> {
    #[cfg(feature = "mocks")]
    if let Ok(raw) = std::env::var("CYEX_CAPTIONS_HOST_MOCK") {
        let test = crate::paths::current().is_some_and(crate::paths::Dirs::is_test);
        // Set but refused: no host at all, never the real one instead.
        return crate::mock_url::pick(Some(&raw), test, "captions").ok().flatten().map(|u| (u, true));
    }
    (!HOST.is_empty()).then(|| (HOST.to_owned(), false))
}

/// Models can be downloaded: there is a host, and the folder is ours.
pub fn can(root: &Root) -> bool {
    root.own && host().is_some()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Problem {
    Offline,
    /// The host answers, but doesn't have the file.
    Gone,
    /// What came wasn't the right file.
    Wrong,
    Space { need: u64, free: u64 },
    /// The folder can't be written to.
    Disk,
}

impl From<FetchError> for Problem {
    fn from(e: FetchError) -> Self {
        match e {
            FetchError::Offline | FetchError::Cancelled => Self::Offline,
            FetchError::Gone(_) => Self::Gone,
            FetchError::Wrong => Self::Wrong,
            FetchError::Disk(_) => Self::Disk,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum State {
    /// Another download runs first.
    Waiting,
    Running,
    /// The line broke; it goes on by itself.
    Retrying,
    Failed { problem: Problem },
}

/// A download as the windows see it.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    key: String,
    spoken: &'static str,
    accurate: bool,
    /// It brings the translation along.
    english: bool,
    total: u64,
    done: u64,
    #[serde(flatten)]
    state: State,
}

struct Job {
    shown: Shown,
    /// What was missing when it was asked for.
    files: Vec<FileSpec>,
    /// Everything the model needs, what was here already too: removing another model must not take it.
    needs: Vec<String>,
    stop: watch::Sender<bool>,
}

#[derive(Default)]
struct Jobs {
    list: Vec<Job>,
    running: bool,
    /// Goes up when a model came or went.
    models: u32,
}

static JOBS: Mutex<Jobs> = Mutex::new(Jobs { list: Vec::new(), running: false, models: 0 });

fn jobs() -> MutexGuard<'static, Jobs> {
    JOBS.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    models: u32,
    jobs: Vec<Shown>,
}

pub fn snapshot() -> Snapshot {
    let j = jobs();
    Snapshot { models: j.models, jobs: j.list.iter().map(|j| j.shown.clone()).collect() }
}

fn emit(app: &AppHandle) {
    let _ = app.emit(EVENT, snapshot());
}

/// A model came or went: every window looks again.
pub fn changed(app: &AppHandle) {
    jobs().models += 1;
    emit(app);
}

/// The files downloads are still after, those they found here included.
pub fn busy() -> BTreeSet<String> {
    let j = jobs();
    let live = j.list.iter().filter(|j| !matches!(j.shown.state, State::Failed { .. }));
    live.flat_map(|j| j.needs.iter().cloned()).collect()
}

/// Bytes of `files` still to fetch; a cut-off file counts what is missing of it.
pub fn left(root: &Path, files: &[FileSpec]) -> u64 {
    files.iter().map(|f| f.size - size(&part_path(&root.join(&f.rel))).min(f.size)).sum()
}

/// Starts the download of what `plan` misses, or joins the one that runs. A failed one starts again.
pub fn start(app: &AppHandle, root: Root, plan: &Plan, spoken: &'static str) {
    let files = plan.missing(&root.path);
    let key = plan.key();
    {
        let mut j = jobs();
        let live = |j: &Job| j.shown.key == key && !matches!(j.shown.state, State::Failed { .. });
        if files.is_empty() || j.list.iter().any(live) {
            return;
        }
        j.list.retain(|j| j.shown.key != key);
        let total = plan::bytes(&files);
        let shown = Shown {
            key,
            spoken,
            accurate: plan.pack.tier == cyex_captions::packs::Tier::Accurate,
            english: plan.translation.is_some(),
            total,
            done: total - left(&root.path, &files),
            state: State::Waiting,
        };
        let needs = plan.files.iter().map(|f| f.rel.clone()).collect();
        j.list.push(Job { shown, files, needs, stop: watch::channel(false).0 });
        if !std::mem::replace(&mut j.running, true) {
            tauri::async_runtime::spawn(run(app.clone(), root));
        }
    }
    emit(app);
}

/// Stops a download and clears what it left; a failed one is only forgotten.
pub fn cancel(app: &AppHandle, key: &str) {
    let (gone, waiting) = {
        let mut j = jobs();
        let Some(i) = j.list.iter().position(|j| j.shown.key == key) else { return };
        // The runner clears up after the one it works on.
        if j.list[i].stop.receiver_count() > 0 {
            let _ = j.list[i].stop.send(true);
            return;
        }
        let gone = j.list.remove(i);
        let waiting = gone.shown.state == State::Waiting;
        (gone, waiting)
    };
    if waiting && let Some(root) = store::root() {
        store::sweep(&root, &gone.files, &busy(), Duration::ZERO);
    }
    emit(app);
}

/// Works through the queue, then ends.
async fn run(app: AppHandle, root: Root) {
    let mut first = true;
    loop {
        let next = {
            let mut j = jobs();
            let Some(job) = j.list.iter_mut().find(|j| j.shown.state == State::Waiting) else {
                j.running = false;
                return;
            };
            job.shown.state = State::Running;
            (job.shown.key.clone(), job.files.clone(), job.stop.subscribe())
        };
        emit(&app);
        if std::mem::take(&mut first) {
            clean(&root).await;
        }
        let (key, files, stop) = next;
        let end = download(&root, &files, stop, |state, done| {
            let mut j = jobs();
            if let Some(job) = j.list.iter_mut().find(|j| j.shown.key == key) {
                job.shown.state = state;
                job.shown.done = done;
            }
            drop(j);
            emit(&app);
        })
        .await;
        match end {
            Ok(()) => {
                super::texts::put(&app, &root);
                jobs().list.retain(|j| j.shown.key != key);
                super::installed(&app);
                changed(&app);
            }
            Err(None) => {
                jobs().list.retain(|j| j.shown.key != key);
                let (root, files) = (root.clone(), files.clone());
                let _ = tokio::task::spawn_blocking(move || store::sweep(&root, &files, &busy(), Duration::ZERO)).await;
                emit(&app);
            }
            Err(Some(problem)) => {
                if let Some(job) = jobs().list.iter_mut().find(|j| j.shown.key == key) {
                    job.shown.state = State::Failed { problem };
                }
                // What did arrive may be a whole model: the speech without a translation that the host
                // no longer has.
                super::installed(&app);
                changed(&app);
            }
        }
    }
}

/// Leftovers of downloads nobody came back to.
pub async fn clean(root: &Root) {
    let root = root.clone();
    let _ = tokio::task::spawn_blocking(move || store::sweep(&root, &plan::known(), &busy(), LEFTOVER)).await;
}

/// Free bytes on the models' drive.
fn free(root: &Path) -> Option<u64> {
    #[cfg(feature = "mocks")]
    if let Some(n) = std::env::var("CYEX_CAPTIONS_FREE_MOCK").ok().and_then(|v| v.parse().ok()) {
        return Some(n);
    }
    crate::sys::disk::free(root)
}

/// The room a download needs, when there is less.
fn too_little(left: u64, free: Option<u64>) -> Option<Problem> {
    let need = left + SPARE;
    free.filter(|f| *f < need).map(|free| Problem::Space { need, free })
}

async fn download(root: &Root, files: &[FileSpec], stop: watch::Receiver<bool>, on: impl FnMut(State, u64)) -> Result<(), Option<Problem>> {
    let room = too_little(left(&root.path, files), free(&root.path));
    let fetcher = host().and_then(|(base, mock)| Fetcher::new(&base, mock)).ok_or(Some(Problem::Gone))?;
    match room {
        Some(p) => Err(Some(p)),
        None => all(&fetcher, &root.path, files, &stop, on).await,
    }
}

/// Every file in turn. `Err(None)`: stopped.
async fn all(f: &Fetcher, root: &Path, files: &[FileSpec], stop: &watch::Receiver<bool>, mut on: impl FnMut(State, u64)) -> Result<(), Option<Problem>> {
    let mut done = 0;
    let mut told: Option<Instant> = None;
    for (i, file) in files.iter().enumerate() {
        // Parts of the files still to come count as done from the start.
        let later: u64 = files[i + 1..].iter().map(|f| f.size).sum::<u64>() - left(root, &files[i + 1..]);
        // Another download brought it meanwhile.
        if !cyex_captions::assets::there(root, &file.rel, file.size) {
            let got = f
                .file(file, root, stop, |step| match step {
                    Step::Have(n) => {
                        if told.is_none_or(|t| t.elapsed() >= BEAT) {
                            told = Some(Instant::now());
                            on(State::Running, done + later + n);
                        }
                    }
                    Step::Retrying => {
                        told = None;
                        on(State::Retrying, done + later + size(&part_path(&root.join(&file.rel))));
                    }
                })
                .await;
            match got {
                Ok(()) => {}
                Err(FetchError::Cancelled) => return Err(None),
                Err(FetchError::Disk(e)) if e.kind() == io::ErrorKind::StorageFull => {
                    let need = left(root, &files[i..]) + SPARE;
                    return Err(Some(Problem::Space { need, free: free(root).unwrap_or(0) }));
                }
                Err(FetchError::Gone(status)) => {
                    eprintln!("captions: the model host answered {status} for {}", file.rel);
                    return Err(Some(Problem::Gone));
                }
                Err(e) => return Err(Some(e.into())),
            }
        }
        done += file.size;
    }
    on(State::Running, done);
    Ok(())
}

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod tests;
