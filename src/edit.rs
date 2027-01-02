use crate::files::linked;
use serde::{Deserialize, Serialize};
use similar::TextDiff;
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;

type Result<T> = std::result::Result<T, &'static str>;
const MAX: usize = 65536;
const UNSAFE: &str = "Invalid or linked edit path";
const STALE: &str = "File changed; refusing to overwrite";
const STORAGE: &str = "Checkpoint unavailable";
pub use crate::approval::CANCELLED;

use rcc::{Create, Edit};

pub(crate) fn visible(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if (c.is_control() && c != '\n' && c != '\t')
            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

fn validate(text: &str) -> Result<()> {
    if text.len() > MAX || text.contains('\0') {
        return Err("Expected UTF-8 text up to 64 KiB");
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    root: PathBuf,
    pub name: String,
}
impl Target {
    pub fn new(root: &Path, name: &str) -> Result<Self> {
        let root = root.canonicalize().map_err(|_| UNSAFE)?;
        if !root.is_dir()
            || name.len() > 1024
            || name.contains([':', '\\'])
            || name.chars().any(char::is_control)
            || name
                .split('/')
                .any(|s| s.is_empty() || s.starts_with('.') || s.ends_with([' ', '.']))
        {
            return Err(UNSAFE);
        }
        let target = Self {
            root,
            name: name.into(),
        };
        target.path()?;
        Ok(target)
    }
    fn path(&self) -> Result<PathBuf> {
        let mut path = self.root.clone();
        let mut parts = self.name.split('/').peekable();
        while let Some(part) = parts.next() {
            path.push(part);
            let last = parts.peek().is_none();
            match path.symlink_metadata() {
                Ok(m) if !linked(&m) && ((last && m.is_file()) || (!last && m.is_dir())) => (),
                Err(e) if last && e.kind() == io::ErrorKind::NotFound => (),
                _ => return Err(UNSAFE),
            }
        }
        if !path
            .parent()
            .ok_or(UNSAFE)?
            .canonicalize()
            .map_err(|_| UNSAFE)?
            .starts_with(&self.root)
        {
            return Err(UNSAFE);
        }
        Ok(path)
    }
    pub fn read(&self) -> Result<Option<String>> {
        let path = self.path()?;
        let file = match fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            _ => return Err(UNSAFE),
        };
        let mut s = String::new();
        file.take(MAX as u64 + 1)
            .read_to_string(&mut s)
            .map_err(|_| "Cannot read UTF-8 text")?;
        validate(&s)?;
        Ok(Some(s))
    }
}

// Missing `before` is corruption. Only an explicit null represents a new file.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    target: Target,
    #[serde(deserialize_with = "Option::<String>::deserialize")]
    before: Option<String>,
    after: String,
    #[serde(default, deserialize_with = "present_operation")]
    operation: Option<Operation>,
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
enum Operation {
    Edit,
    Create,
}

pub struct Plan {
    target: Target,
    before: Option<String>,
    pub after: Option<String>,
}
impl Plan {
    pub fn edit(target: &Target, before: String, args: Edit) -> Result<Self> {
        if target.name != args.file_path {
            return Err("Edit denied");
        }
        let body = before.strip_prefix('\u{feff}').unwrap_or(&before);
        let lf = body.replace("\r\n", "\n");
        let crlf = body.contains("\r\n");
        if lf.contains('\r') || crlf && lf.replace('\n', "\r\n") != body {
            return Err("Mixed or unsupported line endings");
        }
        let old = args.old_string.replace("\r\n", "\n");
        let new = args.new_string.replace("\r\n", "\n");
        // A BOM included in a full-file Read is metadata, not a second replacement character.
        let has_bom = body.len() != before.len();
        let old = if has_bom && old.strip_prefix('\u{feff}') == Some(lf.as_str()) {
            lf.as_str()
        } else {
            old.as_str()
        };
        if old.is_empty() || new.contains('\r') {
            return Err("Invalid or unchanged replacement");
        }
        let start = lf.find(old).ok_or("No exact match")?;
        let new = if has_bom && old == lf {
            new.strip_prefix('\u{feff}').unwrap_or(&new)
        } else {
            &new
        };
        if old == new {
            return Err("Invalid or unchanged replacement");
        }
        let next = start + old.chars().next().unwrap().len_utf8();
        if !args.replace_all && lf[next..].contains(old) {
            return Err("Ambiguous match");
        }
        // Check growth before allocating the replacement, even for repeated one-byte needles.
        let count = lf.matches(old).count();
        if (lf.len() - count * old.len()).saturating_add(count.saturating_mul(new.len())) > MAX {
            return Err("Result too large");
        }
        let mut after = lf.replace(old, new);
        if crlf {
            after = after.replace('\n', "\r\n");
        }
        if body.len() != before.len() {
            after.insert(0, '\u{feff}');
        }
        validate(&after)?;
        Ok(Self {
            target: target.clone(),
            before: Some(before),
            after: Some(after),
        })
    }
    pub fn create(target: &Target, args: Create) -> Result<Self> {
        if target.name != args.file_path || target.read()?.is_some() {
            return Err("Write requires a new authorized file");
        }
        validate(&args.content)?;
        Ok(Self {
            target: target.clone(),
            before: None,
            after: Some(args.content),
        })
    }
    fn check(&self) -> Result<()> {
        if self.target.read()? != self.before {
            return Err(STALE);
        }
        Ok(())
    }
    pub fn preview(&self) -> Result<()> {
        self.check()?;
        let old = self.before.as_deref().unwrap_or("").replace("\r\n", "\n");
        let new = self.after.as_deref().unwrap_or("").replace("\r\n", "\n");
        let action = match (&self.before, &self.after) {
            (None, _) => "CREATE",
            (_, None) => "DELETE",
            _ => "EDIT",
        };
        let diff = TextDiff::configure()
            .timeout(Duration::from_millis(300))
            .diff_lines(&old, &new);
        eprintln!(
            "{action} {}\n{}",
            visible(&self.target.name),
            crate::terminal::diff(&visible(
                &diff.unified_diff().header("before", "after").to_string()
            ))
        );
        Ok(())
    }
    pub fn apply(&self, restore: bool, approve: bool) -> Result<()> {
        self.preview()?;
        if approve {
            let _ = crate::approval::confirm(&self.target.name)?;
        }
        self.commit(restore)
    }
    pub(crate) fn commit(&self, restore: bool) -> Result<()> {
        // Serialize cooperating writers only during commit, never while waiting for approval.
        let state = store()?.parent().ok_or(STORAGE)?.to_path_buf();
        fs::create_dir_all(&state).map_err(|_| STORAGE)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(state.join("commit.lock"))
            .map_err(|_| STORAGE)?;
        lock.try_lock()
            .map_err(|_| "Another RCC commit is busy; preview again")?;
        self.check()?;
        let path = self.target.path()?;
        let staged = if let Some(content) = &self.after {
            validate(content)?;
            let mut tmp = NamedTempFile::new_in(path.parent().ok_or(UNSAFE)?)
                .map_err(|_| "Cannot stage file")?;
            tmp.write_all(content.as_bytes())
                .map_err(|_| "Staging failed")?;
            if self.before.is_some() {
                let perms = path.metadata().map_err(|_| STALE)?.permissions();
                if perms.readonly() {
                    return Err("Read-only file");
                }
                tmp.as_file()
                    .set_permissions(perms)
                    .map_err(|_| "Cannot preserve permissions")?;
            }
            tmp.as_file()
                .sync_all()
                .map_err(|_| "Staging sync failed")?;
            Some(tmp)
        } else {
            None
        };
        let checkpoint = if restore { None } else { Some(self.save()?) };
        let commit = || -> Result<()> {
            self.check()?;
            match staged {
                Some(t) if self.before.is_some() => {
                    t.persist(&path).map_err(|_| "Replace failed")?;
                }
                Some(t) => {
                    t.persist_noclobber(&path).map_err(|_| "Create failed")?;
                }
                None => fs::remove_file(path).map_err(|_| "Restore failed")?,
            }
            Ok(())
        };
        if let Err(reason) = commit() {
            if let Some((_, path)) = checkpoint
                && fs::remove_file(path).is_err()
            {
                eprintln!("Could not remove unused checkpoint");
            }
            return Err(reason);
        }
        if let Some((id, _)) = checkpoint {
            eprintln!("Checkpoint: {id}");
        }
        eprintln!("Applied");
        Ok(())
    }
    fn save(&self) -> Result<(String, PathBuf)> {
        let dir = store()?;
        let home = dir.parent().and_then(Path::parent).ok_or(STORAGE)?;
        if home
            .canonicalize()
            .map_err(|_| STORAGE)?
            .starts_with(&self.target.root)
        {
            return Err(STORAGE);
        }
        fs::create_dir_all(&dir).map_err(|_| STORAGE)?;
        if dir
            .canonicalize()
            .map_err(|_| STORAGE)?
            .starts_with(&self.target.root)
        {
            return Err(STORAGE);
        }
        cleanup_staging(&dir);
        let mut file = tempfile::Builder::new()
            .prefix(STAGE_PREFIX)
            .rand_bytes(16)
            .tempfile_in(&dir)
            .map_err(|_| STORAGE)?;
        let stem = file
            .path()
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix(STAGE_PREFIX))
            .filter(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
            .ok_or(STORAGE)?
            .to_owned();
        let id = format!("rcc-{stem}");
        let checkpoint = Checkpoint {
            target: self.target.clone(),
            before: self.before.clone(),
            after: self.after.clone().ok_or(STORAGE)?,
            operation: Some(if self.before.is_some() {
                Operation::Edit
            } else {
                Operation::Create
            }),
        };
        serde_json::to_writer(&mut file, &checkpoint).map_err(|_| STORAGE)?;
        file.as_file().sync_all().map_err(|_| STORAGE)?;
        let path = publish(file, &dir, &id)?;
        Ok((id, path))
    }
    pub fn restore(target: &Target, id: &str) -> Result<Self> {
        if id.len() != 20
            || !id.starts_with("rcc-")
            || !id[4..].bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return Err(STORAGE);
        }
        let path = store()?.join(id);
        let info = path.symlink_metadata().map_err(|_| STORAGE)?;
        if linked(&info) || !info.is_file() || info.len() > 1024 * 1024 {
            return Err(STORAGE);
        }
        let f = fs::File::open(path).map_err(|_| STORAGE)?;
        let p: Checkpoint =
            serde_json::from_reader(f.take(1024 * 1024 + 1)).map_err(|_| STORAGE)?;
        let expected = if p.before.is_some() {
            Operation::Edit
        } else {
            Operation::Create
        };
        if p.target.root != target.root
            || p.target.name != target.name
            || p.operation.is_some_and(|op| op != expected)
            || p.before.as_ref() == Some(&p.after)
        {
            return Err(STORAGE);
        }
        validate(&p.after).map_err(|_| STORAGE)?;
        if let Some(before) = &p.before {
            validate(before).map_err(|_| STORAGE)?;
        }
        Ok(Self {
            target: target.clone(),
            before: Some(p.after),
            after: p.before,
        })
    }
}

