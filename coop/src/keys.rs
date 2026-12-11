//! The keys co-op's menu can be opened with (`LARPCOOP_MENU_KEY`, set by the launcher's
//! Online page): keys that type nothing, so the menu's own text fields (an address, a
//! name) never see them. The default is F11: larp itself takes F5 to F10.

/// Name (as the launcher writes it) and Windows virtual-key code.
pub const KEYS: &[(&str, i32)] = &[
    ("F1", 0x70),
    ("F2", 0x71),
    ("F3", 0x72),
    ("F4", 0x73),
    ("F5", 0x74),
    ("F6", 0x75),
    ("F7", 0x76),
    ("F8", 0x77),
    ("F9", 0x78),
    ("F10", 0x79),
    ("F11", 0x7A),
    ("F12", 0x7B),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Pause", 0x13),
    ("ScrollLock", 0x91),
    ("NumPad0", 0x60),
    ("NumPad1", 0x61),
    ("NumPad2", 0x62),
    ("NumPad3", 0x63),
    ("NumPad4", 0x64),
    ("NumPad5", 0x65),
    ("NumPad6", 0x66),
    ("NumPad7", 0x67),
    ("NumPad8", 0x68),
    ("NumPad9", 0x69),
    ("NumPadMultiply", 0x6A),
    ("NumPadAdd", 0x6B),
    ("NumPadSubtract", 0x6D),
    ("NumPadDecimal", 0x6E),
    ("NumPadDivide", 0x6F),
];

/// The key when none is set (or the one set is not in [`KEYS`]).
pub const DEFAULT: &str = "F11";

/// The key named `name` (case and spaces ignored).
pub fn parse(name: &str) -> Option<(&'static str, i32)> {
    let wanted: String = name.chars().filter(|c| !c.is_whitespace()).collect();
    KEYS.iter().find(|(n, _)| n.eq_ignore_ascii_case(&wanted)).copied()
}

/// The menu key of this run: `LARPCOOP_MENU_KEY`, else [`DEFAULT`].
pub fn menu_key() -> (&'static str, i32) {
    static KEY: std::sync::OnceLock<(&'static str, i32)> = std::sync::OnceLock::new();
    *KEY.get_or_init(|| {
        let set = std::env::var("LARPCOOP_MENU_KEY").unwrap_or_default();
        match parse(&set) {
            Some(key) => key,
            None => {
                if !set.trim().is_empty() {
                    tracing::warn!(set, "coop: LARPCOOP_MENU_KEY is not a key co-op knows; {DEFAULT} opens its menu");
                }
                parse(DEFAULT).unwrap_or(("F11", 0x7A))
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_found_whatever_their_case_and_spaces() {
        assert_eq!(parse("f11"), Some(("F11", 0x7A)));
        assert_eq!(parse(" Page Down "), Some(("PageDown", 0x22)));
        assert_eq!(parse("numpad 5"), Some(("NumPad5", 0x65)));
        assert_eq!(parse("K"), None, "a key that types is not offered");
        assert!(parse(DEFAULT).is_some());
    }
}
