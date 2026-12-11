//! The mod DLL's own host: what jaxe.exe gave co-op, done here without the program.
//!
//! larp loads every `.dll` of its `mods` folders before it maps the title, and gives a
//! mod nothing but `DllMain`. So this module, on a thread of its own:
//!
//! 1. stops at once unless co-op is on for this run (`LARPCOOP`, set by the launcher);
//! 2. starts co-op ([`crate::entry::COOP`]) with a [`Host`] of its own: a log file,
//!    hooks written here, no overlay places (co-op draws in its own windows);
//! 3. waits for the title: the loaded module whose `PLAYER_PED_ID` handler is where the
//!    address table says (any program that maps the title as a module will do: larp
//!    names it `larp-image-<blake3>.dll`);
//! 4. waits until the title runs (a window of the process shows), so the program has
//!    done its own patching of the title's code;
//! 5. finds the title's TLS index (larp redirects the title's TLS loads to thunks
//!    of its own; the index is read out of them), then hands the title to co-op, which
//!    checks the natives and puts its hook in.
//!
//! The hook is written while the game runs, so the jump over the handler's first bytes
//! goes in as one aligned 8-byte store: a thread sees the old bytes or the new ones.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, TRUE};
use windows_sys::core::BOOL;
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, GetModuleFileNameW};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE, VirtualAlloc, VirtualProtect,
};
use windows_sys::Win32::System::ProcessStatus::EnumProcessModules;
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
};

use crate::abi::regs::Before;
use crate::host::{Host, Place};
use crate::natives::Native;
use crate::table::{Code, native_id_at};

/// This DLL's own module.
static OWN: AtomicUsize = AtomicUsize::new(0);
/// The title's TLS index (`u32::MAX`: not known).
static TLS_INDEX: AtomicU32 = AtomicU32::new(u32::MAX);
/// The most verbose level the log keeps (1 error .. 5 trace).
static LOG_LEVEL: AtomicU32 = AtomicU32::new(3);
/// Where the title is and what it is, once found.
static TITLE: OnceLock<(usize, String)> = OnceLock::new();

#[unsafe(no_mangle)]
#[allow(non_snake_case)]
extern "system" fn DllMain(module: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        OWN.store(module as usize, Ordering::Relaxed);
        // SAFETY: our own module's handle.
        unsafe { DisableThreadLibraryCalls(module) };
        // The thread runs once the loader lock is let go; nothing here waits for it.
        let _ = std::thread::Builder::new().name("larp-coop-start".into()).spawn(|| {
            if std::panic::catch_unwind(run).is_err() {
                tracing::error!("coop: its start panicked; co-op is off for this run");
            }
        });
    }
    TRUE
}

