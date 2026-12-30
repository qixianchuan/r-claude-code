use crate::{USAGE, edit::Target, files, tools::Registry};
use std::path::Path;

pub fn registry(options: &[String]) -> Result<Registry, &'static str> {
    let mut root = None;
    let mut editable = None;
    let mut names = Vec::new();
    let (mut project, mut trace) = (false, false);
    let mut args = options.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--root" if root.is_none() => root = Some(Path::new(args.next().ok_or(USAGE)?)),
            "--allow-read" => names.push(args.next().ok_or(USAGE)?.clone()),
            "--allow-edit" if editable.is_none() => editable = Some(args.next().ok_or(USAGE)?),
            "--share-project" if !project => project = true,
            "--trace-tools" => trace = true,
            _ => return Err(USAGE),
        }
    }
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
        (Some(dir), true, None, true) => files::project(dir)?,
        (Some(dir), false, None, false) => {
            files::snapshot(dir, names).ok_or("Read authorization rejected")?
        }
        (None, false, None, true) => files::Files::new(),
        _ => return Err(USAGE),
    };
    Ok(Registry {
        files,
        project,
        trace,
        target,
        read_first: false,
    })
}
