//! LARP Launcher: a ReVIctory-style window for larp. It sits in larp's
//! package folder (beside `bin\larp.exe`) and keeps everything there: its own
//! `launcher.txt`, `game-dir.txt`, `options.ini`, larp's `data\` (saves and
//! `settings.ini`), `cache\` and `logs\`. It starts larp the way
//! `bin\launch.ps1` does, with what the window chooses. No network access.

#![windows_subsystem = "windows"]

mod bonus;
mod choices;
mod coop;
mod gpu;
mod ini;
mod json;
mod kerosene; // local build, not in git
mod mission_replay;
mod modlist;
mod pagefile;
mod port;
mod editor_dialog;
mod profile_dialog;
mod profiles;
mod ps5_import;
mod quality;
mod save_editor;
mod save_garage_bundle;
mod sha256;
mod tune;
mod window;

use std::collections::BTreeMap;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::null;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use anyhow::{Context, Result};
use choices::Choices;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, FindWindowW, GetWindowThreadProcessId, IsIconic, SW_RESTORE, SW_SHOW,
    SetForegroundWindow, ShowWindow,
};

const TITLE: &str = "game_scarlett_master.exe";
const TITLE_ID: &str = "7952987A";
pub(crate) const LAUNCHER_CLASS: &str = "LarpLauncher";
const SINGLE_INSTANCE_MUTEX: &str = "Local\\LarpLauncherSingleInstance";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CANCELLED_CODE: u32 = 0xC000_013A;
static BUSY: AtomicBool = AtomicBool::new(false);
static CANCELLED: AtomicBool = AtomicBool::new(false);
static PROBE_SEQ: AtomicU64 = AtomicU64::new(0);
static ACTIVE_JOB: Mutex<Option<usize>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CacheCounts {
    shaders: usize,
    pipelines: usize,
    bytes: u64,
    /// `created-pipelines.bin` (the list a preload makes) is there.
    listed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CacheHealth {
    Checking,
    Cold,
    Warm(CacheCounts),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Progress {
    step: usize,
    steps: usize,
    title: String,
    done: usize,
    total: usize,
    detail: String,
}

fn fmt_num(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn fmt_elapsed(secs: u64) -> String {
    if secs >= 60 { format!("{}m {:02}s", secs / 60, secs % 60) } else { format!("{secs}s") }
}

fn fmt_bytes(b: u64) -> String {
    let gb = b as f64 / (1u64 << 30) as f64;
    if gb >= 1.0 { format!("{gb:.1} GB") } else { format!("{} MB", b >> 20) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    /// A `LARP_PRELOAD=1` run: the game starts, larp makes every pipeline
    /// earlier runs listed, saves them and leaves before the menu.
    Preload,
    Play,
    /// Runs of the game measuring its frame rate at less detail each time (`tune`).
    Tune,
}

impl Job {
    fn name(self) -> &'static str {
        match self {
            Job::Preload => "Preloading pipelines",
            Job::Play => "The game",
            Job::Tune => "Tuning for a frame rate",
        }
    }
}

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// larp's package folder: this executable's, or the one over it when this
/// sits in `bin\`.
fn home() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("no path for the launcher")?;
    let mut dir = exe.parent().context("no folder for the launcher")?.to_path_buf();
    if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("bin")) {
        dir = dir.parent().map(Path::to_path_buf).unwrap_or(dir);
    }
    Ok(dir)
}

fn bin() -> PathBuf {
    home().map(|h| h.join("bin")).unwrap_or_default()
}

fn larp_exe() -> PathBuf {
    port::exe_in(&bin())
}

/// `data\<TitleId>`: the title's, else the first one with a settings file.
fn title_data_dir() -> Option<PathBuf> {
    let data = home().ok()?.join("data");
    let ours = data.join(TITLE_ID);
    if ours.is_dir() {
        return Some(ours);
    }
    std::fs::read_dir(&data).ok()?.flatten().map(|e| e.path()).find(|p| p.join("settings.ini").is_file())
}

/// The frame rate options.ini gets for a cap: larp's `launch.ps1` (the
/// series-x.cmd / series-s.cmd start) refuses anything but 30, 40 and 60,
/// so a cap above those (Unlimited) is kept in launcher.txt and passed as
/// `LARP_FRAME_RATE`, and options.ini says 60.
fn options_cap(cap: &str) -> &str {
    if matches!(cap, "30" | "40" | "60") { cap } else { "60" }
}

fn settings_ini() -> Option<PathBuf> {
    title_data_dir().map(|d| d.join("settings.ini")).filter(|p| p.is_file())
}

/// The game's own value of each settings.ini key, Series X's then Series
/// S's, from the `title-defaults-<console>.ini` larp writes beside
/// settings.ini at each start (empty for a console not started yet, or a
/// larp that does not write them).
fn title_defaults() -> [BTreeMap<String, String>; 2] {
    let one = |console: &str| {
        title_data_dir()
            .and_then(|d| std::fs::read_to_string(d.join(format!("title-defaults-{console}.ini"))).ok())
            .map(|t| ini::simple(&t))
            .unwrap_or_default()
    };
    [one("series-x"), one("series-s")]
}

/// When settings.ini was last read or written by us (to see the F10 menu's
/// or Notepad's changes when the window comes back to the front).
static INI_SEEN: Mutex<Option<std::time::SystemTime>> = Mutex::new(None);

fn ini_stamp() -> Option<std::time::SystemTime> {
    settings_ini().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok())
}

