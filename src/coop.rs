//! The Online page's mod: `larp-coop.dll` (the `coop` crate, built by `build.rs` and
//! carried inside the launcher), put in `bin\mods\` for an online run and taken out for
//! any other, so larp itself is never changed. larp loads every DLL of `bin\mods\` (as of
//! `mods\`), and the mod stays idle unless the run's environment turns it on
//! ([`crate::choices::Choices::online_env`]).
//!
//! `bin\mods\` and not `mods\`: the Mods page lists and renumbers `mods\`, and this one is
//! the launcher's to manage.

use std::collections::BTreeMap;
use std::net::{IpAddr, UdpSocket};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::choices::Choices;

/// The mod, as built with this launcher.
const DLL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/larp-coop.dll"));
const FILE: &str = "larp-coop.dll";

fn path(home: &Path) -> PathBuf {
    home.join("bin").join("mods").join(FILE)
}

/// Puts the mod in place for an online run, or takes it out for any other run.
pub fn prepare(home: &Path, online: bool) -> Result<()> {
    let at = path(home);
    if !online {
        if at.exists() {
            std::fs::remove_file(&at).with_context(|| format!("{} could not be removed", at.display()))?;
        }
        return Ok(());
    }
    if std::fs::read(&at).is_ok_and(|have| have == DLL) {
        return Ok(());
    }
    if let Some(dir) = at.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&at, DLL).with_context(|| format!("{} could not be written (is the game still running?)", at.display()))?;
    Ok(())
}

/// The co-op settings of a run: the choices', and where co-op keeps its files.
pub fn env(c: &Choices, home: &Path) -> BTreeMap<String, String> {
    let mut env = c.online_env();
    if !env.is_empty() {
        let path = |p: PathBuf| p.to_string_lossy().into_owned();
        env.insert("LARPCOOP_DIR".into(), path(home.join("coop")));
        env.insert("LARPCOOP_LOG".into(), path(home.join("logs").join("coop.log")));
    }
    env
}

/// This PC's address on the home network (the one the route to the internet leaves
/// from; nothing is sent): what a friend on the same network, or on a VPN, joins.
pub fn lan_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip()).filter(|ip| !ip.is_unspecified())
}

/// The last lines of co-op's log of the last online run, if any.
pub fn last_log_line(home: &Path) -> Option<String> {
    let text = std::fs::read_to_string(home.join("logs").join("coop.log")).ok()?;
    text.lines().rev().find(|l| l.contains("coop:")).map(|l| l.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mod_goes_in_for_online_and_out_for_alone() {
        let home = std::env::temp_dir().join(format!("larp-launcher-coop-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        prepare(&home, true).unwrap();
        assert_eq!(std::fs::read(path(&home)).unwrap(), DLL);
        prepare(&home, true).unwrap();
        prepare(&home, false).unwrap();
        assert!(!path(&home).exists());
        prepare(&home, false).unwrap();
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn online_settings_follow_the_choices() {
        let mut c = Choices::default();
        assert!(env(&c, Path::new(r"E:\L")).is_empty());
        assert_eq!(c.online_problem(), None);
        c.online = 2;
        assert!(c.online_problem().is_some(), "join needs an address");
        c.online_peer = " 192.168.1.20 ".into();
        c.online_name = "Ana=Lopez con nombre largo".into();
        assert_eq!(c.online_problem(), None);
        let e = env(&c, Path::new(r"E:\L"));
        assert_eq!(e["LARPCOOP"], "on");
        assert_eq!(e["LARPCOOP_ROLE"], "guest");
        assert_eq!(e["LARPCOOP_PEER"], "192.168.1.20");
        assert_eq!(e["LARPCOOP_PORT"], "7790");
        assert_eq!(e["LARPCOOP_NAME"], "AnaLopez con nom");
        assert_eq!(e["LARPCOOP_MENU_KEY"], "F11", "F11 by default: larp takes F5 to F10");
        c.online_key = crate::choices::ONLINE_KEYS.iter().position(|(k, _)| *k == "PageUp").unwrap();
        assert_eq!(env(&c, Path::new(r"E:\L"))["LARPCOOP_MENU_KEY"], "PageUp");
        assert!(e.keys().all(|k| !k.starts_with("LARP_")), "no LARP_ name: larp keys its shader cache on those");
        c.online = 1;
        c.online_port = "70000".into();
        assert!(c.online_problem().is_some());
        c.online_port = "7800".into();
        let e = env(&c, Path::new(r"E:\L"));
        assert_eq!(e["LARPCOOP_ROLE"], "host");
        assert!(!e.contains_key("LARPCOOP_PEER"));
        c.mods = false;
        assert!(c.online_problem().is_some());
        let round = Choices::read_own(&{
            let mut c = c.clone();
            c.mods = true;
            c.own()
        });
        assert_eq!((round.online, round.online_name.as_str(), round.online_port.as_str()), (1, "AnaLopez con nom", "7800"));
        assert_eq!(round.online_key_name(), "PageUp");
    }
}
