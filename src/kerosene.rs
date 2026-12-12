//! Kerosene (github.com/ACDevkit/Kerosene, MIT): the story-mode mod menu that runs on
//! ViceHook (github.com/ACDevkit/vicehook, larp-support branch, MIT). Both are built
//! locally from their sources; this module only puts them in front of larp or takes
//! them away, and sets the key that opens and closes the menu.
//!
//! - The local build waits in `<home>\kerosene\`: `ViceHook.dll`, `Kerosene.asi` and
//!   `data\` (Kerosene's own data folder).
//! - On: `ViceHook.dll` and `Kerosene.asi` are copied into `mods\` and `data\` into
//!   `mods\Kerosene\`. larp loads `mods\ViceHook.dll` and leaves the `.asi` beside it to
//!   ViceHook (larp's mods.rs, `ASI_HOSTS`), so no `xinput1_4.dll` loader is needed.
//! - Off: the two files are taken out of `mods\`. `mods\Kerosene\` stays: it holds the
//!   player's settings, outfits and bookmarks, and larp does not load subfolders.
//! - The key is `menu_key` in `mods\Kerosene\settings.ini`, as Kerosene reads it
//!   (Kerosene src/settings.cpp; names from src/ui.cpp `kKeyNames`). `auto` is F4 under
//!   larp. Kerosene itself gives up a key larp uses (F2, F5 to F10) and goes back to auto.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const HOOK: &str = "ViceHook.dll";
const MENU: &str = "Kerosene.asi";

/// The menu keys offered: (settings.ini value, label). Kerosene's key names; larp's own
/// keys (F2, F5 to F10) and ViceHook's (` and Insert) left out.
pub const KEYS: [(&str, &str); 22] = [
    ("auto", "F4 (Kerosene's default)"),
    ("F1", "F1"),
    ("F3", "F3"),
    ("F4", "F4"),
    ("F11", "F11 (also the co-op menu's default)"),
    ("F12", "F12"),
    ("Home", "Home"),
    ("End", "End"),
    ("Page Up", "Page Up"),
    ("Page Down", "Page Down"),
    ("Delete", "Delete"),
    ("Pause", "Pause"),
    ("Scroll Lock", "Scroll Lock"),
    ("Num *", "Num *"),
    ("Num /", "Num /"),
    ("Num -", "Num -"),
    ("Num +", "Num +"),
    ("Num 9", "Num 9"),
    ("Num .", "Num ."),
    ("M", "M (the game sees it too)"),
    ("K", "K (the game sees it too)"),
    ("O", "O (the game sees it too)"),
];

/// What the page shows; [`refresh`] reads it again from disk.
pub static ON: AtomicBool = AtomicBool::new(false);
pub static READY: AtomicBool = AtomicBool::new(false);
pub static KEY: AtomicUsize = AtomicUsize::new(0);

fn store(home: &Path) -> PathBuf {
    home.join("kerosene")
}

fn mods(home: &Path) -> PathBuf {
    crate::modlist::mods_dir(home)
}

fn settings_ini(home: &Path) -> PathBuf {
    mods(home).join("Kerosene").join("settings.ini")
}

/// Kerosene's and ViceHook's own files in `mods\`, kept off the Mods list (renaming them for
/// the load order would break them: larp knows ViceHook by its file name).
pub fn is_own_file(file: &str) -> bool {
    let f = file.to_ascii_lowercase();
    matches!(f.as_str(), "vicehook.dll" | "kerosene.asi")
}

/// The local build is there to install.
pub fn ready(home: &Path) -> bool {
    let s = store(home);
    s.join(HOOK).is_file() && s.join(MENU).is_file() && s.join("data").is_dir()
}

/// Kerosene is in front of larp now.
pub fn enabled(home: &Path) -> bool {
    let m = mods(home);
    m.join(HOOK).is_file() && m.join(MENU).is_file()
}

/// The index in [`KEYS`] of `menu_key` in settings.ini (auto when unset or unknown).
pub fn key(home: &Path) -> usize {
    let Ok(text) = std::fs::read_to_string(settings_ini(home)) else { return 0 };
    let value = text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "menu_key").then(|| v.trim().to_owned())
    });
    value
        .and_then(|v| KEYS.iter().position(|(k, _)| k.eq_ignore_ascii_case(&v)))
        .unwrap_or(0)
}

pub fn refresh(home: &Path) {
    READY.store(ready(home), Ordering::Release);
    ON.store(enabled(home), Ordering::Release);
    KEY.store(key(home), Ordering::Release);
}

fn locked(e: &std::io::Error, what: &Path) -> String {
    let hint = if e.raw_os_error() == Some(32) { " (close the game first)" } else { "" };
    format!("{}: {e}{hint}", what.display())
}

