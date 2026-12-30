use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Component, Path},
};

pub type Files = BTreeMap<String, String>;
const LIMIT: u64 = 65536;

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
            if meta.is_symlink() {
                return None;
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    return None;
                }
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
