//! Second pass: render DocBook nodes to Markdown.

use std::collections::HashMap;

use roxmltree::Node;

use crate::outline::{child_title, normalize_space, IdTarget, TargetKind};

#[derive(Default)]
pub struct Counters {
    pub fig: usize,
    pub tab: usize,
    pub ex: usize,
}

pub struct Renderer<'a> {
    ids: &'a HashMap<String, IdTarget>,
    chapter_number: &'a str,
    current_path: String,
    counters: &'a mut Counters,
    warnings: &'a mut Vec<String>,
}

impl<'a> Renderer<'a> {
    pub fn new(
        ids: &'a HashMap<String, IdTarget>,
        chapter_number: &'a str,
        current_path: &str,
        counters: &'a mut Counters,
        warnings: &'a mut Vec<String>,
    ) -> Self {
        Self {
            ids,
            chapter_number,
            current_path: current_path.to_string(),
            counters,
            warnings,
        }
    }

    pub fn render_readme(&mut self, root: &Node, heading: &str) -> String {
        let mut out = format!("# {heading}\n\n");
        let first_section = root
            .children()
            .filter(Node::is_element)
            .find(|n| is_top_section(*n));
        for child in root.children().filter(Node::is_element) {
            if first_section.map_or(false, |s| s.id() == child.id()) {
                break;
            }
            if child.tag_name().name() == "title" {
                continue;
            }
            out.push_str(&self.block(&child));
        }
        out
    }

    pub fn render_section(&mut self, section: &Node, number: &str, title: &str) -> String {
        let mut out = format!("# {number}. {title}\n\n");
        out.push_str(&self.section_children(section, number, 1));
        out
    }

    fn section_children(&mut self, parent: &Node, parent_number: &str, level: u8) -> String {
        let mut out = String::new();
        let mut index = 0usize;
        for child in parent.children().filter(Node::is_element) {
            if child.tag_name().name() == "title" {
                continue;
            }
            if is_nested_section(child) {
                index += 1;
                let number = format!("{parent_number}.{index}");
                let title = child_title(&child).unwrap_or_else(|| format!("section {index}"));
                let hashes = "#".repeat((level as usize + 1).min(6));
                out.push_str(&format!("{hashes} {number}. {title}\n\n"));
                out.push_str(&self.section_children(&child, &number, level + 1));
            } else {
                out.push_str(&self.block(&child));
            }
        }
        out
    }

    fn block(&mut self, node: &Node) -> String {
        let name = node.tag_name().name();
        match name {
            "para" | "simpara" => {
                let mut s = self.inline_children(node);
                s.push_str("\n\n");
                s
            }
            "programlisting" | "screen" | "literallayout" => self.code_block(node, name),
            "figure" => self.figure(node),
            "example" => self.example(node),
            "table" | "informaltable" => self.table(node, name == "table"),
            "itemizedlist" => self.list(node, false),
            "orderedlist" => self.list(node, true),
            "variablelist" => self.variable_list(node),
            "procedure" => self.procedure(node),
            "note" | "tip" | "important" | "warning" | "caution" => self.admonition(node, name),
            "blockquote" => self.quote_block(node),
            "sidebar" => self.sidebar(node),
            "glosslist" => self.gloss_list(node),
            "glossentry" => self.gloss_entry(node),
            "bibliography" | "bibliodiv" => self.bibliography(node),
            "biblioentry" => self.biblio_entry(node),
            "simplelist" => self.simple_list(node),
            "simplesect" => self.simple_sect(node),
            "legalnotice" => {
                let mut s = self.inline_children(node);
                s.push_str("\n\n");
                s
            }
            "mediaobject" | "inlinemediaobject" => self.media(node),
            "indexterm" | "toc" | "anchor" | "chapterinfo" => String::new(),
            "title" => String::new(),
            _ => {
                if node.children().any(|n| n.is_element()) {
                    let mut out = String::new();
                    for child in node.children().filter(Node::is_element) {
                        out.push_str(&self.block(&child));
                    }
                    out
                } else {
                    let mut s = self.inline_children(node);
                    s.push_str("\n\n");
                    s
                }
            }
        }
    }

