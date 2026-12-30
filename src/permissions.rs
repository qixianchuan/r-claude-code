use crate::{USAGE, edit::Target, files, tools::Registry};
use std::path::Path;

pub fn registry(
    options: &[String],
    cancelled: &dyn Fn() -> bool,
) -> Result<Registry, &'static str> {
    let mut root = None;
    let mut trust = false;
    let mut editable = None;
    let mut names = Vec::new();
    let (mut project, mut trace, mut shell) = (false, false, false);
    let mut args = options.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--root" if root.is_none() => root = Some(Path::new(args.next().ok_or(USAGE)?)),
            "--allow-read" => names.push(args.next().ok_or(USAGE)?.clone()),
            "--allow-edit" if editable.is_none() => editable = Some(args.next().ok_or(USAGE)?),
            "--share-project" if !project => project = true,
            "--allow-shell" if !shell => shell = true,
            "--trace-tools" => trace = true,
            "--trust-rcc" if !trust => trust = true,
            _ => return Err(USAGE),
        }
    }
    if shell && (project || editable.is_some() || !names.is_empty()) {
        return Err("--allow-shell cannot be combined with file access flags");
    }
    let shell_root = if shell {
        let dir = root.ok_or(USAGE)?.canonicalize().map_err(|_| USAGE)?;
        if !dir.is_dir() {
            return Err(USAGE);
        }
        Some(dir)
    } else {
        None
    };
    let instructions = if trust {
        if editable.is_some() {
            return Err("--trust-rcc cannot be combined with --allow-edit");
        }
        let mut files = files::snapshot(root.ok_or(USAGE)?, vec!["RCC.md".into()])
            .ok_or("Cannot load trusted RCC.md")?;
        let text = files
            .remove("RCC.md")
            .filter(|s| s.len() <= 16384 && !s.trim().is_empty())
            .ok_or("RCC.md must be 1..16384 bytes of text")?;
        Some(text)
    } else {
        None
    };
    let mut target = None;
    let files = match (root, project, editable, names.is_empty()) {
        (Some(dir), false, Some(name), true) => {
            let t = Target::new(dir, name)?;
            let mut files = files::Files::new();
            if let Some(text) = t.read()? {
                files.insert(t.name.clone(), text);
            }
            target = Some(t);
            files
        }
        (Some(dir), true, None, true) => files::project_until(dir, cancelled)?,
        (Some(dir), false, None, false) => {
            files::snapshot(dir, names).ok_or("Read authorization rejected")?
        }
        (None, false, None, true) => files::Files::new(),
        (Some(_), false, None, true) if trust || shell => files::Files::new(),
        _ => return Err(USAGE),
    };
    Ok(Registry {
        instructions,
        files,
        project,
        trace,
        target,
        shell: shell_root,
        read_first: false,
    })
}
