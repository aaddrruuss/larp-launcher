//! The Mods page: the `.dll` / `.asi` mods larp loads from `mods\`, without
//! touching larp itself. larp loads every `.dll` / `.asi` straight in
//! `mods\` (not its subfolders), in file-name order, so:
//!
//! - a disabled mod waits in `mods\disabled\`;
//! - the load order is the name order: reordering gives the enabled mods a
//!   `NN-` prefix (`01-`, `02-`, ...).
//!
//! A mod's companion files (same name, other extension: its `.ini`, ...) move
//! and are renamed with it.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const DISABLED: &str = "disabled";

#[derive(Clone, Debug)]
pub struct ModInfo {
    /// File name in its folder (`01-larp_phone_web.dll`).
    pub file: String,
    /// The name shown: without the order prefix and extension.
    pub name: String,
    pub enabled: bool,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
    pub version: Option<String>,
    /// Files beside it with the same name (other extensions).
    pub companions: Vec<String>,
}

pub fn mods_dir(home: &Path) -> PathBuf {
    home.join("mods")
}

fn dir_of(home: &Path, enabled: bool) -> PathBuf {
    if enabled { mods_dir(home) } else { mods_dir(home).join(DISABLED) }
}

fn is_mod(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dll") || e.eq_ignore_ascii_case("asi"))
}

/// `01-name` -> `name`.
fn strip_order(stem: &str) -> &str {
    let b = stem.as_bytes();
    if b.len() > 3 && b[0].is_ascii_digit() && b[1].is_ascii_digit() && b[2] == b'-' { &stem[3..] } else { stem }
}

fn stem_of(file: &str) -> &str {
    Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or(file)
}

fn companions(dir: &Path, file: &str) -> Vec<String> {
    let stem = stem_of(file).to_ascii_lowercase();
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.eq_ignore_ascii_case(file) && stem_of(n).eq_ignore_ascii_case(&stem))
        .collect();
    out.sort();
    out
}

fn in_dir(dir: &Path, enabled: bool) -> Vec<ModInfo> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| is_mod(p)).collect();
    // larp's own order (`load_mods`: sorted paths).
    files.sort();
    files
        .into_iter()
        .filter_map(|p| {
            let file = p.file_name()?.to_str()?.to_owned();
            let meta = std::fs::metadata(&p).ok();
            Some(ModInfo {
                name: strip_order(stem_of(&file)).to_owned(),
                enabled,
                bytes: meta.as_ref().map_or(0, |m| m.len()),
                modified: meta.and_then(|m| m.modified().ok()),
                version: file_version(&p),
                companions: companions(dir, &file),
                file,
            })
        })
        .collect()
}

/// The enabled mods in load order, then the disabled ones.
pub fn list(home: &Path) -> Vec<ModInfo> {
    let mut all = in_dir(&mods_dir(home), true);
    let mut off = in_dir(&dir_of(home, false), false);
    off.sort_by_key(|m| m.name.to_ascii_lowercase());
    all.extend(off);
    all
}

fn locked_hint(e: &std::io::Error) -> String {
    // ERROR_SHARING_VIOLATION / ERROR_ACCESS_DENIED: loaded by a running game.
    if matches!(e.raw_os_error(), Some(32) | Some(5)) {
        format!("{e} (close the game first: Windows keeps a loaded mod locked)")
    } else {
        e.to_string()
    }
}

/// Moves `file` (and its companions) from one folder to another, renamed to
/// `new_stem` (keeping each extension).
fn shift(from: &Path, to: &Path, file: &str, new_stem: &str) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let mut names = vec![file.to_owned()];
    names.extend(companions(from, file));
    let target = |n: &str| {
        let ext = Path::new(n).extension().and_then(|e| e.to_str()).unwrap_or("");
        to.join(if ext.is_empty() { new_stem.to_owned() } else { format!("{new_stem}.{ext}") })
    };
    for n in &names {
        let dest = target(n);
        if dest.exists() && !dest.eq(&from.join(n)) {
            return Err(format!("{} is already there", dest.display()));
        }
    }
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    for n in &names {
        let (src, dest) = (from.join(n), target(n));
        if let Err(e) = std::fs::rename(&src, &dest) {
            // Put back what was moved.
            for (s, d) in done.iter().rev() {
                let _ = std::fs::rename(d, s);
            }
            return Err(format!("{n}: {}", locked_hint(&e)));
        }
        done.push((src, dest));
    }
    Ok(())
}

