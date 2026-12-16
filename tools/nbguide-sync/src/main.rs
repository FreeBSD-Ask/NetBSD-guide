//! Manual upstream sync helper for the NetBSD Guide translation.
//!
//! Commands are intentionally manual: fetch, status, diff, report, lock.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const CVSWEB_HOST: &str = "cvsweb.netbsd.org";
const CVSWEB_BASE: &str = "https://cvsweb.netbsd.org/bsdweb.cgi";
const FILES: &[(&str, &str)] = &[
    ("netbsd.xml", "guide"),
    ("chapters.ent", "guide"),
    ("preface.xml", "guide"),
    ("chap-intro.xml", "guide"),
    ("chap-inst.xml", "guide"),
    ("chap-exinst.xml", "guide"),
    ("chap-upgrading.xml", "guide"),
    ("chap-boot.xml", "guide"),
    ("chap-edit.xml", "guide"),
    ("chap-rc.xml", "guide"),
    ("chap-cons.xml", "guide"),
    ("chap-x.xml", "guide"),
    ("chap-audio.xml", "guide"),
    ("chap-power.xml", "guide"),
    ("chap-print.xml", "guide"),
    ("chap-rmmedia.xml", "guide"),
    ("chap-cgd.xml", "guide"),
    ("chap-ccd.xml", "guide"),
    ("chap-rf.xml", "guide"),
    ("chap-lvm.xml", "guide"),
    ("chap-pam.xml", "guide"),
    ("chap-tuning.xml", "guide"),
    ("chap-veriexec.xml", "guide"),
    ("chap-bluetooth.xml", "guide"),
    ("chap-misc.xml", "guide"),
    ("chap-net-intro.xml", "guide"),
    ("chap-net-practice.xml", "guide"),
    ("chap-inetd.xml", "guide"),
    ("chap-dns.xml", "guide"),
    ("chap-mail.xml", "guide"),
    ("chap-carp.xml", "guide"),
    ("chap-net-services.xml", "guide"),
    ("chap-virt.xml", "guide"),
    ("chap-linux.xml", "guide"),
    ("chap-fetch.xml", "guide"),
    ("chap-build.xml", "guide"),
    ("chap-kernel.xml", "guide"),
    ("chap-updating.xml", "guide"),
    ("chap-inst-media.xml", "guide"),
    ("appendix.xml", "guide"),
    ("ap-contrib.xml", "guide"),
    ("ap-xml.xml", "guide"),
    ("ap-ack.xml", "guide"),
    ("ap-biblio.xml", "guide"),
    ("man-refs.ent", "share"),
    ("misc.ent", "share"),
    ("pam_app.c", "derived"),
    ("pam_module.c", "derived"),
    ("pam_conv.c", "derived"),
];

#[derive(Parser)]
struct Cli {
    #[arg(long, default_value = ".")]
    root: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Generate source-lock.toml from the current en/ snapshot.
    Lock,
    /// Download upstream HEAD files into .work/upstream/HEAD/.
    Fetch {
        /// Keep files already present in the snapshot and fetch only missing ones.
        #[arg(long)]
        resume: bool,
    },
    /// Compare upstream HEAD with source-lock.toml and en/.
    Status,
    /// Write a unified diff of changed files to .work/sync/<date>/changes.md.
    Diff,
    /// Map changed source files to translated Markdown files.
    Report,
}

#[derive(Serialize, Deserialize, Clone)]
struct LockFile {
    file: Vec<LockEntry>,
}

#[derive(Serialize, Deserialize, Clone)]
struct LockEntry {
    path: String,
    origin: String,
    rev: Option<String>,
    date: Option<String>,
    author: Option<String>,
    sha256: String,
    tag: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct StructureMap {
    chapter: Vec<MapChapter>,
}

#[derive(Serialize, Deserialize)]
struct MapChapter {
    source: String,
    dir: String,
    number: String,
    title: String,
    readme: String,
    section: Vec<MapSection>,
}

#[derive(Serialize, Deserialize)]
struct MapSection {
    id: Option<String>,
    number: String,
    title: String,
    path: String,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Lock => cmd_lock(&cli.root),
        Command::Fetch { resume } => cmd_fetch(&cli.root, resume),
        Command::Status => cmd_status(&cli.root),
        Command::Diff => cmd_diff(&cli.root),
        Command::Report => cmd_report(&cli.root),
    }
}

fn cmd_lock(root: &Path) -> Result<()> {
    let en = root.join("en");
    let mut entries = Vec::new();
    for (path, origin) in FILES {
        let file = en.join(path);
        let raw = fs::read_to_string(&file)
            .with_context(|| format!("read {}", file.display()))?;
        entries.push(LockEntry {
            path: path.to_string(),
            origin: origin.to_string(),
            rev: tag_field(&raw, 2),
            date: tag_field(&raw, 3),
            author: tag_field(&raw, 4),
            sha256: hex_sha256(&raw),
            tag: netbsd_tag(&raw),
        });
    }
    let lock = LockFile { file: entries };
    let text = toml::to_string_pretty(&lock)?;
    fs::write(root.join("source-lock.toml"), text)?;
    println!("source-lock.toml written: {} files", lock.file.len());
    Ok(())
}