    fn inline_children(&mut self, node: &Node) -> String {
        let mut out = String::new();
        for child in node.children() {
            match child.node_type() {
                roxmltree::NodeType::Text => {
                    if let Some(text) = child.text() {
                        push_text(&mut out, text);
                    }
                }
                roxmltree::NodeType::Element => {
                    let piece = self.inline_element(&child);
                    if !piece.is_empty() {
                        if !out.is_empty() && !out.ends_with(' ') && !piece.starts_with(' ') {
                            // Preserve natural separation only when the source had it;
                            // inline elements directly adjacent stay adjacent.
                        }
                        out.push_str(&piece);
                    }
                }
                _ => {}
            }
        }
        normalize_space(&out)
    }

    fn inline_element(&mut self, node: &Node) -> String {
        let name = node.tag_name().name();
        match name {
            "emphasis" => format!("*{}*", self.inline_children(node).trim()),
            "quote" => format!("“{}”", self.inline_children(node).trim()),
            "filename"
            | "command"
            | "userinput"
            | "literal"
            | "option"
            | "varname"
            | "constant"
            | "computeroutput"
            | "systemitem"
            | "envar"
            | "parameter"
            | "devicename" => code_span(&self.inline_children(node)),
            "application"
            | "productname"
            | "trademark"
            | "acronym"
            | "abbrev"
            | "orgname"
            | "corpname"
            | "publishername"
            | "volumenum"
            | "pagenums" => self.inline_children(node),
            "firstterm" | "glossterm" => format!("**{}**", self.inline_children(node).trim()),
            "replaceable" => format!("*{}*", self.inline_children(node).trim()),
            "citetitle" => format!("*{}*", self.inline_children(node).trim()),
            "ulink" => {
                let url = node.attribute("url").unwrap_or("");
                format!("[{}]({})", self.inline_children(node).trim(), normalize_url(url))
            }
            "link" => {
                let linkend = node.attribute("linkend").unwrap_or("");
                match self.ids.get(linkend) {
                    Some(target) => {
                        let text = self.inline_children(node).trim().to_string();
                        format!(
                            "[{}]({})",
                            if text.is_empty() { target.title.clone() } else { text },
                            relative_link(&self.current_path, &target.path)
                        )
                    }
                    None => {
                        self.warnings.push(format!("unknown linkend {linkend}"));
                        format!("[[MISSING:LINK:{linkend}]]")
                    }
                }
            }
            "xref" => {
                let linkend = node.attribute("linkend").unwrap_or("");
                match self.ids.get(linkend) {
                    Some(target) => {
                        let label = target_label(target);
                        format!("[{label}]({})", relative_link(&self.current_path, &target.path))
                    }
                    None => {
                        self.warnings.push(format!("unknown xref {linkend}"));
                        format!("[[MISSING:XREF:{linkend}]]")
                    }
                }
            }
            "email" => {
                let addr = self.inline_children(node).trim().to_string();
                format!("[{addr}](mailto:{addr})")
            }
            "citerefentry" => {
                let page = node
                    .children()
                    .filter(Node::is_element)
                    .find(|n| n.tag_name().name() == "refentrytitle")
                    .map(|n| normalize_space(&n.text().unwrap_or("")))
                    .unwrap_or_default();
                let vol = node
                    .children()
                    .filter(Node::is_element)
                    .find(|n| n.tag_name().name() == "manvolnum")
                    .map(|n| normalize_space(&n.text().unwrap_or("")))
                    .unwrap_or_default();
                format!("[{page}({vol})](https://man.netbsd.org/{page}.{vol})")
            }
            "prompt" | "superscript" | "subscript" | "author" | "firstname"
            | "surname" | "contrib" | "date" | "year" | "holder" | "affiliation"
            | "othername" | "username" | "xi" => self.inline_children(node),
            "anchor" | "indexterm" => String::new(),
            _ => self.inline_children(node),
        }
    }

