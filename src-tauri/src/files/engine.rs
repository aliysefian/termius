//! Copying between any two [`FileBackend`]s: scanning the source, making the
//! folders, streaming each file with progress, and stopping, pausing or
//! resuming on request. Nothing here knows which protocols are involved.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{FileBackend, FileError};

pub const CHUNK: usize = 256 * 1024;
/// How many times one file is continued after a network error before the transfer fails.
const MAX_RETRIES: u32 = 5;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TransferProgress {
    /// Totals are known once the source tree has been scanned.
    Started { total_bytes: u64, total_files: u64 },
    Progress { bytes: u64, total_bytes: u64, files_done: u64, total_files: u64, current: String },
    /// Waiting for `resume`. Nothing is transferred meanwhile.
    Paused { bytes: u64, total_bytes: u64 },
    /// A file hit a network error and is being continued after a pause.
    Retrying { bytes: u64, total_bytes: u64, attempt: u32, max: u32, reason: String },
    Done { bytes: u64, files: u64 },
    Failed { message: String },
    Cancelled,
}

pub trait ProgressSink: Send + Sync + 'static {
    fn report(&self, p: TransferProgress);
}

/// What to do when something is already at the destination.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Conflict {
    /// Replace it.
    #[default]
    Overwrite,
    /// Leave it, and don't copy that file.
    Skip,
    /// Copy beside it under a new name: `name (1).ext`.
    Rename,
}

/// Cancel and pause switches for one transfer.
#[derive(Default)]
pub struct TransferCtl {
    cancel: AtomicBool,
    paused: AtomicBool,
    wake: tokio::sync::Notify,
}

impl TransferCtl {
    fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
        self.wake.notify_waiters();
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.wake.notify_waiters();
    }
}

/// The transfers running now, by id, so the window can stop or pause one.
#[derive(Default)]
pub struct TransferRegistry {
    running: Mutex<HashMap<String, Arc<TransferCtl>>>,
}

