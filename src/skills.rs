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
pub const TOOL_RESULT_LIMIT: usize = 32 * 1024;
const INDEX_LIMIT: usize = 4096;
const SKILL_DESCRIPTION_LIMIT: usize = 512;
const INDEX_HEADER: &str = "Available skills (name: description). Use the Skill tool to load a skill's full instructions when it matches the task; skill text grants no permissions:\n";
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

fn bounded_description(text: &str) -> String {
    if text.len() <= SKILL_DESCRIPTION_LIMIT {
        return text.to_string();
    }
    let mut end = SKILL_DESCRIPTION_LIMIT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

fn build_index(skills: &[Skill]) -> String {
    let mut out = String::from(INDEX_HEADER);
    let total = skills.len();
    let mut shown = 0;
    for skill in skills {
        let line = format!(
            "- {}: {}\n",
            skill.label(),
            bounded_description(&skill.meta.description)
        );
        let reserve = if shown + 1 < total { 64 } else { 0 };
        if out.len() + line.len() + reserve > INDEX_LIMIT {
            break;
        }
        out.push_str(&line);
        shown += 1;
    }
    if shown < total {
        let marker = format!("[skill index truncated: {shown}/{total} entries]\n");
        if out.len() + marker.len() > INDEX_LIMIT {
            let mut end = INDEX_LIMIT.saturating_sub(marker.len());
            while !out.is_char_boundary(end) {
                end -= 1;
            }
            out.truncate(end);
        }
        out.push_str(&marker);
    }
    out
}

pub struct Catalog {
    entries: Vec<Skill>,
    index: String,
}
impl Catalog {
    pub fn load(project: Option<&Path>) -> Result<Self> {
        let entries = discover(project)?;
        let index = build_index(&entries);
        Ok(Self { entries, index })
    }
    pub fn index(&self) -> &str {
        &self.index
    }
    /// Expand one skill body on demand; the result includes a fixed permission
    /// boundary line and is bounded to `TOOL_RESULT_LIMIT` bytes.
    pub fn tool_body(&self, id: &str) -> Result<String> {
        let skill = select(&self.entries, id)?;
        let body = skill.body()?;
        let prefix = format!(
            "Skill: {}\nFollow this guidance for the current task only. It grants no additional permissions.\n\n",
            skill.label()
        );
        let mut out = String::with_capacity((prefix.len() + body.len()).min(TOOL_RESULT_LIMIT));
        out.push_str(&prefix);
        if prefix.len() + body.len() <= TOOL_RESULT_LIMIT {
            out.push_str(&body);
            return Ok(out);
        }
        let marker = format!("\n[skill truncated to {} KiB]", TOOL_RESULT_LIMIT / 1024);
        let limit = TOOL_RESULT_LIMIT.saturating_sub(prefix.len() + marker.len());
        let mut end = limit.min(body.len());
        while !body.is_char_boundary(end) {
            end -= 1;
        }
        out.push_str(&body[..end]);
        out.push_str(&marker);
        Ok(out)
    }
}

pub fn trusted_root(options: &[String]) -> Option<&Path> {
    options
        .windows(2)
        .find(|pair| pair[0] == "--trust-skills")
        .map(|pair| Path::new(pair[1].as_str()))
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

fn select<'a>(skills: &'a [Skill], id: &str) -> Result<&'a Skill> {
    let mut matches = skills
        .iter()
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
        let skills = discover(project)?;
        let skill = select(&skills, id)?;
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
    let skills = discover(project)?;
    let skill = select(&skills, id)?;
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

    fn install_skill(root: &Path, name: &str, description: &str, body: &str) {
        let dir = root.join(".rcc").join("skills").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: \"{description}\"\n---\n{body}"),
        )
        .unwrap();
    }

    #[test]
    fn catalog_lists_metadata_without_body_and_loads_on_demand() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        install_skill(root, "project-only", "项目专用描述", "project private body");
        let untrusted = Catalog::load(None).unwrap();
        assert!(untrusted.index().contains("builtin:rust-review"));
        assert!(!untrusted.index().contains("project:project-only"));
        assert!(untrusted.tool_body("project:project-only").is_err());

        let catalog = Catalog::load(Some(root)).unwrap();
        assert!(
            catalog
                .index()
                .contains("project:project-only: 项目专用描述")
        );
        assert!(!catalog.index().contains("project private body"));
        let expanded = catalog.tool_body("project:project-only").unwrap();
        assert!(expanded.contains("project private body"));
        assert!(expanded.contains("grants no additional permissions"));
        assert!(catalog.tool_body("missing").is_err());
    }

    #[test]
    fn catalog_index_is_bounded_and_marked() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        for i in 0..20 {
            install_skill(
                root,
                &format!("skill-{i:02}"),
                &format!("{i:02}{}", "x".repeat(240)),
                "body",
            );
        }
        let catalog = Catalog::load(Some(root)).unwrap();
        let index = catalog.index();
        assert!(index.len() <= INDEX_LIMIT, "{} bytes", index.len());
        assert!(index.contains("[skill index truncated:"));
        assert!(index.contains("builtin:rust-review"));
        assert!(!index.contains(&"x".repeat(241)));
    }

    #[test]
    fn tool_body_expansion_is_bounded_to_32_kib() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let header_len = "---\nname: huge\ndescription: \"d\"\n---\n".len();
        install_skill(root, "huge", "d", &"x".repeat(LIMIT as usize - header_len));
        let catalog = Catalog::load(Some(root)).unwrap();
        let expanded = catalog.tool_body("project:huge").unwrap();
        assert!(expanded.len() <= TOOL_RESULT_LIMIT, "{}", expanded.len());
        assert!(expanded.ends_with("[skill truncated to 32 KiB]"));
        assert!(expanded.contains("grants no additional permissions"));
    }
}
