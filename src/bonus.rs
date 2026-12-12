//! Bonus support for a larp.exe that lacks it: the add-ons the player owns
//! (Ultimate Edition Upgrade, Vice City Pack) are read from `LARP_OWNED` or
//! the `licenses` line of options.ini. larp's source of the build in
//! BUILD.txt is fetched with Git, `xstore.rs` gets the support, and
//! `bin\larp.exe` is rebuilt (the old one kept as `larp.exe.original`).
//! Needs internet, Git (installed through WinGet when missing), Rust and the
//! Visual Studio C++ Build Tools.

use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// In a larp.exe that reads options.ini `licenses` (what this adds).
const MARKER: &str = "store: add-ons read from options.ini";
const DEFAULT_REPO: &str = "https://github.com/gamingwithhomie/larp.git";

/// What replaces larp's `license_for_durables_async`.
const SNIPPET: &str = r#"/// The add-ons the player owns: LARP_OWNED, else the `licenses` line of options.ini.
fn owned_addons() -> &'static [String] {
    static OWNED: OnceLock<Vec<String>> = OnceLock::new();
    OWNED.get_or_init(|| {
        let mut ids: Vec<String> = Vec::new();
        if let Ok(value) = std::env::var("LARP_OWNED") {
            for id in value.split(',') {
                let id = id.trim();
                if !id.is_empty() {
                    ids.push(id.to_owned());
                }
            }
        }
        if ids.is_empty() {
            for value in option_values("licenses") {
                for name in value.split(',') {
                    match name.trim().to_ascii_lowercase().as_str() {
                        "ultimate" => ids.push("9PN4LLBR8RCH".to_owned()),
                        "vcp" => ids.push("9PLVSSH8849X".to_owned()),
                        "all" => {
                            ids.push("9PN4LLBR8RCH".to_owned());
                            ids.push("9PLVSSH8849X".to_owned());
                        }
                        _ => {}
                    }
                }
            }
            if !ids.is_empty() {
                tracing::info!("store: add-ons read from options.ini");
            }
        }
        let mut unique: Vec<String> = Vec::new();
        for id in ids {
            if !unique.contains(&id) {
                unique.push(id);
            }
        }
        if !unique.is_empty() {
            tracing::info!(owned = ?unique, "store: add-ons the user owns (LARP_OWNED)");
        }
        unique
    })
}
/// The values of `key` in the package's options.ini, if any.
fn option_values(key: &str) -> Vec<String> {
    let mut paths = Vec::new();
    if let Ok(dir) = std::env::current_dir() {
        paths.push(dir.join("options.ini"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin) = exe.parent() {
            paths.push(bin.join("options.ini"));
            if let Some(root) = bin.parent() {
                paths.push(root.join("options.ini"));
            }
        }
    }
    let mut values = Vec::new();
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines() {
            let line = line.split([';', '#']).next().unwrap_or("").trim();
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            if name.trim().eq_ignore_ascii_case(key) {
                values.push(value.trim().to_owned());
            }
        }
        if !values.is_empty() {
            break;
        }
    }
    values
}
/// The player owns the durables named in LARP_OWNED (or options.ini): their licences are valid.
extern "system" fn license_for_durables_async(
    _: This,
    _: Handle,
    store_id: *const c_char,
    block: *mut AsyncBlock,
) -> HRESULT {
    let id = text(store_id).unwrap_or_default();
    let owned = owned_addons()
        .iter()
        .any(|owned| owned.eq_ignore_ascii_case(&id));
    tracing::info!(store_id = id, owned, "store: durable licence asked");
    license_for(owned, block)
}
"#;

