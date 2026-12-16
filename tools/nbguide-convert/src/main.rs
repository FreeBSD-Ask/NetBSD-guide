//! Convert the pinned NetBSD Guide DocBook snapshot to per-section Markdown.

mod entities;
mod outline;
mod preprocess;
mod render;
mod slug;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use roxmltree::Node;
use serde::Serialize;

use crate::entities::EntityMap;
use crate::outline::{ChapterOutline, Kind};
use crate::render::Renderer;

struct ChapterSpec {
    source: &'static str,
    dir: &'static str,
    number: &'static str,
    kind: Kind,
}

struct PartSpec {
    file: &'static str,
    roman: &'static str,
    title: &'static str,
    chapters: &'static [usize],
}

const CHAPTERS: &[ChapterSpec] = &[
    ChapterSpec { source: "chap-intro.xml", dir: "chap-intro", number: "1", kind: Kind::Chapter },
    ChapterSpec { source: "chap-inst.xml", dir: "chap-inst", number: "2", kind: Kind::Chapter },
    ChapterSpec { source: "chap-exinst.xml", dir: "chap-exinst", number: "3", kind: Kind::Chapter },
    ChapterSpec { source: "chap-upgrading.xml", dir: "chap-upgrading", number: "4", kind: Kind::Chapter },
    ChapterSpec { source: "chap-boot.xml", dir: "chap-boot", number: "5", kind: Kind::Chapter },
    ChapterSpec { source: "chap-edit.xml", dir: "chap-edit", number: "6", kind: Kind::Chapter },
    ChapterSpec { source: "chap-rc.xml", dir: "chap-rc", number: "7", kind: Kind::Chapter },
    ChapterSpec { source: "chap-cons.xml", dir: "chap-cons", number: "8", kind: Kind::Chapter },
    ChapterSpec { source: "chap-x.xml", dir: "chap-x", number: "9", kind: Kind::Chapter },
    ChapterSpec { source: "chap-audio.xml", dir: "chap-audio", number: "10", kind: Kind::Chapter },
    ChapterSpec { source: "chap-power.xml", dir: "chap-power", number: "11", kind: Kind::Chapter },
    ChapterSpec { source: "chap-print.xml", dir: "chap-print", number: "12", kind: Kind::Chapter },
    ChapterSpec { source: "chap-rmmedia.xml", dir: "chap-rmmedia", number: "13", kind: Kind::Chapter },
    ChapterSpec { source: "chap-cgd.xml", dir: "chap-cgd", number: "14", kind: Kind::Chapter },
    ChapterSpec { source: "chap-ccd.xml", dir: "chap-ccd", number: "15", kind: Kind::Chapter },
    ChapterSpec { source: "chap-rf.xml", dir: "chap-rf", number: "16", kind: Kind::Chapter },
    ChapterSpec { source: "chap-lvm.xml", dir: "chap-lvm", number: "17", kind: Kind::Chapter },
    ChapterSpec { source: "chap-pam.xml", dir: "chap-pam", number: "18", kind: Kind::Chapter },
    ChapterSpec { source: "chap-tuning.xml", dir: "chap-tuning", number: "19", kind: Kind::Chapter },
    ChapterSpec { source: "chap-veriexec.xml", dir: "chap-veriexec", number: "20", kind: Kind::Chapter },
    ChapterSpec { source: "chap-bluetooth.xml", dir: "chap-bluetooth", number: "21", kind: Kind::Chapter },
    ChapterSpec { source: "chap-misc.xml", dir: "chap-misc", number: "22", kind: Kind::Chapter },
    ChapterSpec { source: "chap-net-intro.xml", dir: "chap-net-intro", number: "23", kind: Kind::Chapter },
    ChapterSpec { source: "chap-net-practice.xml", dir: "chap-net-practice", number: "24", kind: Kind::Chapter },
    ChapterSpec { source: "chap-inetd.xml", dir: "chap-inetd", number: "25", kind: Kind::Chapter },
    ChapterSpec { source: "chap-dns.xml", dir: "chap-dns", number: "26", kind: Kind::Chapter },
    ChapterSpec { source: "chap-mail.xml", dir: "chap-mail", number: "27", kind: Kind::Chapter },
    ChapterSpec { source: "chap-carp.xml", dir: "chap-carp", number: "28", kind: Kind::Chapter },
    ChapterSpec { source: "chap-net-services.xml", dir: "chap-net-services", number: "29", kind: Kind::Chapter },
    ChapterSpec { source: "chap-virt.xml", dir: "chap-virt", number: "30", kind: Kind::Chapter },
    ChapterSpec { source: "chap-linux.xml", dir: "chap-linux", number: "31", kind: Kind::Chapter },
    ChapterSpec { source: "chap-fetch.xml", dir: "chap-fetch", number: "32", kind: Kind::Chapter },
    ChapterSpec { source: "chap-build.xml", dir: "chap-build", number: "33", kind: Kind::Chapter },
    ChapterSpec { source: "chap-kernel.xml", dir: "chap-kernel", number: "34", kind: Kind::Chapter },
    ChapterSpec { source: "chap-updating.xml", dir: "chap-updating", number: "35", kind: Kind::Chapter },
    ChapterSpec { source: "chap-inst-media.xml", dir: "chap-inst-media", number: "36", kind: Kind::Chapter },
];

