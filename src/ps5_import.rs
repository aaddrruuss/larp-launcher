//! Bringing PS5 GTA VI saves in as a new save profile.
//!
//! Two kinds of input:
//!
//! - **Save Garage exports** (NotHGM's Save Garage, GPL-3.0,
//!   <https://github.com/NotHGM/save-garage>): the zips its "Use this save on
//!   an Xbox, VIctory or Whiplash" step writes ("Whiplash", "Only its slot
//!   folder"). They already hold slot folders as larp keeps them
//!   (`SARCnnnn~<hash>\v<n>\{0,1,manifest}`), so each is checked and copied.
//!   Save Garage itself gets the save off the PS5 over the home network (the
//!   console's own Data Transfer) and decrypts it through GarlicSaves; it is
//!   started by [`start_save_garage`] from `<package>\tools\SaveGarage`.
//! - **A decrypted PS5 save** (a Garlic Save Manager zip, a folder or a SARC
//!   file): converted by `bin\gta6save.exe`, built from Noamb15's
//!   gta6-ps5-to-victory (MIT), whose Victory import zip has larp's layout.
//!   The tool keeps the file it reads the save keys from under
//!   `%LOCALAPPDATA%\gta6-ps5-to-victory`; it is run with LOCALAPPDATA
//!   pointed at `<package>\tools-data`, so nothing lands outside the package.
//!
//! Either way the saves become a new profile, with the active profile's
//! `Player~*` container (the game's own settings) when none came along.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::profiles;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
pub(crate) const USER: &str = "0009000000000001";
pub(crate) const SCID: &str = "00000000-0000-0000-0000-00007952987a";

/// The converter beside larp: `<package>\bin\gta6save.exe`.
pub fn tool(home: &Path) -> PathBuf {
    home.join("bin").join("gta6save.exe")
}

/// Save Garage's folder: `<package>\tools\SaveGarage`.
pub fn save_garage(home: &Path) -> PathBuf {
    home.join("tools").join("SaveGarage")
}

fn save_garage_python(home: &Path) -> PathBuf {
    save_garage(home).join("app").join("python").join("python.exe")
}

fn save_garage_main(home: &Path) -> PathBuf {
    save_garage(home).join("app").join("engine").join("main.py")
}

pub fn has_save_garage(home: &Path) -> bool {
    save_garage_python(home).is_file() && save_garage_main(home).is_file()
}

/// Starts Save Garage in a console window of its own (closing it stops
/// Save Garage); with `open`, its page opens in the browser. `hidden`
/// starts it with no window at all, as the launcher's save editor does
/// (it asks Save Garage to quit when done). It runs in its portable mode:
/// no SAVEGARAGE_DESKTOP, so its data stays in `tools\SaveGarage\app\data`,
/// where its automatic updates are kept off (`config.json`).
pub fn start_save_garage(home: &Path, open: bool, hidden: bool) -> Result<(), String> {
    crate::save_garage_bundle::ensure(home)?;
    let data = save_garage(home).join("app").join("data");
    let _ = std::fs::create_dir_all(&data);
    let config = data.join("config.json");
    if !config.is_file() {
        let _ = std::fs::write(&config, "{\"autoUpdate\": false}\n");
    }
    let mut cmd = Command::new(save_garage_python(home));
    cmd.arg(save_garage_main(home));
    if open {
        cmd.arg("--open");
    }
    cmd.current_dir(save_garage(home))
        .env_remove("SAVEGARAGE_DESKTOP")
        .creation_flags(if hidden { CREATE_NO_WINDOW } else { CREATE_NEW_CONSOLE })
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Save Garage did not start: {e}"))
}

/// What an import made.
pub struct Imported {
    pub profile: String,
    pub saves: usize,
}

/// One slot to write: its folder name and its three files.
#[derive(Debug)]
pub(crate) struct Slot {
    pub(crate) name: String,
    pub(crate) data: Vec<u8>,
    pub(crate) header: Vec<u8>,
    pub(crate) manifest: Vec<u8>,
}

