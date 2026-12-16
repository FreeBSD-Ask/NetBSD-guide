//! Source preprocessing: comments, conditional sections, XInclude, entities.

use std::path::Path;

use anyhow::{Context, Result};
use regex::Regex;

use crate::entities::EntityMap;

pub fn prepare(
    raw: &str,
    src_dir: &Path,
    entities: &EntityMap,
    warnings: &mut Vec<String>,
) -> Result<String> {
    let mut text = strip_comments(raw);
    text = strip_doctype(&text);
    text = handle_conditional(&text, "%sgml.includes;", false);
    text = handle_conditional(&text, "%xml.includes;", true);
    text = expand_xincludes(&text, src_dir, warnings)?;
    text = escape_bare_ampersands(&text, warnings);
    text = escape_bare_less_than(&text, warnings);
    text = entities.expand(&text, warnings);
    Ok(text)
}

fn escape_bare_ampersands(input: &str, warnings: &mut Vec<String>) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut count = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'&' {
            out.push(input[i..].chars().next().expect("char"));
            i += 1;
            continue;
        }
        if is_entity_reference(input, i + 1) {
            out.push('&');
        } else {
            out.push_str("&amp;");
            count += 1;
        }
        i += 1;
    }
    if count > 0 {
        warnings.push(format!("escaped {count} bare ampersand(s)"));
    }
    out
}

fn escape_bare_less_than(input: &str, warnings: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut count = 0usize;
    let mut chars = input.char_indices().peekable();
    while let Some((_, ch)) = chars.next() {
        if ch != '<' {
            out.push(ch);
            continue;
        }
        let next = chars.peek().map(|(_, c)| *c);
        let is_tag = matches!(next, Some('/') | Some('!') | Some('?'))
            || next.map(|c| c.is_ascii_alphabetic()).unwrap_or(false);
        if is_tag {
            out.push('<');
        } else {
            out.push_str("&lt;");
            count += 1;
        }
    }
    if count > 0 {
        warnings.push(format!("escaped {count} bare less-than sign(s)"));
    }
    out
}

fn is_entity_reference(input: &str, start: usize) -> bool {
    let bytes = input.as_bytes();
    if start >= bytes.len() {
        return false;
    }
    if bytes[start] == b'#' {
        let mut j = start + 1;
        if j < bytes.len() && (bytes[j] == b'x' || bytes[j] == b'X') {
            j += 1;
            let hex_start = j;
            while j < bytes.len() && bytes[j].is_ascii_hexdigit() {
                j += 1;
            }
            return j > hex_start && j < bytes.len() && bytes[j] == b';';
        }
        let dec_start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        return j > dec_start && j < bytes.len() && bytes[j] == b';';
    }
    if !bytes[start].is_ascii_alphabetic() {
        return false;
    }
    let mut j = start + 1;
    while j < bytes.len()
        && (bytes[j].is_ascii_alphanumeric()
            || matches!(bytes[j], b'.' | b'_' | b':' | b'-'))
    {
        j += 1;
    }
    j < bytes.len() && bytes[j] == b';'
}

fn strip_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start + 4..].find("-->") {
            rest = &rest[start + 4 + end + 3..];
        } else {
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

fn strip_doctype(input: &str) -> String {
    let Some(start) = input.find("<!DOCTYPE") else {
        return input.to_string();
    };
    let mut out = String::with_capacity(input.len());
    out.push_str(&input[..start]);
    let rest = &input[start..];
    let end = rest
        .find("]>")
        .or_else(|| rest.find('>'))
        .unwrap_or(rest.len());
    let tail = if rest[end..].starts_with("]>") {
        &rest[end + 2..]
    } else {
        &rest[end + 1..]
    };
    out.push_str(tail);
    out
}

fn handle_conditional(input: &str, marker: &str, keep: bool) -> String {
    let open = format!("<![ {marker} [");
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find(&open) {
        out.push_str(&rest[..start]);
        let after = &rest[start + open.len()..];
        match after.find("]]>") {
            Some(end) => {
                let inner = &after[..end];
                if keep {
                    out.push_str(inner);
                }
                rest = &after[end + 3..];
            }
            None => {
                if keep {
                    out.push_str(after);
                }
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn expand_xincludes(input: &str, src_dir: &Path, warnings: &mut Vec<String>) -> Result<String> {
    let re = Regex::new(r#"(?s)<xi:include[^>]*href="([^"]+)"[^>]*/>"#)
        .expect("valid xinclude regex");
    let mut out = String::with_capacity(input.len());
    let mut last = 0;
    for caps in re.captures_iter(input) {
        let m = caps.get(0).expect("match");
        let href = caps.get(1).expect("href").as_str();
        out.push_str(&input[last..m.start()]);
        let path = src_dir.join(href);
        let content = std::fs::read_to_string(&path)
            .with_context(|| format!("read xinclude target {}", path.display()))?;
        out.push_str(&escape_xml(&content));
        last = m.end();
        warnings.push(format!("inlined xinclude {href}"));
    }
    out.push_str(&input[last..]);
    Ok(out)
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_comments() {
        let input = "a<!-- x -->b";
        assert_eq!(strip_comments(input), "ab");
    }

    #[test]
    fn drops_sgml_branch() {
        let input = "x<![ %sgml.includes; [A]]>y<![ %xml.includes; [B]]>z";
        let out = handle_conditional(input, "%sgml.includes;", false);
        assert_eq!(out, "xy<![ %xml.includes; [B]]>z");
    }

    #[test]
    fn keeps_xml_branch() {
        let input = "x<![ %sgml.includes; [A]]>y<![ %xml.includes; [B]]>z";
        let out = handle_conditional(input, "%xml.includes;", true);
        assert_eq!(out, "x<![ %sgml.includes; [A]]>yBz");
    }
}