fn mark_ini_seen() {
    if let Ok(mut seen) = INI_SEEN.lock() {
        *seen = ini_stamp();
    }
}

/// settings.ini's values as we last read or wrote them: what the window
/// started from, to tell its own changes from the file's.
static INI_BASE: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

pub(crate) fn remember_ini(values: &BTreeMap<String, String>) {
    if let Ok(mut base) = INI_BASE.lock() {
        base.clone_from(values);
    }
}

/// What to write to settings.ini: the window's value of a key it changed
/// since `base`, else the file's (`disk`), so changes made meanwhile by
/// the F10 menu, Notepad or another tool are kept.
fn merge_ini(
    window: &BTreeMap<String, String>,
    base: &BTreeMap<String, String>,
    disk: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    window
        .iter()
        .map(|(k, v)| {
            let value = match disk.get(k) {
                Some(d) if base.get(k) == Some(v) => d,
                _ => v,
            };
            (k.clone(), value.clone())
        })
        .collect()
}

/// Whether settings.ini changed since we last read or wrote it (and marks it seen).
fn ini_changed() -> bool {
    let now = ini_stamp();
    let Ok(mut seen) = INI_SEEN.lock() else { return false };
    let changed = now.is_some() && *seen != now;
    *seen = now;
    changed
}

fn read(name: &str) -> String {
    home().ok().and_then(|h| std::fs::read_to_string(h.join(name)).ok()).unwrap_or_default()
}

/// `options.ini` fsr_fg_version, when it pins a version: `default` (or
/// unset) none; else a version such as `3.1` or `3.1.6`, as `launch.ps1`
/// checks it (anything else is ignored, where the script would stop).
fn fsr_fg_version(options: &BTreeMap<String, String>) -> Option<String> {
    let v = options.get("fsr_fg_version")?.trim();
    let parts: Vec<&str> = v.split('.').collect();
    let ok = (1..=3).contains(&parts.len())
        && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    (ok && !v.eq_ignore_ascii_case("default")).then(|| v.to_owned())
}

/// Whether DittoSR (its folder beside larp.exe) is installed.
fn has_dittosr() -> bool {
    bin().join("dittosr").join("amd_fidelityfx_dx12.dll").is_file()
}

/// Counts what larp keeps in `cache\` (on a thread: there are many files).
fn probe_cache(window: HWND) {
    let seq = PROBE_SEQ.fetch_add(1, Ordering::AcqRel) + 1;
    let target = window as usize;
    std::thread::spawn(move || {
        let health = probe_cache_sync();
        if PROBE_SEQ.load(Ordering::Acquire) == seq {
            window::cache_updated(target as HWND, health);
        }
    });
}