/// Brings the saves in `inputs` into a new profile named `name`: Save
/// Garage exports as they are, else one decrypted PS5 save through
/// `gta6save.exe`.
pub fn import(home: &Path, title_dir: &Path, inputs: &[PathBuf], name: &str, active: &str) -> Result<Imported, String> {
    let work = home.join("temp").join(format!("ps5-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let result = (|| {
        let slots = slots_from_exports(&work, inputs)?;
        let slots = if slots.is_empty() {
            let [input] = inputs else {
                return Err("None of these files holds Save Garage slot folders. A decrypted PS5 save can be \
                            converted one file at a time."
                    .to_owned());
            };
            if tool(home).is_file() { convert(home, &work, input)? } else { crate::save_editor::convert_ps5(home, input)? }
        } else {
            slots
        };
        write_profile(title_dir, &slots, name, active)
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// The slots in Save Garage export zips (or folders): every
/// `SARCnnnn~<hash>` folder's newest complete version, checked. None when no
/// input holds one.
fn slots_from_exports(work: &Path, inputs: &[PathBuf]) -> Result<Vec<Slot>, String> {
    let mut slots: Vec<Slot> = Vec::new();
    for (i, input) in inputs.iter().enumerate() {
        let root = if input.is_dir() {
            input.clone()
        } else {
            let to = work.join(format!("in{i}"));
            std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            if !unzip(input, &to) {
                continue;
            }
            to
        };
        for slot in find_slots(&root)? {
            if slots.iter().any(|s| s.name == slot.name) {
                return Err(format!("Two files hold {}: pick one export of each save.", slot_label(&slot.name)));
            }
            slots.push(slot);
        }
    }
    Ok(slots)
}

fn system_tar() -> Option<PathBuf> {
    std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("tar.exe")).filter(|t| t.is_file())
}

/// Zips `dir\leaf` (kept as the zip's top folder) into `zip`, with
/// Windows' own tar.
pub(crate) fn zip_dir(dir: &Path, leaf: &str, zip: &Path) -> bool {
    let Some(tar) = system_tar() else { return false };
    let _ = std::fs::remove_file(zip);
    Command::new(tar)
        .arg("-a")
        .arg("-c")
        .arg("-f")
        .arg(zip)
        .arg("-C")
        .arg(dir)
        .arg(leaf)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
        && zip.is_file()
}

pub(crate) fn unzip(zip: &Path, to: &Path) -> bool {
    let Some(tar) = system_tar() else { return false };
    Command::new(tar)
        .arg("-xf")
        .arg(zip)
        .arg("-C")
        .arg(to)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
}

/// Whether `name` is a story save slot folder: `SARCnnnn~` and the FNV-1a
/// hash of `SARCnnnn` in 16 lower-case hex digits (as the game names it).
fn is_slot_folder(name: &str) -> bool {
    let Some((slot, hash)) = name.split_once('~') else { return false };
    slot.len() == 8
        && slot.starts_with("SARC")
        && slot[4..].bytes().all(|b| b.is_ascii_digit())
        && hash == format!("{:016x}", fnv1a64(slot))
}

fn fnv1a64(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn slot_label(folder: &str) -> String {
    let slot = folder.split('~').next().unwrap_or(folder);
    if slot == "SARC0015" { "the autosave".to_owned() } else { slot.to_owned() }
}

/// The slot folders anywhere under `root`.
pub(crate) fn find_slots(root: &Path) -> Result<Vec<Slot>, String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if is_slot_folder(&name) {
                out.push(read_slot(&e.path(), &name)?);
            } else {
                stack.push(e.path());
            }
        }
    }
    Ok(out)
}

/// A slot folder's newest version (`v<n>`), checked as the game writes one.
fn read_slot(dir: &Path, name: &str) -> Result<Slot, String> {
    let newest = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.strip_prefix('v').and_then(|v| v.parse::<u64>().ok()).filter(|&v| v > 0).map(|v| (v, e.path()))
        })
        .max_by_key(|(v, _)| *v)
        .map(|(_, p)| p)
        .ok_or_else(|| format!("{}: no version folder in the export.", slot_label(name)))?;
    let read = |f: &str, max: u64| -> Result<Vec<u8>, String> {
        let p = newest.join(f);
        let len = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        if len == 0 || len > max {
            return Err(format!("{}: its file '{f}' is missing or the wrong size.", slot_label(name)));
        }
        std::fs::read(&p).map_err(|e| e.to_string())
    };
    let slot = Slot {
        name: name.to_owned(),
        data: read("0", 16 << 20)?,
        header: read("1", 4096)?,
        manifest: read("manifest", 4096)?,
    };
    check_slot(&slot)?;
    Ok(slot)
}

/// The checks a slot passes before it is written: its manifest names it,
/// its data is an ASAV save and its header gives the data's size.
fn check_slot(slot: &Slot) -> Result<(), String> {
    let short = slot.name.split('~').next().unwrap_or("");
    let mut want = Vec::new();
    for s in [short, short, "Save Game Data", "Save Game Header"] {
        want.extend_from_slice(&(s.len() as u32).to_le_bytes());
        want.extend_from_slice(s.as_bytes());
    }
    let header_size = slot.header.get(4..8).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if slot.manifest != want || !slot.data.starts_with(b"ASAV") || header_size != Some(slot.data.len()) {
        return Err(format!("{} is not a complete save in the port's format.", slot_label(&slot.name)));
    }
    Ok(())
}