/// Copies `from` into `to`, folders too, replacing Kerosene's shipped files (the player's
/// own files have other names and stay).
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| locked(&e, to))?;
    for entry in std::fs::read_dir(from).map_err(|e| locked(&e, from))? {
        let entry = entry.map_err(|e| locked(&e, from))?;
        let src = entry.path();
        let dest = to.join(entry.file_name());
        if src.is_dir() {
            copy_tree(&src, &dest)?;
        } else {
            std::fs::copy(&src, &dest).map_err(|e| locked(&e, &dest))?;
        }
    }
    Ok(())
}

/// Puts Kerosene in front of larp (on) or takes it away (off).
pub fn set_enabled(home: &Path, on: bool) -> Result<(), String> {
    let m = mods(home);
    if on {
        if !ready(home) {
            return Err(format!("The local Kerosene build is missing: {}\\ needs {HOOK}, {MENU} and data\\.", store(home).display()));
        }
        let s = store(home);
        copy_tree(&s.join("data"), &m.join("Kerosene"))?;
        for f in [HOOK, MENU] {
            let dest = m.join(f);
            std::fs::copy(s.join(f), &dest).map_err(|e| locked(&e, &dest))?;
        }
    } else {
        for f in [MENU, HOOK] {
            let p = m.join(f);
            if p.is_file() {
                std::fs::remove_file(&p).map_err(|e| locked(&e, &p))?;
            }
        }
    }
    refresh(home);
    Ok(())
}

/// Writes `menu_key` into Kerosene's settings.ini, every other line as it was.
pub fn set_key(home: &Path, at: usize) -> Result<(), String> {
    let value = KEYS.get(at).map_or("auto", |(k, _)| *k);
    let path = settings_ini(home);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| locked(&e, dir))?;
    }
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut out = String::with_capacity(text.len() + 24);
    let mut done = false;
    for line in text.lines() {
        let is_key = line.split_once('=').is_some_and(|(k, _)| k.trim() == "menu_key");
        if is_key {
            if !done {
                out.push_str(&format!("menu_key={value}\n"));
                done = true;
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !done {
        out.push_str(&format!("menu_key={value}\n"));
    }
    std::fs::write(&path, out).map_err(|e| locked(&e, &path))?;
    refresh(home);
    Ok(())
}

/// The label of the key the menu opens with now, for the status line.
pub fn key_name(at: usize) -> &'static str {
    match KEYS.get(at) {
        Some(("auto", _)) | None => "F4",
        Some((k, _)) => k,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(tag: &str) -> PathBuf {
        let h = std::env::temp_dir().join(format!("larp-launcher-kerosene-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&h);
        std::fs::create_dir_all(h.join("kerosene").join("data").join("locales")).unwrap();
        std::fs::write(h.join("kerosene").join(HOOK), b"hook").unwrap();
        std::fs::write(h.join("kerosene").join(MENU), b"menu").unwrap();
        std::fs::write(h.join("kerosene").join("data").join("peds.txt"), b"new").unwrap();
        std::fs::write(h.join("kerosene").join("data").join("locales").join("es.txt"), b"es").unwrap();
        h
    }

    #[test]
    fn on_off_keeps_the_players_files_and_the_key() {
        let h = home("onoff");
        std::fs::create_dir_all(h.join("mods").join("Kerosene")).unwrap();
        std::fs::write(h.join("mods").join("Kerosene").join("settings.ini"), "accent=3\nmenu_key=F12\nsnow=1\n").unwrap();
        std::fs::write(h.join("mods").join("Kerosene").join("peds.txt"), b"old").unwrap();
        assert!(!enabled(&h));
        set_enabled(&h, true).unwrap();
        assert!(enabled(&h));
        assert_eq!(std::fs::read(h.join("mods").join("Kerosene").join("peds.txt")).unwrap(), b"new");
        assert!(h.join("mods").join("Kerosene").join("locales").join("es.txt").is_file());
        assert_eq!(KEYS[key(&h)].0, "F12");
        set_key(&h, KEYS.iter().position(|(k, _)| *k == "Home").unwrap()).unwrap();
        let ini = std::fs::read_to_string(h.join("mods").join("Kerosene").join("settings.ini")).unwrap();
        assert_eq!(ini, "accent=3\nmenu_key=Home\nsnow=1\n");
        set_enabled(&h, false).unwrap();
        assert!(!enabled(&h));
        assert!(h.join("mods").join("Kerosene").join("settings.ini").is_file());
        let _ = std::fs::remove_dir_all(&h);
    }

    #[test]
    fn key_without_a_settings_file_is_auto_and_can_be_set() {
        let h = home("key");
        assert_eq!(key(&h), 0);
        set_key(&h, 3).unwrap();
        assert_eq!(std::fs::read_to_string(settings_ini(&h)).unwrap(), "menu_key=F4\n");
        assert!(is_own_file("ViceHook.DLL") && is_own_file("kerosene.asi") && !is_own_file("ViceMenu.asi"));
        let _ = std::fs::remove_dir_all(&h);
    }
}