    fn code_block(&mut self, node: &Node, kind: &str) -> String {
        let raw = raw_text(node);
        let trimmed = raw.trim_matches('\n').to_string();
        if trimmed.trim().is_empty() {
            return String::new();
        }
        let lang = node
            .attribute("language")
            .map(str::to_string)
            .unwrap_or_else(|| detect_language(&trimmed, kind));
        let fence = pick_fence(&trimmed);
        format!("{fence}{lang}\n{trimmed}\n{fence}\n\n")
    }

    fn figure(&mut self, node: &Node) -> String {
        self.counters.fig += 1;
        let number = format!("{}.{}", self.chapter_number, self.counters.fig);
        let title = child_title(node).unwrap_or_default();
        let image = find_image(node);
        let mut out = String::new();
        if !title.is_empty() {
            out.push_str(&format!("**Figure {number}. {title}**\n\n"));
        }
        match image {
            Some(file) => out.push_str(&format!(
                "![{title}]({})\n\n",
                relative_link(&self.current_path, &format!("images/{}", basename(&file)))
            )),
            None => {
                let has_image_object = node
                    .descendants()
                    .any(|n| n.is_element() && n.tag_name().name() == "imageobject");
                if has_image_object {
                    self.warnings.push(format!("figure without raster image: {number}"));
                    out.push_str(&format!("[[MISSING:IMAGE:Figure {number}]]\n\n"));
                }
            }
        }
        for child in node.children().filter(Node::is_element) {
            match child.tag_name().name() {
                "title" | "mediaobject" | "imageobject" | "imagedata" => {}
                _ => out.push_str(&self.block(&child)),
            }
        }
        out
    }

    fn example(&mut self, node: &Node) -> String {
        self.counters.ex += 1;
        let number = format!("{}.{}", self.chapter_number, self.counters.ex);
        let title = child_title(node).unwrap_or_default();
        let mut out = format!("**Example {number}. {title}**\n\n");
        for child in node.children().filter(Node::is_element) {
            if child.tag_name().name() == "title" {
                continue;
            }
            out.push_str(&self.block(&child));
        }
        out
    }

    fn table(&mut self, node: &Node, numbered: bool) -> String {
        let mut out = String::new();
        if numbered {
            self.counters.tab += 1;
            let number = format!("{}.{}", self.chapter_number, self.counters.tab);
            let title = child_title(node).unwrap_or_default();
            if !title.is_empty() {
                out.push_str(&format!("**Table {number}. {title}**\n\n"));
            }
        }
        let Some(tgroup) = node
            .descendants()
            .filter(Node::is_element)
            .find(|n| n.tag_name().name() == "tgroup")
        else {
            self.warnings.push("table without tgroup".to_string());
            return out;
        };
        let mut header: Vec<String> = Vec::new();
        let mut rows: Vec<Vec<String>> = Vec::new();
        for group in tgroup.children().filter(Node::is_element) {
            match group.tag_name().name() {
                "thead" => {
                    for row in group.children().filter(|n| n.is_element() && n.tag_name().name() == "row") {
                        header = row_cells(&mut *self, &row);
                    }
                }
                "tbody" => {
                    for row in group.children().filter(|n| n.is_element() && n.tag_name().name() == "row") {
                        rows.push(row_cells(&mut *self, &row));
                    }
                }
                _ => {}
            }
        }
        let cols = tgroup
            .attribute("cols")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or_else(|| header.len().max(rows.iter().map(Vec::len).max().unwrap_or(1)))
            .max(1);
        if header.is_empty() {
            header = vec![String::new(); cols];
        }
        while header.len() < cols {
            header.push(String::new());
        }
        out.push('|');
        for cell in header.iter().take(cols) {
            out.push(' ');
            out.push_str(&escape_cell(cell));
            out.push_str(" |");
        }
        out.push('\n');
        out.push('|');
        for _ in 0..cols {
            out.push_str(" :---: |");
        }
        out.push('\n');
        for row in rows {
            out.push('|');
            for i in 0..cols {
                out.push(' ');
                out.push_str(&escape_cell(row.get(i).map(String::as_str).unwrap_or("")));
                out.push_str(" |");
            }
            out.push('\n');
        }
        out.push('\n');
        out
    }