fn count(dir: &Path, files: &mut usize, bytes: &mut u64) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() => count(&e.path(), files, bytes),
            Ok(t) if t.is_file() => {
                *files += 1;
                *bytes += e.metadata().map_or(0, |m| m.len());
            }
            _ => {}
        }
    }
}

fn probe_cache_sync() -> CacheHealth {
    let Ok(home) = home() else { return CacheHealth::Cold };
    let cache = home.join("cache");
    let (mut shaders, mut pipelines, mut bytes, mut other) = (0, 0, 0u64, 0usize);
    count(&cache.join("shaders"), &mut shaders, &mut bytes);
    count(&cache.join("pipelines"), &mut pipelines, &mut bytes);
    count(&cache.join("images"), &mut other, &mut bytes);
    count(&cache.join("dstorage"), &mut other, &mut bytes);
    let listed = cache.join("pipelines").join("created-pipelines.bin").is_file();
    if shaders == 0 && pipelines == 0 {
        CacheHealth::Cold
    } else {
        CacheHealth::Warm(CacheCounts { shaders, pipelines, bytes, listed })
    }
}

/// Terminates the running preload (or game) and everything it started.
fn cancel() {
    CANCELLED.store(true, Ordering::Release);
    if let Ok(guard) = ACTIVE_JOB.lock()
        && let Some(raw) = *guard
    {
        // SAFETY: a Job Object handle owned while the child runs.
        unsafe { TerminateJobObject(raw as HANDLE, CANCELLED_CODE) };
    }
}

/// The environment of a run: the system's without any `LARP_*` (as
/// `launch.ps1` clears them), larp's folders, then what is chosen.
fn job_env(job: Job, c: &Choices, home: &Path) -> BTreeMap<String, String> {
    let mut env: BTreeMap<String, String> = std::env::vars_os()
        .map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned()))
        .filter(|(k, _)| !k.to_uppercase().starts_with("LARP_"))
        .collect();
    let bin = home.join("bin");
    let path = |p: PathBuf| p.to_string_lossy().into_owned();
    env.insert("LARP_CACHE_DIR".into(), path(home.join("cache")));
    env.insert("LARP_DATA_DIR".into(), path(home.join("data")));
    env.insert("LARP_DLSS_PATH".into(), path(bin.join("dlss")));
    env.insert("LARP_FSR_PATH".into(), path(bin.join("fsr")));
    // options.ini fsr_fg_version (larp v1.2.3-amd.2+): as launch.ps1 passes it.
    if let Some(v) = fsr_fg_version(&ini::simple(&read("options.ini"))) {
        env.insert("LARP_FSR_FG_VERSION".into(), v);
    }
    env.extend(c.settings());
    if job == Job::Preload {
        env.insert("LARP_PRELOAD".into(), "1".into());
    }
    // The layer's own needs (VODKA: the mods folder).
    env.extend(port::env(home, &larp_exe()));
    // Online (the co-op mod): only for a run that plays.
    if job == Job::Play {
        env.extend(coop::env(c, home));
    }
    env
}

/// `larp.exe run "<game>" --execute --console <x|s> [--stream-budget N] -- [-skipToIIS]`.
fn play_command(c: &Choices, game: &Path, env: &BTreeMap<String, String>, home: &Path) -> Command {
    let mut cmd = Command::new(larp_exe());
    cmd.arg("run").arg(game).arg("--execute");
    cmd.args(["--console", if c.series_s { "series-s" } else { "series-x" }]);
    let budget = c.stream_budget.trim();
    if !budget.eq_ignore_ascii_case("default") && budget.parse::<u32>().is_ok_and(|mb| mb > 0) {
        cmd.args(["--stream-budget", budget]);
    }
    cmd.arg("--");
    if c.skip_intro {
        cmd.arg("-skipToIIS");
    }
    cmd.env_clear().envs(env).current_dir(home);
    cmd
}

/// Binds a child to a kill-on-close Job Object, so [`cancel`] ends its tree.
struct JobGuard(HANDLE);

