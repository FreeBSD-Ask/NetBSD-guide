//! Quality checks and mechanical fixes for the NetBSD Guide translation.
//!
//! The man-page rule from `AGENTS.md` is: the first mention of `foo(8)` in a
//! file is a link to man.netbsd.org, later mentions are plain text. This tool
//! enforces that rule in both directions: it promotes the first plain mention
//! and demotes later links. It never edits code fences or headings.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use regex::Regex;

const SKIP_DIRS: &[&str] = &[
    ".git",
    ".github",
    ".work",
    "en",
    "images",
    "target",
    "tools",
];

/// Source errors must not become dead links. `config(8)` is a typo in the
/// source; NetBSD's config manual page is section 1.
const NO_LINK: &[(&str, &str)] = &[("config", "8")];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut root = PathBuf::from(".");
    let mut action = String::from("check-man-links");

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => {
                root = args
                    .next()
                    .map(PathBuf::from)
                    .ok_or("--root requires a path")?;
            }
            "check-man-links" | "fix-man-links" => action = arg,
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }

    let files = collect_markdown(&root)?;
    let man_link = Regex::new(
        r"\[([A-Za-z0-9_.\-]+)\((\d+)\)\]\((?i:https?://man\.netbsd\.org/[^)\s]+)\)",
    )?;
    let man_plain = Regex::new(r"([A-Za-z0-9_.\-]+)\((\d+)\)")?;
    let any_link = Regex::new(r"\[[^\]]*\]\([^)]*\)")?;

    let fix = action == "fix-man-links";
    let mut problem_files = 0usize;
    let mut problems = 0usize;
    let mut fixed = 0usize;

    for path in &files {
        let text = fs::read_to_string(path)?;
        let (rewritten, count, changed) =
            rewrite(&text, &man_link, &man_plain, &any_link, fix);
        if count > 0 {
            problem_files += 1;
            problems += count;
            if !fix {
                println!("{}: {} 处手册页链接不规范", path.display(), count);
            }
        }
        if fix && changed > 0 {
            fs::write(path, rewritten)?;
            fixed += changed;
        }
    }

    if fix {
        println!(
            "修复 {fixed} 处手册页链接，涉及 {problem_files} 个文件；扫描 {files_total} 个 Markdown 文件。",
            files_total = files.len()
        );
    } else {
        println!(
            "发现 {problems} 处手册页链接不规范，涉及 {problem_files} 个文件；扫描 {files_total} 个 Markdown 文件。",
            files_total = files.len()
        );
        if problems > 0 {
            std::process::exit(1);
        }
    }

    Ok(())
}

fn print_usage() {
    println!(
        "用法: nbguide-qa [--root 路径] [check-man-links|fix-man-links]\n\
         默认执行 check-man-links；发现问题时以非零状态退出。"
    );
}

fn collect_markdown(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    walk(root, &mut files)?;
    files.sort();
    Ok(files)
}

fn walk(dir: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            if SKIP_DIRS.iter().any(|skip| name == *skip) {
                continue;
            }
            walk(&path, files)?;
        } else if path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Link,
    Plain,
}

struct Event {
    line: usize,
    start: usize,
    end: usize,
    kind: Kind,
    name: String,
    section: String,
}

fn key(event: &Event) -> String {
    format!("{}\u{0}{}", event.name.to_ascii_lowercase(), event.section)
}

/// Rewrite the man-page links in one file. Returns the rewritten text, the
/// number of rule violations, and the number of edits applied.
fn rewrite(
    text: &str,
    man_link: &Regex,
    man_plain: &Regex,
    any_link: &Regex,
    apply: bool,
) -> (String, usize, usize) {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut events = Vec::new();
    let mut in_fence = false;

    for (idx, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || is_heading(line) {
            continue;
        }

        let mut link_spans = Vec::new();
        for span in any_link.find_iter(line) {
            if !in_code(line, span.start()) {
                link_spans.push((span.start(), span.end()));
            }
        }
        for caps in man_link.captures_iter(line) {
            let Some(full) = caps.get(0) else { continue };
            if in_code(line, full.start()) {
                continue;
            }
            events.push(Event {
                line: idx,
                start: full.start(),
                end: full.end(),
                kind: Kind::Link,
                name: caps[1].to_string(),
                section: caps[2].to_string(),
            });
        }

        for caps in man_plain.captures_iter(line) {
            let Some(full) = caps.get(0) else { continue };
            if in_code(line, full.start())
                || link_spans
                    .iter()
                    .any(|(start, end)| *start <= full.start() && full.start() < *end)
            {
                continue;
            }
            events.push(Event {
                line: idx,
                start: full.start(),
                end: full.end(),
                kind: Kind::Plain,
                name: caps[1].to_string(),
                section: caps[2].to_string(),
            });
        }
    }

    let mut first: HashMap<String, usize> = HashMap::new();
    for (index, event) in events.iter().enumerate() {
        first.entry(key(event)).or_insert(index);
    }

    let mut edits: Vec<(usize, usize, usize, String)> = Vec::new();
    let mut problems = 0usize;
    for (index, event) in events.iter().enumerate() {
        let is_first = first.get(&key(event)).is_some_and(|first| *first == index);
        let linkable = !NO_LINK
            .iter()
            .any(|(name, section)| event.name.eq_ignore_ascii_case(name) && event.section == *section);

        if event.kind == Kind::Plain && is_first && linkable {
            let label = format!("{}({})", event.name, event.section);
            let url = format!(
                "https://man.netbsd.org/{}.{}",
                event.name.to_ascii_lowercase(),
                event.section
            );
            edits.push((
                event.line,
                event.start,
                event.end,
                format!("[{label}]({url})"),
            ));
            problems += 1;
        } else if event.kind == Kind::Link && !is_first {
            edits.push((
                event.line,
                event.start,
                event.end,
                format!("{}({})", event.name, event.section),
            ));
            problems += 1;
        }
    }

    if !apply {
        return (text.to_string(), problems, 0);
    }

    let mut output = String::with_capacity(text.len());
    let mut by_line: HashMap<usize, Vec<(usize, usize, String)>> = HashMap::new();
    for (line, start, end, replacement) in edits {
        by_line.entry(line).or_default().push((start, end, replacement));
    }
    for (idx, line) in lines.iter().enumerate() {
        let mut line_edits = by_line.remove(&idx).unwrap_or_default();
        line_edits.sort_by(|a, b| b.0.cmp(&a.0));
        let mut text = (*line).to_string();
        for (start, end, replacement) in line_edits {
            text.replace_range(start..end, &replacement);
        }
        output.push_str(&text);
    }

    (output, problems, problems)
}

fn is_heading(line: &str) -> bool {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    (1..=6).contains(&hashes) && trimmed.chars().nth(hashes) == Some(' ')
}

/// True when the byte offset is inside a backtick code span on this line.
fn in_code(line: &str, offset: usize) -> bool {
    line[..offset].matches('`').count() % 2 == 1
}