/// Enables or disables `m`. An enabled mod goes last in the order (numbered
/// when the others are).
pub fn set_enabled(home: &Path, m: &ModInfo, on: bool) -> Result<(), String> {
    if m.enabled == on {
        return Ok(());
    }
    let from = dir_of(home, m.enabled);
    let to = dir_of(home, on);
    let name = strip_order(stem_of(&m.file)).to_owned();
    let enabled = in_dir(&to, true);
    let numbered = on && !enabled.is_empty() && enabled.iter().all(|e| strip_order(stem_of(&e.file)) != stem_of(&e.file));
    shift(&from, &to, &m.file, &name)?;
    if numbered {
        // The others are numbered: number it last.
        let mut order = enabled;
        order.extend(in_dir(&to, true).into_iter().filter(|e| strip_order(stem_of(&e.file)) == stem_of(&e.file)));
        renumber(&to, &order)?;
    }
    Ok(())
}

/// Moves the enabled mod `file` one place earlier (`up`) or later in the load
/// order: the enabled mods are numbered `01-`, `02-`, ... in the new order.
pub fn move_mod(home: &Path, file: &str, up: bool) -> Result<(), String> {
    let dir = mods_dir(home);
    let mut order = in_dir(&dir, true);
    let i = order.iter().position(|m| m.file.eq_ignore_ascii_case(file)).ok_or("not an enabled mod")?;
    let j = if up { i.checked_sub(1) } else { (i + 1 < order.len()).then_some(i + 1) };
    let Some(j) = j else { return Ok(()) };
    order.swap(i, j);
    renumber(&dir, &order)
}

fn renumber(dir: &Path, order: &[ModInfo]) -> Result<(), String> {
    // Two steps (through temporary names), so no rename meets a name still
    // in use. A failure leaves names in step 1 or 2: each mod keeps working.
    let temp = dir.join(".larp-reorder");
    let mut staged = Vec::new();
    for m in order {
        let new_stem = format!("{:02}-{}", staged.len() + 1, strip_order(stem_of(&m.file)));
        let wanted = format!("{new_stem}.{}", Path::new(&m.file).extension().and_then(|e| e.to_str()).unwrap_or("dll"));
        if wanted == m.file {
            staged.push(None);
            continue;
        }
        if let Err(e) = shift(dir, &temp, &m.file, &new_stem) {
            // Back from the temporary folder what got there.
            for back in staged.iter().flatten() {
                let (file, stem): &(String, String) = back;
                let _ = shift(&temp, dir, file, stem);
            }
            let _ = std::fs::remove_dir(&temp);
            return Err(e);
        }
        staged.push(Some((wanted, new_stem)));
    }
    let mut result = Ok(());
    for (file, stem) in staged.iter().flatten() {
        if let Err(e) = shift(&temp, dir, file, stem) {
            result = Err(e);
        }
    }
    let _ = std::fs::remove_dir(&temp);
    result
}

/// Copies the mod at `src` (and its companions beside it) into `mods\`;
/// returns its file name there.
pub fn add(home: &Path, src: &Path) -> Result<String, String> {
    if !is_mod(src) {
        return Err("Not a .dll or .asi file.".to_owned());
    }
    let dir = mods_dir(home);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = src.file_name().and_then(|n| n.to_str()).ok_or("bad file name")?.to_owned();
    let from = src.parent().ok_or("no folder")?;
    let name = strip_order(stem_of(&file)).to_ascii_lowercase();
    if list(home).iter().any(|m| m.name.to_ascii_lowercase() == name) {
        return Err(format!("A mod named \"{}\" is already in the list.", strip_order(stem_of(&file))));
    }
    let mut names = vec![file.clone()];
    names.extend(companions(from, &file));
    for n in &names {
        std::fs::copy(from.join(n), dir.join(n)).map_err(|e| format!("{n}: {e}"))?;
    }
    Ok(file)
}

/// Sends `m` and its companions to the Recycle Bin.
pub fn remove(home: &Path, m: &ModInfo) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW};
    let dir = dir_of(home, m.enabled);
    let mut list: Vec<u16> = Vec::new();
    for n in std::iter::once(&m.file).chain(&m.companions) {
        list.extend(dir.join(n).to_string_lossy().encode_utf16());
        list.push(0);
    }
    list.push(0);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: list.as_ptr(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16,
        ..Default::default()
    };
    // SAFETY: a double-NUL-terminated list of our files.
    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc != 0 || op.fAnyOperationsAborted != 0 {
        return Err(format!("could not be removed (error {rc:#x}; close the game first if it is running)"));
    }
    Ok(())
}

/// A file to edit for the mod: its own `.ini` / `.json` / `.cfg` / `.toml` /
/// `.txt`, or a known one (larp_tv: the TV channels).
pub fn config_file(home: &Path, m: &ModInfo) -> Option<PathBuf> {
    let dir = dir_of(home, m.enabled);
    let own = m.companions.iter().find(|c| {
        Path::new(c)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["ini", "json", "cfg", "toml", "txt", "yaml", "yml"].contains(&e.to_ascii_lowercase().as_str()))
    });
    if let Some(c) = own {
        return Some(dir.join(c));
    }
    if m.name.eq_ignore_ascii_case("larp_tv") {
        return Some(home.join("tv-channels.txt"));
    }
    None
}

