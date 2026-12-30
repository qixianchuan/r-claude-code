use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Component, Path},
};

pub type Files = BTreeMap<String, String>;
const LIMIT: u64 = 65536;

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

use ignore::gitignore::{Gitignore, GitignoreBuilder};
const SCAN_ERR: &str = "Cannot safely scan directory or .gitignore";
const FULL: &str = "Project exceeds scan budget; choose a smaller --root";

pub fn project(root: &Path) -> Result<Files, &'static str> {
    project_until(root, &|| false)
}
pub fn project_until(root: &Path, cancelled: &dyn Fn() -> bool) -> Result<Files, &'static str> {
    let root = root.canonicalize().map_err(|_| SCAN_ERR)?;
    let mut state = Scan {
        files: Files::new(),
        seen: 0,
        bytes: 0,
        rules: Vec::new(),
    };
    state.visit(&root, &root, cancelled)?;
    Ok(state.files)
}

struct Scan {
    files: Files,
    seen: usize,
    bytes: usize,
    rules: Vec<Gitignore>,
}

impl Scan {
    fn visit(
        &mut self,
        root: &Path,
        dir: &Path,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), &'static str> {
        if cancelled() {
            return Err("Scan cancelled");
        }
        if self.rules.len() >= 64 {
            return Err(FULL);
        }
        // Load rules only after checking the directory and the rule file itself.
        let rule_path = dir.join(".gitignore");
        let mut builder = GitignoreBuilder::new(dir);
        match rule_path.symlink_metadata() {
            Ok(m) if !linked(&m) && m.is_file() && m.len() <= LIMIT => {
                if builder.add(&rule_path).is_some() {
                    return Err(SCAN_ERR);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return Err(SCAN_ERR),
        }
        self.rules.push(builder.build().map_err(|_| SCAN_ERR)?);
        for entry in fs::read_dir(dir).map_err(|_| SCAN_ERR)? {
            if cancelled() {
                return Err("Scan cancelled");
            }
            self.seen += 1;
            if self.seen > 50000 {
                return Err(FULL);
            }
            let path = entry.map_err(|_| SCAN_ERR)?.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.starts_with('.') || name.chars().any(char::is_control) || name.contains('\\') {
                continue;
            }
            let m = path.symlink_metadata().map_err(|_| SCAN_ERR)?;
            if linked(&m) {
                continue;
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if m.file_attributes() & 0x2 != 0 {
                    continue;
                }
            }
            let lower = name.to_ascii_lowercase();
            if m.is_dir()
                && matches!(
                    lower.as_str(),
                    "target" | "node_modules" | "build" | "dist" | "vendor" | "__pycache__"
                )
            {
                continue;
            }
            if self
                .rules
                .iter()
                .rev()
                .map(|r| r.matched(&path, m.is_dir()))
                .find(|v| !v.is_none())
                .is_some_and(|v| v.is_ignore())
            {
                continue;
            }
            if m.is_dir() {
                self.visit(root, &path, cancelled)?;
                continue;
            }
            if !m.is_file()
                || m.len() > LIMIT
                || lower.ends_with(".pem")
                || lower.ends_with(".key")
                || matches!(
                    lower.as_str(),
                    "id_rsa" | "id_ed25519" | "credentials" | "credentials.json"
                )
            {
                continue;
            }
            let mut data = Vec::new();
            fs::File::open(&path)
                .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut data))
                .map_err(|_| SCAN_ERR)?;
            if data.len() as u64 > LIMIT {
                continue;
            }
            let Some(text) = decode(data) else { continue };
            self.bytes += text.len();
            if self.bytes > 16 * 1024 * 1024 || self.files.len() >= 10000 {
                return Err(FULL);
            }
            let key = path
                .strip_prefix(root)
                .map_err(|_| SCAN_ERR)?
                .to_str()
                .ok_or(SCAN_ERR)?
                .replace('\\', "/");
            self.files.insert(key, text);
        }
        self.rules.pop();
        Ok(())
    }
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