fn run() {
    if !crate::on() {
        return;
    }
    let log = log_path();
    start_log(log.as_deref());
    tracing::info!(
        label = env!("LARPCOOP_BUILD_LABEL"),
        log = log.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
        "coop: larp-coop loaded as a mod"
    );
    (crate::entry::COOP.init)(host_table(), None);

    let (table, from) = match crate::table() {
        Ok(found) => found,
        Err(why) => {
            tracing::error!("coop: off, its address table cannot be used: {why}");
            crate::control::fail(format!("co-op is off: address table: {why}"));
            return;
        }
    };
    let Some(&(want_id, want_rva)) = table.natives.get(Native::PLAYER_PED_ID.name()) else {
        tracing::error!(table = from, "coop: off, the address table has no PLAYER_PED_ID");
        return;
    };

    let started = Instant::now();
    let (base, size, hash) = loop {
        if let Some(found) = find_title(want_id, want_rva, &table.build) {
            break found;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    tracing::info!(
        base = format!("{base:#x}"),
        size = format!("{size:#x}"),
        hash,
        after_ms = started.elapsed().as_millis() as u64,
        "coop: the title is mapped"
    );

    // The program patches the title's code between mapping it and running it: wait
    // for the game's window, then a little more.
    let started = Instant::now();
    while !process_has_window() {
        std::thread::sleep(Duration::from_millis(250));
    }
    std::thread::sleep(Duration::from_secs(3));
    tracing::info!(after_ms = started.elapsed().as_millis() as u64, "coop: the title runs");

    match tls_index(base) {
        Some((index, how)) => {
            TLS_INDEX.store(index, Ordering::Relaxed);
            tracing::info!(index, how, "coop: the title's TLS index");
        }
        None => tracing::warn!("coop: the title has no static TLS: what needs it stays off"),
    }
    let _ = TITLE.set((base, hash.clone()));
    (crate::entry::COOP.title_mapped)(base, &hash);
}

// ---------------------------------------------------------------------------
// The log
// ---------------------------------------------------------------------------

/// `LARPCOOP_LOG`, else `logs\coop.log` beside co-op's folder (the package's `logs`).
fn log_path() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("LARPCOOP_LOG").filter(|p| !p.is_empty()) {
        return Some(p.into());
    }
    Some(crate::dir()?.parent()?.join("logs").join("coop.log"))
}

fn start_log(path: Option<&std::path::Path>) {
    use tracing::level_filters::LevelFilter;
    let level = match std::env::var("LARPCOOP_LOG_LEVEL").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "error" => 1,
        "warn" => 2,
        "debug" => 4,
        "trace" => 5,
        _ => 3,
    };
    LOG_LEVEL.store(level, Ordering::Relaxed);
    let filter = match level {
        1 => LevelFilter::ERROR,
        2 => LevelFilter::WARN,
        4 => LevelFilter::DEBUG,
        5 => LevelFilter::TRACE,
        _ => LevelFilter::INFO,
    };
    let Some(path) = path else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // The run before is kept beside it.
    if path.is_file() {
        let _ = std::fs::rename(path, path.with_extension("prev.log"));
    }
    let Ok(file) = std::fs::File::create(path) else { return };
    let _ = tracing_subscriber::fmt()
        .with_writer(Mutex::new(file))
        .with_ansi(false)
        .with_target(false)
        .with_thread_names(true)
        .with_max_level(filter)
        .try_init();
}

fn log(level: u8, text: &str) {
    match level {
        1 => tracing::error!("{text}"),
        2 => tracing::warn!("{text}"),
        4 => tracing::debug!("{text}"),
        5 => tracing::trace!("{text}"),
        _ => tracing::info!("{text}"),
    }
}

fn log_level() -> u8 {
    LOG_LEVEL.load(Ordering::Relaxed) as u8
}

// ---------------------------------------------------------------------------
// The host table
// ---------------------------------------------------------------------------

fn host_table() -> Host {
    Host {
        hook_entry,
        unhook,
        title_tls_index,
        // No overlay places of the program's: co-op draws in windows of its own.
        has_places: false,
        show: |_: Place, _| {},
        hide: |_: Place| {},
        move_tag: |_, _| {},
        slide: |_| {},
        log,
        log_level,
        alloc: std::alloc::alloc,
        dealloc: std::alloc::dealloc,
        realloc: std::alloc::realloc,
        reload: |_, _| false,
        loaded,
        live: false,
    }
}

fn title_tls_index() -> Option<u32> {
    let index = TLS_INDEX.load(Ordering::Relaxed);
    (index != u32::MAX).then_some(index)
}

fn loaded() -> String {
    let own = OWN.load(Ordering::Relaxed);
    let path = module_path(own).unwrap_or_default();
    format!("{} (mod DLL {path})", env!("LARPCOOP_BUILD_LABEL"))
}

// ---------------------------------------------------------------------------
// Finding the title
// ---------------------------------------------------------------------------

