//! Editing a save profile's story saves in Save Garage's editor.
//!
//! Save Garage (NotHGM, GPL-3.0, <https://github.com/NotHGM/save-garage>),
//! installed in `<package>\tools\SaveGarage`, edits GTA VI story saves:
//! money, guns, garage, wardrobe, map fog, collectibles, cheats and more. Its
//! local API (127.0.0.1:7283, this computer only) opens saves made by PC
//! ports such as larp and writes them back, with no PS5 and no GarlicSaves
//! account (docs/API.md, "Saves from other platforms"). It needs the save
//! key file, which it downloads from its published address only when asked
//! ([`open`] asks, after the player chose to edit) and checks against the
//! fingerprint it ships.
//!
//! [`list`] sends Save Garage a zip of the profile's newest story saves,
//! [`open`] opens the one the player picks in the editor, in the browser;
//! [`apply`] takes the saved edits back, checks them, zips the profile into
//! `<package>\backups\saves\` first and writes the edited save as the slot's
//! next version, so the game loads it and the old ones stay.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use crate::json::{self, Value};
use crate::profiles;
use crate::ps5_import::{self, SCID, USER};

const ADDR: &str = "127.0.0.1:7283";
const UPLOAD_NAME: &str = "larp-profile.zip";

/// The save the launcher opened in Save Garage, for [`apply`].
#[derive(Clone)]
struct Editing {
    profile: String,
    slot: String,
    title: String,
}

static EDITING: Mutex<Option<Editing>> = Mutex::new(None);

/// One story save of a profile, as Save Garage reads it.
pub struct Save {
    pub id: i64,
    pub slot: String,
    pub title: String,
    pub time: i64,
    pub percent: f64,
    pub supported: bool,
}

pub struct Listed {
    pub upload: String,
    pub saves: Vec<Save>,
}

struct ApiError {
    code: String,
    text: String,
}

fn http(method: &str, path: &str, ctype: &str, body: &[u8], wait: Duration) -> Result<(u16, Vec<u8>), String> {
    let addr: SocketAddr = ADDR.parse().map_err(|_| "bad address".to_owned())?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
        .map_err(|e| format!("Save Garage is not answering: {e}"))?;
    let _ = s.set_read_timeout(Some(wait));
    let _ = s.set_write_timeout(Some(Duration::from_secs(60)));
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {ADDR}\r\nConnection: close\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(body)).map_err(|e| format!("Sending to Save Garage: {e}"))?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).map_err(|e| format!("Save Garage did not answer: {e}"))?;
    parse_response(&raw)
}

fn parse_response(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("A broken answer from Save Garage.")?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let mut body = raw[split + 4..].to_vec();
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse::<u16>().ok()).ok_or("A broken answer from Save Garage.")?;
    let mut chunked = false;
    for line in head.lines().skip(1) {
        let Some((k, v)) = line.split_once(':') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        if k == "content-length" {
            if let Ok(n) = v.parse::<usize>() {
                body.truncate(n);
            }
        } else if k == "transfer-encoding" && v.eq_ignore_ascii_case("chunked") {
            chunked = true;
        }
    }
    if chunked {
        body = dechunk(&body)?;
    }
    Ok((status, body))
}

fn dechunk(mut b: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let line_end = b.windows(2).position(|w| w == b"\r\n").ok_or("A broken answer from Save Garage.")?;
        let size_text = String::from_utf8_lossy(&b[..line_end]);
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| "A broken answer from Save Garage.")?;
        b = &b[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        out.extend_from_slice(b.get(..size).ok_or("A broken answer from Save Garage.")?);
        b = b.get(size + 2..).unwrap_or(&[]);
    }
}

