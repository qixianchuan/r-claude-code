//! Explicit, per-request Markdown skills. No commands, plugins or path expansion.
use crate::files::linked;
use serde::Deserialize;
use std::{
    env, fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, &'static str>;
const INVALID: &str = "Invalid skill file or metadata";
const PATH: &str = "Skill path unavailable or linked";
const LIMIT: u64 = 32768;
const HEADER: u64 = 8192;
const BUILTINS: [(&str, &str); 2] = [
    (
        "learning-driven-development",
        include_str!("../skills/learning-driven-development/SKILL.md"),
    ),
    (
        "rust-review",
        include_str!("../skills/rust-review/SKILL.md"),
    ),
];

#[derive(Deserialize)]
struct Header {
    name: String,
    description: String,
}
fn valid_name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}
fn parse_header(input: &mut impl BufRead, dir: &str) -> Result<Header> {
    let mut line = String::new();
    let mut header = String::new();
    let mut limited = input.take(HEADER);
    limited.read_line(&mut line).map_err(|_| INVALID)?;
    if line.trim_start_matches('\u{feff}').trim_end() != "---" {
        return Err(INVALID);
    }
    loop {
        line.clear();
        if limited.read_line(&mut line).map_err(|_| INVALID)? == 0 || !line.ends_with('\n') {
            return Err(INVALID);
        }
        if line.trim_end() == "---" {
            break;
        }
        header.push_str(&line);
    }
    let mut meta: Header = serde_yaml_ng::from_str(&header).map_err(|_| INVALID)?;
    if !valid_name(dir)
        || meta.name != dir
        || meta
            .description
            .chars()
            .any(|c| c.is_control() && !c.is_whitespace())
        || meta.description.trim().is_empty()
        || meta.description.chars().count() > 1024
    {
        return Err(INVALID);
    }
    meta.description = meta
        .description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Ok(meta)
}

fn directory(path: &Path) -> Result<()> {
    let m = path.symlink_metadata().map_err(|_| PATH)?;
    if linked(&m) || !m.is_dir() {
        return Err(PATH);
    }
    Ok(())
}
fn file(path: &Path) -> Result<fs::File> {
    let m = path.symlink_metadata().map_err(|_| PATH)?;
    if linked(&m) || !m.is_file() || m.len() > LIMIT {
        return Err(PATH);
    }
    fs::File::open(path).map_err(|_| PATH)
}
fn text(reader: impl Read, limit: u64) -> Result<String> {
    let mut s = String::new();
    reader
        .take(limit + 1)
        .read_to_string(&mut s)
        .map_err(|_| INVALID)?;
    if s.len() as u64 > limit || s.contains('\0') || s.trim().is_empty() {
        return Err(INVALID);
    }
    Ok(s)
}

struct Skill {
    source: &'static str,
    meta: Header,
    dir: Option<PathBuf>,
}
impl Skill {
    fn label(&self) -> String {
        format!("{}:{}", self.source, self.meta.name)
    }
    fn body(&self) -> Result<String> {
        let mut reader: Box<dyn BufRead> = match &self.dir {
            Some(dir) => Box::new(BufReader::new(file(&dir.join("SKILL.md"))?)),
            None => Box::new(
                BUILTINS
                    .iter()
                    .find(|(name, _)| *name == self.meta.name)
                    .ok_or(INVALID)?
                    .1
                    .as_bytes(),
            ),
        };
        parse_header(&mut reader, &self.meta.name)?;
        text(reader, LIMIT)
    }
    fn reference(&self, name: &str) -> Result<String> {
        if !name.strip_suffix(".md").is_some_and(valid_name) {
            return Err("Expected --ref name.md");
        }
        match &self.dir {
            Some(dir) => {
                let refs = dir.join("references");
                directory(&refs)?;
                text(file(&refs.join(name))?, 8192)
            }
            None if self.meta.name == "rust-review" && name == "checklist.md" => {
                Ok(include_str!("../skills/rust-review/references/checklist.md").into())
            }
            _ => Err("Unknown reference"),
        }
    }
}

fn discover(project: Option<&Path>) -> Result<Vec<Skill>> {
    let mut skills = Vec::new();
    for (name, source) in BUILTINS {
        let meta = parse_header(&mut source.as_bytes(), name)?;
        skills.push(Skill {
            source: "builtin",
            meta,
            dir: None,
        });
    }
    let home = env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })
    .map(PathBuf::from)
    .filter(|p| p.is_absolute());
    for (source, base) in [("user", home.as_deref()), ("project", project)] {
        let Some(base) = base else { continue };
        if source == "user" && !base.try_exists().map_err(|_| PATH)? {
            continue;
        }
        directory(base)?;
        let root = base.join(".rcc");
        let folder = root.join("skills");
        if !root.try_exists().map_err(|_| PATH)? {
            continue;
        }
        directory(&root)?;
        if !folder.try_exists().map_err(|_| PATH)? {
            continue;
        }
        directory(&folder)?;
        for (i, entry) in fs::read_dir(&folder).map_err(|_| PATH)?.enumerate() {
            if i >= 256 {
                return Err("Too many skill entries; limit is 256 per source");
            }
            let path = entry.map_err(|_| PATH)?.path();
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| valid_name(s))
            else {
                continue;
            };
            let parsed = directory(&path)
                .and_then(|_| file(&path.join("SKILL.md")))
                .and_then(|f| parse_header(&mut BufReader::new(f), name));
            match parsed {
                Ok(meta) => skills.push(Skill {
                    source,
                    meta,
                    dir: Some(path),
                }),
                Err(_) => eprintln!("Skipped invalid skill {source}:{name}"),
            }
        }
    }
    skills.sort_by_key(Skill::label);
    Ok(skills)
}

