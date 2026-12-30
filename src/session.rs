use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, &'static str>;
const IO: &str = "Session storage unavailable";
const BAD: &str = "Invalid or damaged session";
const MAX: u64 = 16 * 1024 * 1024;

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
}

#[derive(Serialize, Deserialize)]
pub struct Pair {
    pub question: String,
    pub answer: String,
    pub usage: Usage,
    at: u64,
}
impl Pair {
    pub fn cost(&self) -> usize {
        crate::context::estimate(&self.question) + crate::context::estimate(&self.answer) + 8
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
    _writer: Option<File>,
    meta: Meta,
    file: File,
}
#[derive(Default)]
pub struct Session {
    memory_bytes: usize,
    log: Option<Log>,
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
    fn lock(id: &str) -> Result<File> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir()?.join(format!("{id}.lock")))
            .map_err(|_| IO)?;
        file.try_lock().map_err(|_| "Session busy")?;
        Ok(file)
    }
    fn create((endpoint, model): (&str, &str)) -> Result<Self> {
        let folder = dir()?;
        fs::create_dir_all(&folder).map_err(|_| IO)?;
        let temp = tempfile::Builder::new()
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
        let (mut file, _) = temp.keep().map_err(|_| IO)?;
        append(&mut file, &meta)?;
        Ok(Self {
            file,
            meta,
            _writer: Some(writer),
        })
    }
}

fn open(id: &str, write: bool) -> Result<File> {
    if !valid(id) {
        return Err(BAD);
    }
    let path = dir()?.join(format!("{id}.jsonl"));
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

fn load(id: &str) -> Result<Session> {
    let file = open(id, true)?;
    let writer = Some(Log::lock(id)?);
    let mut data = Vec::new();
    (&file)
        .take(MAX + 1)
        .read_to_end(&mut data)
        .map_err(|_| IO)?;
    if data.len() as u64 > MAX {
        return Err(BAD);
    }
    let end = data.iter().rposition(|&c| c == b'\n').ok_or(BAD)?;
    let mut lines = data[..end].split(|&c| c == b'\n');
    let meta: Meta = serde_json::from_slice(lines.next().ok_or(BAD)?).map_err(|_| BAD)?;
    if meta.id != id || meta.version != 1 || meta.cwd != cwd()? {
        return Err(BAD);
    }
    let pairs = lines
        .map(|l| serde_json::from_slice(l).map_err(|_| BAD))
        .collect::<Result<Vec<Pair>>>()?;
    if pairs.is_empty() {
        return Err(BAD);
    }
    if end + 1 < data.len() {
        // A newline commits a record. Keep the valid prefix before the next append.
        file.set_len((end + 1) as u64).map_err(|_| IO)?;
        eprintln!("Discarded incomplete session tail");
    }
    Ok(Session {
        memory_bytes: 0,
        log: Some(Log {
            file,
            meta,
            _writer: writer,
        }),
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
        load(&id)
    }
    pub fn id(&self) -> &str {
        self.log.as_ref().map_or("(new)", |l| l.meta.id.as_str())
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
    pub fn remember(
        &mut self,
        question: String,
        answer: String,
        usage: Usage,
        save: bool,
        identity: (&str, &str),
    ) -> Result<()> {
        let pair = Pair {
            question,
            answer,
            usage,
            at: now(),
        };
        if save {
            if self.log.is_none() {
                self.log = Some(Log::create(identity)?);
                eprintln!("Session: {}", self.id());
            }
            append(&mut self.log.as_mut().unwrap().file, &pair)?;
        } else {
            let size = pair.question.len() + pair.answer.len() + std::mem::size_of::<Pair>();
            if self.memory_bytes + size > MAX as usize {
                return Err("Memory session full; start a new chat");
            }
            self.memory_bytes += size;
        }
        self.pairs.push(pair);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn usage_saturates() {
        let mut u = Usage::default();
        u.record(Some(u64::MAX));
        u.record(Some(1));
        u.record(None);
        assert_eq!((u.tokens, u.missing), (u64::MAX, 1));
    }
    #[test]
    fn rejects_path_ids() {
        for s in ["../x", "s-123456789012345/", "s-123456789012345.", ""] {
            assert!(!valid(s));
        }
    }
}
