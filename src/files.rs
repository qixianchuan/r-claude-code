use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
    },
};

use ignore::{
    DirEntry, Error as WalkError, WalkBuilder, WalkState,
    gitignore::{Gitignore, GitignoreBuilder},
};

pub type Files = BTreeMap<String, String>;
pub(crate) const LIMIT: u64 = 65536;

const SCAN_ERR: &str = "Cannot safely scan directory or .gitignore";
const FULL: &str = "Project exceeds scan budget; choose a smaller --root";
const SCAN_CANCELLED: &str = "Scan cancelled";
const SEEN_LIMIT: usize = 50_000;
const BYTE_BUDGET: usize = 16 * 1024 * 1024;
const FILE_BUDGET: usize = 10_000;
const MAX_RULE_DEPTH: usize = 64;
const MAX_SCAN_THREADS: usize = 8;

const ERROR_NONE: u8 = 0;
const ERROR_SAFE: u8 = 1;
const ERROR_FULL: u8 = 2;
const ERROR_CANCELLED: u8 = 3;

pub(crate) fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

fn decode(bytes: Vec<u8>) -> Option<String> {
    let text = if bytes.starts_with(&[255, 254]) || bytes.starts_with(&[254, 255]) {
        if !bytes.len().is_multiple_of(2) {
            return None;
        }
        let word = if bytes[0] == 255 {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        };
        char::decode_utf16(bytes[2..].as_chunks::<2>().0.iter().copied().map(word))
            .collect::<Result<String, _>>()
            .ok()?
    } else {
        let mut s = String::from_utf8(bytes).ok()?;
        if s.starts_with('\u{feff}') {
            s.remove(0);
        }
        s
    };
    (!text.contains('\0')).then_some(text)
}

pub fn project(root: &Path) -> Result<Files, &'static str> {
    project_until(root, &|| false)
}
pub fn project_until(root: &Path, cancelled: &dyn Fn() -> bool) -> Result<Files, &'static str> {
    let root = root.canonicalize().map_err(|_| SCAN_ERR)?;
    if cancelled() {
        return Err(SCAN_CANCELLED);
    }
    if !root.is_dir() {
        return Err(SCAN_ERR);
    }
    let state = Arc::new(Scan::new(root.clone()));
    state.set_rules(&root, load_rules(&root)?);
    std::thread::scope(|scope| {
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker = {
            let state = Arc::clone(&state);
            scope.spawn(move || {
                let result = walk(state);
                let _ = done_tx.send(());
                result
            })
        };
        loop {
            match done_rx.recv_timeout(std::time::Duration::from_millis(1)) {
                Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if cancelled() {
                        state.cancel.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
        worker.join().unwrap_or(Err(SCAN_ERR))
    })
}

/// Load one directory's `.gitignore` after applying the same safety checks as
/// the serial scanner: absent is fine; links, non-files, oversize or read/add
/// errors reject the whole scan.
fn load_rules(dir: &Path) -> Result<Arc<Gitignore>, &'static str> {
    let rule_path = dir.join(".gitignore");
    let mut builder = GitignoreBuilder::new(dir);
    match rule_path.symlink_metadata() {
        Ok(m) if !linked(&m) && m.is_file() && m.len() <= LIMIT => {
            if builder.add(&rule_path).is_some() {
                return Err(SCAN_ERR);
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err(SCAN_ERR),
    }
    Ok(Arc::new(builder.build().map_err(|_| SCAN_ERR)?))
}

struct Scan {
    root: PathBuf,
    files: Mutex<Vec<(String, String)>>,
    rules: RwLock<HashMap<PathBuf, Arc<Gitignore>>>,
    seen: AtomicUsize,
    bytes: AtomicUsize,
    count: AtomicUsize,
    error: AtomicU8,
    cancel: AtomicBool,
    has_rules: AtomicBool,
}

impl Scan {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            files: Mutex::new(Vec::new()),
            rules: RwLock::new(HashMap::new()),
            seen: AtomicUsize::new(0),
            bytes: AtomicUsize::new(0),
            count: AtomicUsize::new(0),
            error: AtomicU8::new(ERROR_NONE),
            cancel: AtomicBool::new(false),
            has_rules: AtomicBool::new(false),
        }
    }

    fn fail(&self, code: u8) {
        let _ = self
            .error
            .compare_exchange(ERROR_NONE, code, Ordering::Relaxed, Ordering::Relaxed);
    }

    fn failed(&self) -> bool {
        self.error.load(Ordering::Relaxed) != ERROR_NONE
    }

    fn outcome(&self) -> Result<(), &'static str> {
        match self.error.load(Ordering::Relaxed) {
            ERROR_NONE => Ok(()),
            ERROR_FULL => Err(FULL),
            ERROR_CANCELLED => Err(SCAN_CANCELLED),
            _ => Err(SCAN_ERR),
        }
    }

    fn set_rules(&self, dir: &Path, rules: Arc<Gitignore>) {
        if rules.is_empty() {
            return;
        }
        self.rules
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(dir.to_path_buf(), rules);
        self.has_rules.store(true, Ordering::Release);
    }

    /// Evaluate the cached `.gitignore` matchers from the nearest directory
    /// upward, returning on the first non-`None` decision.
    fn ignored(&self, path: &Path, is_dir: bool) -> bool {
        if !self.has_rules.load(Ordering::Acquire) {
            return false;
        }
        let rules = self.rules.read().unwrap_or_else(|e| e.into_inner());
        let mut dir = path.parent();
        while let Some(d) = dir {
            if let Some(rule) = rules.get(d) {
                let m = rule.matched(path, is_dir);
                if !m.is_none() {
                    return m.is_ignore();
                }
            }
            if d == self.root {
                break;
            }
            dir = d.parent();
        }
        false
    }
}