    fn list(&mut self, node: &Node, ordered: bool) -> String {
        let mut out = String::new();
        let mut index = 0usize;
        for item in node
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "listitem")
        {
            index += 1;
            let content = self.children_blocks(&item);
            let marker = if ordered {
                format!("{index}. ")
            } else {
                "- ".to_string()
            };
            out.push_str(&indent_first(&content, &marker));
            out.push('\n');
        }
        out.push('\n');
        out
    }

    fn variable_list(&mut self, node: &Node) -> String {
        let mut out = String::new();
        for entry in node
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "varlistentry")
        {
            let term = entry
                .children()
                .filter(Node::is_element)
                .find(|n| n.tag_name().name() == "term")
                .map(|n| self.inline_children(&n))
                .unwrap_or_default();
            out.push_str(&format!("**{}**\n\n", term.trim()));
            if let Some(listitem) = entry
                .children()
                .filter(Node::is_element)
                .find(|n| n.tag_name().name() == "listitem")
            {
                out.push_str(&self.children_blocks(&listitem));
            }
        }
        out
    }

    fn procedure(&mut self, node: &Node) -> String {
        let mut out = String::new();
        let mut index = 0usize;
        for step in node
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "step")
        {
            index += 1;
            let content = self.children_blocks(&step);
            out.push_str(&indent_first(&content, &format!("{index}. ")));
            out.push('\n');
        }
        out.push('\n');
        out
    }

    fn admonition(&mut self, node: &Node, kind: &str) -> String {
        let label = match kind {
            "note" => "Note",
            "tip" => "Tip",
            "important" => "Important",
            "warning" => "Warning",
            "caution" => "Caution",
            _ => "Note",
        };
        let content = self.children_blocks(node);
        let mut out = format!("> **{label}**\n>\n");
        for line in content.trim().lines() {
            out.push_str("> ");
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
        out
    }

    fn quote_block(&mut self, node: &Node) -> String {
        let content = self.children_blocks(node);
        quote_lines(&content)
    }

    fn sidebar(&mut self, node: &Node) -> String {
        let title = child_title(node).unwrap_or_default();
        let mut inner = String::new();
        if !title.is_empty() {
            inner.push_str(&format!("**{title}**\n\n"));
        }
        for child in node.children().filter(Node::is_element) {
            if child.tag_name().name() == "title" {
                continue;
            }
            inner.push_str(&self.block(&child));
        }
        quote_lines(&inner)
    }

    fn gloss_list(&mut self, node: &Node) -> String {
        let mut out = String::new();
        for entry in node
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "glossentry")
        {
            out.push_str(&self.gloss_entry(&entry));
        }
        out
    }

    fn gloss_entry(&mut self, node: &Node) -> String {
        let term = node
            .children()
            .filter(Node::is_element)
            .find(|n| n.tag_name().name() == "glossterm")
            .map(|n| self.inline_children(&n))
            .unwrap_or_default();
        let def = node
            .children()
            .filter(Node::is_element)
            .find(|n| n.tag_name().name() == "glossdef")
            .map(|n| self.children_blocks(&n))
            .unwrap_or_default();
        format!("**{}**：{}\n\n", term.trim(), def.trim())
    }

    fn bibliography(&mut self, node: &Node) -> String {
        let mut out = String::new();
        let title = child_title(node);
        if let Some(title) = title {
            out.push_str(&format!("## {title}\n\n"));
        }
        for child in node.children().filter(Node::is_element) {
            if child.tag_name().name() == "title" {
                continue;
            }
            out.push_str(&self.block(&child));
        }
        out
    }

    fn biblio_entry(&mut self, node: &Node) -> String {
        let mut parts: Vec<String> = Vec::new();
        for child in node.children().filter(Node::is_element) {
            match child.tag_name().name() {
                "authorgroup" | "author" => {
                    let names = biblio_authors(&child);
                    if !names.is_empty() {
                        parts.push(names.join(", "));
                    }
                }
                "title" => parts.push(format!("*{}*", self.inline_children(&child).trim())),
                "publisher" | "publishername" => {
                    let inner = self.inline_children(&child);
                    if !inner.trim().is_empty() {
                        parts.push(inner.trim().to_string());
                    }
                }
                "pubdate" | "year" => {
                    let inner = self.inline_children(&child);
                    if !inner.trim().is_empty() {
                        parts.push(inner.trim().to_string());
                    }
                }
                "pages" | "pagenums" => {
                    let inner = self.inline_children(&child);
                    if !inner.trim().is_empty() {
                        parts.push(format!("pp. {}", inner.trim()));
                    }
                }
                _ => {
                    let inner = self.inline_children(&child);
                    if !inner.trim().is_empty() {
                        parts.push(inner.trim().to_string());
                    }
                }
            }
        }
        format!("- {}\n", parts.join(". "))
    }

    fn simple_list(&mut self, node: &Node) -> String {
        let mut out = String::new();
        for item in node
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "member")
        {
            out.push_str(&format!("- {}\n", self.inline_children(&item).trim()));
        }
        out.push('\n');
        out
    }

    fn simple_sect(&mut self, node: &Node) -> String {
        let title = child_title(node).unwrap_or_default();
        let mut out = format!("**{title}**\n\n");
        for child in node.children().filter(Node::is_element) {
            if child.tag_name().name() == "title" {
                continue;
            }
            out.push_str(&self.block(&child));
        }
        out
    }

    fn media(&mut self, node: &Node) -> String {
        match find_image(node) {
            Some(file) => format!(
                "![image]({})\n\n",
                relative_link(&self.current_path, &format!("images/{}", basename(&file)))
            ),
            None => String::new(),
        }
    }

    fn children_blocks(&mut self, node: &Node) -> String {
        let mut out = String::new();
        for child in node.children().filter(Node::is_element) {
            out.push_str(&self.block(&child));
        }
        out
    }
}