fn module_path(module: usize) -> Option<String> {
    let mut buf = vec![0u16; 32_768];
    // SAFETY: a module handle of this process and a buffer of the length given.
    let len = unsafe { GetModuleFileNameW(module as _, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    (len > 0 && len < buf.len()).then(|| String::from_utf16_lossy(&buf[..len]))
}

fn modules() -> Vec<usize> {
    let mut handles = vec![std::ptr::null_mut(); 1024];
    loop {
        let mut needed = 0u32;
        let bytes = (handles.len() * size_of::<*mut c_void>()) as u32;
        // SAFETY: our own process and a buffer of the size given.
        if unsafe { EnumProcessModules(GetCurrentProcess(), handles.as_mut_ptr(), bytes, &mut needed) } == 0 {
            return Vec::new();
        }
        let count = needed as usize / size_of::<*mut c_void>();
        if count <= handles.len() {
            return handles[..count].iter().map(|&h| h as usize).collect();
        }
        handles.resize(count + 64, std::ptr::null_mut());
    }
}

fn read_u32(addr: usize) -> Option<u32> {
    crate::game::peek_u32(addr)
}

/// `SizeOfImage` of the module at `base`.
fn image_size(base: usize) -> Option<usize> {
    if read_u32(base)? & 0xFFFF != 0x5A4D {
        return None;
    }
    let pe = read_u32(base + 0x3C)? as usize;
    if read_u32(base + pe)? != 0x0000_4550 {
        return None;
    }
    Some(read_u32(base + pe + 24 + 56)? as usize)
}

/// The module that holds the `PLAYER_PED_ID` handler at `rva` (its id read back out of
/// the code): its base, size and the title's hash (from larp's `-image-<hash>` file name,
/// else the table's build, which the native's id has just confirmed).
fn find_title(id: u64, rva: u32, build: &str) -> Option<(usize, usize, String)> {
    let own = OWN.load(Ordering::Relaxed);
    for base in modules().into_iter().filter(|&m| m != own) {
        let Some(size) = image_size(base) else { continue };
        if (rva as usize) + 0x50 > size {
            continue;
        }
        let mut head = [0u8; 0x50];
        if !crate::game::peek_bytes(base + rva as usize, &mut head) {
            continue;
        }
        // The handler's id is in a cold block of its own, away from its first bytes: the
        // whole executable section holding it is read.
        let Some(section) = sections(base).and_then(|all| {
            all.into_iter().find(|s| s.flags & SCN_MEM_EXECUTE != 0 && s.rva <= rva && rva < s.rva.saturating_add(s.size))
        }) else {
            continue;
        };
        if (section.rva as usize).saturating_add(section.size as usize) > size {
            continue;
        }
        // SAFETY: an executable section of a loaded module, inside its image: committed and readable.
        let text = unsafe { std::slice::from_raw_parts((base + section.rva as usize) as *const u8, section.size as usize) };
        if native_id_at(Code { rva: section.rva, bytes: text }, rva, None) != Some(id) {
            continue;
        }
        let name = module_path(base).unwrap_or_default();
        let hash = name
            .to_ascii_lowercase()
            .rsplit_once("-image-")
            .map(|(_, rest)| rest.chars().take_while(char::is_ascii_hexdigit).collect::<String>())
            .filter(|h| h.len() >= 16)
            .unwrap_or_else(|| build.to_owned());
        tracing::info!(module = name, "coop: the title's module");
        return Some((base, size, hash));
    }
    None
}

/// Whether a window of this process (not co-op's own, not a console) shows.
fn process_has_window() -> bool {
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        let mut pid = 0u32;
        // SAFETY: a window handle EnumWindows gave; `found` is the bool below.
        unsafe {
            GetWindowThreadProcessId(window, &mut pid);
            if pid != GetCurrentProcessId() || IsWindowVisible(window) == 0 {
                return TRUE;
            }
            let mut class = [0u16; 128];
            let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
            let class = String::from_utf16_lossy(&class[..len]);
            if class.starts_with("larp-coop") || class == "ConsoleWindowClass" {
                return TRUE;
            }
            let mut rect = std::mem::zeroed();
            if GetWindowRect(window, &mut rect) == 0 || rect.right - rect.left < 320 || rect.bottom - rect.top < 200 {
                return TRUE;
            }
            *(found as *mut bool) = true;
        }
        0
    }
    let mut found = false;
    // SAFETY: the callback writes only `found`, which outlives the call.
    unsafe { EnumWindows(Some(each), &raw mut found as LPARAM) };
    found
}

// ---------------------------------------------------------------------------
// The title's TLS index
// ---------------------------------------------------------------------------

const SCN_MEM_EXECUTE: u32 = 0x2000_0000;

struct Section {
    rva: u32,
    size: u32,
    flags: u32,
}

fn sections(base: usize) -> Option<Vec<Section>> {
    let pe = read_u32(base + 0x3C)? as usize;
    let count = (read_u32(base + pe + 4)? >> 16) as usize;
    let optional = (read_u32(base + pe + 20)? & 0xFFFF) as usize;
    let first = base + pe + 24 + optional;
    (0..count)
        .map(|i| {
            let at = first + i * 40;
            Some(Section { size: read_u32(at + 8)?, rva: read_u32(at + 12)?, flags: read_u32(at + 36)? })
        })
        .collect()
}

/// The index of the title's static TLS block in the thread's TLS array.
///
/// A program that maps the title as a DLL rewrites each `mov r64, gs:[58h]` of its code
/// as `call thunk; nop4`, the thunk being `mov r, gs:[58h]; lea r, [r + index*8]; ret`
/// (larp's `tls.rs`), and sets the image's `_tls_index` to 0: the index is read out of a
/// thunk. With no thunk, the title's own `_tls_index` is the index.
fn tls_index(base: usize) -> Option<(u32, &'static str)> {
    let pe = read_u32(base + 0x3C)? as usize;
    let optional = base + pe + 24;
    if read_u32(optional)? & 0xFFFF != 0x20B {
        return None;
    }
    // Data directory 9 (TLS): RVA and size.
    let tls_rva = read_u32(optional + 112 + 9 * 8)? as usize;
    if tls_rva == 0 {
        return None;
    }
    for section in sections(base)?.iter().filter(|s| s.flags & SCN_MEM_EXECUTE != 0) {
        let start = base + section.rva as usize;
        // SAFETY: an executable section of the mapped title: committed and readable.
        let code = unsafe { std::slice::from_raw_parts(start as *const u8, section.size as usize) };
        let mut i = 0;
        while i + 9 <= code.len() {
            if code[i] == 0xE8 && code[i + 5..i + 9] == [0x0F, 0x1F, 0x40, 0x00] {
                let rel = i32::from_le_bytes([code[i + 1], code[i + 2], code[i + 3], code[i + 4]]);
                let target = (start + i + 5).wrapping_add_signed(rel as isize);
                if let Some(index) = thunk_index(target) {
                    return Some((index, "from the program's TLS thunks"));
                }
            }
            i += 1;
        }
    }
    // No thunk: the index the OS wrote into the image (`AddressOfIndex`, a VA).
    let index_at = crate::game::peek_u64(base + tls_rva + 16)? as usize;
    Some((read_u32(index_at)?, "the title's own _tls_index"))
}

/// The index a TLS thunk at `at` adds, if the code there is one.
fn thunk_index(at: usize) -> Option<u32> {
    let mut t = [0u8; 18];
    if !crate::game::peek_bytes(at, &mut t) {
        return None;
    }
    // mov r64, gs:[0x58]
    if t[0] != 0x65 || t[1] & 0xFB != 0x48 || t[2] != 0x8B || t[3] & 0xC7 != 0x04 || t[4..9] != [0x25, 0x58, 0, 0, 0] {
        return None;
    }
    let r = (t[1] >> 2) & 1;
    let low = (t[3] >> 3) & 7;
    // lea r, [r + disp32]
    if t[9] != (0x48 | r << 2 | r) || t[10] != 0x8D || t[11] != (0x80 | low << 3 | low) {
        return None;
    }
    let at = if low == 4 { 13 } else { 12 };
    if low == 4 && t[12] != 0x24 {
        return None;
    }
    let disp = u32::from_le_bytes([t[at], t[at + 1], t[at + 2], t[at + 3]]);
    (disp % 8 == 0 && t[at + 4] == 0xC3).then_some(disp / 8)
}

// ---------------------------------------------------------------------------
// Hooks
// ---------------------------------------------------------------------------

/// An entry hooked: its thunk's slot (the routine it calls, 0 none).
struct Hooked {
    entry: usize,
    slot: &'static AtomicU64,
}

static HOOKS: Mutex<Vec<Hooked>> = Mutex::new(Vec::new());

/// The thunk: saves the volatile registers, the flags and xmm0-5, calls the routine in
/// `slot` (none: nothing) with the saved registers, restores everything, runs `replaced`
/// and jumps on to `resume`. The register save is jaxe-loader's `callhook` (GPL-3.0).
fn thunk(slot: usize, replaced: &[u8], resume: usize) -> Vec<u8> {
    let mut c = vec![0x9C, 0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53];
    c.extend([0x48, 0x81, 0xEC, 0x88, 0, 0, 0]); // sub rsp, 0x88
    for x in 0..6u8 {
        c.extend([0xF3, 0x0F, 0x7F, 0x44 | x << 3, 0x24, 0x20 + 0x10 * x]); // movdqu [rsp+..], xmmN
    }
    c.extend([0x48, 0x8D, 0x8C, 0x24, 0x88, 0, 0, 0]); // lea rcx, [rsp+0x88]: the saved registers
    c.extend([0x48, 0xB8]);
    c.extend((slot as u64).to_le_bytes()); // mov rax, slot
    c.extend([0x48, 0x8B, 0x00]); // mov rax, [rax]
    c.extend([0x48, 0x85, 0xC0]); // test rax, rax
    c.extend([0x74, 0x02]); // jz over the call
    c.extend([0xFF, 0xD0]); // call rax
    for x in 0..6u8 {
        c.extend([0xF3, 0x0F, 0x6F, 0x44 | x << 3, 0x24, 0x20 + 0x10 * x]); // movdqu xmmN, [rsp+..]
    }
    c.extend([0x48, 0x81, 0xC4, 0x88, 0, 0, 0]); // add rsp, 0x88
    c.extend([0x41, 0x5B, 0x41, 0x5A, 0x41, 0x59, 0x41, 0x58, 0x5A, 0x59, 0x58, 0x9D]);
    c.extend(replaced);
    c.extend([0xFF, 0x25, 0, 0, 0, 0]); // jmp [rip]
    c.extend((resume as u64).to_le_bytes());
    c
}

/// A fresh page within `rel32` reach of `near_to`.
fn page_near(near_to: usize) -> Result<*mut u8, String> {
    const GRANULE: usize = 0x1_0000;
    let around = near_to & !(GRANULE - 1);
    for k in 1..(1usize << 14) {
        for hint in [around.checked_sub(k * GRANULE), around.checked_add(k * GRANULE)] {
            let Some(hint) = hint else { continue };
            // SAFETY: a fresh allocation at a free address, or null.
            let p = unsafe { VirtualAlloc(hint as *const c_void, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
            if !p.is_null() {
                return Ok(p.cast());
            }
        }
    }
    Err("no free page near the title's code".into())
}

fn rel32(from_end: usize, to: usize) -> Result<[u8; 4], String> {
    i32::try_from(to as i64 - from_end as i64).map(i32::to_le_bytes).map_err(|_| "hook thunk out of rel32 reach".to_owned())
}

/// Hooks the function at `entry`, whose first bytes are `prologue` (whole, position
/// independent instructions, 5 to 8 bytes): a jump to a thunk that calls `before`.
///
/// # Safety
/// `entry` is the title's mapped code, starting with `prologue`, and no code jumps into
/// the middle of the prologue.
unsafe fn hook_entry(entry: usize, prologue: &[u8], before: Before) -> Result<(), String> {
    let mut hooks = HOOKS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = hooks.iter().find(|h| h.entry == entry) {
        h.slot.store(before as usize as u64, Ordering::Release);
        return Ok(());
    }
    if !(5..=8).contains(&prologue.len()) {
        return Err(format!("a prologue of {} bytes cannot be hooked here (5 to 8)", prologue.len()));
    }
    let mut found = [0u8; 8];
    if !crate::game::peek_bytes(entry, &mut found) {
        return Err(format!("the code at {entry:#x} cannot be read"));
    }
    if found[..prologue.len()] != *prologue {
        return Err(format!("bytes at {entry:#x} are {:02x?}, expected {prologue:02x?} (hooked by another mod?)", &found[..prologue.len()]));
    }
    if entry % 8 != 0 {
        return Err(format!("the entry {entry:#x} is not 8-byte aligned: it cannot be hooked while the game runs"));
    }
    let slot: &'static AtomicU64 = Box::leak(Box::new(AtomicU64::new(before as usize as u64)));
    let page = page_near(entry)?;
    let code = thunk(std::ptr::from_ref(slot) as usize, prologue, entry + prologue.len());
    // SAFETY: a fresh writable page of ours, 4096 bytes; the thunk is far smaller.
    unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len()) };
    let mut old = 0;
    // SAFETY: our page.
    if unsafe { VirtualProtect(page.cast(), 4096, PAGE_EXECUTE_READ, &mut old) } == 0 {
        return Err(format!("VirtualProtect(thunk) failed: {}", std::io::Error::last_os_error()));
    }
    // SAFETY: our page, made executable.
    unsafe { FlushInstructionCache(GetCurrentProcess(), page.cast(), code.len()) };

    // jmp thunk; nops to the end of the prologue; the rest of the 8 bytes unchanged.
    let mut new = found;
    new[0] = 0xE9;
    new[1..5].copy_from_slice(&rel32(entry + 5, page as usize)?);
    for b in &mut new[5..prologue.len()] {
        *b = 0x90;
    }
    // SAFETY: the title's code, made writable for the store and put back.
    unsafe {
        if VirtualProtect(entry as _, 8, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(format!("VirtualProtect(code) failed: {}", std::io::Error::last_os_error()));
        }
        let cell = &*(entry as *const AtomicU64);
        let swapped = cell.compare_exchange(u64::from_le_bytes(found), u64::from_le_bytes(new), Ordering::SeqCst, Ordering::SeqCst);
        VirtualProtect(entry as _, 8, old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), entry as _, 8);
        if swapped.is_err() {
            return Err(format!("the code at {entry:#x} changed while it was hooked"));
        }
    }
    hooks.push(Hooked { entry, slot });
    Ok(())
}

