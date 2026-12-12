//! Which layer the package runs: larp (`bin\larp.exe`) or VODKA (`bin\vodka.exe`,
//! github.com/skuza-oss/vodka, a fork of larp). Both take the same command line and
//! the same `LARP_*` environment; VODKA differs where this module says so:
//!
//! - it loads native mods only from the `mods` folder beside `vodka.exe` (`bin\mods`,
//!   where the co-op mod goes) and from `LARP_MODS_DIR`, so the Mods page's `mods\`
//!   is passed in `LARP_MODS_DIR`;
//! - its frame generators are DLSS, FSR and XeSS: larp's MVFG and DittoSR are not
//!   offered.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const LARP: &str = "larp.exe";
pub const VODKA: &str = "vodka.exe";

/// The layer's program in `bin`: `larp.exe`, else `vodka.exe` when only that one is
/// there (`larp.exe` when neither is, for the messages that name it).
pub fn exe_in(bin: &Path) -> PathBuf {
    let larp = bin.join(LARP);
    let vodka = bin.join(VODKA);
    if !larp.is_file() && vodka.is_file() { vodka } else { larp }
}

/// Whether `exe` is VODKA's program.
pub fn is_vodka(exe: &Path) -> bool {
    exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case(VODKA))
}

/// Whether the package runs VODKA.
pub fn vodka() -> bool {
    is_vodka(&crate::larp_exe())
}

/// The process name of the layer, for `tasklist`.
pub fn process_name() -> &'static str {
    if vodka() { VODKA } else { LARP }
}

/// What a run of `exe` needs besides larp's environment.
pub fn env(home: &Path, exe: &Path) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    if is_vodka(exe) {
        env.insert("LARP_MODS_DIR".into(), home.join("mods").to_string_lossy().into_owned());
    }
    env
}

/// Whether the layer has frame generator `by` (`settings.ini` `frame_generator`).
pub fn has_generator(exe: &Path, by: &str) -> bool {
    !is_vodka(exe) || matches!(by, "fsr" | "dlss" | "xess")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn larp_first_then_vodka_and_its_mods_folder() {
        let bin = std::env::temp_dir().join(format!("larp-launcher-port-{}", std::process::id())).join("bin");
        let _ = std::fs::remove_dir_all(&bin);
        std::fs::create_dir_all(&bin).unwrap();
        assert_eq!(exe_in(&bin), bin.join(LARP));
        std::fs::write(bin.join(VODKA), b"").unwrap();
        assert_eq!(exe_in(&bin), bin.join(VODKA));
        let home = bin.parent().unwrap();
        assert_eq!(env(home, &bin.join(VODKA)).get("LARP_MODS_DIR").map(String::as_str), Some(home.join("mods").to_str().unwrap()));
        assert!(env(home, &bin.join(LARP)).is_empty());
        assert!(!has_generator(&bin.join(VODKA), "mvfg") && has_generator(&bin.join(VODKA), "fsr"));
        assert!(has_generator(&bin.join(LARP), "mvfg"));
        std::fs::write(bin.join(LARP), b"").unwrap();
        assert_eq!(exe_in(&bin), bin.join(LARP));
        let _ = std::fs::remove_dir_all(bin.parent().unwrap());
    }
}
