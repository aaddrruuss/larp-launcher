//! The build's name for the co-op panel's title (`CO-OP host - NAME`):
//! `LARPCOOP_LABEL` when the build is made with it, else `larp-coop` and the
//! crate's version.

fn main() {
    println!("cargo:rerun-if-env-changed=LARPCOOP_LABEL");
    let label = std::env::var("LARPCOOP_LABEL")
        .ok()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| format!("larp-coop {}", std::env::var("CARGO_PKG_VERSION").unwrap_or_default()));
    println!("cargo:rustc-env=LARPCOOP_BUILD_LABEL={label}");
}
