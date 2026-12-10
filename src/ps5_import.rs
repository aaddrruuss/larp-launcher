//! Importing a PS5 GTA VI save as a new save profile.
//!
//! The conversion is done by `bin\gta6save.exe`, built from Noamb15's
//! gta6-ps5-to-victory (MIT): it takes a PS5 save already decrypted on the
//! PS5 side (a Garlic Save Manager zip, a folder or a single SARC file) and
//! writes the zip Victory imports, whose `saves\` tree is laid out as larp's
//! own. That tree becomes the new profile's saves, with the active profile's
//! `Player~*` container (the game's own settings) when the zip has none.
//!
//! The tool keeps the file it reads the save keys from under
//! `%LOCALAPPDATA%\gta6-ps5-to-victory`; it is run with LOCALAPPDATA pointed
//! at `<package>\tools-data`, so nothing lands outside the package.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::profiles;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const USER: &str = "0009000000000001";
const SCID: &str = "00000000-0000-0000-0000-00007952987a";

/// The converter beside larp: `<package>\bin\gta6save.exe`.
pub fn tool(home: &Path) -> PathBuf {
    home.join("bin").join("gta6save.exe")
}

/// What an import made.
pub struct Imported {
    pub profile: String,
    pub saves: usize,
}

/// Converts the PS5 save at `input` into a new profile named `name`.
pub fn import(home: &Path, title_dir: &Path, input: &Path, name: &str, active: &str) -> Result<Imported, String> {
    let tool = tool(home);
    if !tool.is_file() {
        return Err(format!("The PS5 save converter is not installed:\n{}", tool.display()));
    }
    let work = home.join("temp").join(format!("ps5-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let result = convert_into(home, title_dir, &tool, &work, input, name, active);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn convert_into(
    home: &Path,
    title_dir: &Path,
    tool: &Path,
    work: &Path,
    input: &Path,
    name: &str,
    active: &str,
) -> Result<Imported, String> {
    let zip = work.join("import.zip");
    let data = home.join("tools-data");
    let _ = std::fs::create_dir_all(&data);
    let out = Command::new(tool)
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

    let unpacked = work.join("unpacked");
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    let tar = std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("tar.exe"))
        .filter(|t| t.is_file())
        .ok_or("Windows' tar.exe (to unpack the zip) was not found.")?;
    let status = Command::new(tar)
        .arg("-xf")
        .arg(&zip)
        .arg("-C")
        .arg(&unpacked)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Unpacking the converted save: {e}"))?;
    let tree = unpacked.join("saves");
    let containers = tree.join(USER).join(SCID);
    if !status.success() || !containers.is_dir() {
        return Err("The converted zip does not hold a saves folder.".into());
    }
    let saves = count_saves(&containers);
    if saves == 0 {
        return Err(format!("No save came out of the conversion.\n\n{}", tail(&log, 18)));
    }

    let created = profiles::create(title_dir, name, None)?;
    let dest = profiles::saves_dir_for(title_dir, &created.name);
    let fill = || -> std::io::Result<()> {
        copy_tree(&tree, &dest)?;
        // The game's settings come along from the active profile when the
        // zip has no profile container of its own.
        let target = dest.join(USER).join(SCID);
        let has_player = list_containers(&target).iter().any(|n| n.starts_with("Player~"));
        if !has_player {
            let from = profiles::saves_dir_for(title_dir, active).join(USER).join(SCID);
            for n in list_containers(&from).into_iter().filter(|n| n.starts_with("Player~")) {
                copy_tree(&from.join(&n), &target.join(&n))?;
            }
        }
        Ok(())
    };
    if let Err(e) = fill() {
        let _ = std::fs::remove_dir_all(dest.parent().unwrap_or(&dest));
        return Err(format!("Copying the converted save: {e}"));
    }
    Ok(Imported { profile: created.name, saves })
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

/// The story saves in a containers folder (`SARC*~*`).
fn count_saves(dir: &Path) -> usize {
    list_containers(dir).iter().filter(|n| n.starts_with("SARC") && n.contains('~')).count()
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

fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_story_save_containers() {
        let d = std::env::temp_dir().join(format!("larp-ps5-count-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for n in ["SARC0000~f3a9b4e1a0576c96", "SARC0015~f3ad35e1a05a7da0", "Player~333dc56ddffd8ea0", "junk"] {
            std::fs::create_dir_all(d.join(n)).unwrap();
        }
        assert_eq!(count_saves(&d), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        assert_eq!(tail("a\n\nb\nc\n", 2), "b\nc");
    }
}
