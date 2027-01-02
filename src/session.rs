use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, &'static str>;
const IO: &str = "Session storage unavailable";
const BAD: &str = "Invalid or damaged session";
const MAX: u64 = 16 * 1024 * 1024;
const MAX_PAIRS: usize = 100_000;
const PAIR_LIMIT: &str = "Session exceeds 100000 pairs; start a new session";

#[derive(Default, Serialize, Deserialize)]
pub struct Usage {
    #[serde(skip)]
    pub last: crate::context::Stats,
    pub tokens: u64,
    pub missing: u64,
}
impl Usage {
    pub fn record(&mut self, n: Option<u64>) {
        if let Some(n) = n {
            self.tokens = self.tokens.saturating_add(n);
        } else {
            self.missing = self.missing.saturating_add(1);
        }
    }
    /// Fold a child run's token counters into the parent turn without touching
    /// the parent's context stats (`last`). Saturating on overflow.
    pub fn merge(&mut self, other: &Usage) {
        self.tokens = self.tokens.saturating_add(other.tokens);
        self.missing = self.missing.saturating_add(other.missing);
    }
}

#[derive(Serialize, Deserialize)]
pub struct Pair {
    pub question: String,
    pub answer: String,
    pub usage: Usage,
    at: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_summary: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub compressed: bool,
}
#[derive(Default)]
pub struct PairMeta {
    pub tools: Vec<String>,
    pub result_summary: Option<String>,
    pub compressed: bool,
}
impl Pair {
    pub fn cost(&self) -> usize {
        crate::context::estimate(&self.question) + crate::context::estimate(&self.answer) + 8
    }
    /// In-memory footprint charged against `MAX` while a pair is not on disk.
    fn memory_cost(&self) -> usize {
        self.question.len() + self.answer.len() + std::mem::size_of::<Pair>()
    }
}

#[derive(Serialize, Deserialize)]
struct Meta {
    version: u8,
    id: String,
    cwd: PathBuf,
    endpoint: String,
    model: String,
    created: u64,
}
struct Log {
    modified: Option<SystemTime>,
    observed: u64,
    committed: u64,
    _writer: File,
    meta: Meta,
    path: PathBuf,
}
#[derive(Default)]
pub struct Session {
    memory_bytes: usize,
    log: Option<Log>,
    save_failed: bool,
    /// Pairs `[..persisted]` are complete on disk; `[persisted..]` exist only in memory.
    persisted: usize,
    pub pairs: Vec<Pair>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn cwd() -> Result<PathBuf> {
    env::current_dir()
        .and_then(|p| p.canonicalize())
        .map_err(|_| IO)
}
fn dir() -> Result<PathBuf> {
    let home = PathBuf::from(
        env::var_os(if cfg!(windows) {
            "LOCALAPPDATA"
        } else {
            "HOME"
        })
        .ok_or(IO)?,
    );
    if !home.is_absolute() {
        return Err(IO);
    }
    Ok(home.join(".rcc").join("sessions"))
}
fn valid(id: &str) -> bool {
    id.len() == 18 && id.starts_with("s-") && id[2..].bytes().all(|c| c.is_ascii_alphanumeric())
}
fn append(file: &mut File, item: &impl Serialize) -> Result<()> {
    let mut data = serde_json::to_vec(item).map_err(|_| IO)?;
    data.push(b'\n');
    let offset = file.seek(SeekFrom::End(0)).map_err(|_| IO)?;
    if offset + data.len() as u64 > MAX {
        return Err("Session full; use /clear");
    }
    if file
        .write_all(&data)
        .and_then(|_| file.sync_data())
        .is_err()
    {
        let _ = file.set_len(offset);
        return Err(IO);
    }
    Ok(())
}

impl Log {
    fn record(&mut self, pair: &Pair) -> Result<()> {
        let path = self.path.clone();
        let mut file = open_path(&path, true)?;
        let info = file.metadata().map_err(|_| IO)?;
        if info.len() != self.observed || info.modified().ok() != self.modified {
            return Err("Session changed externally; reopen before continuing");
        }
        if self.committed < self.observed {
            // Repair only when a new complete pair can be saved. Keep the old log on failure.
            let mut temp = tempfile::NamedTempFile::new_in(parent_dir(&path)).map_err(|_| IO)?;
            let copied = std::io::copy(&mut file.take(self.committed), temp.as_file_mut())
                .map_err(|_| IO)?;
            if copied != self.committed {
                return Err(IO);
            }
            append(temp.as_file_mut(), pair)?;
            let info = path.metadata().map_err(|_| IO)?;
            if info.len() != self.observed || info.modified().ok() != self.modified {
                return Err("Session changed externally");
            }
            file = temp.persist(&path).map_err(|_| "Session repair failed")?;
            eprintln!("Repaired incomplete session tail");
        } else {
            append(&mut file, pair)?;
        }
        self.observed = file.metadata().map_err(|_| IO)?.len();
        drop(file);
        self.modified = path.metadata().map_err(|_| IO)?.modified().ok();
        self.committed = self.observed;
        Ok(())
    }
    fn lock_file(path: &Path) -> Result<File> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)
            .map_err(|_| IO)?;
        file.try_lock().map_err(|_| "Session busy")?;
        Ok(file)
    }
    fn lock(id: &str) -> Result<File> {
        Self::lock_file(&lock_path(id)?)
    }
    fn create((endpoint, model): (&str, &str), pairs: &[Pair]) -> Result<Self> {
        if pairs.is_empty() {
            return Err(BAD);
        }
        let folder = dir()?;
        fs::create_dir_all(&folder).map_err(|_| IO)?;
        let mut temp = tempfile::Builder::new()
            .prefix("s-")
            .suffix(".jsonl")
            .rand_bytes(16)
            .tempfile_in(folder)
            .map_err(|_| IO)?;
        let id = temp
            .path()
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or(IO)?
            .to_owned();
        let meta = Meta {
            version: 1,
            id,
            cwd: cwd()?,
            endpoint: endpoint.into(),
            model: model.into(),
            created: now(),
        };
        let writer = Self::lock(&meta.id)?;
        append(temp.as_file_mut(), &meta)?;
        for pair in pairs {
            append(temp.as_file_mut(), pair)?;
        }
        let observed = temp.as_file().metadata().map_err(|_| IO)?.len();
        temp.keep().map_err(|_| IO)?;
        let path = dir_path(&meta.id)?;
        Ok(Self {
            modified: path.metadata().map_err(|_| IO)?.modified().ok(),
            observed,
            committed: observed,
            meta,
            path,
            _writer: writer,
        })
    }
}