fn target_label(target: &IdTarget) -> String {
    match target.kind {
        TargetKind::Chapter => match &target.number {
            Some(n) => format!("Chapter {n}. {}", target.title),
            None => target.title.clone(),
        },
        TargetKind::Section => match &target.number {
            Some(n) => format!("{n}. {}", target.title),
            None => target.title.clone(),
        },
        TargetKind::Figure => match &target.number {
            Some(n) => format!("Figure {n}. {}", target.title),
            None => target.title.clone(),
        },
        TargetKind::Table => match &target.number {
            Some(n) => format!("Table {n}. {}", target.title),
            None => target.title.clone(),
        },
        TargetKind::Example => match &target.number {
            Some(n) => format!("Example {n}. {}", target.title),
            None => target.title.clone(),
        },
        TargetKind::Other => target.title.clone(),
    }
}

fn push_text(out: &mut String, text: &str) {
    let mut collapsed = String::new();
    let mut pending_space = false;
    let mut started = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space && started {
            collapsed.push(' ');
        }
        pending_space = false;
        started = true;
        collapsed.push(ch);
    }
    if collapsed.is_empty() {
        return;
    }
    let leading = text.chars().next().map(char::is_whitespace).unwrap_or(false);
    let trailing = text.chars().last().map(char::is_whitespace).unwrap_or(false);
    if leading && !out.is_empty() && !out.ends_with(' ') {
        out.push(' ');
    }
    out.push_str(&collapsed);
    if trailing {
        out.push(' ');
    }
}