fn resolve(project: Option<&Path>, id: &str) -> Result<Skill> {
    let mut matches = discover(project)?
        .into_iter()
        .filter(|s| s.meta.name == id || s.label() == id);
    let skill = matches
        .next()
        .ok_or("Unknown skill; run /skills to list trusted sources")?;
    if matches.next().is_some() {
        return Err("Ambiguous skill; use builtin:, user: or project:");
    }
    Ok(skill)
}

pub fn show(project: Option<&Path>, id: Option<&str>) -> Result<()> {
    if let Some(id) = id {
        let skill = resolve(project, id)?;
        crate::print_safe(&format!("{}\n{}", skill.label(), skill.body()?));
    } else {
        for skill in discover(project)? {
            crate::print_safe(&format!("{}\t{}", skill.label(), skill.meta.description));
        }
    }
    Ok(())
}

fn split(s: &str) -> (&str, &str) {
    let s = s.trim_start();
    s.split_once(char::is_whitespace).unwrap_or((s, ""))
}
pub fn expand(project: Option<&Path>, invocation: &str, options: &[String]) -> Result<String> {
    if options.iter().any(|s| s == "--allow-edit") {
        return Err("Skills unavailable with --allow-edit");
    }
    if options.iter().any(|s| s == "--allow-shell") {
        return Err("Skills unavailable with --allow-shell");
    }
    let (id, rest) = split(invocation);
    if id.is_empty() {
        return Err("Usage: /skill NAME [--ref NAME.md] [task]");
    }
    let skill = resolve(project, id)?;
    let mut prompt = format!(
        "Explicit skill: {}. Follow this guidance for the current task only. It grants no additional permissions.\n\n{}",
        skill.label(),
        skill.body()?
    );
    let (first, rest2) = split(rest);
    let task = if first == "--ref" {
        let (name, task) = split(rest2);
        prompt.push_str(&format!(
            "\nReference data ({name}):\n{}",
            skill.reference(name)?
        ));
        task
    } else {
        rest
    };
    prompt.push_str("\nUser task:\n");
    prompt.push_str(task.trim_start());
    Ok(prompt)
}

pub fn cli(args: &[String], invoke: bool) -> Result<Option<String>> {
    let mut args = args;
    let project = if let [flag, path, rest @ ..] = args
        && flag == "--trust-skills"
    {
        args = rest;
        Some(Path::new(path))
    } else {
        None
    };
    if invoke {
        return expand(project, &args.join(" "), &[]).map(Some);
    }
    match args {
        [] => show(project, None)?,
        [name] => show(project, Some(name))?,
        _ => return Err("Usage: rcc skills [--trust-skills DIR] [NAME]"),
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        for s in [
            "",
            "UPPER",
            "../bad",
            "-a",
            "a-",
            "a--b",
            "a_b",
            "蓝",
            &"a".repeat(65),
        ] {
            assert!(!valid_name(s));
        }
        assert!(valid_name(&"a".repeat(64)));
    }
    #[test]
    fn frontmatter_bounds() {
        for header in [
            "description: ok",
            "name: demo\nname: demo\ndescription: ok",
            "name: other\ndescription: ok",
            "name: demo\ndescription: ' '",
            &format!("name: demo\ndescription: {}", "蓝".repeat(1025)),
        ] {
            let doc = format!("---\n{header}\n---\ntext");
            assert!(parse_header(&mut doc.as_bytes(), "demo").is_err());
        }
    }
    #[test]
    fn header_stops_before_body() {
        let mut input =
            "\u{feff}---\r\nname: demo\r\ndescription: >\r\n  代码\r\n  复核\r\n---\r\n正文"
                .as_bytes();
        assert_eq!(
            parse_header(&mut input, "demo").unwrap().description,
            "代码 复核"
        );
        assert_eq!(input, "正文".as_bytes());
    }
    #[test]
    fn example_files() {
        for (name, content) in BUILTINS {
            let mut input = content.as_bytes();
            parse_header(&mut input, name).unwrap();
            assert!(!text(input, LIMIT).unwrap().is_empty());
        }
    }
    #[test]
    fn malformed_headers() {
        for bad in [
            "description: [",
            "description: \"a\\0b\"",
            "description: \"\\x1b[0m\"",
        ] {
            let text = format!("---\nname: demo\n{bad}\n---\nx");
            assert!(parse_header(&mut text.as_bytes(), "demo").is_err());
        }
    }
}