/// Whether a larp.exe has bonus support: its log line for a durable's
/// licence (larp's own says "durable not owned"). Not `LARP_OWNED`, which
/// larp's `LARP_OWNED_SLAB` holds too.
pub fn supported(exe: &Path) -> bool {
    std::fs::read(exe).is_ok_and(|b| contains(&b, b"store: durable licence asked"))
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// Rebuilds `home\bin\larp.exe` with bonus support; `step` is told what is
/// being done. The answer is what to show when it ends well.
pub fn apply(home: &Path, step: &dyn Fn(&str)) -> Result<String, String> {
    let exe = home.join("bin").join("larp.exe");
    if !exe.is_file() {
        return Err(format!("No larp.exe at {}.", exe.display()));
    }
    if larp_running() {
        return Err("Close the game (larp.exe) first.".into());
    }
    let build_txt = std::fs::read_to_string(home.join("BUILD.txt"))
        .map_err(|_| "No BUILD.txt: without it there is no telling which commit to build.".to_owned())?;
    let repo = repo_of(&build_txt).unwrap_or_else(|| DEFAULT_REPO.to_owned());
    let short = commit_of(&build_txt).ok_or("BUILD.txt names no commit of larp's source.")?;
    step("Checking Git, Rust and the Build Tools...");
    let git = match find_git() {
        Some(g) => g,
        None => {
            step("Git not found: installing Git for Windows with WinGet (accept the Windows prompt)...");
            install_git()?;
            find_git().ok_or("Git is still not there after WinGet. Install it from https://git-scm.com and try again.")?
        }
    };
    let cargo = find_cargo().ok_or("Rust (cargo) not found. Install it from https://rustup.rs and try again.")?;
    let vcvars = find_vcvars().ok_or("Visual Studio Build Tools (C++) not found. Install them and try again.")?;

    let sha = full_sha(&repo, &short);
    let src = home.join("temp").join("larp-bonus").join("src");
    step(&format!("Downloading larp's source ({})...", &sha[..sha.len().min(7)]));
    if !src.join(".git").is_dir() {
        let _ = std::fs::remove_dir_all(&src);
        std::fs::create_dir_all(&src).map_err(|e| format!("Could not make {}: {e}", src.display()))?;
        run_git(&git, &src, &["init", "-q"])?;
        run_git(&git, &src, &["remote", "add", "origin", &repo])?;
    } else {
        run_git(&git, &src, &["remote", "set-url", "origin", &repo])?;
    }
    run_git(&git, &src, &["fetch", "--depth", "1", "origin", &sha])
        .map_err(|e| format!("Could not download commit {sha} (maybe it is not public yet).\n{e}"))?;
    run_git(&git, &src, &["checkout", "-q", "-f", "FETCH_HEAD"])?;

    patch_source(&src)?;
    step("Building larp.exe with bonus support (several minutes)...");
    let built = build(home, &src, &cargo, &vcvars)?;
    let new = std::fs::read(&built).map_err(|e| e.to_string())?;
    if !contains(&new, MARKER.as_bytes()) {
        return Err("The larp.exe built has no bonus support.".into());
    }
    let tag = &sha[..sha.len().min(7)];
    let bin = home.join("bin");
    let old = std::fs::read(&exe).map_err(|e| e.to_string())?;
    if !contains(&old, MARKER.as_bytes()) {
        let versioned = bin.join(format!("larp.exe.original-{tag}"));
        if !versioned.exists() {
            std::fs::copy(&exe, &versioned).map_err(|e| format!("Could not back up larp.exe: {e}"))?;
        }
        std::fs::copy(&exe, bin.join("larp.exe.original")).map_err(|e| format!("Could not back up larp.exe: {e}"))?;
    }
    std::fs::copy(&built, &exe).map_err(|e| format!("Could not replace larp.exe (is the game open?): {e}"))?;

    let mut notes = Vec::new();
    if let Some(n) = patch_launch_ps1(home) {
        notes.push(n);
    }
    add_licenses_line(home);
    write_note(home, &sha);
    let mut done = format!(
        "larp.exe rebuilt with bonus support (backup: bin\\larp.exe.original-{tag}). Pick the add-ons in Bonus add-ons. The first start of a new build makes its pipelines again: slow, as usual."
    );
    for n in notes {
        done.push_str("\n\n");
        done.push_str(&n);
    }
    Ok(done)
}

fn larp_running() -> bool {
    Command::new("tasklist.exe")
        .args(["/FI", &format!("IMAGENAME eq {}", crate::port::process_name()), "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains(crate::port::process_name()))
}

/// BUILD.txt `Repo: <url>`.
fn repo_of(build_txt: &str) -> Option<String> {
    build_txt.lines().find_map(|l| {
        let l = l.trim_start();
        let rest = l.get(..5).filter(|p| p.eq_ignore_ascii_case("repo:")).map(|_| &l[5..])?;
        rest.split_whitespace().next().map(str::to_owned)
    })
}

/// The commit in BUILD.txt: 7 to 40 hex digits after `@` or `commit`.
fn commit_of(build_txt: &str) -> Option<String> {
    let t = build_txt.to_ascii_lowercase();
    let b = t.as_bytes();
    for i in 0..b.len() {
        let (after, need_gap) = if b[i] == b'@' {
            (i + 1, false)
        } else if t[i..].starts_with("commit") {
            (i + 6, true)
        } else {
            continue;
        };
        let mut j = after;
        while j < b.len() && (b[j].is_ascii_whitespace() || (need_gap && b[j] == b':')) {
            j += 1;
        }
        if need_gap && j == after {
            continue;
        }
        let k = (j..b.len()).find(|&k| !b[k].is_ascii_hexdigit()).unwrap_or(b.len());
        if k - j >= 7 {
            return Some(t[j..j + (k - j).min(40)].to_owned());
        }
    }
    None
}

/// A short commit made whole through GitHub's API (git fetches whole ones only).
fn full_sha(repo: &str, sha: &str) -> String {
    if sha.len() >= 40 {
        return sha.to_owned();
    }
    let api = repo.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("github.com/");
    let api = api.trim_end_matches(".git");
    let url = format!("https://api.github.com/repos/{api}/commits/{sha}");
    let out = Command::new("curl.exe")
        .args(["-s", "-f", "-L", "-H", "User-Agent: larp-launcher", &url])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    if let Ok(o) = out
        && o.status.success()
    {
        let body = String::from_utf8_lossy(&o.stdout);
        if let Some(at) = body.find("\"sha\"") {
            let rest = &body[at + 5..];
            if let Some(q) = rest.find('"') {
                let whole: String = rest[q + 1..].chars().take_while(char::is_ascii_hexdigit).collect();
                if whole.len() == 40 && whole.starts_with(sha) {
                    return whole;
                }
            }
        }
    }
    sha.to_owned()
}

fn on_path(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")
        .and_then(|p| std::env::split_paths(&p).map(|d| d.join(name)).find(|c| c.is_file()))
}

fn env_path(var: &str, rest: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(|v| PathBuf::from(v).join(rest))
}

fn find_git() -> Option<PathBuf> {
    if let Some(g) = on_path("git.exe") {
        return Some(g);
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    for key in [r"HKLM\SOFTWARE\GitForWindows", r"HKCU\SOFTWARE\GitForWindows", r"HKLM\SOFTWARE\WOW6432Node\GitForWindows"] {
        if let Some(p) = reg_value(key, "InstallPath") {
            roots.push(PathBuf::from(p));
        }
    }
    roots.extend(env_path("ProgramFiles", "Git"));
    roots.extend(env_path("LOCALAPPDATA", r"Programs\Git"));
    roots.into_iter().map(|r| r.join(r"cmd\git.exe")).find(|c| c.is_file())
}

/// A registry string through reg.exe.
fn reg_value(key: &str, name: &str) -> Option<String> {
    let out = Command::new("reg.exe")
        .args(["query", key, "/v", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().find_map(|l| {
        let l = l.trim();
        let rest = l.strip_prefix(name)?.trim_start();
        let rest = rest.strip_prefix("REG_SZ").or_else(|| rest.strip_prefix("REG_EXPAND_SZ"))?;
        Some(rest.trim().to_owned()).filter(|v| !v.is_empty())
    })
}

fn install_git() -> Result<(), String> {
    let winget = on_path("winget.exe")
        .or_else(|| env_path("LOCALAPPDATA", r"Microsoft\WindowsApps\winget.exe").filter(|p| p.is_file()))
        .ok_or("Git not found and WinGet is not available. Install Git from https://git-scm.com and try again.")?;
    let out = Command::new(winget)
        .args([
            "install",
            "--id",
            "Git.Git",
            "--exact",
            "--source",
            "winget",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("WinGet could not start: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("WinGet could not install Git:\n{}", String::from_utf8_lossy(&out.stdout).trim()))
    }
}

fn find_cargo() -> Option<PathBuf> {
    on_path("cargo.exe").or_else(|| env_path("USERPROFILE", r".cargo\bin\cargo.exe").filter(|p| p.is_file()))
}

fn find_vcvars() -> Option<PathBuf> {
    const VCVARS: &str = r"VC\Auxiliary\Build\vcvars64.bat";
    if let Some(vswhere) = env_path("ProgramFiles(x86)", r"Microsoft Visual Studio\Installer\vswhere.exe").filter(|p| p.is_file())
        && let Ok(out) = Command::new(vswhere)
            .args([
                "-latest",
                "-products",
                "*",
                "-requires",
                "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                "-property",
                "installationPath",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
    {
        let path = String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("").trim().to_owned();
        let c = PathBuf::from(path).join(VCVARS);
        if c.is_file() {
            return Some(c);
        }
    }
    let mut cands = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        for ed in ["BuildTools", "Community", "Professional", "Enterprise"] {
            cands.extend(env_path(var, &format!(r"Microsoft Visual Studio\2022\{ed}\{VCVARS}")));
        }
    }
    cands.into_iter().find(|c| c.is_file())
}

fn run_git(git: &Path, dir: &Path, args: &[&str]) -> Result<(), String> {
    let out = Command::new(git)
        .arg("-C")
        .arg(dir)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("git could not start: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("git {} failed:\n{}", args.first().unwrap_or(&""), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// Where `tokens` follow one another (any blanks between them).
fn find_tokens(t: &str, tokens: &[&str]) -> Option<usize> {
    let mut from = 0;
    'start: while let Some(rel) = t[from..].find(tokens[0]) {
        let start = from + rel;
        let mut at = start + tokens[0].len();
        for tok in &tokens[1..] {
            let rest = &t[at..];
            let skipped = rest.len() - rest.trim_start().len();
            if !rest[skipped..].starts_with(tok) {
                from = start + 1;
                continue 'start;
            }
            at += skipped + tok.len();
        }
        return Some(start);
    }
    None
}

/// `xstore.rs`: `license_for_durables_async` (and its comment lines) becomes [`SNIPPET`].
fn patch_source(src: &Path) -> Result<(), String> {
    let file = src.join(r"crates\larp-hle\src\modules\xstore.rs");
    let mut t = std::fs::read_to_string(&file).map_err(|_| "xstore.rs not found in larp's source.".to_owned())?;
    if t.contains(MARKER) {
        return Ok(());
    }
    if find_tokens(&t, &["fn", "license_for", "("]).is_none() {
        return Err("larp's xstore.rs changed too much: no license_for.".into());
    }
    let sig = find_tokens(&t, &["extern", "\"system\"", "fn", "license_for_durables_async", "("])
        .ok_or("larp's xstore.rs changed too much: no license_for_durables_async.")?;
    let open = t[sig..].find('{').map(|i| sig + i).ok_or("No body for license_for_durables_async.")?;
    let mut depth = 0i32;
    let mut close = None;
    for (i, c) in t[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close.ok_or("No end for license_for_durables_async.")?;
    let mut start = t[..sig].rfind('\n').map_or(0, |i| i + 1);
    while start > 0 {
        let prev_start = t[..start - 1].rfind('\n').map_or(0, |i| i + 1);
        if t[prev_start..start - 1].trim().starts_with("//") {
            start = prev_start;
        } else {
            break;
        }
    }
    let nl = if t.contains("\r\n") { "\r\n" } else { "\n" };
    let snippet = SNIPPET.replace("\r\n", "\n").trim_end().replace('\n', nl);
    t = format!("{}{}{}", &t[..start], snippet, &t[close + 1..]);
    if !t.lines().any(|l| l.trim_start().starts_with("use ") && l.contains("OnceLock")) {
        let u = t.find("use std::ffi::").ok_or("No `use std::ffi` in larp's xstore.rs.")?;
        let end = t[u..].find(['\r', '\n']).map_or(t.len(), |i| u + i);
        t.insert_str(end, &format!("{nl}use std::sync::OnceLock;"));
    }
    std::fs::write(&file, t).map_err(|e| format!("Could not write xstore.rs: {e}"))
}

/// `cargo build --release -p larp` with the C++ tools set, its output in
/// `logs\bonus-build.log`.
fn build(home: &Path, src: &Path, cargo: &Path, vcvars: &Path) -> Result<PathBuf, String> {
    let built = src.join(r"target\release\larp.exe");
    let _ = std::fs::remove_file(&built);
    let logs = home.join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let log_path = logs.join("bonus-build.log");
    let log = std::fs::File::create(&log_path).map_err(|e| format!("Could not write {}: {e}", log_path.display()))?;
    let log2 = log.try_clone().map_err(|e| e.to_string())?;
    let line = format!(
        "/d /s /c \"call \"{}\" >nul 2>&1 && \"{}\" build --release -p larp\"",
        vcvars.display(),
        cargo.display()
    );
    let status = Command::new("cmd.exe")
        .raw_arg(line)
        .current_dir(src)
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(log2)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("The build could not start: {e}"))?;
    if !status.success() || !built.is_file() {
        let text = std::fs::read_to_string(&log_path).unwrap_or_default();
        let tail: Vec<&str> = text.lines().rev().take(15).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        return Err(format!("The build failed ({status}). Log: {}\n\n{}", log_path.display(), tail.join("\n")));
    }
    Ok(built)
}

/// larp's `bin\launch.ps1` (series-x.cmd) refuses options.ini keys it does
/// not know: `licenses` is let through. A note when that could not be done.
fn patch_launch_ps1(home: &Path) -> Option<String> {
    let path = home.join(r"bin\launch.ps1");
    let t = std::fs::read_to_string(&path).ok()?;
    if t.contains("k -ne 'licenses'") || t.contains("k -ne \"licenses\"") {
        return None;
    }
    let needle = "-not $opt.ContainsKey($k)";
    if t.contains(needle) {
        let t = t.replace(needle, "(-not $opt.ContainsKey($k) -and $k -ne 'licenses')");
        let _ = std::fs::write(&path, t);
        return None;
    }
    t.contains("not an option").then(|| {
        "bin\\launch.ps1 of this build could not be changed: series-x.cmd may refuse the licenses line of options.ini (the launcher is not affected). If it does, set licenses = none there.".to_owned()
    })
}

/// options.ini `licenses = all`, for starts without the launcher (series-x.cmd).
fn add_licenses_line(home: &Path) {
    let ini = home.join("options.ini");
    let text = std::fs::read_to_string(&ini).unwrap_or_default();
    let has = text.lines().any(|l| {
        l.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("licenses"))
    });
    if has {
        return;
    }
    let block = [
        "",
        "; The add-ons you own on your own Xbox account, whose licences the game then sees as valid: none,",
        "; all, or names from this list separated by commas (as: vcp, ultimate). The launcher's Bonus",
        "; add-ons choice wins over this line.",
        ";   ultimate   the Ultimate Edition Upgrade",
        ";   vcp        the Vice City Pack",
        "licenses = all",
        "",
    ]
    .join("\r\n");
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&ini) {
        let _ = f.write_all(block.as_bytes());
    }
}

fn write_note(home: &Path, sha: &str) {
    let hash = |p: &Path| std::fs::read(p).map_or_else(|_| "none".to_owned(), |b| crate::sha256::hex(&b));
    let tag = &sha[..sha.len().min(7)];
    let mut backup = home.join(format!(r"bin\larp.exe.original-{tag}"));
    if !backup.is_file() {
        backup = home.join(r"bin\larp.exe.original");
    }
    let backup_name = backup.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let note = [
        "Bonus add-ons (Ultimate Edition + Vice City Pack)".to_owned(),
        "=================================================".to_owned(),
        String::new(),
        "This larp.exe was rebuilt by LARP Launcher (Settings > Game & Cache > APPLY BONUS SUPPORT)".to_owned(),
        "so the game can see these add-ons as owned:".to_owned(),
        String::new(),
        "  ultimate   Ultimate Edition Upgrade   9PN4LLBR8RCH".to_owned(),
        "  vcp        Vice City Pack             9PLVSSH8849X".to_owned(),
        String::new(),
        format!("larp source commit: {sha}"),
        String::new(),
        "larp.exe reads LARP_OWNED (the launcher's Bonus add-ons choice), else the `licenses` line of".to_owned(),
        "options.ini (none, all, or names separated by commas: ultimate, vcp).".to_owned(),
        String::new(),
        "logs\\play.log then shows:".to_owned(),
        "  store: add-ons the user owns (LARP_OWNED) owned=[\"9PN4LLBR8RCH\", \"9PLVSSH8849X\"]".to_owned(),
        "  store: durable licence asked store_id=\"9PN4LLBR8RCH\" owned=true".to_owned(),
        String::new(),
        "SHA-256 of larp.exe".to_owned(),
        format!("  now:     {}", hash(&home.join(r"bin\larp.exe"))),
        format!("  backup:  {}  (bin\\{backup_name})", hash(&backup)),
        String::new(),
        "For a new larp build: put it in place, then press APPLY BONUS SUPPORT again.".to_owned(),
        String::new(),
    ]
    .join("\r\n");
    let _ = std::fs::write(home.join("BONUSES.txt"), note);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_and_repo_from_build_txt() {
        let t = "larp v1.2.4-amd (larpcity/larp release/amd-v1.2.4, commit 15c6efc) - built\nRepo: https://github.com/x/y.git\n";
        assert_eq!(commit_of(t).as_deref(), Some("15c6efc"));
        assert_eq!(repo_of(t).as_deref(), Some("https://github.com/x/y.git"));
        assert_eq!(commit_of("larp@0123456789abcdef").as_deref(), Some("0123456789abcdef"));
        assert_eq!(commit_of("committed to nothing"), None);
    }

    #[test]
    fn source_patch_replaces_the_function() {
        let dir = std::env::temp_dir().join(format!("larp-bonus-test-{}", std::process::id()));
        let file = dir.join(r"crates\larp-hle\src\modules");
        std::fs::create_dir_all(&file).unwrap();
        let src = "use std::ffi::c_char;\r\nfn license_for(owned: bool, block: *mut AsyncBlock) -> HRESULT { 0 }\r\n/// old\r\nextern \"system\" fn license_for_durables_async(\r\n    _: This,\r\n) -> HRESULT {\r\n    if true { 1 } else { 2 }\r\n}\r\nfn after() {}\r\n";
        std::fs::write(file.join("xstore.rs"), src).unwrap();
        patch_source(&dir).unwrap();
        let out = std::fs::read_to_string(file.join("xstore.rs")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(out.contains(MARKER));
        assert!(out.contains("use std::ffi::c_char;\r\nuse std::sync::OnceLock;\r\n"));
        assert!(!out.contains("/// old"));
        assert!(out.contains("license_for(owned, block)\r\n}\r\nfn after() {}"));
        assert!(!out.replace("\r\n", "").contains('\n'));
    }
}