impl JobGuard {
    fn attach(process: HANDLE) -> Option<Self> {
        // SAFETY: standard Job Object creation and assignment.
        unsafe {
            let h = CreateJobObjectW(null(), null());
            if h.is_null() {
                return None;
            }
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            let _ = AssignProcessToJobObject(h, process);
            if let Ok(mut slot) = ACTIVE_JOB.lock() {
                *slot = Some(h as usize);
            }
            Some(Self(h))
        }
    }
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        if let Ok(mut slot) = ACTIVE_JOB.lock()
            && *slot == Some(self.0 as usize)
        {
            *slot = None;
        }
        // SAFETY: the handle `CreateJobObjectW` gave.
        unsafe { CloseHandle(self.0) };
    }
}

/// Does `jobs` one after the other, up to the first that fails.
fn start(window: HWND, jobs: Vec<Job>, c: Choices) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    CANCELLED.store(false, Ordering::Release);
    let target = window as usize;
    let prep_steps = jobs.iter().filter(|j| **j != Job::Play).count();
    std::thread::spawn(move || {
        let (mut code, mut last) = (0u32, Job::Play);
        let mut prep_idx = 0usize;
        for job in jobs {
            if CANCELLED.load(Ordering::Acquire) {
                code = CANCELLED_CODE;
                break;
            }
            last = job;
            if job != Job::Play {
                prep_idx += 1;
            } else {
                window::progress(target as HWND, None);
            }
            window::status(target as HWND, &format!("{} ...", job.name()));
            match one(job, prep_idx, prep_steps, &c, target as HWND) {
                Ok(0) => {}
                Ok(failed) => {
                    code = failed;
                    break;
                }
                Err(e) => {
                    code = u32::MAX;
                    window::say(target as HWND, &format!("{e:#}"));
                    break;
                }
            }
        }
        window::progress(target as HWND, None);
        BUSY.store(false, Ordering::Release);
        window::done(target as HWND, code, last);
    });
}

fn one(job: Job, step: usize, steps: usize, c: &Choices, window: HWND) -> Result<u32> {
    if job == Job::Tune {
        return tune::run(c, window);
    }
    let game = Path::new(&c.exe);
    anyhow::ensure!(game.is_file(), "The game's executable was not found.");
    let exe = larp_exe();
    anyhow::ensure!(exe.is_file(), "No larp.exe at {}.", exe.display());
    let home = home()?;
    let logs = home.join("logs");
    for dir in [home.join("cache"), home.join("data"), logs.clone()] {
        std::fs::create_dir_all(&dir)?;
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
    let log_path = match job {
        Job::Preload => logs.join("preload.log"),
        Job::Play if c.log => logs.join(format!("play-{stamp}.log")),
        Job::Play | Job::Tune => logs.join("play.log"),
    };
    let err_path = log_path.with_extension("log.err");
    let online = job == Job::Play && c.online_on();
    if online && let Some(problem) = c.online_problem() {
        anyhow::bail!("{problem}");
    }
    coop::prepare(&home, online)?;
    let env = job_env(job, c, &home);
    let mut cmd = play_command(c, game, &env, &home);
    cmd.stdin(Stdio::null())
        .stdout(std::fs::File::create(&log_path)?)
        .stderr(std::fs::File::create(&err_path)?)
        .creation_flags(CREATE_NO_WINDOW);
    if job == Job::Play {
        window::hide(window);
    }
    let started = std::time::Instant::now();
    let mut child = cmd.spawn().with_context(|| format!("{} could not be started", job.name()))?;
    let _guard = JobGuard::attach(child.as_raw_handle() as HANDLE);
    if CANCELLED.load(Ordering::Acquire) {
        cancel();
    }
    let code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code().unwrap_or(-1) as u32;
        }
        if job != Job::Play {
            window::progress(
                window,
                Some(Progress {
                    step,
                    steps,
                    title: job.name().to_owned(),
                    done: 0,
                    total: 0,
                    detail: format!(
                        "The game window opens and closes by itself when every listed pipeline is made  \u{00b7}  {}",
                        fmt_elapsed(started.elapsed().as_secs())
                    ),
                }),
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    };
    // stderr after stdout, as launch.ps1 leaves play.log.
    if let Ok(err) = std::fs::read(&err_path) {
        if !err.is_empty()
            && let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&log_path)
        {
            use std::io::Write as _;
            let _ = f.write_all(&err);
        }
        let _ = std::fs::remove_file(&err_path);
    }
    Ok(if CANCELLED.load(Ordering::Acquire) { CANCELLED_CODE } else { code })
}

