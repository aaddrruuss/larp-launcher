//! Tune for a frame rate (the idea of jaxe's launcher tuner, adapted to
//! larp): the game runs once per step with less world detail each time,
//! uncapped, presses through the start screens to the active profile's
//! newest save by a scripted pad (`LARP_INPUT_SCRIPT`), turns the camera
//! (the busiest view) and is measured from larp's own `fps ... draws/frame`
//! log line (every 5 s). Kept: the most detailed step that reaches the
//! target, else the fastest one; the frame rate cap becomes the target.
//!
//! What stays as the player set it: resolution, upscaler, frame generation,
//! every other key. A step only lowers a key (never raises one the player
//! already set lower). The active saves folder is copied before the first
//! run and put back after the last, so nothing the test runs save remains.

use std::collections::BTreeMap;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE};

use crate::choices::Choices;
use crate::window;
use crate::{CANCELLED, CANCELLED_CODE, CREATE_NO_WINDOW, Job, JobGuard, Progress, home, ini, job_env, play_command, settings_ini};

/// The frames a second the next tune aims for.
pub static TARGET: Mutex<u32> = Mutex::new(60);
/// The last tune's report, for the window to show.
pub static REPORT: Mutex<Option<String>> = Mutex::new(None);

#[derive(Clone, Copy)]
enum Limit {
    /// The value is at most this.
    Max(f32),
    /// The value is at least this.
    Min(f32),
    /// The quality is at most this (low, medium, high, ultra).
    Quality(&'static str),
}

struct Step {
    name: &'static str,
    limits: &'static [(&'static str, Limit)],
}

const ODD: &str = "object_detail_distance";
const GRASS: &str = "grass_lod";
const CULL: &str = "small_cull_threshold";
const SHADOW: &str = "directional_shadow_quality";
const REFLECT: &str = "reflection_quality";

const STEPS: &[Step] = &[
    Step { name: "your settings as they are", limits: &[] },
    Step { name: "draw distance 0.75, grass 0.5", limits: &[(ODD, Limit::Max(0.75)), (GRASS, Limit::Max(0.5))] },
    Step {
        name: "draw distance 0.75, grass 0.25, small objects 2",
        limits: &[(ODD, Limit::Max(0.75)), (GRASS, Limit::Max(0.25)), (CULL, Limit::Min(2.0))],
    },
    Step {
        name: "draw distance 0.5, grass 0.25, small objects 4",
        limits: &[(ODD, Limit::Max(0.5)), (GRASS, Limit::Max(0.25)), (CULL, Limit::Min(4.0))],
    },
    Step {
        name: "as above, sun shadows and reflections medium",
        limits: &[
            (ODD, Limit::Max(0.5)),
            (GRASS, Limit::Max(0.25)),
            (CULL, Limit::Min(4.0)),
            (SHADOW, Limit::Quality("medium")),
            (REFLECT, Limit::Quality("medium")),
        ],
    },
    Step {
        name: "as above, sun shadows and reflections low",
        limits: &[
            (ODD, Limit::Max(0.5)),
            (GRASS, Limit::Max(0.25)),
            (CULL, Limit::Min(4.0)),
            (SHADOW, Limit::Quality("low")),
            (REFLECT, Limit::Quality("low")),
        ],
    },
];

const QUALITIES: [&str; 6] = ["low", "medium", "high", "ultra", "custom", "special"];

fn quality_rank(v: &str) -> Option<usize> {
    QUALITIES.iter().position(|q| q.eq_ignore_ascii_case(v.trim()))
}

/// The keys a step changes, from the values now set (`now`, `default`
/// read through the game's own values `defaults`).
fn step_values(step: &Step, now: &BTreeMap<String, String>, defaults: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for &(key, limit) in step.limits {
        let set = now.get(key).map(String::as_str).unwrap_or("default");
        let actual = if set.trim().eq_ignore_ascii_case("default") { defaults.get(key).map(String::as_str) } else { Some(set) };
        let new = match limit {
            Limit::Max(cap) => match actual.and_then(|v| v.trim().parse::<f32>().ok()) {
                Some(v) if v <= cap => None,
                _ => Some(fmt(cap)),
            },
            Limit::Min(floor) => match actual.and_then(|v| v.trim().parse::<f32>().ok()) {
                Some(v) if v >= floor => None,
                _ => Some(fmt(floor)),
            },
            Limit::Quality(cap) => match actual.and_then(quality_rank) {
                Some(r) if r <= quality_rank(cap).unwrap_or(0) => None,
                _ => Some(cap.to_owned()),
            },
        };
        if let Some(v) = new {
            out.insert(key.to_owned(), v);
        }
    }
    out
}

