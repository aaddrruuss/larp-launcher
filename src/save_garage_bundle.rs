//! Save Garage built into the launcher (vendor/save-garage/README.md).
//!
//! Save Garage by NotHGM (GPL-3.0, <https://github.com/NotHGM/save-garage>),
//! the official 1.54.0 release zip byte for byte: build.rs checks its
//! SHA-256, and [`ensure`] checks it again before it unpacks it into
//! `<package>\tools\SaveGarage` the first time Save Garage is used. Nothing
//! is downloaded.

use std::path::Path;

use crate::ps5_import;

pub const VERSION: &str = "1.54.0";
const SHA256: &str = "4e175d15063f6f4b37e2b60f77d34f449b53186031c70b025a0931677d9d7449";
static ZIP: &[u8] = include_bytes!("../vendor/save-garage/SaveGarage-1.54.0-windows-x64.zip");

/// Save Garage in `tools\SaveGarage`, unpacked from the launcher when it
/// isn't there.
pub fn ensure(home: &Path) -> Result<(), String> {
    if ps5_import::has_save_garage(home) {
        return Ok(());
    }
    if crate::sha256::hex(ZIP) != SHA256 {
        return Err("The Save Garage built into the launcher is damaged (its SHA-256 does not match); nothing was unpacked.".into());
    }
    let work = home.join("temp").join(format!("save-garage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let result = (|| {
        let unpacked = work.join("x");
        std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
        let zip = work.join("SaveGarage.zip");
        std::fs::write(&zip, ZIP).map_err(|e| e.to_string())?;
        if !ps5_import::unzip(&zip, &unpacked) {
            return Err("Unpacking Save Garage failed.".into());
        }
        let from = unpacked.join("SaveGarage");
        if !from.join("app").join("engine").join("main.py").is_file() {
            return Err("The Save Garage zip did not hold what it should.".into());
        }
        let to = ps5_import::save_garage(home);
        std::fs::create_dir_all(to.parent().unwrap_or(home)).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir_all(&to);
        std::fs::rename(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        let data = to.join("app").join("data");
        std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
        std::fs::write(data.join("config.json"), "{\"autoUpdate\": false}\n").map_err(|e| e.to_string())?;
        let _ = std::fs::write(
            to.parent().unwrap_or(home).join("SaveGarage-SOURCE.txt"),
            format!(
                "Save Garage {VERSION} by NotHGM - https://github.com/NotHGM/save-garage\r\n\
                 License: GPL-3.0 with the additional terms in app/NOTICE (see app/LICENSE, app/CREDITS.md).\r\n\
                 The official release zip SaveGarage-{VERSION}-windows-x64.zip, SHA-256 {SHA256},\r\n\
                 built into the LARP launcher and unpacked unchanged. Automatic updates are off (app/data/config.json).\r\n"
            ),
        );
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_bundled_release_is_the_official_one() {
        assert_eq!(crate::sha256::hex(super::ZIP), super::SHA256);
    }

    /// Unpacks into an empty package folder (LARP_TEST_HOME); run by hand.
    #[test]
    #[ignore]
    fn unpacks_into_an_empty_package() {
        let home = std::path::PathBuf::from(std::env::var("LARP_TEST_HOME").unwrap());
        super::ensure(&home).unwrap();
        assert!(crate::ps5_import::has_save_garage(&home));
        let config = std::fs::read_to_string(home.join("tools/SaveGarage/app/data/config.json")).unwrap();
        assert!(config.contains("\"autoUpdate\": false"));
    }
}