/// Keeps what the window shows: `launcher.txt`, `game-dir.txt`,
/// `options.ini`, larp's `settings.ini`, and the save profile in `saves\`.
/// Returns a note for the status line when the profile was switched.
fn keep(c: &Choices) -> Result<Option<String>> {
    let home = home()?;
    std::fs::create_dir_all(&home)?;
    std::fs::write(home.join("launcher.txt"), c.own())?;
    if let Some(dir) = Path::new(c.exe.trim()).parent().filter(|_| Path::new(c.exe.trim()).is_file()) {
        let line = dir.to_string_lossy().into_owned();
        if read("game-dir.txt").lines().next().map(str::trim) != Some(line.as_str()) {
            std::fs::write(home.join("game-dir.txt"), format!("{line}\r\n"))?;
        }
    }
    let options = home.join("options.ini");
    let cap = options_cap(&c.cap);
    let wanted: BTreeMap<String, String> =
        [("frame_rate".to_owned(), cap.to_owned()), ("stream_budget".to_owned(), c.stream_budget.clone())].into();
    if options.is_file() {
        ini::write(&options, &wanted)?;
    } else {
        std::fs::write(
            &options,
            format!("frame_rate = {cap}\r\nstream_budget = {}\r\nfsr_fg_version = default\r\n", c.stream_budget),
        )?;
    }
    if let Some(path) = settings_ini() {
        let base = INI_BASE.lock().map(|b| b.clone()).unwrap_or_default();
        let values = merge_ini(&c.ini, &base, &ini::read(&path).1);
        ini::write(&path, &values)?;
        mark_ini_seen();
        remember_ini(&values);
    }
    let mut note = None;
    if let Some(title) = title_data_dir() {
        let want = profiles::display_name(&c.save_profile);
        if !profiles::active(&title).eq_ignore_ascii_case(&want) {
            profiles::switch(&title, &want).map_err(anyhow::Error::msg)?;
            note = Some(format!("Save profile \"{want}\" is in place."));
        }
    }
    Ok(note)
}

/// Every card found, the one with the most memory first.
fn detected_gpus() -> &'static [gpu::AdapterInfo] {
    static GPUS: std::sync::OnceLock<Vec<gpu::AdapterInfo>> = std::sync::OnceLock::new();
    GPUS.get_or_init(gpu::probe_all)
}

/// The card named, or the first found.
fn selected_gpu(adapter: &str) -> Option<gpu::AdapterInfo> {
    let want = adapter.trim();
    let gpus = detected_gpus();
    (!want.is_empty())
        .then(|| gpus.iter().find(|g| g.name.eq_ignore_ascii_case(want)))
        .flatten()
        .or_else(|| gpus.first())
        .cloned()
}

/// The title folder and its save profiles.
fn load_save_profiles() -> (Option<PathBuf>, Vec<profiles::ProfileInfo>) {
    match title_data_dir() {
        Some(dir) => {
            let list = profiles::list(&dir);
            (Some(dir), list)
        }
        None => (None, Vec::new()),
    }
}