fn api_raw(method: &str, path: &str, ctype: &str, body: &[u8], wait: Duration) -> Result<Value, ApiError> {
    let (status, bytes) = http(method, path, ctype, body, wait).map_err(|text| ApiError { code: String::new(), text })?;
    let text = String::from_utf8_lossy(&bytes);
    let v = json::parse(&text).map_err(|e| ApiError { code: String::new(), text: format!("Save Garage answered {status}: {e}") })?;
    if status == 200 {
        return Ok(v);
    }
    let code = v.get("error").str().unwrap_or("").to_owned();
    let detail = v.get("detail").str().unwrap_or("");
    let text = match code.as_str() {
        "busy" => "Save Garage is busy with another task. Let it finish, then try again.".to_owned(),
        "xbox_keys_missing" | "xbox_keys_download" | "xbox_keys_unknown" => {
            "Save Garage could not set up the save key file. In Save Garage, open a save file once and press \
             \"Download the key file\", then try again."
                .to_owned()
        }
        "forbidden" => "Save Garage refused the launcher (another Save Garage, started as a desktop app, may be running).".to_owned(),
        _ if detail.is_empty() => format!("Save Garage said: {code} (HTTP {status})."),
        _ => format!("Save Garage said: {code}: {detail}"),
    };
    Err(ApiError { code, text })
}

fn api(method: &str, path: &str, body: Option<&str>, wait: Duration) -> Result<Value, String> {
    api_raw(method, path, "application/json", body.unwrap_or("").as_bytes(), wait).map_err(|e| e.text)
}

fn answering() -> bool {
    api("GET", "/api/state", None, Duration::from_secs(5)).is_ok()
}

/// Save Garage answering, started (without its own browser tab) if it
/// isn't. True when it was started now.
fn ensure_running(home: &Path) -> Result<bool, String> {
    if answering() {
        return Ok(false);
    }
    crate::save_garage_bundle::ensure(home)?;
    ps5_import::start_save_garage(home, false)?;
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(500));
        if answering() {
            return Ok(true);
        }
    }
    Err("Save Garage started but did not answer in 30 seconds. Look at its console window.".into())
}