const APPENDICES: &[ChapterSpec] = &[
    ChapterSpec { source: "appendix.xml", dir: "appendix", number: "A", kind: Kind::Appendix },
    ChapterSpec { source: "ap-contrib.xml", dir: "ap-contrib", number: "B", kind: Kind::Appendix },
    ChapterSpec { source: "ap-xml.xml", dir: "ap-xml", number: "C", kind: Kind::Appendix },
    ChapterSpec { source: "ap-ack.xml", dir: "ap-ack", number: "D", kind: Kind::Appendix },
    ChapterSpec { source: "ap-biblio.xml", dir: "ap-biblio", number: "E", kind: Kind::Appendix },
];

const PARTS: &[PartSpec] = &[
    PartSpec { file: "part-about.md", roman: "I", title: "About NetBSD", chapters: &[0] },
    PartSpec { file: "part-install.md", roman: "II", title: "System installation and related issues", chapters: &[1, 2, 3] },
    PartSpec {
        file: "part-config.md",
        roman: "III",
        title: "System configuration, administration and tuning",
        chapters: &[4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21],
    },
    PartSpec {
        file: "part-net.md",
        roman: "IV",
        title: "Networking and related issues",
        chapters: &[22, 23, 24, 25, 26, 27, 28],
    },
    PartSpec { file: "part-virt.md", roman: "V", title: "Virtualization and emulation", chapters: &[29, 30] },
    PartSpec {
        file: "part-compile.md",
        roman: "VI",
        title: "Building the system",
        chapters: &[31, 32, 33, 34, 35],
    },
];

#[derive(Serialize)]
struct MapFile {
    chapter: Vec<MapChapter>,
}

#[derive(Serialize)]
struct MapChapter {
    source: String,
    dir: String,
    number: String,
    title: String,
    readme: String,
    section: Vec<MapSection>,
}

#[derive(Serialize)]
struct MapSection {
    id: Option<String>,
    number: String,
    title: String,
    path: String,
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let src = PathBuf::from(args.next().unwrap_or_else(|| "en".to_string()));
    let out = PathBuf::from(args.next().unwrap_or_else(|| ".".to_string()));
    let map_path = PathBuf::from(
        args.next()
            .unwrap_or_else(|| "structure-map.toml".to_string()),
    );
    let outline_path = PathBuf::from(
        args.next()
            .unwrap_or_else(|| ".work/audit/outline.md".to_string()),
    );

    let entities = EntityMap::load(&src)?;
    let mut warnings = Vec::new();
    let mut prepared: HashMap<&'static str, String> = HashMap::new();
    let mut outlines: Vec<ChapterOutline> = Vec::new();
    let mut all_ids = HashMap::new();

    let mut specs: Vec<(&'static ChapterSpec, &'static str)> = Vec::new();
    for spec in CHAPTERS {
        specs.push((spec, "chapter"));
    }
    for spec in APPENDICES {
        specs.push((spec, "appendix"));
    }

    let preface_spec = ChapterSpec {
        source: "preface.xml",
        dir: "preface",
        number: "",
        kind: Kind::Preface,
    };
    let mut with_preface = vec![(&preface_spec, "preface")];
    with_preface.extend(specs.iter().copied());