fn code_span(inner: &str) -> String {
    let inner = inner.trim();
    if inner.contains('`') {
        format!("`` {inner} ``")
    } else {
        format!("`{inner}`")
    }
}

fn raw_text(node: &Node) -> String {
    let mut out = String::new();
    for child in node.descendants() {
        if child.node_type() == roxmltree::NodeType::Text {
            if let Some(t) = child.text() {
                out.push_str(t);
            }
        }
    }
    out
}

fn detect_language(content: &str, kind: &str) -> String {
    if kind == "programlisting" {
        let lower = content.to_ascii_lowercase();
        if lower.contains("#include") || lower.contains("/*") || lower.contains("int main(") {
            return "c".to_string();
        }
        if content.lines().any(|l| {
            let t = l.trim();
            t.len() > 2 && t.starts_with('[') && t.ends_with(']')
        }) {
            return "ini".to_string();
        }
    }
    "sh".to_string()
}

fn pick_fence(content: &str) -> String {
    let mut fence = "```".to_string();
    while content.contains(&fence) {
        fence.push('`');
    }
    fence
}

fn find_image(node: &Node) -> Option<String> {
    let mut fallback = None;
    for data in node
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "imagedata")
    {
        let file = data.attribute("fileref")?.to_string();
        let lower = file.to_ascii_lowercase();
        if lower.ends_with(".png") {
            return Some(file);
        }
        if lower.ends_with(".gif") && fallback.is_none() {
            fallback = Some(file);
        }
    }
    fallback
}

fn basename(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

fn normalize_url(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        url.to_string()
    }
}

fn indent_first(content: &str, marker: &str) -> String {
    let mut lines = content.trim_end().lines();
    let Some(first) = lines.next() else {
        return marker.trim_end().to_string();
    };
    let mut out = format!("{marker}{first}");
    for line in lines {
        out.push('\n');
        out.push_str("  ");
        out.push_str(line);
    }
    out
}

fn quote_lines(content: &str) -> String {
    let mut out = String::new();
    for line in content.trim().lines() {
        out.push_str("> ");
        out.push_str(line);
        out.push('\n');
    }
    out.push('\n');
    out
}

fn escape_cell(cell: &str) -> String {
    cell.replace('\n', " ").replace('|', "\\|").trim().to_string()
}

fn row_cells(renderer: &mut Renderer, row: &Node) -> Vec<String> {
    row.children()
        .filter(|n| n.is_element() && n.tag_name().name() == "entry")
        .map(|entry| renderer.inline_children(&entry))
        .collect()
}

fn biblio_authors(node: &Node) -> Vec<String> {
    let mut names = Vec::new();
    for author in node
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "author")
    {
        let first = author
            .children()
            .find(|n| n.is_element() && n.tag_name().name() == "firstname")
            .and_then(|n| n.text())
            .unwrap_or("")
            .trim();
        let surname = author
            .children()
            .find(|n| n.is_element() && n.tag_name().name() == "surname")
            .and_then(|n| n.text())
            .unwrap_or("")
            .trim();
        let name = format!("{first} {surname}").trim().to_string();
        if !name.is_empty() {
            names.push(name);
        }
    }
    names
}

pub fn relative_link(from: &str, to: &str) -> String {
    let from_dir = from.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let from_parts: Vec<&str> = if from_dir.is_empty() {
        Vec::new()
    } else {
        from_dir.split('/').collect()
    };
    let to_parts: Vec<&str> = to.split('/').collect();
    let mut common = 0usize;
    while common < from_parts.len()
        && common + 1 < to_parts.len()
        && from_parts[common] == to_parts[common]
    {
        common += 1;
    }
    let ups = from_parts.len() - common;
    let mut out = "../".repeat(ups);
    out.push_str(&to_parts[common..].join("/"));
    out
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
