//! Save profiles for larp, which has one save folder per title
//! (`data\<TitleId>\saves`). The active profile's saves are in that folder;
//! every other profile is parked in `data\<TitleId>\save-profiles\<Name>\saves`.
//! Switching renames the two folders (same volume: instant and atomic), so
//! larp always finds the chosen saves where it looks. The active name is kept
//! in `save-profiles\active.txt`.

use std::path::{Path, PathBuf};

pub const DEFAULT_NAME: &str = "Default";
pub const DEFAULT_GAMERTAG: &str = "Player";
pub const MAX_NAME_LEN: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileInfo {
    pub name: String,
    pub gamertag: String,
    pub is_default: bool,
    pub saves_dir: PathBuf,
    pub bytes: u64,
    pub files: u64,
}

/// `""` and any spelling of "Default" are the default profile.
pub fn is_default_name(name: &str) -> bool {
    let n = name.trim();
    n.is_empty() || n.eq_ignore_ascii_case(DEFAULT_NAME)
}

pub fn display_name(name: &str) -> String {
    if is_default_name(name) { DEFAULT_NAME.to_owned() } else { name.trim().to_owned() }
}

pub fn validate_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Enter a name.".into());
    }
    if name.chars().count() > MAX_NAME_LEN {
        return Err(format!("At most {MAX_NAME_LEN} characters."));
    }
    if is_default_name(name) {
        return Err("\"Default\" is reserved.".into());
    }
    if !name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')')) {
        return Err("Use letters, digits, spaces and - _ . ( ) only.".into());
    }
    if name.ends_with('.') || name.eq_ignore_ascii_case("active.txt") {
        return Err("Not a usable folder name.".into());
    }
    Ok(name.to_owned())
}

pub fn format_size(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb >= 0.1 {
        format!("{mb:.1} MB")
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

fn parked_root(title_dir: &Path) -> PathBuf {
    title_dir.join("save-profiles")
}

fn parked(title_dir: &Path, name: &str) -> PathBuf {
    parked_root(title_dir).join(display_name(name)).join("saves")
}

fn live(title_dir: &Path) -> PathBuf {
    title_dir.join("saves")
}

/// The profile whose saves are in `saves\` now.
pub fn active(title_dir: &Path) -> String {
    std::fs::read_to_string(parked_root(title_dir).join("active.txt"))
        .ok()
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .map_or_else(|| DEFAULT_NAME.to_owned(), |t| display_name(&t))
}

fn set_active(title_dir: &Path, name: &str) -> Result<(), String> {
    let root = parked_root(title_dir);
    std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    std::fs::write(root.join("active.txt"), display_name(name)).map_err(|e| format!("active.txt: {e}"))
}

/// Where the saves of `name` are now.
pub fn saves_dir_for(title_dir: &Path, name: &str) -> PathBuf {
    if display_name(name).eq_ignore_ascii_case(&active(title_dir)) { live(title_dir) } else { parked(title_dir, name) }
}

fn tree(dir: &Path) -> (u64, u64) {
    let Ok(entries) = std::fs::read_dir(dir) else { return (0, 0) };
    let (mut bytes, mut files) = (0, 0);
    for e in entries.flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() => {
                let (b, f) = tree(&e.path());
                bytes += b;
                files += f;
            }
            Ok(t) if t.is_file() => {
                bytes += e.metadata().map_or(0, |m| m.len());
                files += 1;
            }
            _ => {}
        }
    }
    (bytes, files)
}

fn info(title_dir: &Path, name: &str) -> ProfileInfo {
    let saves_dir = saves_dir_for(title_dir, name);
    let (bytes, files) = tree(&saves_dir);
    ProfileInfo {
        name: display_name(name),
        gamertag: DEFAULT_GAMERTAG.to_owned(),
        is_default: is_default_name(name),
        saves_dir,
        bytes,
        files,
    }
}