fn storage_failure(error: &str) -> bool {
    error == IO || error == "Session cannot be opened"
}

fn dir_path(id: &str) -> Result<PathBuf> {
    if !valid(id) {
        return Err(BAD);
    }
    Ok(dir()?.join(format!("{id}.jsonl")))
}
fn lock_path(id: &str) -> Result<PathBuf> {
    if !valid(id) {
        return Err(BAD);
    }
    Ok(dir()?.join(format!("{id}.lock")))
}
fn parent_dir(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}
fn lock_path_for(path: &Path) -> PathBuf {
    let standard = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(".jsonl"))
        .is_some_and(valid);
    if standard {
        path.with_extension("lock")
    } else {
        let mut lock = path.as_os_str().to_owned();
        lock.push(".lock");
        PathBuf::from(lock)
    }
}
fn open_path(path: &Path, write: bool) -> Result<File> {
    let info = path.symlink_metadata().map_err(|_| BAD)?;
    if crate::files::linked(&info) || !info.is_file() || info.len() > MAX {
        return Err(BAD);
    }
    let file = OpenOptions::new()
        .read(true)
        .write(write)
        .open(path)
        .map_err(|_| "Session cannot be opened")?;
    Ok(file)
}
fn open(id: &str, write: bool) -> Result<File> {
    open_path(&dir_path(id)?, write)
}

fn load(id: &str) -> Result<Session> {
    let path = dir_path(id)?;
    if !path.is_file() {
        return Err(BAD);
    }
    let writer = Log::lock(id)?;
    load_from(&path, writer, Some(id))
}

fn load_path(path: &str) -> Result<Session> {
    let path = Path::new(path);
    if path.as_os_str().is_empty() || path.to_string_lossy().chars().any(char::is_control) {
        return Err(BAD);
    }
    let info = path.symlink_metadata().map_err(|_| BAD)?;
    if crate::files::linked(&info) || !info.is_file() || info.len() > MAX {
        return Err(BAD);
    }
    let writer = Log::lock_file(&lock_path_for(path))?;
    load_from(path, writer, None)
}

fn load_from(path: &Path, writer: File, expected_id: Option<&str>) -> Result<Session> {
    let file = open_path(path, false)?;
    let initial = file.metadata().map_err(|_| IO)?;
    let observed = initial.len();
    if observed > MAX {
        return Err(BAD);
    }
    let mut reader = BufReader::new((&file).take(observed));
    let mut line = Vec::new();
    let mut committed = reader.read_until(b'\n', &mut line).map_err(|_| IO)? as u64;
    let meta: Meta = serde_json::from_slice(&line).map_err(|_| BAD)?;
    if !valid(&meta.id)
        || expected_id.is_some_and(|id| meta.id.as_str() != id)
        || meta.version != 1
        || meta.cwd != cwd()?
    {
        return Err(BAD);
    }
    let mut pairs = Vec::new();
    loop {
        line.clear();
        reader.read_until(b'\n', &mut line).map_err(|_| IO)?;
        if !line.ends_with(b"\n") {
            break;
        }
        if pairs.len() >= MAX_PAIRS {
            return Err(PAIR_LIMIT);
        }
        pairs.push(serde_json::from_slice(&line).map_err(|_| BAD)?);
        committed += line.len() as u64;
    }
    if pairs.is_empty() {
        return Err(BAD);
    }
    let latest = file.metadata().map_err(|_| IO)?;
    if latest.len() != observed || latest.modified().ok() != initial.modified().ok() {
        return Err("Session changed while loading");
    }
    Ok(Session {
        memory_bytes: 0,
        log: Some(Log {
            modified: initial.modified().ok(),
            observed,
            committed,
            meta,
            path: path.to_path_buf(),
            _writer: writer,
        }),
        save_failed: false,
        persisted: pairs.len(),
        pairs,
    })
}

type Summary = (u64, String, usize, String);
fn summary(id: &str, project: &std::path::Path) -> Result<Summary> {
    let mut reader = BufReader::new(open(id, false)?.take(MAX + 1));
    let mut line = Vec::new();
    reader.read_until(b'\n', &mut line).map_err(|_| IO)?;
    let meta: Meta = serde_json::from_slice(&line).map_err(|_| BAD)?;
    if meta.id != id || meta.version != 1 || meta.cwd != project {
        return Err(BAD);
    }
    let mut count = 0;
    let mut last = 0;
    let mut title = String::new();
    loop {
        line.clear();
        reader.read_until(b'\n', &mut line).map_err(|_| IO)?;
        if !line.ends_with(b"\n") {
            break;
        }
        let pair: Pair = serde_json::from_slice(&line).map_err(|_| BAD)?;
        if count == 0 {
            title = pair
                .question
                .chars()
                .filter(|c| !c.is_control())
                .take(48)
                .collect();
        }
        count += 1;
        if count > MAX_PAIRS {
            return Err(PAIR_LIMIT);
        }
        last = pair.at;
    }
    if count == 0 {
        return Err(BAD);
    }
    Ok((last, id.into(), count, title))
}
pub fn list() -> Result<Vec<Summary>> {
    let project = cwd()?;
    let folder = dir()?;
    if !folder.exists() {
        return Ok(vec![]);
    }
    let mut entries = vec![];
    for item in fs::read_dir(folder).map_err(|_| IO)?.flatten() {
        let path = item.path();
        if path.extension().is_none_or(|s| s != "jsonl") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Ok(entry) = summary(id, &project) {
            entries.push(entry);
        }
    }
    entries.sort_by(|a, b| b.cmp(a));
    Ok(entries)
}

