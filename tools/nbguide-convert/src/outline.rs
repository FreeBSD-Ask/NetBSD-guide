//! First pass: chapter/section numbering, output paths, and id targets.

use std::collections::{HashMap, HashSet};

use roxmltree::{Document, Node};

use crate::slug::slugify;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Chapter,
    Preface,
    Appendix,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    Chapter,
    Section,
    Figure,
    Table,
    Example,
    Other,
}

pub struct IdTarget {
    pub kind: TargetKind,
    pub number: Option<String>,
    pub title: String,
    pub path: String,
}

pub struct SectionOutline {
    pub id: Option<String>,
    pub number: String,
    pub title: String,
    pub path: String,
    pub level: u8,
}

pub struct ChapterOutline {
    pub source: String,
    pub dir: String,
    pub number: String,
    pub title: String,
    pub kind: Kind,
    pub readme: String,
    pub sections: Vec<SectionOutline>,
    pub ids: HashMap<String, IdTarget>,
    pub has_intro: bool,
    pub figure_count: usize,
    pub table_count: usize,
    pub example_count: usize,
}

pub fn build(
    source: &str,
    doc: &Document,
    dir: &str,
    number: &str,
    kind: Kind,
) -> ChapterOutline {
    let root = doc.root_element();
    let title = child_title(&root).unwrap_or_else(|| source.to_string());
    let readme = format!("{dir}/README.md");

    let mut ids = HashMap::new();
    let mut sections = Vec::new();
    let mut used_slugs = HashSet::new();

    let mut chapter_target = IdTarget {
        kind: TargetKind::Chapter,
        number: if number.is_empty() {
            None
        } else {
            Some(number.to_string())
        },
        title: title.clone(),
        path: readme.clone(),
    };
    if number.is_empty() {
        chapter_target.title = title.clone();
    }
    if let Some(id) = root.attribute("id") {
        ids.insert(id.to_string(), chapter_target);
    }

    let mut index = 0usize;
    for child in root.children().filter(Node::is_element) {
        if is_top_section(child) {
            index += 1;
            let sec_number = format!("{number}.{index}");
            let sec_title = child_title(&child).unwrap_or_else(|| format!("section {index}"));
            let mut slug = slugify(&sec_title);
            if slug.is_empty() {
                slug = format!("section-{index}");
            }
            if !used_slugs.insert(slug.clone()) {
                let mut n = 2;
                loop {
                    let candidate = format!("{slug}-{n}");
                    if used_slugs.insert(candidate.clone()) {
                        slug = candidate;
                        break;
                    }
                    n += 1;
                }
            }
            let path = format!("{dir}/{sec_number}.-{slug}.md");
            if let Some(id) = child.attribute("id") {
                ids.insert(
                    id.to_string(),
                    IdTarget {
                        kind: TargetKind::Section,
                        number: Some(sec_number.clone()),
                        title: sec_title.clone(),
                        path: path.clone(),
                    },
                );
            }
            sections.push(SectionOutline {
                id: child.attribute("id").map(str::to_string),
                number: sec_number.clone(),
                title: sec_title,
                path: path.clone(),
                level: 1,
            });
            collect_child_sections(
                &child,
                &sec_number,
                &path,
                2,
                &mut sections,
                &mut ids,
            );
        }
    }

    // Figure/table/example counters in document order.
    let mut fig = 0usize;
    let mut tab = 0usize;
    let mut ex = 0usize;
    for node in root.descendants().filter(Node::is_element) {
        let counter = match node.tag_name().name() {
            "figure" => {
                fig += 1;
                Some((fig, TargetKind::Figure, "Figure"))
            }
            "table" | "informaltable" => {
                tab += 1;
                Some((tab, TargetKind::Table, "Table"))
            }
            "example" => {
                ex += 1;
                Some((ex, TargetKind::Example, "Example"))
            }
            _ => None,
        };
        let Some((n, kind, label)) = counter else {
            continue;
        };
        let title = child_title(&node).unwrap_or_default();
        let number = format!("{number}.{n}");
        let path = enclosing_section_path(&node, &ids).unwrap_or_else(|| readme.clone());
        if let Some(id) = node.attribute("id") {
            ids.insert(
                id.to_string(),
                IdTarget {
                    kind,
                    number: Some(number.clone()),
                    title: if title.is_empty() {
                        format!("{label} {number}")
                    } else {
                        title
                    },
                    path,
                },
            );
        }
    }

    for node in root.descendants().filter(Node::is_element) {
        let Some(id) = node.attribute("id") else {
            continue;
        };
        if ids.contains_key(id) {
            continue;
        }
        let title = child_title(&node).unwrap_or_else(|| plain_text(&node));
        let path = enclosing_section_path(&node, &ids).unwrap_or_else(|| readme.clone());
        ids.insert(
            id.to_string(),
            IdTarget {
                kind: TargetKind::Other,
                number: None,
                title: if title.is_empty() {
                    id.to_string()
                } else {
                    title
                },
                path,
            },
        );
    }

    let first_section = root
        .children()
        .filter(Node::is_element)
        .find(|n| is_top_section(*n));
    let has_intro = root
        .children()
        .filter(|n| {
            !matches!(n.node_type(), roxmltree::NodeType::Comment)
        })
        .take_while(|n| first_section.map_or(true, |s| n.id() != s.id()))
        .any(|n| match n.node_type() {
            roxmltree::NodeType::Text => !n.text().unwrap_or("").trim().is_empty(),
            roxmltree::NodeType::Element => n.tag_name().name() != "title",
            _ => false,
        });

    ChapterOutline {
        source: source.to_string(),
        dir: dir.to_string(),
        number: number.to_string(),
        title,
        kind,
        readme,
        sections,
        ids,
        has_intro,
        figure_count: fig,
        table_count: tab,
        example_count: ex,
    }
}