    for (spec, _) in &with_preface {
        let path = src.join(spec.source);
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("read source {}", path.display()))?;
        let prepared_text = preprocess::prepare(&raw, &src, &entities, &mut warnings)?;
        let doc = roxmltree::Document::parse(&prepared_text)
            .with_context(|| format!("parse {}", spec.source))?;
        let chapter = outline::build(spec.source, &doc, spec.dir, spec.number, spec.kind);
        for (id, target) in &chapter.ids {
            all_ids.insert(id.clone(), outline::IdTarget {
                kind: target.kind,
                number: target.number.clone(),
                title: target.title.clone(),
                path: target.path.clone(),
            });
        }
        outlines.push(chapter);
        prepared.insert(spec.source, prepared_text);
    }

    let mut map_chapters = Vec::new();
    let mut outline_md = String::from("# 结构大纲\n\n");
    outline_md.push_str("源快照：见 source-lock.toml\n\n");

    for (idx, (spec, _)) in with_preface.iter().enumerate() {
        let chapter = &outlines[idx];
        let prepared_text = prepared
            .get(spec.source)
            .expect("prepared source");
        let doc = roxmltree::Document::parse(prepared_text)?;
        let root = doc.root_element();
        let dir = out.join(spec.dir);
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("create dir {}", dir.display()))?;

        let heading = match spec.kind {
            Kind::Chapter => format!("Chapter {}. {}", spec.number, chapter.title),
            Kind::Appendix => format!("Appendix {}. {}", spec.number, chapter.title),
            Kind::Preface => chapter.title.clone(),
        };
        let mut counters = render::Counters::default();
        let mut renderer = Renderer::new(
            &all_ids,
            spec.number,
            &chapter.readme,
            &mut counters,
            &mut warnings,
        );
        let readme = renderer.render_readme(&root, &heading);
        write_file(&out.join(&chapter.readme), &readme)?;

        outline_md.push_str(&format!(
            "\n{} `{}` — {}\n",
            heading, chapter.readme, chapter.title
        ));

        let mut top_index = 0usize;
        for (_sidx, section) in chapter.sections.iter().enumerate() {
            if section.level != 1 {
                continue;
            }
            let current_index = top_index;
            top_index += 1;
            let node = find_top_section(root, section.id.as_deref(), current_index)
                .with_context(|| format!("locate section {} in {}", section.number, spec.source))?;
            let mut renderer = Renderer::new(
                &all_ids,
                spec.number,
                &section.path,
                &mut counters,
                &mut warnings,
            );
            let text = renderer.render_section(&node, &section.number, &section.title);
            write_file(&out.join(&section.path), &text)?;
            outline_md.push_str(&format!("  - {} {}\n", section.number, section.title));
        }

        map_chapters.push(MapChapter {
            source: chapter.source.clone(),
            dir: chapter.dir.clone(),
            number: chapter.number.clone(),
            title: chapter.title.clone(),
            readme: chapter.readme.clone(),
            section: chapter
                .sections
                .iter()
                .filter(|s| s.level == 1)
                .map(|s| MapSection {
                    id: s.id.clone(),
                    number: s.number.clone(),
                    title: s.title.clone(),
                    path: s.path.clone(),
                })
                .collect(),
        });
    }

    for part in PARTS {
        let mut text = format!("# Part {}. {}\n\n", part.roman, part.title);
        for chapter_index in part.chapters {
            let spec = &CHAPTERS[*chapter_index];
            let outline_idx = outlines
                .iter()
                .position(|c| c.source == spec.source)
                .expect("chapter outline present");
            let chapter = &outlines[outline_idx];
            text.push_str(&format!(
                "- [Chapter {}. {}]({})\n",
                spec.number, chapter.title, chapter.readme
            ));
        }
        text.push('\n');
        write_file(&out.join(part.file), &text)?;
    }

    let map = MapFile { chapter: map_chapters };
    let toml = toml::to_string_pretty(&map)?;
    std::fs::write(&map_path, toml)
        .with_context(|| format!("write {}", map_path.display()))?;

    if let Some(parent) = outline_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&outline_path, outline_md)
        .with_context(|| format!("write {}", outline_path.display()))?;

    let mut warning_file = String::new();
    for w in &warnings {
        warning_file.push_str(w);
        warning_file.push('\n');
    }
    std::fs::write(out.join(".work/audit/convert-warnings.txt"), warning_file).ok();

    println!(
        "converted {} files, {} section files, {} warnings",
        outlines.len(),
        map.chapter.iter().map(|c| c.section.len()).sum::<usize>(),
        warnings.len()
    );
    Ok(())
}

fn find_top_section<'a, 'input>(
    root: Node<'a, 'input>,
    id: Option<&str>,
    index: usize,
) -> Option<Node<'a, 'input>> {
    if let Some(id) = id {
        return root
            .descendants()
            .find(|n| n.is_element() && n.attribute("id") == Some(id));
    }
    root.children()
        .filter(Node::is_element)
        .filter(|n| matches!(n.tag_name().name(), "sect1" | "section"))
        .nth(index)
}

fn write_file(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, content)
        .with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