/// One decrypted PS5 save through gta6save.exe, as slots.
fn convert(home: &Path, work: &Path, input: &Path) -> Result<Vec<Slot>, String> {
    let tool = tool(home);
    if !tool.is_file() {
        return Err(format!(
            "This file is not a Save Garage export, and the PS5 save converter for decrypted saves is not installed:\n{}",
            tool.display()
        ));
    }
    let zip = work.join("import.zip");
    let data = home.join("tools-data");
    let _ = std::fs::create_dir_all(&data);
    let out = Command::new(&tool)
        .arg("ps5-to-victory")
        .arg(input)
        .arg(&zip)
        .env("LOCALAPPDATA", &data)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("The converter did not start: {e}"))?;
    let log = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    if !out.status.success() || !zip.is_file() {
        return Err(format!("The PS5 save was not converted.\n\n{}", tail(&log, 18)));
    }
    let unpacked = work.join("converted");
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    if !unzip(&zip, &unpacked) {
        return Err("Unpacking the converted save failed.".into());
    }
    let slots = find_slots(&unpacked)?;
    if slots.is_empty() {
        return Err(format!("No save came out of the conversion.\n\n{}", tail(&log, 18)));
    }
    Ok(slots)
}

/// Writes `slots` as a new profile `name` (each in its own `v1`), with the
/// active profile's `Player~*` settings container.
fn write_profile(title_dir: &Path, slots: &[Slot], name: &str, active: &str) -> Result<Imported, String> {
    let created = profiles::create(title_dir, name, None)?;
    let dest = profiles::saves_dir_for(title_dir, &created.name);
    let target = dest.join(USER).join(SCID);
    let fill = || -> std::io::Result<()> {
        for slot in slots {
            let v = target.join(&slot.name).join("v1");
            std::fs::create_dir_all(&v)?;
            std::fs::write(v.join("0"), &slot.data)?;
            std::fs::write(v.join("1"), &slot.header)?;
            std::fs::write(v.join("manifest"), &slot.manifest)?;
        }
        let from = profiles::saves_dir_for(title_dir, active).join(USER).join(SCID);
        for n in list_containers(&from).into_iter().filter(|n| n.starts_with("Player~")) {
            copy_tree(&from.join(&n), &target.join(&n))?;
        }
        Ok(())
    };
    if let Err(e) = fill() {
        let _ = std::fs::remove_dir_all(dest.parent().unwrap_or(&dest));
        return Err(format!("Writing the imported saves: {e}"));
    }
    Ok(Imported { profile: created.name, saves: slots.len() })
}

fn list_containers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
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

fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(name: &str, data_len: usize) -> Slot {
        let short = name.split('~').next().unwrap();
        let mut manifest = Vec::new();
        for s in [short, short, "Save Game Data", "Save Game Header"] {
            manifest.extend_from_slice(&(s.len() as u32).to_le_bytes());
            manifest.extend_from_slice(s.as_bytes());
        }
        let mut data = b"ASAV".to_vec();
        data.resize(data_len, 0);
        let mut header = vec![0u8; 0x128];
        header[4..8].copy_from_slice(&(data_len as u32).to_le_bytes());
        Slot { name: name.to_owned(), data, header, manifest }
    }

    #[test]
    fn slot_folders_carry_the_games_own_hash() {
        // As in a real save folder: SARC0000~f3a9b4e1a0576c96.
        assert!(is_slot_folder("SARC0000~f3a9b4e1a0576c96"));
        assert!(is_slot_folder("SARC0015~f3ad35e1a05a7da0"));
        assert!(!is_slot_folder("SARC0000~0000000000000000"));
        assert!(!is_slot_folder("Player~333dc56ddffd8ea0"));
    }

    #[test]
    fn a_slot_is_checked_before_it_is_written() {
        assert!(check_slot(&slot("SARC0000~f3a9b4e1a0576c96", 64)).is_ok());
        let mut bad = slot("SARC0000~f3a9b4e1a0576c96", 64);
        bad.header[4] = 1;
        assert!(check_slot(&bad).is_err());
        let mut bad = slot("SARC0000~f3a9b4e1a0576c96", 64);
        bad.data[0] = b'X';
        assert!(check_slot(&bad).is_err());
    }

    #[test]
    fn exports_are_read_from_their_newest_version() {
        let d = std::env::temp_dir().join(format!("larp-ps5-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let s = slot("SARC0001~f3a9b5e1a0576e49", 80);
        for (v, len) in [("v1", 40usize), ("v3", 80)] {
            let p = d.join("saves").join(&s.name).join(v);
            std::fs::create_dir_all(&p).unwrap();
            let t = slot(&s.name, len);
            std::fs::write(p.join("0"), &t.data).unwrap();
            std::fs::write(p.join("1"), &t.header).unwrap();
            std::fs::write(p.join("manifest"), &t.manifest).unwrap();
        }
        let found = find_slots(&d).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].data.len(), 80);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        assert_eq!(tail("a\n\nb\nc\n", 2), "b\nc");
    }
}