const STAGE_PREFIX: &str = ".rcc-stage-";

fn publish(file: NamedTempFile, dir: &Path, id: &str) -> Result<PathBuf> {
    let path = dir.join(id);
    if file.persist_noclobber(&path).is_err() {
        return Err(STORAGE);
    }
    if !sync_dir(dir) {
        // A checkpoint whose directory entry was not flushed may vanish on
        // power loss; keep the store clean instead of returning a bogus id.
        let _ = fs::remove_file(&path);
        return Err(STORAGE);
    }
    Ok(path)
}

fn cleanup_staging(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with(STAGE_PREFIX) {
            continue;
        }
        let Ok(info) = entry.path().symlink_metadata() else {
            continue;
        };
        if !linked(&info) && info.is_file() {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(unix)]
fn sync_dir(dir: &Path) -> bool {
    fs::File::open(dir).and_then(|f| f.sync_all()).is_ok()
}

#[cfg(windows)]
fn sync_dir(dir: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    // Opening a directory needs FILE_FLAG_BACKUP_SEMANTICS; sync_all maps to
    // FlushFileBuffers, which persists the new checkpoint directory entry.
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(dir)
        .and_then(|f| f.sync_all())
        .is_ok()
}

#[cfg(not(any(unix, windows)))]
fn sync_dir(_dir: &Path) -> bool {
    false
}

fn store() -> Result<PathBuf> {
    let home = env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })
    .ok_or(STORAGE)?;
    let home = PathBuf::from(home);
    if !home.is_absolute() {
        return Err(STORAGE);
    }
    Ok(home.join(".rcc").join("checkpoints"))
}