fn fmt(v: f32) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v}") }
}

/// A's through the start screens (press to start, Continue: the active
/// profile's newest save), then the right stick turns the camera. The
/// presses end before the measured part.
fn input_script() -> String {
    let mut lines = vec!["# larp launcher tune: scripted pad".to_owned(), "20s stick r 0.6 0".to_owned()];
    for s in (30..=150).step_by(10) {
        lines.push(format!("{s}s press A"));
    }
    lines.join("\r\n") + "\r\n"
}

/// The figures of one `larp_gpu::host` headline: frames a second and draws a frame.
fn headline(line: &str) -> Option<(f64, f64)> {
    let mut clean = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            clean.push(ch);
        }
    }
    let at = clean.find("larp_gpu::host:")?;
    let rest = clean[at + "larp_gpu::host:".len()..].trim_start();
    let (fps, rest) = rest.split_once(" fps, ")?;
    let fps = fps.trim().parse::<f64>().ok()?;
    let before = rest.split(" draws/frame").next()?;
    let draws = before.rsplit([' ', '(']).next()?.trim().parse::<f64>().ok()?;
    Some((fps, draws))
}

/// Posts WM_CLOSE to every top-level window of process `pid`.
fn close_windows(pid: u32) {
    unsafe extern "system" fn each(hwnd: HWND, l: LPARAM) -> i32 {
        let mut owner = 0u32;
        // SAFETY: a window handle Windows passed.
        unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
        if owner == l as u32 {
            // SAFETY: as above.
            unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
        }
        1
    }
    // SAFETY: the callback only reads its arguments.
    unsafe { EnumWindows(Some(each), pid as LPARAM) };
}

/// Copies the tree `from` to `to`.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), &target)?;
        }
    }
    Ok(())
}

/// The active saves, copied aside for the tune; put back by [`restore`].
struct SavesGuard {
    saves: PathBuf,
    backup: PathBuf,
}

impl SavesGuard {
    fn take(title_dir: &Path) -> Result<Option<Self>> {
        let saves = title_dir.join("saves");
        let backup = title_dir.join("saves.tune-backup");
        if !saves.is_dir() {
            return Ok(None);
        }
        // A backup left by a tune that never finished is the real save: kept.
        if !backup.is_dir() {
            copy_tree(&saves, &backup).context("copying the saves aside")?;
        }
        Ok(Some(Self { saves, backup }))
    }
}

