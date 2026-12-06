//! larp's own settings file for the title (`data\<TitleId>\settings.ini`):
//! the same options as the menu over the game (F10). Read with each key's
//! name, description and allowed values from the comments over it; written
//! back by changing only the `key = value` lines whose value changed, so its
//! comments and the game's own edits stay.

use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IniKey {
    pub section: String,
    pub key: String,
    pub label: String,
    pub help: String,
    pub values: Vec<String>,
}

fn expand(values: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in values.split(", ") {
        let part = part.trim().trim_end_matches('.');
        if let Some((a, b)) = part.split_once(" to ")
            && let (Ok(a), Ok(b)) = (a.trim().parse::<i32>(), b.trim().parse::<i32>())
            && b >= a
            && b - a <= 64
        {
            out.extend((a..=b).map(|v| v.to_string()));
        } else if !part.is_empty() {
            out.push(part.to_owned());
        }
    }
    out
}

/// Every key with its metadata, in file order, and the values now set.
pub fn read(path: &Path) -> (Vec<IniKey>, BTreeMap<String, String>) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut keys = Vec::new();
    let mut now = BTreeMap::new();
    let mut section = String::new();
    let mut comments: Vec<String> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            comments.clear();
        } else if let Some(c) = t.strip_prefix(';') {
            comments.push(c.trim().to_owned());
        } else if t.starts_with('[') && t.ends_with(']') {
            section = t[1..t.len() - 1].to_owned();
            comments.clear();
        } else if let Some((k, v)) = t.split_once('=') {
            let (k, v) = (k.trim().to_owned(), v.trim().to_owned());
            let first = comments.first().cloned().unwrap_or_default();
            let (label, help) = match first.split_once(". ") {
                Some((l, rest)) => (l.trim().to_owned(), rest.trim().to_owned()),
                None => (first.trim_end_matches('.').to_owned(), String::new()),
            };
            let values = comments
                .iter()
                .find_map(|c| c.strip_prefix("Values:"))
                .map(|v| {
                    let v = v.split(". Takes effect").next().unwrap_or(v);
                    expand(v)
                })
                .unwrap_or_default();
            let label = if label.is_empty() { k.replace('_', " ") } else { label };
            keys.push(IniKey { section: section.clone(), key: k.clone(), label, help, values });
            now.insert(k, v);
            comments.clear();
        }
    }
    (keys, now)
}

/// Sets each key of `values` whose line says otherwise; keeps the rest of
/// the file as it is. Keys the file does not have are left out.
pub fn write(path: &Path, values: &BTreeMap<String, String>) -> std::io::Result<bool> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(false) };
    let crlf = text.contains("\r\n");
    let mut changed = false;
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if !t.starts_with(';')
            && !t.starts_with('[')
            && let Some((k, v)) = t.split_once('=')
            && let Some(want) = values.get(k.trim())
            && v.trim() != want
        {
            out.push(format!("{} = {want}", k.trim()));
            changed = true;
            continue;
        }
        out.push(line.to_owned());
    }
    if changed {
        let nl = if crlf { "\r\n" } else { "\n" };
        let mut body = out.join(nl);
        body.push_str(nl);
        let fresh = path.with_extension("ini.new");
        std::fs::write(&fresh, body)?;
        std::fs::rename(&fresh, path)?;
    }
    Ok(changed)
}

/// `key = value` lines (`;` and `#` start comments), for `options.ini`.
pub fn simple(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .map(|l| l.split([';', '#']).next().unwrap_or(""))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_owned()))
        .collect()
}