pub fn prune(keep: usize, current: Option<&str>) -> Result<(usize, usize, usize)> {
    prune_mode(keep, current, false, None)
}

pub fn prune_dry_run(keep: usize, current: Option<&str>) -> Result<(usize, usize, usize)> {
    prune_mode(keep, current, true, None)
}

/// Prune sessions whose last recorded pair is strictly older than `days` 24-hour periods.
pub fn prune_older(
    keep: usize,
    current: Option<&str>,
    days: u64,
    dry_run: bool,
) -> Result<(usize, usize, usize)> {
    let cutoff = now().saturating_sub(days.saturating_mul(86_400_000));
    prune_mode(keep, current, dry_run, Some(cutoff))
}

fn prune_mode(
    keep: usize,
    current: Option<&str>,
    dry_run: bool,
    cutoff: Option<u64>,
) -> Result<(usize, usize, usize)> {
    let entries = list()?;
    let total = entries.len();
    let mut removed = 0;
    let mut skipped = 0;
    for (index, entry) in entries.iter().enumerate() {
        if index < keep
            || Some(entry.1.as_str()) == current
            || cutoff.is_some_and(|cutoff| entry.0 >= cutoff)
        {
            continue;
        }
        match Log::lock(&entry.1) {
            Ok(_writer) if dry_run => removed += 1,
            Ok(writer) => {
                let path = dir_path(&entry.1)?;
                let lock = lock_path(&entry.1)?;
                match fs::remove_file(path) {
                    Ok(()) => {
                        removed += 1;
                        // Take the session's own sidecar with it: pruning must not leave one
                        // `<id>.lock` behind per deleted session. Windows refuses to unlink an
                        // open file, so retry once the handle is closed.
                        let unlinked = fs::remove_file(&lock).is_ok();
                        drop(writer);
                        if !unlinked {
                            let _ = fs::remove_file(&lock);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(_) => return Err(IO),
                }
            }
            Err("Session busy") => skipped += 1,
            Err(e) => return Err(e),
        }
    }
    if !dry_run {
        reclaim_orphan_locks()?;
    }
    Ok((removed, total - removed, skipped))
}

/// A session log is deleted together with its `<id>.lock`, so a sidecar without a log means
/// a crash in between or a session pruned by an older rcc. Busy sidecars (another rcc
/// creating that id) are skipped rather than broken, and a dry run touches nothing.
fn reclaim_orphan_locks() -> Result<()> {
    let folder = dir()?;
    let items = match fs::read_dir(&folder) {
        Ok(items) => items,
        // Nothing has been saved yet; a missing folder is not a broken one.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        // This is rcc's own folder: if it cannot be listed, saying nothing would report a
        // clean prune while the sidecars stay behind.
        Err(_) => return Err(IO),
    };
    for item in items.flatten() {
        let path = item.path();
        if path.extension().is_none_or(|s| s != "lock") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !valid(id) || folder.join(format!("{id}.jsonl")).exists() {
            continue;
        }
        // Same rule as `open` / `audit` / `skills`: only a plain file is ours to delete. A sidecar
        // swapped for a link (or a directory) is left alone instead of being unlinked.
        let Ok(info) = path.symlink_metadata() else {
            continue;
        };
        if crate::files::linked(&info) || !info.is_file() {
            continue;
        }
        let Ok(file) = OpenOptions::new().read(true).write(true).open(&path) else {
            continue;
        };
        if file.try_lock().is_err() {
            continue;
        }
        let unlinked = fs::remove_file(&path).is_ok();
        drop(file);
        if !unlinked {
            let _ = fs::remove_file(&path);
        }
    }
    Ok(())
}

pub fn export(path: &str, id: &str, pairs: &[Pair]) -> Result<()> {
    if path.is_empty() || path.chars().any(char::is_control) {
        return Err("Invalid export path");
    }
    let mut file = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(Path::new(path))
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err("Export destination already exists");
        }
        Err(_) => return Err("Export failed"),
    };
    let mut writer = std::io::BufWriter::new(&mut file);
    let written = (|| -> std::io::Result<()> {
        write!(
            writer,
            "# rcc session export\n\nSession: {id}\nPairs: {}\n",
            pairs.len()
        )?;
        for (i, pair) in pairs.iter().enumerate() {
            write!(
                writer,
                "\n## Question {}\n\n{}\n\n### Answer {}\n\n{}\n",
                i + 1,
                pair.question,
                i + 1,
                pair.answer
            )?;
        }
        writer.flush()
    })();
    drop(writer);
    if written.and_then(|_| file.sync_all()).is_err() {
        drop(file);
        let _ = fs::remove_file(path);
        return Err("Export failed");
    }
    Ok(())
}

pub fn save_as(path: &str, identity: (&str, &str), pairs: &[Pair]) -> Result<String> {
    if path.is_empty() || path.chars().any(char::is_control) {
        return Err("Invalid save path");
    }
    if pairs.is_empty() {
        return Err("No pairs to save");
    }
    let target = Path::new(path);
    let parent = parent_dir(target);
    let mut temp = tempfile::Builder::new()
        .prefix("s-")
        .suffix(".jsonl")
        .rand_bytes(16)
        .tempfile_in(parent)
        .map_err(|_| "Save failed")?;
    let id = temp
        .path()
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Save failed")?
        .to_owned();
    let meta = Meta {
        version: 1,
        id: id.clone(),
        cwd: cwd().map_err(|_| "Save failed")?,
        endpoint: identity.0.into(),
        model: identity.1.into(),
        created: now(),
    };
    let written = (|| -> Result<()> {
        append(temp.as_file_mut(), &meta)?;
        for pair in pairs {
            append(temp.as_file_mut(), pair)?;
        }
        temp.as_file().sync_all().map_err(|_| IO)?;
        Ok(())
    })();
    if let Err(error) = written {
        return Err(if error == IO { "Save failed" } else { error });
    }
    match temp.persist_noclobber(target) {
        Ok(_) => Ok(id),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            Err("Save destination already exists")
        }
        Err(_) => Err("Save failed"),
    }
}