/// The file's version resource (`1.2.3.4`), if it has one.
fn file_version(path: &Path) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW};
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    // SAFETY: our own buffers, sized as Windows says.
    unsafe {
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut info: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let root = [b'\\' as u16, 0];
        if VerQueryValueW(data.as_ptr().cast(), root.as_ptr(), &mut info, &mut len) == 0 || info.is_null() {
            return None;
        }
        let f = &*(info as *const VS_FIXEDFILEINFO);
        let v = [f.dwFileVersionMS >> 16, f.dwFileVersionMS & 0xffff, f.dwFileVersionLS >> 16, f.dwFileVersionLS & 0xffff];
        (v != [0, 0, 0, 0]).then(|| format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3]))
    }
}

pub fn format_size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b if b >= 1 << 10 => format!("{} KB", b >> 10),
        b => format!("{b} B"),
    }
}

/// `2026-12-06` from a file time.
pub fn format_date(t: Option<SystemTime>) -> String {
    let Some(secs) = t.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64) else {
        return String::new();
    };
    // Days to civil date (Howard Hinnant's algorithm).
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(tag: &str) -> PathBuf {
        let h = std::env::temp_dir().join(format!("larp-modlist-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&h);
        std::fs::create_dir_all(mods_dir(&h)).unwrap();
        h
    }

    fn touch(p: PathBuf) {
        std::fs::write(p, b"x").unwrap();
    }

    fn names(h: &Path) -> Vec<(String, bool)> {
        list(h).into_iter().map(|m| (m.file, m.enabled)).collect()
    }

    #[test]
    fn disable_enable_reorder_remove_keep_companions() {
        let h = home("all");
        let d = mods_dir(&h);
        touch(d.join("alpha.dll"));
        touch(d.join("alpha.ini"));
        touch(d.join("beta.asi"));
        touch(d.join("readme.txt"));
        assert_eq!(names(&h), [("alpha.dll".into(), true), ("beta.asi".into(), true)]);
        let alpha = list(&h)[0].clone();
        assert_eq!(alpha.companions, ["alpha.ini"]);

        // Disable: off to mods\disabled with its .ini.
        set_enabled(&h, &alpha, false).unwrap();
        assert!(d.join(DISABLED).join("alpha.ini").is_file());
        assert_eq!(names(&h), [("beta.asi".into(), true), ("alpha.dll".into(), false)]);

        // Enable again: last.
        let alpha = list(&h)[1].clone();
        set_enabled(&h, &alpha, true).unwrap();
        assert_eq!(names(&h), [("alpha.dll".into(), true), ("beta.asi".into(), true)]);

        // Move beta up: numbered in the new order, companions renamed too.
        move_mod(&h, "beta.asi", true).unwrap();
        assert_eq!(names(&h), [("01-beta.asi".into(), true), ("02-alpha.dll".into(), true)]);
        assert!(d.join("02-alpha.ini").is_file());
        assert_eq!(list(&h)[1].name, "alpha");
        move_mod(&h, "02-alpha.dll", true).unwrap();
        assert_eq!(names(&h), [("01-alpha.dll".into(), true), ("02-beta.asi".into(), true)]);
        assert!(!d.join(".larp-reorder").exists());

        // A disabled then enabled mod gets the next number.
        let beta = list(&h)[1].clone();
        set_enabled(&h, &beta, false).unwrap();
        assert_eq!(list(&h)[1].file, "beta.asi");
        let beta = list(&h)[1].clone();
        set_enabled(&h, &beta, true).unwrap();
        assert_eq!(names(&h), [("01-alpha.dll".into(), true), ("02-beta.asi".into(), true)]);

        // Add: copied with its companion; a second of the same name refused.
        let src = h.join("downloads");
        std::fs::create_dir_all(&src).unwrap();
        touch(src.join("gamma.dll"));
        touch(src.join("gamma.json"));
        assert_eq!(add(&h, &src.join("gamma.dll")).unwrap(), "gamma.dll");
        assert!(d.join("gamma.json").is_file());
        assert!(add(&h, &src.join("gamma.dll")).is_err());
        assert_eq!(config_file(&h, &list(&h)[2]).unwrap(), d.join("gamma.json"));
        let _ = std::fs::remove_dir_all(&h);
    }

    #[test]
    fn order_prefix_and_dates() {
        assert_eq!(strip_order("07-mod"), "mod");
        assert_eq!(strip_order("7-mod"), "7-mod");
        assert_eq!(format_date(Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_796_515_200))), "2026-12-06");
    }
}