/// The profile's newest story saves (and its Player container), zipped
/// and handed to Save Garage, with what it found in them.
pub fn list(home: &Path, title_dir: &Path, profile: &str) -> Result<Listed, String> {
    ensure_running(home)?;
    let from = profiles::saves_dir_for(title_dir, profile).join(USER).join(SCID);
    let work = home.join("temp").join(format!("save-edit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let result = (|| {
        let to = work.join("saves").join(USER).join(SCID);
        let mut stories = 0;
        for name in container_names(&from) {
            let story = name.starts_with("SARC");
            if !story && !name.starts_with("Player~") {
                continue;
            }
            let Some((_, newest)) = newest_version(&from.join(&name)) else { continue };
            let vname = newest.file_name().map(|n| n.to_owned()).unwrap_or_default();
            ps5_import::copy_tree(&newest, &to.join(&name).join(vname)).map_err(|e| e.to_string())?;
            stories += usize::from(story);
        }
        if stories == 0 {
            return Err(format!("The profile \"{}\" has no story saves to edit.", profiles::display_name(profile)));
        }
        let zip = work.join(UPLOAD_NAME);
        if !ps5_import::zip_dir(&work, "saves", &zip) {
            return Err("Zipping the saves for Save Garage failed.".into());
        }
        let bytes = std::fs::read(&zip).map_err(|e| e.to_string())?;
        let v = api_raw(
            "POST",
            &format!("/api/platform/inspect?name={UPLOAD_NAME}"),
            "application/octet-stream",
            &bytes,
            Duration::from_secs(120),
        )
        .map_err(|e| e.text)?;
        let upload = v.get("id").str().ok_or("Save Garage did not keep the saves.")?.to_owned();
        let mut saves: Vec<Save> = v
            .get("saves")
            .arr()
            .iter()
            .filter_map(|s| {
                Some(Save {
                    id: s.get("id").num()? as i64,
                    slot: s.get("slot").str()?.to_owned(),
                    title: s.get("title").str().unwrap_or("").to_owned(),
                    time: s.get("time").num().unwrap_or(0.0) as i64,
                    percent: s.get("percent").num().unwrap_or(0.0),
                    supported: s.get("supported").bool().unwrap_or(false),
                })
            })
            .collect();
        saves.sort_by(|a, b| b.time.cmp(&a.time));
        if saves.is_empty() {
            let why = v.get("why").str().unwrap_or("none found");
            return Err(format!("Save Garage found no story save it can edit in this profile ({why})."));
        }
        Ok(Listed { upload, saves })
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Save Garage's save key file set up: it downloads it from its pinned,
/// fingerprint-checked address (data, never run) when it has none.
fn ensure_keys() -> Result<(), String> {
    let status = api("GET", "/api/xbox/status", None, Duration::from_secs(10))?;
    if status.get("keys").bool() != Some(true) {
        let v = api("POST", "/api/xbox/keys", Some("{\"fetch\": true}"), Duration::from_secs(90))?;
        if v.get("keys").bool() != Some(true) {
            return Err("Save Garage could not download the save key file. Check the internet connection and try again.".into());
        }
    }
    Ok(())
}

/// Opens save `save` of upload `upload` as a file on its own (closing one
/// Save Garage had open); its selection id.
fn open_upload(upload: &str, save: i64, platform: &str) -> Result<String, String> {
    let body = format!("{{\"id\": {}, \"save\": {save}, \"platform\": {}}}", json::quote(upload), json::quote(platform));
    let opened = match api_raw("POST", "/api/platform/open", "application/json", body.as_bytes(), Duration::from_secs(120)) {
        Err(e) if e.code == "busy" => {
            let state = api("GET", "/api/state", None, Duration::from_secs(10))?;
            if state.get("localEdit").bool() != Some(true) || state.get("job").get("status").str() == Some("running") {
                return Err(e.text);
            }
            let sel = state.get("selectionId").str().unwrap_or("");
            api("POST", "/api/local-close", Some(&format!("{{\"selectionId\": {}}}", json::quote(sel))), Duration::from_secs(30))?;
            api("POST", "/api/platform/open", Some(&body), Duration::from_secs(120))
        }
        other => other.map_err(|e| e.text),
    }?;
    opened.get("selectionId").str().map(str::to_owned).ok_or_else(|| "Save Garage opened nothing.".to_owned())
}

/// Opens one listed save in Save Garage's editor (closing a file it had
/// open on its own), with the key file set up first.
pub fn open(profile: &str, listed: &Listed, save: &Save) -> Result<(), String> {
    ensure_keys()?;
    open_upload(&listed.upload, save.id, "whiplash")?;
    *EDITING.lock().unwrap_or_else(|p| p.into_inner()) =
        Some(Editing { profile: profile.to_owned(), slot: save.slot.clone(), title: save.title.clone() });
    Ok(())
}

/// The story saves in a decrypted PS5 save (a GarlicSaves zip, a SARC or
/// memory.dat file) in the port's format, converted by Save Garage: each
/// opened on its own and written for Whiplash as a slot folder.
pub(crate) fn convert_ps5(home: &Path, input: &Path) -> Result<Vec<ps5_import::Slot>, String> {
    ensure_running(home)?;
    ensure_keys()?;
    let bytes = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let name: String = input
        .file_name()
        .map(|n| n.to_string_lossy().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).collect())
        .filter(|n: &String| !n.is_empty())
        .unwrap_or_else(|| "ps5-save.zip".to_owned());
    let v = api_raw("POST", &format!("/api/platform/inspect?name={name}"), "application/octet-stream", &bytes, Duration::from_secs(120))
        .map_err(|e| e.text)?;
    let upload = v.get("id").str().ok_or("Save Garage did not keep the file.")?.to_owned();
    let platform = v.get("platform").str().unwrap_or("ps5").to_owned();
    let work = home.join("temp").join(format!("ps5-convert-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let mut slots = Vec::new();
    let mut skipped = Vec::new();
    for s in v.get("saves").arr() {
        let (Some(id), Some(slot)) = (s.get("id").num(), s.get("slot").str()) else { continue };
        if s.get("supported").bool() != Some(true) {
            skipped.push(slot.to_owned());
            continue;
        }
        let sel = open_upload(&upload, id as i64, &platform)?;
        let body = format!(
            "{{\"target\": \"whiplash\", \"mode\": \"folder\", \"selectionId\": {}, \"slot\": {}, \"base\": \"none\"}}",
            json::quote(&sel),
            json::quote(slot)
        );
        let exported = api("POST", "/api/platform/export", Some(&body), Duration::from_secs(120));
        let _ = api("POST", "/api/local-close", Some(&format!("{{\"selectionId\": {}}}", json::quote(&sel))), Duration::from_secs(30));
        let eid = exported?.get("id").str().ok_or("Save Garage wrote no export.")?.to_owned();
        let (code, zip) = http("GET", &format!("/api/platform/download?id={eid}"), "application/json", b"", Duration::from_secs(60))?;
        if code != 200 {
            return Err(format!("Downloading a converted save from Save Garage failed (HTTP {code})."));
        }
        let dir = work.join(slot);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let zpath = dir.join("save.zip");
        std::fs::write(&zpath, &zip).map_err(|e| e.to_string())?;
        if !ps5_import::unzip(&zpath, &dir) {
            let _ = std::fs::remove_dir_all(&work);
            return Err("Unpacking a converted save failed.".into());
        }
        let found = ps5_import::find_slots(&dir);
        match found {
            Ok(mut f) if f.len() == 1 => slots.push(f.remove(0)),
            Ok(f) => {
                let _ = std::fs::remove_dir_all(&work);
                return Err(format!("Save Garage's export of {slot} held {} saves instead of one.", f.len()));
            }
            Err(e) => {
                let _ = std::fs::remove_dir_all(&work);
                return Err(e);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    if slots.is_empty() {
        let why = v.get("why").str().unwrap_or("no story save in it");
        return Err(format!("Save Garage found no story save it can convert in this file ({why}; skipped: {}).", skipped.join(", ")));
    }
    Ok(slots)
}

pub fn editor_url() -> String {
    format!("http://{ADDR}/")
}

/// What [`apply`] did.
pub struct Applied {
    pub profile: String,
    pub slot: String,
    pub title: String,
    pub version: u64,
    pub backup: PathBuf,
}

/// Takes the edits saved in Save Garage back into the profile the save
/// came from: checked, with the profile zipped first, as the slot's next
/// version.
pub fn apply(home: &Path, title_dir: &Path) -> Result<Applied, String> {
    let ed = EDITING
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .ok_or("Open a save with EDIT SAVE first, edit it in Save Garage and press its Save button.")?;
    let state = api("GET", "/api/state", None, Duration::from_secs(10))?;
    let platform = state.get("platform");
    if state.get("localEdit").bool() != Some(true)
        || platform.get("slot").str() != Some(ed.slot.as_str())
        || platform.get("fileName").str() != Some(UPLOAD_NAME)
    {
        return Err("The save the launcher opened is no longer open in Save Garage. Use EDIT SAVE again.".into());
    }
    let sel = state.get("selectionId").str().ok_or("Save Garage has no save open.")?;
    let body = format!(
        "{{\"target\": \"whiplash\", \"mode\": \"folder\", \"selectionId\": {}, \"slot\": {}, \"base\": \"source\"}}",
        json::quote(sel),
        json::quote(&ed.slot)
    );
    let export = api("POST", "/api/platform/export", Some(&body), Duration::from_secs(120))?;
    if export.get("summary").get("unchanged").bool() == Some(true) {
        return Err("Save Garage has no saved edits for this save yet. Make your changes, press Save in Save Garage, then APPLY EDITS.".into());
    }
    let id = export.get("id").str().ok_or("Save Garage wrote no export.")?;
    let (code, zip) = http("GET", &format!("/api/platform/download?id={id}"), "application/json", b"", Duration::from_secs(60))?;
    if code != 200 || zip.is_empty() {
        return Err(format!("Downloading the edited save from Save Garage failed (HTTP {code})."));
    }

    let work = home.join("temp").join(format!("save-apply-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let result = (|| {
        std::fs::create_dir_all(work.join("x")).map_err(|e| e.to_string())?;
        let zpath = work.join("edited.zip");
        std::fs::write(&zpath, &zip).map_err(|e| e.to_string())?;
        if !ps5_import::unzip(&zpath, &work.join("x")) {
            return Err("Unpacking the edited save failed.".into());
        }
        let slots = ps5_import::find_slots(&work.join("x"))?;
        let [slot] = slots.as_slice() else {
            return Err(format!("Save Garage's export held {} saves instead of one.", slots.len()));
        };
        if slot.name.split('~').next() != Some(ed.slot.as_str()) {
            return Err(format!("Save Garage's export is for {}, not {}.", slot.name, ed.slot));
        }

        let saves = profiles::saves_dir_for(title_dir, &ed.profile);
        let backup = backup_profile(home, &saves, &ed.profile)?;
        let dir = saves.join(USER).join(SCID).join(&slot.name);
        let version = newest_version(&dir).map(|(v, _)| v).unwrap_or(0) + 1;
        let v = dir.join(format!("v{version}"));
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&v)?;
            std::fs::write(v.join("0"), &slot.data)?;
            std::fs::write(v.join("1"), &slot.header)?;
            std::fs::write(v.join("manifest"), &slot.manifest)
        };
        if let Err(e) = write() {
            let _ = std::fs::remove_dir_all(&v);
            return Err(format!("Writing the edited save: {e}"));
        }
        Ok(Applied { profile: profiles::display_name(&ed.profile), slot: ed.slot.clone(), title: ed.title.clone(), version, backup })
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// The whole `saves` folder of a profile, zipped into
/// `<package>\backups\saves\<profile> <date time>.zip`.
fn backup_profile(home: &Path, saves: &Path, profile: &str) -> Result<PathBuf, String> {
    let dir = home.join("backups").join("saves");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let safe: String = profiles::display_name(profile)
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let zip = dir.join(format!("{safe} {}.zip", stamp()));
    let parent = saves.parent().ok_or("The profile has no folder.")?;
    let leaf = saves.file_name().and_then(|n| n.to_str()).ok_or("The profile has no folder.")?;
    if !ps5_import::zip_dir(parent, leaf, &zip) {
        return Err("Backing up the profile failed, so nothing was changed.".into());
    }
    Ok(zip)
}

fn stamp() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: GetLocalTime fills the SYSTEMTIME it is given.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

fn container_names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// A container's newest `v<n>` folder that holds its files.
fn newest_version(dir: &Path) -> Option<(u64, PathBuf)> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let v = n.strip_prefix('v')?.parse::<u64>().ok().filter(|&v| v > 0)?;
            e.file_type().ok()?.is_dir().then(|| (v, e.path()))
        })
        .max_by_key(|(v, _)| *v)
}

/// A save's date for the picker.
pub fn when(time: i64) -> String {
    if time <= 0 {
        return String::new();
    }
    // Days since 1970-01-01 to a civil date (UTC; enough to tell saves apart).
    let days = time.div_euclid(86_400);
    let secs = time.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{d:02}-{m:02}-{y} {:02}:{:02} UTC", secs / 3600, secs % 3600 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_and_chunked_answers() {
        let (s, b) = parse_response(b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\n{}xx").unwrap();
        assert_eq!((s, b.as_slice()), (200, &b"{}"[..]));
        let (s, b) = parse_response(b"HTTP/1.1 409 Conflict\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n").unwrap();
        assert_eq!((s, b.as_slice()), (409, &b"abcde"[..]));
    }

    #[test]
    fn dates_read_as_the_calendar_does() {
        assert_eq!(when(0), "");
        assert_eq!(when(1_796_416_800), "04-12-2026 20:40 UTC");
    }

    /// Converts LARP_TEST_PS5 through a running Save Garage; run by hand.
    #[test]
    #[ignore]
    fn converts_a_decrypted_ps5_save() {
        let home = std::path::PathBuf::from(std::env::var("LARP_TEST_HOME").unwrap());
        let input = std::path::PathBuf::from(std::env::var("LARP_TEST_PS5").unwrap());
        let slots = convert_ps5(&home, &input).unwrap();
        for s in &slots {
            println!("{} {} bytes", s.name, s.data.len());
        }
        assert!(!slots.is_empty());
    }

    #[test]
    fn picks_the_newest_version() {
        let d = std::env::temp_dir().join(format!("larp-newest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for v in ["v1", "v9", "v10", "vx"] {
            std::fs::create_dir_all(d.join(v)).unwrap();
        }
        assert_eq!(newest_version(&d).map(|(v, _)| v), Some(10));
        let _ = std::fs::remove_dir_all(&d);
    }
}