fn collect_child_sections(
    parent: &Node,
    parent_number: &str,
    path: &str,
    level: u8,
    sections: &mut Vec<SectionOutline>,
    ids: &mut HashMap<String, IdTarget>,
) {
    let mut index = 0usize;
    for child in parent.children().filter(Node::is_element) {
        if !is_nested_section(child) {
            continue;
        }
        index += 1;
        let number = format!("{parent_number}.{index}");
        let title = child_title(&child).unwrap_or_else(|| format!("section {index}"));
        if let Some(id) = child.attribute("id") {
            ids.insert(
                id.to_string(),
                IdTarget {
                    kind: TargetKind::Section,
                    number: Some(number.clone()),
                    title: title.clone(),
                    path: path.to_string(),
                },
            );
        }
        sections.push(SectionOutline {
            id: child.attribute("id").map(str::to_string),
            number: number.clone(),
            title,
            path: path.to_string(),
            level,
        });
        collect_child_sections(&child, &number, path, level + 1, sections, ids);
    }
}

fn enclosing_section_path(node: &Node, ids: &HashMap<String, IdTarget>) -> Option<String> {
    let mut current = Some(*node);
    while let Some(n) = current {
        if let Some(id) = n.attribute("id") {
            if let Some(target) = ids.get(id) {
                if matches!(target.kind, TargetKind::Section | TargetKind::Chapter) {
                    return Some(target.path.clone());
                }
            }
        }
        current = n.parent();
    }
    None
}

fn is_top_section(node: Node) -> bool {
    matches!(node.tag_name().name(), "sect1" | "section")
}

fn is_nested_section(node: Node) -> bool {
    matches!(
        node.tag_name().name(),
        "sect2" | "sect3" | "sect4" | "section"
    )
}

pub fn child_title(node: &Node) -> Option<String> {
    node.children()
        .filter(Node::is_element)
        .find(|n| n.tag_name().name() == "title")
        .map(|n| plain_text(&n))
}

pub fn plain_text(node: &Node) -> String {
    let mut out = String::new();
    collect_plain(node, &mut out);
    normalize_space(&out)
}

fn collect_plain(node: &Node, out: &mut String) {
    if node.tag_name().name() == "citerefentry" {
        let page = node
            .children()
            .filter(Node::is_element)
            .find(|n| n.tag_name().name() == "refentrytitle")
            .map(|n| n.text().unwrap_or("").trim().to_string())
            .unwrap_or_default();
        let vol = node
            .children()
            .filter(Node::is_element)
            .find(|n| n.tag_name().name() == "manvolnum")
            .map(|n| n.text().unwrap_or("").trim().to_string())
            .unwrap_or_default();
        out.push_str(&format!("{page}({vol})"));
        return;
    }
    for child in node.children() {
        match child.node_type() {
            roxmltree::NodeType::Text => {
                if let Some(t) = child.text() {
                    out.push_str(t);
                }
            }
            roxmltree::NodeType::Element => collect_plain(&child, out),
            _ => {}
        }
    }
}

pub fn normalize_space(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space && !out.is_empty() {
            out.push(' ');
        }
        pending_space = false;
        out.push(ch);
    }
    out
}