fn cmd_fetch(root: &Path, resume: bool) -> Result<()> {
    let lock = read_lock(root)?;
    let dest = root.join(".work/upstream/HEAD");
    fs::create_dir_all(&dest)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .connect_timeout(std::time::Duration::from_secs(30))
        .user_agent("nbguide-sync/0.1 (manual upstream sync)")
        .build()?;
    let mut failures = Vec::new();
    for entry in &lock.file {
        if entry.origin == "derived" {
            continue;
        }
        let cached = dest.join(&entry.path);
        if resume && cached.is_file() && cached.metadata().is_ok_and(|meta| meta.len() > 0) {
            println!("cached {}", entry.path);
            continue;
        }
        let url = url_for(entry)?;
        match fetch_text(&client, &url) {
            Ok(text) => {
                fs::write(dest.join(&entry.path), text)?;
                println!("fetched {}", entry.path);
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            Err(error) => {
                eprintln!("failed {}: {error:#}", entry.path);
                failures.push(entry.path.clone());
            }
        }
    }
    if !failures.is_empty() {
        bail!(
            "{} 个文件下载失败：{}；请重新运行 fetch 以重试",
            failures.len(),
            failures.join(", ")
        );
    }
    println!("fetch complete: {}", dest.display());
    Ok(())
}

/// Download one CVSweb file, retrying transient timeouts and 5xx responses.
fn fetch_text(client: &reqwest::blocking::Client, url: &str) -> Result<String> {
    const ATTEMPTS: usize = 3;
    let mut last_error = String::new();
    for attempt in 0..ATTEMPTS {
        let result = (|| -> Result<String> {
            let response = client
                .get(url)
                .header("Accept-Encoding", "identity")
                .send()?;
            if !response.status().is_success() {
                bail!("HTTP {}", response.status());
            }
            let bytes = response.bytes()?;
            let text = String::from_utf8(bytes.to_vec())
                .with_context(|| format!("non-UTF-8 response for {url}"))?;
            let head = text.trim_start().to_ascii_lowercase();
            if head.starts_with("<!doctype html") || head.starts_with("<html") {
                bail!("HTML error page");
            }
            Ok(text)
        })();
        match result {
            Ok(text) => return Ok(text),
            Err(error) => {
                last_error = format!("{error:#}");
                if attempt + 1 < ATTEMPTS {
                    let wait = std::time::Duration::from_secs(2 * (attempt as u64 + 1));
                    eprintln!("retry {url} after {wait:?}: {last_error}");
                    std::thread::sleep(wait);
                }
            }
        }
    }
    bail!("GET {url} failed after {ATTEMPTS} attempts: {last_error}")
}

fn cmd_status(root: &Path) -> Result<()> {
    let lock = read_lock(root)?;
    let head = root.join(".work/upstream/HEAD");
    let mut changed = 0usize;
    let mut missing = 0usize;
    let mut integrity = 0usize;
    println!("path\trev\tdate\tstate");
    for entry in &lock.file {
        let local = root.join("en").join(&entry.path);
        if local.is_file() {
            let raw = fs::read_to_string(&local)?;
            if hex_sha256(&raw) != entry.sha256 {
                integrity += 1;
                println!("{}\t-\t-\ten/ 与锁清单不一致", entry.path);
            }
        } else {
            integrity += 1;
            println!("{}\t-\t-\ten/ 缺文件", entry.path);
        }
        if entry.origin == "derived" {
            continue;
        }
        let fetched = head.join(&entry.path);
        if !fetched.is_file() {
            missing += 1;
            println!("{}\t-\t-\tHEAD 未取回", entry.path);
            continue;
        }
        let raw = fs::read_to_string(&fetched)?;
        let rev = tag_field(&raw, 2);
        let date = tag_field(&raw, 3);
        let same = rev == entry.rev
            && date == entry.date
            && hex_sha256(&raw) == entry.sha256;
        if !same {
            changed += 1;
            println!(
                "{}\t{}\t{}\t变化 → {}\t{}",
                entry.path,
                entry.rev.as_deref().unwrap_or("-"),
                entry.date.as_deref().unwrap_or("-"),
                rev.as_deref().unwrap_or("-"),
                date.as_deref().unwrap_or("-"),
            );
        }
    }
    println!(
        "合计：变化 {}，未取回 {}，快照完整性问题 {}",
        changed, missing, integrity
    );
    Ok(())
}

fn cmd_diff(root: &Path) -> Result<()> {
    let lock = read_lock(root)?;
    let head = root.join(".work/upstream/HEAD");
    let sync_dir = root.join(".work/sync").join(today());
    fs::create_dir_all(&sync_dir)?;
    let mut out = String::from("# 上游差异\n\n");
    let mut files = 0usize;
    for entry in &lock.file {
        if entry.origin == "derived" {
            continue;
        }
        let old_path = root.join("en").join(&entry.path);
        let new_path = head.join(&entry.path);
        if !new_path.is_file() {
            continue;
        }
        let old = fs::read_to_string(&old_path).unwrap_or_default();
        let new = fs::read_to_string(&new_path)?;
        if old == new {
            continue;
        }
        files += 1;
        out.push_str(&format!("## {}\n\n", entry.path));
        out.push_str("```diff\n");
        out.push_str(&unified_diff(&old, &new));
        out.push_str("```\n\n");
    }
    if files == 0 {
        out.push_str("没有检测到差异（请先运行 fetch）。\n");
    }
    let path = sync_dir.join("changes.md");
    fs::write(&path, out)?;
    println!("diff written: {} ({} files)", path.display(), files);
    Ok(())
}

fn cmd_report(root: &Path) -> Result<()> {
    let lock = read_lock(root)?;
    let head = root.join(".work/upstream/HEAD");
    let map_path = root.join("structure-map.toml");
    let map: StructureMap = toml::from_str(
        &fs::read_to_string(&map_path)
            .with_context(|| format!("read {}", map_path.display()))?,
    )?;
    let mut changed_sources = BTreeMap::new();
    for entry in &lock.file {
        if entry.origin == "derived" {
            continue;
        }
        let old_path = root.join("en").join(&entry.path);
        let new_path = head.join(&entry.path);
        if !new_path.is_file() {
            continue;
        }
        let old = fs::read_to_string(&old_path).unwrap_or_default();
        let new = fs::read_to_string(&new_path)?;
        if old != new {
            changed_sources.insert(entry.path.clone(), true);
        }
    }
    let sync_dir = root.join(".work/sync").join(today());
    fs::create_dir_all(&sync_dir)?;
    let mut out = String::from("# 待复核译文清单\n\n");
    if changed_sources.is_empty() {
        out.push_str("没有检测到变化（请先运行 fetch）。\n");
    }
    for (source, _) in &changed_sources {
        if let Some(chapter) = map.chapter.iter().find(|c| &c.source == source) {
            out.push_str(&format!(
                "\n## {} — {}\n\n",
                source, chapter.title
            ));
            out.push_str(&format!("- [ ] {}\n", chapter.readme));
            for section in &chapter.section {
                out.push_str(&format!(
                    "- [ ] {} {}（{}）\n",
                    section.number, section.title, section.path
                ));
            }
        } else {
            out.push_str(&format!("\n## {}（未在 structure-map.toml 中映射）\n\n", source));
        }
    }
    let path = sync_dir.join("report.md");
    fs::write(&path, out)?;
    println!(
        "report written: {} ({} changed sources)",
        path.display(),
        changed_sources.len()
    );
    Ok(())
}

fn read_lock(root: &Path) -> Result<LockFile> {
    let path = root.join("source-lock.toml");
    let text = fs::read_to_string(&path)
        .with_context(|| format!("read {}", path.display()))?;
    Ok(toml::from_str(&text)?)
}

fn url_for(entry: &LockEntry) -> Result<String> {
    let relative = match entry.origin.as_str() {
        "guide" => format!("~checkout~/htdocs/docs/guide/en/{}", entry.path),
        "share" => format!("~checkout~/htdocs/share/xml/{}", entry.path),
        other => bail!("unknown origin {other}"),
    };
    let url = format!("{CVSWEB_BASE}/{relative}?rev=HEAD&content-type=text/plain");
    let parsed = url::Url::parse(&url)?;
    if parsed.scheme() != "https" {
        bail!("refusing non-https URL: {url}");
    }
    if parsed.host_str() != Some(CVSWEB_HOST) {
        bail!("refusing host outside allowlist: {url}");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("refusing URL with credentials: {url}");
    }
    Ok(url)
}

fn netbsd_tag(raw: &str) -> Option<String> {
    let re = Regex::new(r"\$NetBSD: [^$]*\$").expect("tag regex");
    re.find(raw).map(|m| m.as_str().to_string())
}

fn tag_field(raw: &str, index: usize) -> Option<String> {
    let tag = netbsd_tag(raw)?;
    let inner = tag
        .trim_start_matches("$NetBSD: ")
        .trim_end_matches('$')
        .trim();
    let mut parts = inner.split_whitespace();
    let _file = parts.next()?;
    let rev = parts.next()?;
    let date = parts.next()?;
    let time = parts.next()?;
    let author = parts.next()?;
    match index {
        2 => Some(rev.to_string()),
        3 => Some(format!("{date} {time}")),
        4 => Some(author.to_string()),
        _ => None,
    }
}

fn hex_sha256(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn unified_diff(old: &str, new: &str) -> String {
    let diff = similar::TextDiff::from_lines(old, new);
    diff.unified_diff().context_radius(3).to_string()
}

fn today() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}",
        now.year(),
        now.month() as u8,
        now.day()
    )
}