impl TransferRegistry {
    fn add(&self, id: &str) -> Arc<TransferCtl> {
        let ctl = Arc::new(TransferCtl::default());
        self.running.lock().unwrap_or_else(|p| p.into_inner()).insert(id.to_string(), Arc::clone(&ctl));
        ctl
    }
    fn remove(&self, id: &str) {
        self.running.lock().unwrap_or_else(|p| p.into_inner()).remove(id);
    }
    fn get(&self, id: &str) -> Option<Arc<TransferCtl>> {
        self.running.lock().unwrap_or_else(|p| p.into_inner()).get(id).cloned()
    }
    pub fn cancel(&self, id: &str) {
        if let Some(c) = self.get(id) {
            c.cancel();
        }
    }
    pub fn cancel_all(&self) {
        for c in self.running.lock().unwrap_or_else(|p| p.into_inner()).values() {
            c.cancel();
        }
    }
    /// Pause between chunks. The connection stays open.
    pub fn pause(&self, id: &str) {
        if let Some(c) = self.get(id) {
            c.set_paused(true);
        }
    }
    pub fn resume(&self, id: &str) {
        if let Some(c) = self.get(id) {
            c.set_paused(false);
        }
    }
    pub fn len(&self) -> usize {
        self.running.lock().unwrap_or_else(|p| p.into_inner()).len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

pub(super) struct Progress<'a> {
    sink: &'a dyn ProgressSink,
    ctl: &'a TransferCtl,
    bytes: u64,
    total: u64,
    files_done: u64,
    total_files: u64,
    last: Instant,
}

impl Progress<'_> {
    /// Stop if cancelled; wait here while paused.
    pub(super) async fn check(&mut self, current: &str) -> Result<(), FileError> {
        if self.ctl.paused.load(Ordering::SeqCst) && !self.ctl.cancel.load(Ordering::SeqCst) {
            self.sink.report(TransferProgress::Paused { bytes: self.bytes, total_bytes: self.total });
            loop {
                // Register before re-checking, so a resume can't slip by.
                let woken = self.ctl.wake.notified();
                if !self.ctl.paused.load(Ordering::SeqCst) || self.ctl.cancel.load(Ordering::SeqCst) {
                    break;
                }
                woken.await;
            }
            self.emit(current);
        }
        if self.ctl.cancel.load(Ordering::SeqCst) {
            Err(FileError::Cancelled)
        } else {
            Ok(())
        }
    }
    /// Wait `d`, still answering cancel (a pause is honoured by the next `check`).
    async fn sleep(&self, d: Duration) -> Result<(), FileError> {
        let end = Instant::now() + d;
        loop {
            let woken = self.ctl.wake.notified();
            if self.ctl.cancel.load(Ordering::SeqCst) {
                return Err(FileError::Cancelled);
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            tokio::select! {
                _ = woken => {}
                _ = tokio::time::sleep(left) => {}
            }
        }
    }
    pub(super) fn add(&mut self, n: u64, current: &str) {
        self.bytes += n;
        if self.last.elapsed() >= PROGRESS_INTERVAL {
            self.last = Instant::now();
            self.emit(current);
        }
    }
    fn emit(&self, current: &str) {
        self.sink.report(TransferProgress::Progress {
            bytes: self.bytes,
            total_bytes: self.total,
            files_done: self.files_done,
            total_files: self.total_files,
            current: current.to_string(),
        });
    }
}

struct Plan {
    /// Files left alone because "skip" found them already there.
    skipped: u64,
    /// Folders to create at the destination, parents first.
    dirs: Vec<String>,
    /// (source, destination, size) for every file.
    files: Vec<(String, String, u64)>,
    total: u64,
}

/// `name (1).ext`, `name (2).ext`, … : the first that nothing is using.
pub async fn unique_name(dst: &dyn FileBackend, dir: &str, name: &str) -> Result<String, FileError> {
    if dst.stat(&dst.join(dir, name)).await?.is_none() {
        return Ok(name.to_string());
    }
    // The extension stays last: "archive.tar.gz" becomes "archive.tar (1).gz".
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 1..10_000 {
        let candidate = format!("{stem} ({n}){ext}");
        if dst.stat(&dst.join(dir, &candidate)).await?.is_none() {
            return Ok(candidate);
        }
    }
    Err(FileError::InvalidPath(format!("no free name for {name}")))
}

async fn plan(src: &dyn FileBackend, dst: &dyn FileBackend, sources: &[String], dest_dir: &str, conflict: Conflict, resume: bool) -> Result<Plan, FileError> {
    let mut plan = Plan { skipped: 0, dirs: Vec::new(), files: Vec::new(), total: 0 };
    // Resuming picks up files that are already there, so it never renames or skips.
    let conflict = if resume { Conflict::Overwrite } else { conflict };
    for source in sources {
        let name = src.basename(source)?;
        // The entry the person picked is checked like the ones inside a folder: a server can name a file `..\x` or
        // `C:\x`, which joined onto a Windows folder lands somewhere else.
        if !dst.accepts_picked_name(&name) {
            return Err(FileError::InvalidPath(format!("{name:?} is not a name this computer can store as one file, so it was not copied")));
        }
        let name = if conflict == Conflict::Rename { unique_name(dst, dest_dir, &name).await? } else { name };
        let top = dst.join(dest_dir, &name);
        let stat = src.stat(source).await?.ok_or_else(|| FileError::InvalidPath(format!("{source} is gone")))?;
        if !stat.is_dir {
            add_file(&mut plan, dst, source.clone(), top, stat.size, conflict).await?;
            continue;
        }
        let mut queue = vec![(source.clone(), top)];
        while let Some((sdir, ddir)) = queue.pop() {
            plan.dirs.push(ddir.clone());
            for e in src.list(&sdir).await? {
                if e.is_symlink {
                    continue; // links aren't followed in a recursive copy
                }
                if !dst.accepts_name(&e.name) {
                    plan.skipped += 1; // a name that could point outside the destination folder
                    continue;
                }
                let (schild, dchild) = (src.join(&sdir, &e.name), dst.join(&ddir, &e.name));
                if e.is_dir {
                    queue.push((schild, dchild));
                } else {
                    add_file(&mut plan, dst, schild, dchild, e.size, conflict).await?;
                }
            }
        }
    }
    Ok(plan)
}

async fn add_file(plan: &mut Plan, dst: &dyn FileBackend, from: String, to: String, size: u64, conflict: Conflict) -> Result<(), FileError> {
    if conflict == Conflict::Skip && dst.stat(&to).await?.is_some() {
        plan.skipped += 1;
        return Ok(());
    }
    plan.total += size;
    plan.files.push((from, to, size));
    Ok(())
}

fn io_err(path: &str) -> impl FnOnce(std::io::Error) -> FileError + '_ {
    move |source| FileError::Local { path: PathBuf::from(path), source }
}