/// `WalkBuilder` predicate. Returning `false` drops the entry and, for
/// directories, prevents descent without enqueuing work for it.
fn keep(state: &Scan, entry: &DirEntry) -> bool {
    if state.cancel.load(Ordering::Relaxed) {
        state.fail(ERROR_CANCELLED);
        return false;
    }
    if state.failed() {
        return false;
    }
    let seen = state.seen.fetch_add(1, Ordering::Relaxed) + 1;
    if seen > SEEN_LIMIT {
        state.fail(ERROR_FULL);
        return false;
    }
    let path = entry.path();
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if name.starts_with('.') || name.chars().any(char::is_control) || name.contains('\\') {
        return false;
    }
    let Ok(m) = entry.metadata() else {
        state.fail(ERROR_SAFE);
        return false;
    };
    if linked(&m) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x2 != 0 {
            return false;
        }
    }
    let lower = name.to_ascii_lowercase();
    let is_dir = m.is_dir();
    if is_dir
        && matches!(
            lower.as_str(),
            "target" | "node_modules" | "build" | "dist" | "vendor" | "__pycache__"
        )
    {
        return false;
    }
    if state.ignored(path, is_dir) {
        return false;
    }
    if is_dir {
        if entry.depth() >= MAX_RULE_DEPTH {
            state.fail(ERROR_FULL);
            return false;
        }
        match load_rules(path) {
            Ok(rules) => state.set_rules(path, rules),
            Err(_) => {
                state.fail(ERROR_SAFE);
                return false;
            }
        }
        true
    } else {
        m.is_file()
            && m.len() <= LIMIT
            && !lower.ends_with(".pem")
            && !lower.ends_with(".key")
            && !matches!(
                lower.as_str(),
                "id_rsa" | "id_ed25519" | "credentials" | "credentials.json"
            )
    }
}

fn visit(state: &Scan, result: Result<DirEntry, WalkError>) -> WalkState {
    if state.cancel.load(Ordering::Relaxed) {
        state.fail(ERROR_CANCELLED);
        return WalkState::Quit;
    }
    if state.failed() {
        return WalkState::Quit;
    }
    let Ok(entry) = result else {
        state.fail(ERROR_SAFE);
        return WalkState::Quit;
    };
    if entry.depth() == 0 {
        return WalkState::Continue;
    }
    if entry.file_type().is_some_and(|t| t.is_dir()) {
        return WalkState::Continue;
    }
    let path = entry.path();
    let mut data = Vec::new();
    if fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut data))
        .is_err()
    {
        state.fail(ERROR_SAFE);
        return WalkState::Quit;
    }
    if data.len() as u64 > LIMIT {
        return WalkState::Continue;
    }
    let Some(text) = decode(data) else {
        return WalkState::Continue;
    };
    let bytes = state.bytes.fetch_add(text.len(), Ordering::Relaxed) + text.len();
    if bytes > BYTE_BUDGET {
        state.fail(ERROR_FULL);
        return WalkState::Quit;
    }
    let count = state.count.fetch_add(1, Ordering::Relaxed) + 1;
    if count > FILE_BUDGET {
        state.fail(ERROR_FULL);
        return WalkState::Quit;
    }
    let Ok(relative) = path.strip_prefix(&state.root) else {
        state.fail(ERROR_SAFE);
        return WalkState::Quit;
    };
    let Some(key) = relative.to_str() else {
        state.fail(ERROR_SAFE);
        return WalkState::Quit;
    };
    let key = key.replace('\\', "/");
    state
        .files
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((key, text));
    WalkState::Continue
}

