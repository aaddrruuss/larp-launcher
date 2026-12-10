//! Playing a mission again: a new save profile from a point of a profile's
//! story.
//!
//! larp keeps a copy of a story save each time the story moves on (the
//! mission named in the save's header or the completion percentage
//! changes) in the profile's `saves\_history\<time>-<slot>\` (larp's
//! `save_history`). Each one is the story just after a mission ended, which
//! is just before the next one. The profile's own story saves are points
//! too. [`make_profile`] makes a profile holding only the point picked (and
//! the source profile's `Player~*` settings), so the game continues there.

use std::path::{Path, PathBuf};

use crate::profiles;
use crate::ps5_import::{SCID, USER};

const HISTORY: &str = "_history";
const HEADER: usize = 0x170;

pub struct Point {
    /// The version folder holding the save's files.
    pub dir: PathBuf,
    /// The container folder's name (`SARCnnnn~<hash>`).
    pub folder: String,
    pub title: String,
    pub percent: f32,
    pub time: u64,
    /// Kept by larp's history (else one of the profile's saves now).
    pub history: bool,
}

/// The mission and percentage in a story save's header (without the
/// "(Autosave)" mark), and its time.
fn read_point(data: &Path) -> Option<(String, f32, u64)> {
    let mut h = vec![0u8; HEADER];
    let mut f = std::fs::File::open(data).ok()?;
    std::io::Read::read_exact(&mut f, &mut h).ok()?;
    if &h[..4] != b"ASAV" {
        return None;
    }
    let units: Vec<u16> = h[0x28..0x128].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    let mut title = String::from_utf16_lossy(&units[..end]).trim().to_owned();
    if title.starts_with('(') {
        if let Some(close) = title.find(") ") {
            title = title[close + 2..].trim().to_owned();
        }
    }
    let percent = f32::from_le_bytes(h[0x158..0x15c].try_into().ok()?);
    let time = u64::from_le_bytes(h[0x20..0x28].try_into().ok()?);
    percent.is_finite().then_some((title, percent, time))
}

fn dirs(dir: &Path) -> Vec<(String, PathBuf)> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
                .collect()
        })
        .unwrap_or_default()
}

fn newest_version(container: &Path) -> Option<PathBuf> {
    dirs(container)
        .into_iter()
        .filter_map(|(n, p)| Some((n.strip_prefix('v')?.parse::<u64>().ok().filter(|&v| v > 0)?, p)))
        .max_by_key(|(v, _)| *v)
        .map(|(_, p)| p)
}

fn is_story(folder: &str) -> bool {
    folder.len() > 9 && folder.starts_with("SARC") && folder[4..8].bytes().all(|b| b.is_ascii_digit()) && folder.as_bytes()[8] == b'~'
}

/// The story points of a profile, newest first: one per mission and
/// percentage, the earliest copy of each.
pub fn points(title_dir: &Path, profile: &str) -> Vec<Point> {
    let saves = profiles::saves_dir_for(title_dir, profile);
    let mut all = Vec::new();
    for (_, point) in dirs(&saves.join(HISTORY)) {
        for (folder, container) in dirs(&point) {
            if let Some(v) = is_story(&folder).then(|| newest_version(&container)).flatten() {
                all.push((folder, v, true));
            }
        }
    }
    for (folder, container) in dirs(&saves.join(USER).join(SCID)) {
        if let Some(v) = is_story(&folder).then(|| newest_version(&container)).flatten() {
            all.push((folder, v, false));
        }
    }
    let mut out: Vec<Point> = all
        .into_iter()
        .filter_map(|(folder, dir, history)| {
            let (title, percent, time) = read_point(&dir.join("0"))?;
            Some(Point { dir, folder, title, percent, time, history })
        })
        .collect();
    out.sort_by_key(|p| p.time);
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(format!("{:.2}|{}", p.percent, p.title)));
    out.reverse();
    out
}

/// A free profile name for a replay of `title`.
fn replay_name(title: &str, existing: &[String]) -> String {
    let clean: String = title
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '(' | ')') { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let base: String = format!("Replay {clean}").chars().take(profiles::MAX_NAME_LEN - 3).collect::<String>().trim().to_owned();
    (1..)
        .map(|i| if i == 1 { base.clone() } else { format!("{base} {i}") })
        .find(|n| !existing.iter().any(|e| e.eq_ignore_ascii_case(n)))
        .unwrap_or(base)
}

/// A new profile holding only `point` and `from`'s settings container.
pub fn make_profile(title_dir: &Path, from: &str, point: &Point, existing: &[String]) -> Result<String, String> {
    let name = replay_name(&point.title, existing);
    let created = profiles::create(title_dir, &name, None)?;
    let dest = profiles::saves_dir_for(title_dir, &created.name).join(USER).join(SCID);
    let fill = || -> std::io::Result<()> {
        let v = dest.join(&point.folder).join("v1");
        std::fs::create_dir_all(&v)?;
        for e in std::fs::read_dir(&point.dir)?.flatten() {
            if e.file_type()?.is_file() {
                std::fs::copy(e.path(), v.join(e.file_name()))?;
            }
        }
        let src = profiles::saves_dir_for(title_dir, from).join(USER).join(SCID);
        for (folder, container) in dirs(&src) {
            if folder.starts_with("Player~") {
                if let Some(newest) = newest_version(&container) {
                    let to = dest.join(&folder).join("v1");
                    std::fs::create_dir_all(&to)?;
                    for e in std::fs::read_dir(&newest)?.flatten() {
                        if e.file_type()?.is_file() {
                            std::fs::copy(e.path(), to.join(e.file_name()))?;
                        }
                    }
                }
            }
        }
        Ok(())
    };
    if let Err(e) = fill() {
        let parked = profiles::saves_dir_for(title_dir, &created.name);
        let _ = std::fs::remove_dir_all(parked.parent().unwrap_or(&parked));
        return Err(format!("Writing the replay profile: {e}"));
    }
    Ok(created.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_names_are_valid_and_free() {
        let n = replay_name("Operación Bestia Gloriosa: parte 2!", &[]);
        assert!(n.starts_with("Replay Operación Bestia"));
        assert!(n.chars().count() <= profiles::MAX_NAME_LEN);
        assert!(profiles::validate_name(&n).is_ok());
        assert_eq!(replay_name("Abe el Honesto", &[]), "Replay Abe el Honesto");
        assert_eq!(replay_name("A", &["Replay A".to_owned()]), "Replay A 2");
    }

    #[test]
    fn story_folders_only() {
        assert!(is_story("SARC0015~f3ad35e1a05a7da0"));
        assert!(!is_story("Player~333dc56ddffd8ea0"));
    }
}