/// What is kept: the launcher's file, larp's settings.ini and options.ini,
/// and the game folder from game-dir.txt.
fn kept() -> Choices {
    let own = read("launcher.txt");
    let fresh = own.trim().is_empty();
    let mut c = Choices::read_own(&own);
    let gpu = selected_gpu(&c.adapter);
    if let Some(g) = &gpu {
        c.nvidia = g.vendor.is_nvidia();
        if fresh {
            c.apply_vendor_defaults(g);
        }
    }
    if !c.nvidia && c.engine == "dlss" {
        c.engine = "fsr".into();
    }
    if let Some(path) = settings_ini() {
        c.ini = ini::read(&path).1;
        mark_ini_seen();
        remember_ini(&c.ini);
        let up = c.get(choices::KEY_UPSCALER).to_owned();
        if matches!(up.as_str(), "fsr" | "dittosr") || (up == "dlss" && c.nvidia) {
            c.engine = up;
        }
    }
    let options = ini::simple(&read("options.ini"));
    if let Some(v) = options.get("frame_rate").filter(|v| choices::CAPS.iter().any(|(k, _)| k == v)) {
        // options.ini holds 60 for Unlimited (launch.ps1 takes 30, 40 or 60
        // only): launcher.txt's Unlimited stands then.
        if options_cap(&c.cap) != v.as_str() {
            c.cap = v.clone();
        }
    }
    if let Some(v) = options.get("stream_budget") {
        c.stream_budget = v.clone();
    }
    let from_file = read("game-dir.txt").lines().next().map(|l| Path::new(l.trim().trim_matches('"')).join(TITLE));
    if let Some(game) = from_file.filter(|g| g.is_file()) {
        c.exe = game.to_string_lossy().into_owned();
    } else if !Path::new(&c.exe).is_file() {
        let beside = home().map(|h| h.join(TITLE)).unwrap_or_default();
        c.exe = if beside.is_file() { beside.to_string_lossy().into_owned() } else { String::new() };
    }
    if let Some(dir) = title_data_dir() {
        c.save_profile = profiles::active(&dir);
        if profiles::is_default_name(&c.save_profile) {
            c.save_profile.clear();
        }
    }
    c
}

/// The per-session mutex of the running launcher.
struct SingleInstanceGuard(HANDLE);

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the mutex handle this guard owns.
            unsafe { CloseHandle(self.0) };
        }
    }
}

fn acquire_single_instance(mutex_name: &str) -> Option<SingleInstanceGuard> {
    let name = wide(mutex_name);
    // SAFETY: a NUL-terminated name, no security attributes.
    let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
    if handle.is_null() {
        return Some(SingleInstanceGuard(std::ptr::null_mut()));
    }
    // SAFETY: right after `CreateMutexW` on this thread.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY: the duplicate handle just returned.
        unsafe { CloseHandle(handle) };
        return None;
    }
    Some(SingleInstanceGuard(handle))
}

/// Brings the launcher already open to the front.
fn focus_existing_launcher() {
    let class = wide(LAUNCHER_CLASS);
    let mut hwnd: HWND = std::ptr::null_mut();
    for _ in 0..20 {
        // SAFETY: a NUL-terminated class name.
        hwnd = unsafe { FindWindowW(class.as_ptr(), null()) };
        if !hwnd.is_null() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    if hwnd.is_null() {
        return;
    }
    // SAFETY: a top-level window found by its class.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != 0 {
            AllowSetForegroundWindow(pid);
        }
        ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
    }
}