#[allow(clippy::too_many_arguments)]
async fn run(
    src: &dyn FileBackend,
    dst: &dyn FileBackend,
    sources: &[String],
    dest_dir: &str,
    resume: bool,
    conflict: Conflict,
    sink: &dyn ProgressSink,
    ctl: &TransferCtl,
) -> Result<Copied, FileError> {
    let plan = plan(src, dst, sources, dest_dir, conflict, resume).await?;
    sink.report(TransferProgress::Started { total_bytes: plan.total, total_files: plan.files.len() as u64 });
    let mut p = Progress { sink, ctl, bytes: 0, total: plan.total, files_done: 0, total_files: plan.files.len() as u64, last: Instant::now() };
    // A side that can't continue a file starts it over.
    let can_resume = resume && src.caps().resume && dst.caps().resume;

    // Many small files between two hosts that both speak SSH: one tar stream beats a round trip per file.
    if tar_applicable(src, dst, &plan, sources, dest_dir, resume, conflict).await {
        if let Some((src_dir, entries)) = tar_entries(src, &plan, sources, dest_dir) {
            let (a, b) = (src.ssh().expect("checked"), dst.ssh().expect("checked"));
            super::tarrelay::relay(&a, &b, &src_dir, dest_dir, &entries, &mut p).await?;
            #[cfg(test)]
            TAR_RELAYS.fetch_add(1, Ordering::SeqCst);
            p.files_done = p.total_files;
            p.emit("");
            return Ok(Copied { bytes: p.bytes, files: p.files_done, skipped: plan.skipped });
        }
    }

    for dir in &plan.dirs {
        p.check(dir).await?;
        dst.ensure_dir(dir).await?;
    }

    let mut buf = vec![0u8; CHUNK];
    for (from, to, size) in &plan.files {
        p.check(from).await?;
        let base = p.bytes;
        let mut attempt = 0u32;
        loop {
            // A retry counts the file again from wherever it can continue.
            p.bytes = base;
            let mut reconnect_failed = false;
            let result = if attempt > 0 {
                match reconnect_both(src, dst).await {
                    Ok(()) => copy_one(src, dst, from, to, *size, can_resume, true, &mut p, &mut buf).await,
                    Err(e) => {
                        reconnect_failed = true;
                        Err(e)
                    }
                }
            } else {
                copy_one(src, dst, from, to, *size, can_resume, false, &mut p, &mut buf).await
            };
            match result {
                Ok(()) => break,
                Err(e) if attempt < MAX_RETRIES && (reconnect_failed || is_transient(&e)) => {
                    attempt += 1;
                    sink.report(TransferProgress::Retrying { bytes: p.bytes, total_bytes: p.total, attempt, max: MAX_RETRIES, reason: e.to_string() });
                    p.sleep(Duration::from_secs(1 << (attempt - 1).min(4))).await?;
                }
                Err(e) => return Err(e),
            }
        }
        p.files_done += 1;
        p.emit(from);
    }
    Ok(Copied { bytes: p.bytes, files: p.files_done, skipped: plan.skipped })
}

/// Network trouble that may pass: a stalled or reset connection, not a refusal (permissions, a missing file).
fn is_transient(e: &FileError) -> bool {
    use std::io::ErrorKind as K;
    use russh_sftp::client::error::Error as S;
    match e {
        FileError::Sftp(S::Timeout | S::IO(_)) | FileError::Channel(_) => true,
        FileError::Local { source, .. } => matches!(
            source.kind(),
            K::TimedOut | K::ConnectionReset | K::ConnectionAborted | K::BrokenPipe | K::UnexpectedEof | K::NotConnected | K::Other
        ),
        _ => false,
    }
}

async fn reconnect_both(src: &dyn FileBackend, dst: &dyn FileBackend) -> Result<(), FileError> {
    src.reconnect().await?;
    dst.reconnect().await
}

/// Copy one file from where the destination already has it (when both sides can continue a file).
#[allow(clippy::too_many_arguments)]
async fn copy_one(
    src: &dyn FileBackend,
    dst: &dyn FileBackend,
    from: &str,
    to: &str,
    size: u64,
    can_resume: bool,
    retry: bool,
    p: &mut Progress<'_>,
    buf: &mut [u8],
) -> Result<(), FileError> {
    // After an error the file is only continued if the destination keeps what it got in order: pipelined SFTP
    // writes can leave a gap, so those files start over.
    let can_continue = if retry { src.caps().resume && dst.caps().resume && dst.ordered_writes() } else { can_resume };
    let have = if can_continue { dst.stat(to).await?.map(|s| s.size).unwrap_or(0) } else { 0 };
    // Larger than the source means it's a different file: start over.
    let offset = if have <= size { have } else { 0 };
    p.add(offset, from);
    if can_continue && offset == size {
        p.emit(from);
        return Ok(());
    }
    let mut r = src.read(from, offset).await?;
    let mut w = dst.write(to, offset, size).await?;
    let copied: Result<(), FileError> = async {
        loop {
            p.check(from).await?;
            let n = r.read(buf).await.map_err(io_err(from))?;
            if n == 0 {
                return Ok(());
            }
            w.write_all(&buf[..n]).await.map_err(io_err(to))?;
            p.add(n as u64, from);
        }
    }
    .await;
    if copied.is_err() {
        // What was received reaches the disk, so the next try continues from the true size.
        let _ = w.flush().await;
        return copied;
    }
    w.flush().await.map_err(io_err(to))?;
    w.shutdown().await.map_err(io_err(to))
}

