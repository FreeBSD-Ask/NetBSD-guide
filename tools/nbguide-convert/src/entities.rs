//! Entity table loading and recursive expansion for NetBSD DocBook sources.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};
use regex::Regex;

pub struct EntityMap {
    values: HashMap<String, String>,
}

const PREDEFINED: &[&str] = &["amp", "lt", "gt", "quot", "apos"];

impl EntityMap {
    pub fn load(src: &Path) -> Result<Self> {
        let mut values = builtins();
        for name in ["misc.ent", "man-refs.ent"] {
            let path = src.join(name);
            let raw = std::fs::read_to_string(&path)
                .with_context(|| format!("read entity file {}", path.display()))?;
            parse_entities(&raw, &mut values);
        }
        Ok(Self { values })
    }

    pub fn expand(&self, input: &str, warnings: &mut Vec<String>) -> String {
        let re = Regex::new(r"&([A-Za-z0-9._:-]+);").expect("valid entity regex");
        let mut out = input.to_string();
        for _ in 0..12 {
            let mut changed = false;
            let mut next = String::with_capacity(out.len());
            let mut last = 0;
            for caps in re.captures_iter(&out) {
                let m = caps.get(0).expect("match");
                let name = caps.get(1).expect("name").as_str();
                next.push_str(&out[last..m.start()]);
                last = m.end();
                if PREDEFINED.contains(&name) {
                    next.push_str(m.as_str());
                } else if let Some(value) = self.values.get(name) {
                    next.push_str(value);
                    changed = true;
                } else {
                    warnings.push(format!("unknown entity &{name};"));
                    next.push_str(&format!("[[MISSING:&{name};]]"));
                }
            }
            next.push_str(&out[last..]);
            out = next;
            if !changed {
                break;
            }
        }
        out
    }
}

fn builtins() -> HashMap<String, String> {
    let pairs: &[(&str, &str)] = &[
        ("reg", "®"),
        ("trade", "™"),
        ("copy", "©"),
        ("nbsp", "\u{00A0}"),
        ("mdash", "—"),
        ("ndash", "–"),
        ("hellip", "…"),
        ("lsquo", "‘"),
        ("rsquo", "’"),
        ("ldquo", "“"),
        ("rdquo", "”"),
        ("times", "×"),
        ("deg", "°"),
        ("plusmn", "±"),
        ("frac12", "½"),
        ("frac14", "¼"),
        ("frac34", "¾"),
        ("sup2", "²"),
        ("sup3", "³"),
        ("micro", "µ"),
        ("para", "¶"),
        ("sect", "§"),
        ("dagger", "†"),
        ("bull", "•"),
        ("euro", "€"),
        ("yen", "¥"),
        ("cent", "¢"),
        ("laquo", "«"),
        ("raquo", "»"),
        ("shy", "\u{00AD}"),
        ("imagesdir", "../images"),
        ("Auml", "Ä"),
        ("Ouml", "Ö"),
        ("Uuml", "Ü"),
        ("auml", "ä"),
        ("ouml", "ö"),
        ("uuml", "ü"),
        ("agrave", "à"),
        ("egrave", "è"),
        ("igrave", "ì"),
        ("ograve", "ò"),
        ("ugrave", "ù"),
        ("ccedil", "ç"),
        ("oslash", "ø"),
        ("szlig", "ß"),
        ("pound", "£"),
        ("eacute", "é"),
        ("aacute", "á"),
        ("iacute", "í"),
        ("oacute", "ó"),
        ("uacute", "ú"),
        ("ntilde", "ñ"),
        ("atilde", "ã"),
        ("otilde", "õ"),
        ("AElig", "Æ"),
        ("aelig", "æ"),
        ("Oslash", "Ø"),

    ];
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn parse_entities(raw: &str, values: &mut HashMap<String, String>) {
    let re = Regex::new(
        r#"(?s)<!ENTITY\s+([A-Za-z0-9._:-]+)\s+(?:"([^"]*)"|'([^']*)')"#,
    )
    .expect("valid entity declaration regex");
    for caps in re.captures_iter(raw) {
        let name = caps.get(1).expect("name").as_str().to_string();
        let value = caps
            .get(2)
            .or_else(|| caps.get(3))
            .expect("value")
            .as_str()
            .to_string();
        values.insert(name, value);
    }
}