impl Session {
    pub fn latest() -> Result<String> {
        list()?
            .into_iter()
            .next()
            .map(|e| e.1)
            .ok_or("No session for this directory")
    }
    pub fn resume(id: Option<&str>) -> Result<Self> {
        let id = match id {
            Some(id) => id.to_owned(),
            None => Self::latest()?,
        };
        if valid(&id) {
            load(&id)
        } else {
            load_path(&id)
        }
    }
    pub fn id(&self) -> &str {
        self.log.as_ref().map_or("(new)", |l| l.meta.id.as_str())
    }
    pub fn path(&self) -> Option<&Path> {
        self.log.as_ref().map(|log| log.path.as_path())
    }
    pub fn saved_identity(&self) -> Option<(&str, &str)> {
        self.log
            .as_ref()
            .map(|log| (log.meta.endpoint.as_str(), log.meta.model.as_str()))
    }
    pub fn verify(&self, identity: (&str, &str)) -> Result<()> {
        if let Some(log) = &self.log
            && (log.meta.endpoint.as_str(), log.meta.model.as_str()) != identity
        {
            return Err("Model or endpoint changed; use /clear to start fresh");
        }
        Ok(())
    }
    pub fn context(&self, mut budget: usize) -> &[Pair] {
        let mut start = self.pairs.len();
        for pair in self.pairs.iter().rev() {
            let Some(left) = budget.checked_sub(pair.cost()) else {
                break;
            };
            budget = left;
            start -= 1;
        }
        &self.pairs[start..]
    }
    #[allow(dead_code)]
    pub fn remember(
        &mut self,
        question: String,
        answer: String,
        usage: Usage,
        save: bool,
        identity: (&str, &str),
    ) -> Result<()> {
        self.remember_with_meta(question, answer, usage, save, identity, PairMeta::default())
    }
    pub fn remember_with_meta(
        &mut self,
        question: String,
        answer: String,
        usage: Usage,
        save: bool,
        identity: (&str, &str),
        meta: PairMeta,
    ) -> Result<()> {
        if self.pairs.len() >= MAX_PAIRS {
            return Err(PAIR_LIMIT);
        }
        let pair = Pair {
            question,
            answer,
            usage,
            at: now(),
            tools: meta.tools,
            result_summary: meta.result_summary,
            compressed: meta.compressed,
        };
        let mut on_disk = false;
        if save && !self.save_failed {
            if let Some(log) = &mut self.log {
                match log.record(&pair) {
                    Ok(()) => on_disk = true,
                    // Keep the log (id, lock, observed bytes) so `/save` can resume it.
                    Err(error) if storage_failure(error) => {
                        eprintln!(
                            "Warning: session save failed ({error}); continuing in memory without saving"
                        );
                        self.save_failed = true;
                    }
                    Err(error) => return Err(error),
                }
            } else {
                match Log::create(identity, std::slice::from_ref(&pair)) {
                    Ok(log) => {
                        self.log = Some(log);
                        on_disk = true;
                        eprintln!("Session: {}", self.id());
                    }
                    Err(error) if storage_failure(error) => {
                        eprintln!(
                            "Warning: session save failed ({error}); continuing in memory without saving"
                        );
                        self.save_failed = true;
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        if !on_disk {
            let size = pair.memory_cost();
            if self.memory_bytes + size > MAX as usize {
                return Err("Memory session full; start a new chat");
            }
            self.memory_bytes += size;
        }
        self.pairs.push(pair);
        if on_disk {
            self.persisted += 1;
        }
        Ok(())
    }
    pub fn full(&self) -> bool {
        self.pairs.len() >= MAX_PAIRS
    }
    pub fn degraded(&self) -> bool {
        self.save_failed
    }
    /// Pairs that exist only in memory because a save failed.
    pub fn pending(&self) -> usize {
        self.pairs.len() - self.persisted
    }
    fn memory_cost(&self) -> usize {
        self.pairs[self.persisted..]
            .iter()
            .map(Pair::memory_cost)
            .sum()
    }
    /// Re-attempt writing pairs that only exist in memory after a save failure.
    /// Returns `(created_log, pairs_written)`. A failure writes what it can, keeps
    /// the session degraded and returns the reason.
    pub fn retry_save(&mut self, identity: (&str, &str)) -> Result<(bool, usize)> {
        if !self.save_failed {
            return Ok((false, 0));
        }
        let pending = self.pending();
        let mut written = 0;
        let mut created = false;
        let mut log = self.log.take();
        // Without a log nothing from this session is on disk; a new one holds every pair.
        if log.is_none() {
            self.persisted = 0;
        }
        let failure = match &mut log {
            Some(log) => {
                let mut failure = None;
                for pair in &self.pairs[self.persisted..] {
                    match log.record(pair) {
                        Ok(()) => written += 1,
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    }
                }
                failure
            }
            None => match Log::create(identity, &self.pairs) {
                Ok(new) => {
                    log = Some(new);
                    created = true;
                    written = self.pairs.len();
                    None
                }
                Err(error) => Some(error),
            },
        };
        self.log = log;
        self.persisted += written;
        self.memory_bytes = self.memory_cost();
        if let Some(reason) = failure {
            eprintln!(
                "Warning: session save failed again ({reason}); {written} of {pending} pairs saved, still in memory"
            );
            return Err(reason);
        }
        self.save_failed = false;
        eprintln!(
            "Saved {written} pairs to {}session {}",
            if created { "new " } else { "" },
            self.id()
        );
        Ok((created, written))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_resume_contract() {
        // A child test process keeps HOME and cwd isolated from parallel tests.
        if std::env::var_os("RCC_RESUME_CHILD").is_none() {
            let temp = tempfile::tempdir().unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "session::tests::isolated_resume_contract"])
                .current_dir(temp.path())
                .env("HOME", temp.path())
                .env("LOCALAPPDATA", temp.path())
                .env("RCC_RESUME_CHILD", "1")
                .output()
                .unwrap();
            assert!(
                child.status.success(),
                "{}{}",
                String::from_utf8_lossy(&child.stdout),
                String::from_utf8_lossy(&child.stderr)
            );
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let mut s = Session::default();
        s.remember(
            "question".into(),
            "answer".into(),
            Usage::default(),
            true,
            ("mock", "m"),
        )
        .unwrap();
        let id = s.id().to_string();
        drop(s);
        let file = dir_path(&id).unwrap();
        let original = fs::read(&file).unwrap();
        let mut partial = original.clone();
        partial.extend_from_slice(b"{\"partial\":");
        fs::write(&file, &partial).unwrap();
        let resumed = load(&id).unwrap();
        assert_eq!(resumed.pairs.len(), 1);
        assert_eq!(resumed.pairs[0].answer, "answer");
        drop(resumed);
        assert_eq!(fs::read(&file).unwrap(), partial);
        let mut meta: Meta =
            serde_json::from_slice(original.split(|b| *b == b'\n').next().unwrap()).unwrap();
        meta.cwd = temp.path().to_owned();
        let mut other = serde_json::to_vec(&meta).unwrap();
        other.extend_from_slice(&original[original.iter().position(|b| *b == b'\n').unwrap()..]);
        fs::write(&file, other).unwrap();
        assert!(load(&id).is_err());
        fs::remove_file(file).unwrap();
    }
    #[test]
    fn snapshot_save_and_resume_from_alternative_path() {
        if std::env::var_os("RCC_RESUME_CHILD").is_none() {
            let temp = tempfile::tempdir().unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "session::tests::snapshot_save_and_resume_from_alternative_path",
                ])
                .current_dir(temp.path())
                .env("HOME", temp.path())
                .env("LOCALAPPDATA", temp.path())
                .env("RCC_RESUME_CHILD", "1")
                .output()
                .unwrap();
            assert!(
                child.status.success(),
                "{}{}",
                String::from_utf8_lossy(&child.stdout),
                String::from_utf8_lossy(&child.stderr)
            );
            return;
        }
        let home = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
        let identity = ("mock", "m");
        let lines = |path: &Path| {
            fs::read(path)
                .unwrap()
                .iter()
                .filter(|b| **b == b'\n')
                .count()
        };
        let mut s = Session::default();
        s.remember("q1".into(), "a1".into(), Usage::default(), true, identity)
            .unwrap();
        s.remember("q2".into(), "a2".into(), Usage::default(), true, identity)
            .unwrap();
        let original_id = s.id().to_owned();
        let original = dir_path(&original_id).unwrap();
        let original_bytes = fs::read(&original).unwrap();
        let snapshot = home.join("backup snapshot.jsonl");
        let snapshot_text = snapshot.to_string_lossy().into_owned();
        let new_id = save_as(&snapshot_text, identity, &s.pairs).unwrap();
        assert!(valid(&new_id));
        assert_ne!(new_id, original_id);
        assert_eq!(lines(&snapshot), 3);
        let first = fs::read(&snapshot).unwrap();
        let meta: Meta =
            serde_json::from_slice(first.split(|b| *b == b'\n').next().unwrap()).unwrap();
        assert_eq!((meta.id.as_str(), meta.version), (new_id.as_str(), 1));
        assert_eq!((meta.endpoint.as_str(), meta.model.as_str()), identity);
        assert_eq!(meta.cwd, cwd().unwrap());

        let mut resumed = Session::resume(Some(&snapshot_text)).unwrap();
        assert_eq!(resumed.id(), new_id.as_str());
        assert_eq!(resumed.path(), Some(snapshot.as_path()));
        assert_eq!(resumed.saved_identity(), Some(identity));
        assert_eq!(resumed.pairs.len(), 2);
        resumed
            .remember("q3".into(), "a3".into(), Usage::default(), true, identity)
            .unwrap();
        assert_eq!(lines(&snapshot), 4);
        assert_eq!(lines(&original), 3);
        drop(resumed);
        assert_eq!(
            Session::resume(Some(&snapshot_text)).unwrap().pairs.len(),
            3
        );
        assert_eq!(fs::read(&original).unwrap(), original_bytes);

        let before = fs::read(&snapshot).unwrap();
        assert_eq!(
            save_as(&snapshot_text, identity, &s.pairs),
            Err("Save destination already exists")
        );
        assert_eq!(fs::read(&snapshot).unwrap(), before);
        assert_eq!(
            save_as(&snapshot_text, identity, &[]),
            Err("No pairs to save")
        );
        assert_eq!(save_as("", identity, &s.pairs), Err("Invalid save path"));
        assert_eq!(
            save_as("bad\nname", identity, &s.pairs),
            Err("Invalid save path")
        );

        let broken = home.join("broken.jsonl");
        let broken_text = broken.to_string_lossy().into_owned();
        let mut bad = before.clone();
        let start = bad.iter().position(|b| *b == b'\n').unwrap() + 1;
        let end = bad[start..].iter().position(|b| *b == b'\n').unwrap() + start;
        bad.splice(start..end, b"{}\n".iter().copied());
        fs::write(&broken, bad).unwrap();
        assert_eq!(Session::resume(Some(&broken_text)).err(), Some(BAD));
        drop(s);
        fs::remove_file(&original).unwrap();
    }
    #[test]
    fn save_retry_contract() {
        // Same child-process isolation as `isolated_resume_contract`.
        if std::env::var_os("RCC_RESUME_CHILD").is_none() {
            let temp = tempfile::tempdir().unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "session::tests::save_retry_contract"])
                .current_dir(temp.path())
                .env("HOME", temp.path())
                .env("LOCALAPPDATA", temp.path())
                .env("RCC_RESUME_CHILD", "1")
                .output()
                .unwrap();
            assert!(
                child.status.success(),
                "{}{}",
                String::from_utf8_lossy(&child.stdout),
                String::from_utf8_lossy(&child.stderr)
            );
            return;
        }
        let home = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
        fs::create_dir_all(home.join(".rcc")).unwrap();
        let block = home.join(".rcc").join("sessions");
        let identity = ("mock", "m");
        let lines = |path: &std::path::Path| {
            fs::read(path)
                .unwrap()
                .iter()
                .filter(|b| **b == b'\n')
                .count()
        };
        let readonly = |path: &std::path::Path, on: bool| {
            let mut perm = fs::metadata(path).unwrap().permissions();
            perm.set_readonly(on);
            fs::set_permissions(path, perm).unwrap();
        };

        // A · first create failed: retry creates a new log with every in-memory pair.
        fs::write(&block, b"not a directory").unwrap();
        let mut s = Session::default();
        s.remember("q1".into(), "a1".into(), Usage::default(), true, identity)
            .unwrap();
        s.remember("q2".into(), "a2".into(), Usage::default(), true, identity)
            .unwrap();
        assert!(s.degraded());
        assert_eq!(s.pending(), 2);
        assert!(s.log.is_none());
        assert_eq!(s.retry_save(identity), Err(IO));
        assert!(s.degraded());
        assert_eq!(s.pending(), 2);
        fs::remove_file(&block).unwrap();
        assert_eq!(s.retry_save(identity), Ok((true, 2)));
        assert!(!s.degraded());
        assert_eq!((s.pending(), s.memory_bytes), (0, 0));
        let path = dir_path(s.id()).unwrap();
        assert_eq!(lines(&path), 3);
        assert_eq!(s.retry_save(identity), Ok((false, 0)));
        s.remember("q3".into(), "a3".into(), Usage::default(), true, identity)
            .unwrap();
        assert_eq!(lines(&path), 4);
        drop(s);
        fs::remove_file(path).unwrap();

        // B · append failed: the log is kept and retry appends only the pending pairs.
        let mut s = Session::default();
        s.remember("q1".into(), "a1".into(), Usage::default(), true, identity)
            .unwrap();
        let id = s.id().to_owned();
        let path = dir_path(&id).unwrap();
        let before = fs::read(&path).unwrap();
        readonly(&path, true);
        s.remember("q2".into(), "a2".into(), Usage::default(), true, identity)
            .unwrap();
        assert!(s.degraded());
        assert!(s.log.is_some());
        assert_eq!(s.id(), id.as_str());
        assert_eq!(s.pending(), 1);
        assert_eq!(fs::read(&path).unwrap(), before);
        readonly(&path, false);
        assert_eq!(s.retry_save(identity), Ok((false, 1)));
        assert!(!s.degraded());
        let after = fs::read(&path).unwrap();
        assert!(after.starts_with(&before));
        assert_eq!(lines(&path), 3);
        s.remember("q3".into(), "a3".into(), Usage::default(), true, identity)
            .unwrap();
        assert_eq!(lines(&path), 4);
        drop(s);
        fs::remove_file(path).unwrap();

        // C · the log changed externally while degraded: retry fails closed and stays in memory.
        let mut s = Session::default();
        s.remember("q1".into(), "a1".into(), Usage::default(), true, identity)
            .unwrap();
        let path = dir_path(s.id()).unwrap();
        readonly(&path, true);
        s.remember("q2".into(), "a2".into(), Usage::default(), true, identity)
            .unwrap();
        readonly(&path, false);
        let mut tampered = fs::read(&path).unwrap();
        tampered.extend_from_slice(b"{}\n");
        fs::write(&path, &tampered).unwrap();
        assert_eq!(
            s.retry_save(identity),
            Err("Session changed externally; reopen before continuing")
        );
        assert!(s.degraded());
        assert_eq!(s.pending(), 1);
        s.remember("q3".into(), "a3".into(), Usage::default(), true, identity)
            .unwrap();
        assert_eq!(fs::read(&path).unwrap(), tampered);
        assert_eq!(s.pending(), 2);
        drop(s);
        fs::remove_file(path).unwrap();

        // Not degraded: nothing to do, nothing touched.
        let mut s = Session::default();
        s.remember("q1".into(), "a1".into(), Usage::default(), true, identity)
            .unwrap();
        let path = dir_path(s.id()).unwrap();
        assert_eq!(s.retry_save(identity), Ok((false, 0)));
        assert_eq!(lines(&path), 2);
        drop(s);
        fs::remove_file(path).unwrap();
        assert_eq!(Log::create(identity, &[]).err(), Some(BAD));
    }
    #[test]
    fn history_suffix_property() {
        let mut s = Session::default();
        for i in 1..50 {
            s.remember(
                "蓝".repeat(i),
                "x".repeat(2 * i),
                Usage::default(),
                false,
                ("", ""),
            )
            .unwrap();
        }
        for budget in 0..3000 {
            let selected = s.context(budget);
            let cost: usize = selected.iter().map(Pair::cost).sum();
            assert!(cost <= budget);
            let omitted = s.pairs.len() - selected.len();
            if omitted > 0 {
                assert!(s.pairs[omitted - 1].cost() + cost > budget);
            }
            assert_eq!(selected.as_ptr(), s.pairs[omitted..].as_ptr());
        }
    }
    #[test]
    fn pair_optional_metadata_is_backward_compatible() {
        let old: Pair = serde_json::from_str(
            r#"{"question":"q","answer":"a","usage":{"tokens":0,"missing":0},"at":1}"#,
        )
        .unwrap();
        assert!(old.tools.is_empty());
        assert!(old.result_summary.is_none());
        assert!(!old.compressed);
        let plain = serde_json::to_string(&old).unwrap();
        assert!(!plain.contains("tools"));
        assert!(!plain.contains("result_summary"));
        assert!(!plain.contains("compressed"));
        let full = Pair {
            question: "q".into(),
            answer: "a".into(),
            usage: Usage::default(),
            at: 1,
            tools: vec!["Read".into(), "Edit".into()],
            result_summary: Some("Read:ok, Edit:ok".into()),
            compressed: true,
        };
        let json = serde_json::to_string(&full).unwrap();
        assert!(json.contains(r#""tools":["Read","Edit"]"#));
        assert!(json.contains(r#""result_summary":"Read:ok, Edit:ok""#));
        assert!(json.contains(r#""compressed":true"#));
        let round: Pair = serde_json::from_str(&json).unwrap();
        assert_eq!(round.tools, full.tools);
        assert_eq!(round.result_summary, full.result_summary);
        assert!(round.compressed);
    }
    #[test]
    fn usage_saturates() {
        let mut u = Usage::default();
        u.record(Some(u64::MAX));
        u.record(Some(1));
        u.record(None);
        assert_eq!((u.tokens, u.missing), (u64::MAX, 1));
    }
    #[test]
    fn usage_merge_saturates_and_preserves_parent_stats() {
        let mut parent = Usage {
            last: crate::context::Stats {
                input: 7,
                kept: 1,
                excerpts: 2,
                shortened: 3,
                summary: false,
            },
            ..Usage::default()
        };
        parent.record(Some(u64::MAX - 1));
        parent.record(None);
        let mut child = Usage {
            last: crate::context::Stats {
                input: 99,
                ..crate::context::Stats::default()
            },
            ..Usage::default()
        };
        child.record(Some(5));
        child.record(None);
        parent.merge(&child);
        assert_eq!((parent.tokens, parent.missing), (u64::MAX, 2));
        assert_eq!((parent.last.input, parent.last.kept), (7, 1));
        assert_eq!(parent.last.excerpts, 2);
    }
    #[test]
    fn export_writes_transcript_and_rejects_invalid_paths() {
        let temp = tempfile::tempdir().unwrap();
        let mut s = Session::default();
        s.remember(
            "问题".into(),
            "回答".into(),
            Usage::default(),
            false,
            ("", ""),
        )
        .unwrap();
        let path = temp.path().join("transcript.md");
        let path = path.to_str().unwrap();
        assert_eq!(export(path, s.id(), &s.pairs), Ok(()));
        let text = fs::read_to_string(path).unwrap();
        assert!(text.starts_with("# rcc session export\n\nSession: (new)\nPairs: 1\n"));
        assert!(text.contains("\n## Question 1\n\n问题\n\n### Answer 1\n\n回答\n"));
        assert_eq!(
            export(path, s.id(), &s.pairs),
            Err("Export destination already exists")
        );
        assert_eq!(
            export("bad\npath", s.id(), &s.pairs),
            Err("Invalid export path")
        );
        let missing = temp.path().join("missing").join("out.md");
        assert_eq!(
            export(missing.to_str().unwrap(), s.id(), &s.pairs),
            Err("Export failed")
        );
    }
    #[test]
    fn rejects_path_ids() {
        for s in ["../x", "s-123456789012345/", "s-123456789012345.", ""] {
            assert!(!valid(s));
        }
    }
    #[test]
    fn prune_reclaims_lock_sidecars() {
        // Same child-process isolation as `isolated_resume_contract`.
        if std::env::var_os("RCC_PRUNE_CHILD").is_none() {
            let temp = tempfile::tempdir().unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "session::tests::prune_reclaims_lock_sidecars"])
                .current_dir(temp.path())
                .env("HOME", temp.path())
                .env("LOCALAPPDATA", temp.path())
                .env("RCC_PRUNE_CHILD", "1")
                .output()
                .unwrap();
            assert!(
                child.status.success(),
                "{}{}",
                String::from_utf8_lossy(&child.stdout),
                String::from_utf8_lossy(&child.stderr)
            );
            return;
        }
        let identity = ("mock", "m");
        for name in ["one", "two", "three"] {
            let mut s = Session::default();
            s.remember(
                name.into(),
                "answer".into(),
                Usage::default(),
                true,
                identity,
            )
            .unwrap();
        }
        let folder = dir().unwrap();
        let sidecars = || {
            fs::read_dir(&folder)
                .unwrap()
                .flatten()
                .filter(|entry| entry.path().extension().is_some_and(|s| s == "lock"))
                .count()
        };
        assert_eq!((list().unwrap().len(), sidecars()), (3, 3));

        // A preview leaves every log and sidecar alone.
        assert_eq!(prune_dry_run(1, None), Ok((2, 1, 0)));
        assert_eq!((list().unwrap().len(), sidecars()), (3, 3));

        // Deleting a session takes its own sidecar with it.
        let kept = list().unwrap()[0].1.clone();
        assert_eq!(prune(1, None), Ok((2, 1, 0)));
        assert_eq!((list().unwrap().len(), sidecars()), (1, 1));
        assert!(lock_path(&kept).unwrap().is_file());

        // A sidecar left without a log is reclaimed; a busy one is not broken.
        let orphan = lock_path("s-0000000000000000").unwrap();
        fs::write(&orphan, b"").unwrap();
        let busy = lock_path("s-9999999999999999").unwrap();
        let held = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&busy)
            .unwrap();
        held.try_lock().unwrap();
        assert_eq!(prune(1, None), Ok((0, 1, 0)));
        assert!(!orphan.exists());
        assert!(busy.exists());
        drop(held);
    }
    #[test]
    fn prune_older_respects_age_cutoff_and_keep() {
        // Same child-process isolation as `prune_reclaims_lock_sidecars`.
        if std::env::var_os("RCC_PRUNE_AGE_CHILD").is_none() {
            let temp = tempfile::tempdir().unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "session::tests::prune_older_respects_age_cutoff_and_keep",
                ])
                .current_dir(temp.path())
                .env("HOME", temp.path())
                .env("LOCALAPPDATA", temp.path())
                .env("RCC_PRUNE_AGE_CHILD", "1")
                .output()
                .unwrap();
            assert!(
                child.status.success(),
                "{}{}",
                String::from_utf8_lossy(&child.stdout),
                String::from_utf8_lossy(&child.stderr)
            );
            return;
        }
        let identity = ("mock", "m");
        let base = now();
        let mut ids = vec![];
        for name in ["newest", "second", "third", "oldest"] {
            let mut s = Session::default();
            s.remember(
                name.into(),
                "answer".into(),
                Usage::default(),
                true,
                identity,
            )
            .unwrap();
            ids.push(s.id().to_owned());
            drop(s);
        }
        let age = |id: &str, at: u64| {
            let path = dir_path(id).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            let mut lines = text.lines().map(str::to_owned).collect::<Vec<_>>();
            for line in lines.iter_mut().skip(1) {
                let mut pair: Pair = serde_json::from_str(line).unwrap();
                pair.at = at;
                *line = serde_json::to_string(&pair).unwrap();
            }
            fs::write(&path, lines.join("\n") + "\n").unwrap();
        };
        age(&ids[0], base);
        age(&ids[1], base - 2 * 86_400_000);
        age(&ids[2], base - 4 * 86_400_000);
        age(&ids[3], base - 10 * 86_400_000);
        let found = list().unwrap().into_iter().map(|e| e.1).collect::<Vec<_>>();
        assert_eq!(found, ids);

        // The current session is protected; an aged session beyond KEEP is removed in preview.
        assert_eq!(prune_older(0, Some(&ids[3]), 3, true), Ok((1, 3, 0)));
        assert_eq!(prune_older(1, None, 3, true), Ok((2, 2, 0)));
        assert_eq!(list().unwrap().len(), 4);

        // KEEP protects an aged session: only the oldest of the four is removed.
        assert_eq!(prune_older(3, None, 3, false), Ok((1, 3, 0)));
        assert_eq!(list().unwrap().len(), 3);

        // With KEEP=1 the aged `third` goes, while `second` survives because it is younger.
        assert_eq!(prune_older(1, None, 3, false), Ok((1, 2, 0)));
        assert_eq!(list().unwrap().len(), 2);
        // A one-day cutoff removes `second`; `newest` remains.
        assert_eq!(prune_older(0, None, 1, false), Ok((1, 1, 0)));
        assert_eq!(list().unwrap()[0].1, ids[0]);
    }
    /// A link at `link` pointing at `target`: `remove_file` on it would unlink only the link,
    /// but it is still not a sidecar rcc wrote. File symlinks need developer mode / admin on
    /// Windows, so the caller falls back to a directory there.
    fn link_file(target: &std::path::Path, link: &std::path::Path) -> std::io::Result<()> {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link)
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_file(target, link)
        }
    }
    #[test]
    fn prune_leaves_a_sidecar_that_became_a_link() {
        // Same child-process isolation as `prune_reclaims_lock_sidecars`.
        if std::env::var_os("RCC_PRUNE_LINK_CHILD").is_none() {
            let temp = tempfile::tempdir().unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "session::tests::prune_leaves_a_sidecar_that_became_a_link",
                ])
                .current_dir(temp.path())
                .env("HOME", temp.path())
                .env("LOCALAPPDATA", temp.path())
                .env("RCC_PRUNE_LINK_CHILD", "1")
                .output()
                .unwrap();
            assert!(
                child.status.success(),
                "{}{}",
                String::from_utf8_lossy(&child.stdout),
                String::from_utf8_lossy(&child.stderr)
            );
            return;
        }
        let identity = ("mock", "m");
        let mut s = Session::default();
        s.remember(
            "question".into(),
            "answer".into(),
            Usage::default(),
            true,
            identity,
        )
        .unwrap();
        drop(s);
        let folder = dir().unwrap();
        let outside = folder.join("outside.txt");
        fs::write(&outside, b"not ours").unwrap();
        let sidecar = lock_path("s-0000000000000000").unwrap();
        // A plain directory covers the `!is_file` half of the precheck where the symlink is
        // refused; `is_ok()` on the link is what makes this a link test elsewhere.
        assert!(
            link_file(&outside, &sidecar).is_ok() || fs::create_dir(&sidecar).is_ok(),
            "neither a symlink nor a directory at the sidecar path"
        );
        assert_eq!(prune(1, None), Ok((0, 1, 0)));
        assert_eq!(fs::read(&outside).unwrap(), b"not ours");
        assert!(
            fs::symlink_metadata(&sidecar).is_ok(),
            "the sidecar must be left alone"
        );
    }
    #[test]
    fn prune_reports_an_unreadable_folder() {
        // Same child-process isolation as `prune_reclaims_lock_sidecars`.
        if std::env::var_os("RCC_PRUNE_BLOCKED_CHILD").is_none() {
            let temp = tempfile::tempdir().unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "session::tests::prune_reports_an_unreadable_folder",
                ])
                .current_dir(temp.path())
                .env("HOME", temp.path())
                .env("LOCALAPPDATA", temp.path())
                .env("RCC_PRUNE_BLOCKED_CHILD", "1")
                .output()
                .unwrap();
            assert!(
                child.status.success(),
                "{}{}",
                String::from_utf8_lossy(&child.stdout),
                String::from_utf8_lossy(&child.stderr)
            );
            return;
        }
        let identity = ("mock", "m");
        let mut s = Session::default();
        s.remember(
            "question".into(),
            "answer".into(),
            Usage::default(),
            true,
            identity,
        )
        .unwrap();
        let id = s.id().to_owned();
        drop(s);
        // Park the real folder and put a file in its place: rcc's own folder is then there but
        // cannot be listed, which used to read as "nothing to reclaim".
        let folder = dir().unwrap();
        let parked = folder.with_extension("parked");
        fs::rename(&folder, &parked).unwrap();
        fs::write(&folder, b"not a directory").unwrap();
        assert_eq!(reclaim_orphan_locks(), Err(IO));
        assert_eq!(prune(0, None), Err(IO));
        assert!(parked.join(format!("{id}.jsonl")).is_file());
        assert!(parked.join(format!("{id}.lock")).is_file());
        fs::remove_file(&folder).unwrap();
        fs::rename(&parked, &folder).unwrap();
        // No folder yet (nothing saved) is still "nothing to reclaim", not an error.
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(reclaim_orphan_locks(), Ok(()));
    }
}