fn unhook(entry: usize) -> bool {
    let hooks = HOOKS.lock().unwrap_or_else(|e| e.into_inner());
    match hooks.iter().find(|h| h.entry == entry) {
        Some(h) => {
            h.slot.store(0, Ordering::Release);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// larp's thunk for `reg` and `index` (`larp-loader/src/tls.rs`).
    fn larp_thunk(reg: u8, index: u32) -> Vec<u8> {
        let (r, low) = (reg >> 3, reg & 7);
        let mut code = vec![0x65, 0x48 | r << 2, 0x8B, low << 3 | 4, 0x25, 0x58, 0, 0, 0];
        code.extend([0x48 | r << 2 | r, 0x8D, 0x80 | low << 3 | low]);
        if low == 4 {
            code.push(0x24);
        }
        code.extend((index * 8).to_le_bytes());
        code.push(0xC3);
        code.resize(32, 0xCC);
        code
    }

    #[test]
    fn the_index_is_read_out_of_each_register_s_thunk() {
        for reg in [0u8, 1, 3, 5, 8, 12, 15] {
            let code = larp_thunk(reg, 0x2A);
            assert_eq!(thunk_index(code.as_ptr() as usize), Some(0x2A), "reg {reg}");
        }
        let mut not = larp_thunk(0, 3);
        not[10] = 0x8B;
        assert_eq!(thunk_index(not.as_ptr() as usize), None);
    }

    static SEEN: AtomicU64 = AtomicU64::new(0);

    unsafe extern "C" fn record(regs: *mut crate::abi::regs::Regs) {
        // SAFETY: the thunk's saved registers.
        SEEN.store(unsafe { (*regs).rcx }, Ordering::SeqCst);
    }

    #[test]
    fn a_hooked_function_still_returns_its_value_and_the_routine_sees_its_argument() {
        // push rsi; push rdi; push rbx; sub rsp,0x30 | lea rax,[rcx+rdx] |
        // add rsp,0x30; pop rbx; pop rdi; pop rsi; ret
        let prologue = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30];
        let mut code = prologue.to_vec();
        code.extend([0x48, 0x8D, 0x04, 0x11, 0x48, 0x83, 0xC4, 0x30, 0x5B, 0x5F, 0x5E, 0xC3]);
        // SAFETY: a fresh page of ours.
        let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
        // SAFETY: as above.
        unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len()) };
        let f: extern "C" fn(u64, u64) -> u64 = unsafe { std::mem::transmute(page) };
        assert_eq!(f(2, 3), 5);
        // SAFETY: the function above.
        unsafe { hook_entry(page, &prologue, record) }.expect("hooked");
        assert_eq!(f(40, 2), 42);
        assert_eq!(SEEN.load(Ordering::SeqCst), 40);
        assert!(unhook(page));
        assert_eq!(f(1, 1), 2);
        assert_eq!(SEEN.load(Ordering::SeqCst), 40);
        // SAFETY: as above.
        unsafe { hook_entry(page, &prologue, record) }.expect("hooked again");
        assert_eq!(f(7, 1), 8);
        assert_eq!(SEEN.load(Ordering::SeqCst), 7);
    }
}