fn walk(state: Arc<Scan>) -> Result<Files, &'static str> {
    let filter_state = Arc::clone(&state);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(MAX_SCAN_THREADS));
    let mut builder = WalkBuilder::new(&state.root);
    builder
        .standard_filters(false)
        .follow_links(false)
        .max_filesize(None)
        .threads(threads)
        .filter_entry(move |entry| keep(&filter_state, entry));
    let visitor_state = Arc::clone(&state);
    let visitor_builder = move || {
        let state = Arc::clone(&visitor_state);
        let visitor: Box<dyn FnMut(Result<DirEntry, WalkError>) -> WalkState + Send> =
            Box::new(move |result| visit(&state, result));
        visitor
    };
    builder.build_parallel().run(visitor_builder);
    if state.cancel.load(Ordering::Relaxed) {
        state.fail(ERROR_CANCELLED);
    }
    state.outcome()?;
    let mut items = std::mem::take(&mut *state.files.lock().unwrap_or_else(|e| e.into_inner()));
    items.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(items.into_iter().collect())
}

pub fn snapshot(root: &Path, names: Vec<String>) -> Option<Files> {
    if names.is_empty() || names.len() > 8 || !root.is_dir() {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let mut files = Files::new();
    for name in names {
        let mut path = root.clone();
        if name.contains(':') {
            return None;
        }
        for part in Path::new(&name).components() {
            let Component::Normal(part) = part else {
                return None;
            };
            path.push(part);
            let meta = path.symlink_metadata().ok()?;
            if linked(&meta) {
                return None;
            }
        }
        let real = path.canonicalize().ok()?;
        if !real.starts_with(&root) || !real.is_file() {
            return None;
        }
        let mut text = String::new();
        fs::File::open(real)
            .ok()?
            .take(LIMIT + 1)
            .read_to_string(&mut text)
            .ok()?;
        if text.len() as u64 > LIMIT || text.contains('\0') {
            return None;
        }
        files.insert(name, text);
    }
    Some(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_scan_preserves_filtering_encoding_and_order() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("a.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join("src/b.rs"), "fn b() {}\n").unwrap();
        fs::write(root.join("src/skip.rs"), "skipped").unwrap();
        fs::write(root.join("src/x.log"), "log").unwrap();
        fs::write(root.join("src/keep.log"), "kept").unwrap();
        fs::write(
            root.join("src/utf16.txt"),
            "\u{feff}hi"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        fs::write(root.join(".env"), "hidden").unwrap();
        fs::write(root.join("key.pem"), "secret").unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::write(root.join("node_modules/pkg.js"), "ignored dir").unwrap();
        fs::write(root.join(".gitignore"), "*.log\n").unwrap();
        fs::write(root.join("src/.gitignore"), "skip.rs\n!keep.log\n").unwrap();

        let files = project(root).unwrap();
        let keys: Vec<_> = files.keys().cloned().collect();
        assert_eq!(keys, ["a.rs", "src/b.rs", "src/keep.log", "src/utf16.txt"]);
        assert_eq!(files["a.rs"], "fn main() {}\n");
        assert_eq!(files["src/keep.log"], "kept");
        assert_eq!(files["src/utf16.txt"], "hi");
    }

    #[test]
    fn cancelled_scan_returns_cancelled_error() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("a.txt"), "a").unwrap();
        assert_eq!(project_until(temp.path(), &|| true), Err(SCAN_CANCELLED));
    }

    #[test]
    fn unsafe_or_oversized_gitignore_rejects_scan() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::write(root.join("a.txt"), "a").unwrap();
        fs::write(root.join(".gitignore"), "x".repeat((LIMIT + 1) as usize)).unwrap();
        assert_eq!(project(root), Err(SCAN_ERR));

        fs::remove_file(root.join(".gitignore")).unwrap();
        fs::create_dir(root.join(".gitignore")).unwrap();
        assert_eq!(project(root), Err(SCAN_ERR));
    }

    #[test]
    fn scan_depth_limit_matches_64_rule_stack() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let mut dir = root.to_path_buf();
        for _ in 0..63 {
            dir.push("d");
            fs::create_dir(&dir).unwrap();
        }
        fs::write(dir.join("a.txt"), "a").unwrap();
        assert!(project(root).is_ok());

        dir.push("d");
        fs::create_dir(&dir).unwrap();
        assert_eq!(project(root), Err(FULL));
    }
}