pub fn local(args: &[String]) -> Result<()> {
    let (args, apply) = match args {
        [rest @ .., flag] if flag == "--apply" => (rest, true),
        _ => (args, false),
    };
    let [cmd, name, flag, root, rest @ ..] = args else {
        return Err(crate::USAGE);
    };
    if flag != "--root" {
        return Err(crate::USAGE);
    }
    let target = Target::new(Path::new(root), name)?;
    let plan = match (cmd.as_str(), rest) {
        ("edit", [old, new] | [old, new, _]) if rest.len() == 2 || rest[2] == "--all" => {
            Plan::edit(
                &target,
                target.read()?.ok_or("Missing file")?,
                Edit {
                    file_path: name.clone(),
                    old_string: old.clone(),
                    new_string: new.clone(),
                    replace_all: rest.len() == 3,
                },
            )?
        }
        ("write", [content]) => Plan::create(
            &target,
            Create {
                file_path: name.clone(),
                content: content.clone(),
            },
        )?,
        ("restore", [id]) => Plan::restore(&target, id)?,
        _ => return Err(crate::USAGE),
    };
    if apply {
        plan.apply(cmd == "restore", true)
    } else {
        plan.preview()
    }
}

fn present_operation<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Operation>, D::Error> {
    Operation::deserialize(d).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_size_and_overlapping_matches() {
        let dir = tempfile::tempdir().unwrap();
        let target = Target::new(dir.path(), "a.txt").unwrap();
        let change = |old: &str, new: String, all: bool| Edit {
            file_path: target.name.clone(),
            old_string: old.into(),
            new_string: new,
            replace_all: all,
        };
        let result = Plan::edit(&target, "a".into(), change("a", "x".repeat(MAX), false)).unwrap();
        assert_eq!(result.after.unwrap().len(), MAX);
        assert!(Plan::edit(&target, "a".into(), change("a", "x".repeat(MAX + 1), false)).is_err());
        assert!(Plan::edit(&target, "aaa".into(), change("aa", "x".into(), false)).is_err());
        assert_eq!(
            Plan::edit(&target, "aaa".into(), change("aa", "x".into(), true))
                .unwrap()
                .after
                .unwrap(),
            "xa"
        );
    }

    #[test]
    fn sync_dir_flushes_and_reports_failures() {
        let dir = tempfile::tempdir().unwrap();
        assert!(sync_dir(dir.path()));
        assert!(!sync_dir(&dir.path().join("missing")));
    }

    #[test]
    fn publish_rejects_existing_target() {
        let dir = tempfile::tempdir().unwrap();
        let file = NamedTempFile::new_in(dir.path()).unwrap();
        fs::write(file.path(), b"staged").unwrap();
        let target = dir.path().join("rcc-occupied");
        fs::write(&target, b"keep").unwrap();
        assert!(publish(file, dir.path(), "rcc-occupied").is_err());
        assert_eq!(fs::read(&target).unwrap(), *b"keep");
    }

    #[test]
    fn publish_fails_closed_when_dir_unsyncable() {
        let dir = tempfile::tempdir().unwrap();
        let file = NamedTempFile::new_in(dir.path()).unwrap();
        fs::write(file.path(), b"staged").unwrap();
        let Some(restore) = make_unsyncable(dir.path()) else {
            return;
        };
        let result = publish(file, dir.path(), "rcc-late");
        restore();
        assert!(result.is_err());
        assert!(!dir.path().join("rcc-late").exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[cfg(windows)]
    fn make_unsyncable(dir: &Path) -> Option<Box<dyn FnOnce()>> {
        let icacls = |dir: &Path, args: &[&str]| {
            std::process::Command::new("icacls")
                .arg(dir)
                .args(args)
                .output()
        };
        icacls(dir, &["/deny", "*S-1-1-0:(WA)"]).ok()?;
        if sync_dir(dir) {
            let _ = icacls(dir, &["/remove:d", "*S-1-1-0"]);
            return None;
        }
        let dir = dir.to_path_buf();
        Some(Box::new(move || {
            let _ = icacls(&dir, &["/remove:d", "*S-1-1-0"]);
        }))
    }

    #[cfg(unix)]
    fn make_unsyncable(dir: &Path) -> Option<Box<dyn FnOnce()>> {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o300)).ok()?;
        if sync_dir(dir) {
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
            return None;
        }
        let dir = dir.to_path_buf();
        Some(Box::new(move || {
            let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
        }))
    }

    #[cfg(not(any(unix, windows)))]
    fn make_unsyncable(_dir: &Path) -> Option<Box<dyn FnOnce()>> {
        None
    }
}