fn main() {
    let Some(_instance) = acquire_single_instance(SINGLE_INSTANCE_MUTEX) else {
        focus_existing_launcher();
        return;
    };
    if let Err(e) = window::run() {
        window::say(std::ptr::null_mut(), &format!("{e:#}"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn options_ini_gets_a_rate_launch_ps1_takes() {
        assert_eq!(super::options_cap("40"), "40");
        assert_eq!(super::options_cap("1000"), "60");
    }

    #[test]
    fn fsr_fg_version_as_launch_ps1_reads_it() {
        let opt = |v: &str| std::collections::BTreeMap::from([("fsr_fg_version".to_owned(), v.to_owned())]);
        assert_eq!(super::fsr_fg_version(&Default::default()), None);
        assert_eq!(super::fsr_fg_version(&opt("default")), None);
        assert_eq!(super::fsr_fg_version(&opt("3.1")).as_deref(), Some("3.1"));
        assert_eq!(super::fsr_fg_version(&opt(" 3.1.6 ")).as_deref(), Some("3.1.6"));
        assert_eq!(super::fsr_fg_version(&opt("4")).as_deref(), Some("4"));
        assert_eq!(super::fsr_fg_version(&opt("3.x")), None);
        assert_eq!(super::fsr_fg_version(&opt("1.2.3.4")), None);
    }

    use super::*;

    /// `LARP_TEST_INI`: a copy of a real settings.ini.
    #[test]
    fn ini_round_trip_and_run_line() {
        let Some(src) = std::env::var_os("LARP_TEST_INI") else { return };
        let dir = std::env::temp_dir().join(format!("larp-launcher-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::copy(&src, &path).unwrap();
        let before = std::fs::read(&path).unwrap();
        let (keys, values) = ini::read(&path);
        println!("{} keys; first: {:?}", keys.len(), keys.first());
        for k in keys.iter().filter(|k| k.key.starts_with("rt_") || k.key == "upscaler_mode" || k.key == "gamma") {
            println!("{} [{}] {:?} -> {:?}", k.key, k.section, k.label, k.values);
        }
        assert!(!ini::write(&path, &values).unwrap(), "unchanged values rewrote the file");
        assert_eq!(before, std::fs::read(&path).unwrap());
        let mut c = Choices::default();
        c.ini = values;
        c.set("upscaler_sharpening", "0.7");
        assert!(ini::write(&path, &c.ini).unwrap());
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.contains("upscaler_sharpening = 0.7"));
        assert_eq!(after.lines().count(), String::from_utf8_lossy(&before).lines().count());
        println!("tier {:?} render {:?} fg {} rt {:?} line: {}", c.tier(), c.render_size(), c.framegen(), c.rt_preset(), c.engine_label());
        let env = job_env(Job::Play, &c, Path::new(r"E:\X"));
        for (k, v) in env.iter().filter(|(k, _)| k.starts_with("LARP_")) {
            println!("{k}={v}");
        }
        let cmd = play_command(&c, Path::new(r"E:\G\game_scarlett_master.exe"), &env, Path::new(r"E:\X"));
        println!("{:?} {:?}", cmd.get_program(), cmd.get_args().collect::<Vec<_>>());
        println!("{:?}", choices::extra("LARP_HDR_MAX_NITS=800 LARP_X=\"a b\"; VICTORY_Y=1; LARP_CACHE_DIR=C:/evil"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn profiles_swap() {
        let t = std::env::temp_dir().join(format!("larp-launcher-prof-{}", std::process::id()));
        let saves = t.join("saves");
        std::fs::create_dir_all(saves.join("u")).unwrap();
        std::fs::write(saves.join("u").join("a"), "story").unwrap();
        profiles::create(&t, "Chapter 4", None).unwrap();
        profiles::switch(&t, "Chapter 4").unwrap();
        assert!(!saves.join("u").join("a").exists());
        std::fs::write(saves.join("c4"), "four").unwrap();
        profiles::switch(&t, "Default").unwrap();
        assert_eq!(std::fs::read_to_string(saves.join("u").join("a")).unwrap(), "story");
        let list = profiles::list(&t);
        println!("{list:?}");
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].files, 1);
        profiles::rename(&t, "Chapter 4", "Cap 4").unwrap();
        profiles::switch(&t, "Cap 4").unwrap();
        assert_eq!(std::fs::read_to_string(saves.join("c4")).unwrap(), "four");
        profiles::delete(&t, "Cap 4").unwrap();
        assert_eq!(profiles::active(&t), "Default");
        assert_eq!(std::fs::read_to_string(saves.join("u").join("a")).unwrap(), "story");
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn saving_keeps_what_changed_on_disk_meanwhile() {
        let m = |p: &[(&str, &str)]| p.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect::<BTreeMap<_, _>>();
        let base = m(&[("a", "1"), ("b", "1"), ("c", "1")]);
        let window = m(&[("a", "1"), ("b", "2"), ("c", "1")]);
        let disk = m(&[("a", "9"), ("b", "9"), ("c", "1")]);
        assert_eq!(merge_ini(&window, &base, &disk), m(&[("a", "9"), ("b", "2"), ("c", "1")]));
    }
}