/// Copies made by the tar relay (tests only), to see it was used.
#[cfg(test)]
pub static TAR_RELAYS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The tar relay is for a plain overwrite of many small files between two SSH hosts: not for continuing a copy, skipping
/// what is there or keeping both (tar overwrites), and not when the files are big (bandwidth, not round trips, is then
/// the limit, and per-file copies can resume).
async fn tar_applicable(src: &dyn FileBackend, dst: &dyn FileBackend, plan: &Plan, sources: &[String], dest_dir: &str, resume: bool, conflict: Conflict) -> bool {
    let _ = (sources, dest_dir);
    if resume || conflict != Conflict::Overwrite || plan.files.len() < super::tarrelay::MIN_FILES {
        return false;
    }
    if plan.total / plan.files.len() as u64 >= super::tarrelay::MAX_AVERAGE_BYTES {
        return false;
    }
    super::tarrelay::available(src, dst).await
}

/// What the archive must hold: every planned folder and file as a path under the one folder the sources share, which
/// must be the same path under the destination folder. `None` where the sources do not line up like that.
fn tar_entries(src: &dyn FileBackend, plan: &Plan, sources: &[String], dest_dir: &str) -> Option<(String, Vec<super::tarrelay::Entry>)> {
    let parent = src.parent(sources.first()?)?;
    if sources.iter().any(|s| src.parent(s).as_deref() != Some(parent.as_str())) {
        return None;
    }
    let under = |base: &str, path: &str| -> Option<String> {
        let prefix = if base == "/" { "/".to_string() } else { format!("{}/", base.trim_end_matches('/')) };
        path.strip_prefix(&prefix).map(str::to_string)
    };
    let mut entries = Vec::new();
    for d in &plan.dirs {
        entries.push(super::tarrelay::Entry { path: under(dest_dir, d)?, dir: true });
    }
    for (from, to, _) in &plan.files {
        let rel = under(dest_dir, to)?;
        if under(&parent, from).as_deref() != Some(rel.as_str()) {
            return None;
        }
        entries.push(super::tarrelay::Entry { path: rel, dir: false });
    }
    Some((parent, entries))
}

struct Copied {
    bytes: u64,
    files: u64,
    skipped: u64,
}

/// Copy `sources` into `dest_dir`. Always ends by reporting `Done`, `Failed`
/// or `Cancelled` to `sink`.
///
/// With `resume`, files already at the destination continue from where they
/// stop (a partial file is appended to, a complete one skipped) instead of
/// being copied again. That's how "Retry" picks up a transfer that failed or
/// was cancelled.
#[allow(clippy::too_many_arguments)]
pub async fn transfer(
    registry: &TransferRegistry,
    transfer_id: String,
    src: &dyn FileBackend,
    dst: &dyn FileBackend,
    sources: &[String],
    dest_dir: &str,
    resume: bool,
    conflict: Conflict,
    sink: &dyn ProgressSink,
) {
    let ctl = registry.add(&transfer_id);
    let result = run(src, dst, sources, dest_dir, resume, conflict, sink, &ctl).await;
    report(sink, result.map(|c| (c.bytes, c.files)));
    registry.remove(&transfer_id);
}

fn report(sink: &dyn ProgressSink, result: Result<(u64, u64), FileError>) {
    match result {
        Ok((bytes, files)) => sink.report(TransferProgress::Done { bytes, files }),
        Err(FileError::Cancelled) => sink.report(TransferProgress::Cancelled),
        Err(e) => sink.report(TransferProgress::Failed { message: e.to_string() }),
    }
}

/// Move: copy, then delete the originals. The originals go only if every file
/// was copied: with "skip", anything that was left alone keeps all of them, so
/// nothing is lost to a name clash. Works between any two places.
#[allow(clippy::too_many_arguments)]
pub async fn move_items(
    registry: &TransferRegistry,
    transfer_id: String,
    src: &dyn FileBackend,
    dst: &dyn FileBackend,
    sources: &[String],
    dest_dir: &str,
    resume: bool,
    conflict: Conflict,
    sink: &dyn ProgressSink,
) {
    let ctl = registry.add(&transfer_id);
    let copied = run(src, dst, sources, dest_dir, resume, conflict, sink, &ctl).await;
    let result = match copied {
        Ok(c) if c.skipped == 0 => remove_all(src, sources).await.map(|()| (c.bytes, c.files)),
        Ok(c) => Ok((c.bytes, c.files)),
        Err(e) => Err(e),
    };
    report(sink, result);
    registry.remove(&transfer_id);
}

async fn remove_all(src: &dyn FileBackend, paths: &[String]) -> Result<(), FileError> {
    for p in paths {
        src.remove(p).await?;
    }
    Ok(())
}