impl Drop for SavesGuard {
    fn drop(&mut self) {
        for _ in 0..10 {
            let _ = std::fs::remove_dir_all(&self.saves);
            if std::fs::rename(&self.backup, &self.saves).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

/// One measured run. `None`: no reading (never in the world, or too few lines).
fn measure(c: &Choices, home: &Path, script: &Path, n: usize, steps: usize, name: &str, window: HWND) -> Result<Option<f64>> {
    let logs = home.join("logs");
    let log_path = logs.join(format!("tune-{n}.log"));
    let err_path = log_path.with_extension("log.err");
    let mut run = c.clone();
    run.skip_intro = true;
    let mut env = job_env(Job::Tune, &run, home);
    env.insert("LARP_FRAME_RATE".into(), "1000".into());
    env.insert("LARP_SKIP_INTRO".into(), "1".into());
    env.insert("LARP_INPUT_SCRIPT".into(), script.to_string_lossy().into_owned());
    let mut cmd = play_command(&run, Path::new(&run.exe), &env, home);
    cmd.stdin(Stdio::null())
        .stdout(std::fs::File::create(&log_path)?)
        .stderr(std::fs::File::create(&err_path)?)
        .creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd.spawn().context("larp could not be started")?;
    let guard = JobGuard::attach(child.as_raw_handle() as _);
    let started = Instant::now();
    let mut in_world: Option<Instant> = None;
    let mut readings: Vec<f64> = Vec::new();
    let mut offset = 0u64;
    let mut partial = String::new();
    let mut measure_from: Option<Instant> = None;
    loop {
        if CANCELLED.load(Ordering::Acquire) || child.try_wait()?.is_some() {
            break;
        }
        if let Ok(mut f) = std::fs::File::open(&err_path)
            && f.seek(SeekFrom::Start(offset)).is_ok()
        {
            let mut buf = Vec::new();
            if f.read_to_end(&mut buf).is_ok() {
                offset += buf.len() as u64;
                partial.push_str(&String::from_utf8_lossy(&buf));
                while let Some(nl) = partial.find('\n') {
                    let line: String = partial.drain(..=nl).collect();
                    let Some((fps, draws)) = headline(&line) else { continue };
                    if draws < 1500.0 {
                        continue;
                    }
                    let now = Instant::now();
                    let first = *in_world.get_or_insert(now);
                    // Measured from 30 s in the world and after the last scripted press (150 s).
                    let from = *measure_from.get_or_insert_with(|| (first + Duration::from_secs(30)).max(started + Duration::from_secs(160)));
                    if now >= from {
                        readings.push(fps);
                    }
                }
            }
        }
        let elapsed = started.elapsed().as_secs();
        let phase = match (in_world, measure_from) {
            (None, _) => "loading into the world".to_owned(),
            (Some(_), Some(from)) if Instant::now() < from => "in the world, settling".to_owned(),
            _ => format!("measuring ({} readings)", readings.len()),
        };
        window::progress(
            window,
            Some(Progress {
                step: n + 1,
                steps,
                title: "Tuning for a frame rate".to_owned(),
                done: 0,
                total: 0,
                detail: format!("{name}  \u{00b7}  {phase}  \u{00b7}  {}:{:02}  \u{00b7}  LAUNCH cancels", elapsed / 60, elapsed % 60),
            }),
        );
        // Done: 12 readings (60 s); given up: 9 minutes without the world.
        if readings.len() >= 12 || (in_world.is_none() && elapsed >= 540) || elapsed >= 900 {
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    if child.try_wait()?.is_none() {
        close_windows(child.id());
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(30) && child.try_wait()?.is_none() {
            std::thread::sleep(Duration::from_millis(500));
        }
        if child.try_wait()?.is_none() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    drop(guard);
    // stderr after stdout, as the play log.
    if let Ok(err) = std::fs::read(&err_path) {
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&log_path) {
            use std::io::Write as _;
            let _ = f.write_all(&err);
        }
        let _ = std::fs::remove_file(&err_path);
    }
    if readings.len() < 6 {
        return Ok(None);
    }
    readings.sort_by(f64::total_cmp);
    Ok(Some(readings[readings.len() / 2]))
}

/// The whole tune; 0 when it ran to its end.
pub fn run(c: &Choices, window: HWND) -> Result<u32> {
    let target = *TARGET.lock().unwrap_or_else(|e| e.into_inner());
    let home = home()?;
    anyhow::ensure!(Path::new(&c.exe).is_file(), "The game's executable was not found.");
    anyhow::ensure!(crate::larp_exe().is_file(), "No bin\\larp.exe beside the launcher.");
    let ini_path = settings_ini().context("larp's settings.ini is not there yet: start the game once first")?;
    let title_dir = ini_path.parent().context("no data folder")?.to_path_buf();
    std::fs::create_dir_all(home.join("logs"))?;
    let original = ini::read(&ini_path).1;
    let defaults = crate::title_defaults()[usize::from(c.series_s)].clone();
    let script = home.join("logs").join("tune-input.txt");
    std::fs::write(&script, input_script())?;
    let saves = SavesGuard::take(&title_dir)?;

    // The steps that change something (a step equal to the one before is left out).
    let mut plan: Vec<(&Step, BTreeMap<String, String>)> = Vec::new();
    for st in STEPS {
        let v = step_values(st, &original, &defaults);
        if plan.last().is_none_or(|(_, prev)| *prev != v) {
            plan.push((st, v));
        }
    }

    let mut results: Vec<String> = Vec::new();
    let (mut chosen, mut best): (Option<usize>, Option<(usize, f64)>) = (None, None);
    let mut outcome: Result<()> = Ok(());
    for (i, (st, values)) in plan.iter().enumerate() {
        if CANCELLED.load(Ordering::Acquire) {
            break;
        }
        let mut write = original.clone();
        write.extend(values.clone());
        if let Err(e) = ini::write(&ini_path, &write) {
            outcome = Err(e.into());
            break;
        }
        match measure(c, &home, &script, i, plan.len(), st.name, window) {
            Ok(fps) => {
                results.push(format!(
                    "{}. {}: {}",
                    i + 1,
                    st.name,
                    fps.map_or("no reading (did not reach the world in time)".to_owned(), |f| format!("{f:.1} fps"))
                ));
                if let Some(f) = fps {
                    if best.is_none_or(|(_, b)| f > b) {
                        best = Some((i, f));
                    }
                    if f >= f64::from(target) {
                        chosen = Some(i);
                        break;
                    }
                }
            }
            Err(e) => {
                outcome = Err(e);
                break;
            }
        }
    }
    // Back to the player's settings, then the kept step over them.
    let _ = ini::write(&ini_path, &original);
    drop(saves);
    let _ = std::fs::remove_file(&script);
    window::progress(window, None);
    outcome?;
    if CANCELLED.load(Ordering::Acquire) {
        return Ok(CANCELLED_CODE);
    }
    let keep_idx = chosen.or(best.map(|(i, _)| i));
    let head = match (chosen, best) {
        (Some(i), _) => format!("Kept: {} (reaches {target} fps).", plan[i].0.name),
        (None, Some((i, f))) => format!("No step reached {target} fps; kept the fastest: {} ({f:.1} fps).", plan[i].0.name),
        (None, None) => "No reading at all: nothing was changed. Is the game reaching your save by itself? See logs\\tune-*.log.".to_owned(),
    };
    let mut changed: Vec<String> = Vec::new();
    if let Some(i) = keep_idx {
        let mut c2 = c.clone();
        c2.cap = target.to_string();
        for (k, v) in &plan[i].1 {
            c2.ini.insert(k.clone(), v.clone());
            changed.push(format!("  {k} = {v}"));
        }
        crate::keep(&c2)?;
    }
    let mut report = format!("{head}\n\n{}", results.join("\n"));
    if keep_idx.is_some() {
        report.push_str(&format!(
            "\n\nFrame rate cap set to {target}.{}",
            if changed.is_empty() { String::new() } else { format!("\nChanged in settings.ini:\n{}", changed.join("\n")) }
        ));
    }
    report.push_str("\n\nYour saves were put back as they were before the test.");
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = std::fs::write(home.join("logs").join(format!("tune-{stamp}.txt")), report.replace('\n', "\r\n"));
    *REPORT.lock().unwrap_or_else(|e| e.into_inner()) = Some(report);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_larps_headline() {
        let line = "\u{1b}[2m2026-12-09T00:46:46.555286Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m \u{1b}[2mlarp_gpu::host\u{1b}[0m\u{1b}[2m:\u{1b}[0m 58.4 fps, 17.1 ms/frame (0.2 ms preparing: copies 0.0 ms 0.0 MB; 0.0 ms on the GPU; 0.0 ms copying back 0.0 MB), 5466 draws/frame; dropped per frame: 0";
        assert_eq!(headline(line), Some((58.4, 5466.0)));
        assert_eq!(headline("something else 3 fps, 4 draws/frame"), None);
    }

    #[test]
    fn steps_only_lower() {
        let defaults: BTreeMap<String, String> =
            [(ODD, "1"), (GRASS, "0.8"), (CULL, "1"), (SHADOW, "medium"), (REFLECT, "low")].map(|(k, v)| (k.to_owned(), v.to_owned())).into();
        let now: BTreeMap<String, String> =
            [(ODD, "default"), (GRASS, "0.25"), (CULL, "2"), (SHADOW, "low"), (REFLECT, "default")].map(|(k, v)| (k.to_owned(), v.to_owned())).into();
        let v = step_values(&STEPS[4], &now, &defaults);
        assert_eq!(v.get(ODD).map(String::as_str), Some("0.5"));
        assert_eq!(v.get(GRASS), None);
        assert_eq!(v.get(CULL).map(String::as_str), Some("4"));
        assert_eq!(v.get(SHADOW), None);
        assert_eq!(v.get(REFLECT), None);
        assert!(step_values(&STEPS[0], &now, &defaults).is_empty());
    }
}