/// Default first, then the others by name.
pub fn list(title_dir: &Path) -> Vec<ProfileInfo> {
    let mut names = vec![DEFAULT_NAME.to_owned()];
    if let Ok(entries) = std::fs::read_dir(parked_root(title_dir)) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                let n = e.file_name().to_string_lossy().into_owned();
                if !is_default_name(&n) {
                    names.push(n);
                }
            }
        }
    }
    let act = active(title_dir);
    if !names.iter().any(|n| n.eq_ignore_ascii_case(&act)) {
        names.push(act);
    }
    names[1..].sort_by_key(|n| n.to_lowercase());
    names.iter().map(|n| info(title_dir, n)).collect()
}

fn exists(title_dir: &Path, name: &str) -> bool {
    list(title_dir).iter().any(|p| p.name.eq_ignore_ascii_case(name.trim()))
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), target)?;
        }
    }
    Ok(())
}

/// A new parked profile, empty or with a copy of `copy_from`'s saves.
pub fn create(title_dir: &Path, name: &str, copy_from: Option<&str>) -> Result<ProfileInfo, String> {
    let name = validate_name(name)?;
    if exists(title_dir, &name) {
        return Err(format!("A profile named \"{name}\" already exists."));
    }
    let dir = parked(title_dir, &name);
    match copy_from {
        Some(src) => {
            let from = saves_dir_for(title_dir, src);
            if from.is_dir() {
                copy_tree(&from, &dir).map_err(|e| format!("Copying saves: {e}"))?;
            } else {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            }
        }
        None => std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?,
    }
    Ok(info(title_dir, &name))
}

pub fn rename(title_dir: &Path, old: &str, new: &str) -> Result<ProfileInfo, String> {
    if is_default_name(old) {
        return Err("The Default profile cannot be renamed.".into());
    }
    let new = validate_name(new)?;
    if !old.trim().eq_ignore_ascii_case(&new) && exists(title_dir, &new) {
        return Err(format!("A profile named \"{new}\" already exists."));
    }
    let was_active = display_name(old).eq_ignore_ascii_case(&active(title_dir));
    let from = parked_root(title_dir).join(display_name(old));
    let to = parked_root(title_dir).join(&new);
    if from.is_dir() {
        std::fs::rename(&from, &to).map_err(|e| format!("Renaming: {e}"))?;
    } else {
        std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    }
    if was_active {
        set_active(title_dir, &new)?;
    }
    Ok(info(title_dir, &new))
}

/// Deletes a parked profile (the active one is switched away from first).
pub fn delete(title_dir: &Path, name: &str) -> Result<(), String> {
    if is_default_name(name) {
        return Err("The Default profile cannot be deleted.".into());
    }
    if display_name(name).eq_ignore_ascii_case(&active(title_dir)) {
        switch(title_dir, DEFAULT_NAME)?;
    }
    let dir = parked_root(title_dir).join(display_name(name));
    if dir.is_dir() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("Deleting: {e}"))?;
    }
    Ok(())
}

/// Puts `name`'s saves into `saves\` (parking the ones there now).
pub fn switch(title_dir: &Path, name: &str) -> Result<(), String> {
    let cur = active(title_dir);
    let want = display_name(name);
    if cur.eq_ignore_ascii_case(&want) {
        return Ok(());
    }
    let live = live(title_dir);
    let park_cur = parked(title_dir, &cur);
    let bring = parked(title_dir, &want);
    if park_cur.exists() && std::fs::read_dir(&park_cur).is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!(
            "Both {} and {} hold saves of \"{cur}\": move one away by hand first.",
            live.display(),
            park_cur.display()
        ));
    }
    let _ = std::fs::remove_dir(&park_cur);
    std::fs::create_dir_all(park_cur.parent().unwrap_or(title_dir)).map_err(|e| e.to_string())?;
    if live.exists() {
        std::fs::rename(&live, &park_cur).map_err(|e| format!("Parking \"{cur}\" (is the game running?): {e}"))?;
    }
    let brought = if bring.is_dir() { std::fs::rename(&bring, &live) } else { std::fs::create_dir_all(&live) };
    if let Err(e) = brought {
        // Put the old saves back where they were.
        let _ = std::fs::rename(&park_cur, &live);
        return Err(format!("Bringing in \"{want}\": {e}"));
    }
    // The parked profile's folder stays (it is how the profile is listed).
    let _ = std::fs::create_dir_all(parked_root(title_dir).join(&want));
    set_active(title_dir, &want)
}
