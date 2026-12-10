//! The save editor's window: what the save holds and what can be changed,
//! as native controls. The changes themselves are made by
//! [`crate::save_editor`].

use std::ptr::{null, null_mut};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{SetWindowTheme, EM_SETLIMITTEXT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::save_editor::{Choices, Loaded};
use crate::wide;

const ID_SAVE: i32 = 203;
const ID_CANCEL: i32 = 204;
const ID_ALL: i32 = 205;
const ID_MONEY: i32 = 300;
const ID_MAX: i32 = 310;
const ID_ZERO: i32 = 320;
const ID_CHECK: i32 = 400;

const BG_RGB: u32 = 0x0b0c0f;
const FIELD_RGB: u32 = 0x12151d;
const INK_RGB: u32 = 0xeef1f6;
const SUB_RGB: u32 = 0x8a93a6;

fn colour(rgb: u32) -> COLORREF {
    (rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16
}

/// The options, in the order of their checkboxes.
#[derive(Clone, Copy)]
enum Opt {
    Ammo,
    Consumables,
    Guns,
    Health,
    Armour,
    Skills,
    Growth,
    Profile,
    Fog,
    Cheats,
}

const OPTS: [Opt; 10] =
    [Opt::Ammo, Opt::Consumables, Opt::Guns, Opt::Health, Opt::Armour, Opt::Skills, Opt::Growth, Opt::Profile, Opt::Fog, Opt::Cheats];

fn names(chars: &[String]) -> String {
    let n: Vec<&str> = chars
        .iter()
        .map(|k| match k.as_str() {
            "lucia" => "Lucia",
            "jason" => "Jason",
            other => other,
        })
        .collect();
    n.join(" and ")
}

/// The checkbox text and whether the save offers the option.
fn option(l: &Loaded, o: Opt) -> (String, bool) {
    match o {
        Opt::Ammo => (format!("Fill all ammo  ({} types not full)", l.ammo_low), l.ammo_low > 0),
        Opt::Consumables => {
            let n: usize = l.consumables.iter().map(|c| c.1).sum();
            (format!("Max pocket items: adrenaline, Zombix, cigarettes...  ({n} to fill)"), n > 0)
        }
        Opt::Guns => {
            let n: usize = l.guns.iter().map(|c| c.1).sum();
            let who: Vec<String> = l.guns.iter().map(|c| c.0.clone()).collect();
            let text = if n > 0 {
                format!("Every gun for {}  ({n} missing; bought guns go to the car's trunk)", names(&who))
            } else {
                "Every gun  (both characters have them all)".to_owned()
            };
            (text, n > 0)
        }
        Opt::Health => (
            format!("Full health  ({:.0} of {:.0})", l.health.0, l.health.1),
            l.health.1 > 0.0 && l.health.0 < l.health.1,
        ),
        Opt::Armour => (
            "Full armour on every vest  (put the vest on at a wardrobe in the game)".to_owned(),
            l.armour.1 > 0.0 && l.armour.0 < l.armour.1,
        ),
        Opt::Skills => (format!("Max skills and special ability meter  ({})", names(&l.player)), !l.player.is_empty()),
        Opt::Growth => {
            (format!("Max health, stamina and focus bars  ({})", names(&l.growth)), !l.growth.is_empty())
        }
        Opt::Profile => (
            "Professional criminal profile  (tested on Jason; Lucia's may stay as the story holds it)".to_owned(),
            !l.player.is_empty(),
        ),
        Opt::Fog => (format!("Clear the map fog  ({} regions still covered)", l.fog_missing), l.fog_missing > 0),
        Opt::Cheats => (
            format!("Unlock all cheat codes  ({} locked; using one turns off saving for that session)", l.cheats_left),
            l.cheats_left > 0,
        ),
    }
}

struct DialogState {
    values: Vec<(i64, i64)>,
    result: Option<Choices>,
    done: bool,
    error: Option<String>,
}

static DIALOG: Mutex<Option<DialogState>> = Mutex::new(None);

fn text_of(hwnd: HWND) -> String {
    let mut buf = vec![0u16; 64];
    // SAFETY: child control of our modal dialog.
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn set_text(hwnd: HWND, text: &str) {
    // SAFETY: child control of our modal dialog.
    unsafe { SetWindowTextW(hwnd, wide(text).as_ptr()) };
}

fn checked(hwnd: HWND, id: i32) -> bool {
    // SAFETY: BM_GETCHECK on our own checkbox.
    unsafe { SendMessageW(GetDlgItem(hwnd, id), BM_GETCHECK, 0, 0) == 1 }
}

/// Reads the controls into [`Choices`]; an error names a bad amount.
fn gather(hwnd: HWND) -> Result<Choices, String> {
    let values = DIALOG.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.values.clone()).unwrap_or_default();
    let mut c = Choices::default();
    for (i, &(value, max)) in values.iter().enumerate() {
        // SAFETY: our own child EDIT control.
        let raw = text_of(unsafe { GetDlgItem(hwnd, ID_MONEY + i as i32) });
        let digits: String = raw.chars().filter(|ch| !matches!(ch, ',' | '.' | ' ' | '$')).collect();
        let v: i64 = digits.parse().map_err(|_| format!("\"{raw}\" is not an amount of money."))?;
        if v > max {
            return Err(format!("{} is more than this account can hold ({}).", money(v), money(max)));
        }
        if v != value {
            c.money.push((i, v));
        }
    }
    for (k, o) in OPTS.iter().enumerate() {
        if !checked(hwnd, ID_CHECK + k as i32) {
            continue;
        }
        match o {
            Opt::Ammo => c.ammo = true,
            Opt::Consumables => c.consumables = true,
            Opt::Guns => c.guns = true,
            Opt::Health => c.health = true,
            Opt::Armour => c.armour = true,
            Opt::Skills => c.skills = true,
            Opt::Growth => c.growth = true,
            Opt::Profile => c.profile = true,
            Opt::Fog => c.fog = true,
            Opt::Cheats => c.cheats = true,
        }
    }
    Ok(c)
}

/// `1234567` as `$1,234,567`.
pub(super) fn money(v: i64) -> String {
    let s = v.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    format!("{}${out}", if v < 0 { "-" } else { "" })
}

fn finish(hwnd: HWND, result: Option<Choices>) {
    if let Some(state) = DIALOG.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        state.result = result;
        state.done = true;
    }
    // SAFETY: closes our modal window.
    unsafe { DestroyWindow(hwnd) };
}

fn submit(hwnd: HWND) {
    match gather(hwnd) {
        Ok(c) if c.is_empty() => {
            if let Some(s) = DIALOG.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                s.error = Some("Nothing picked: change an amount or tick an option.".into());
            }
            show_error(hwnd);
        }
        Ok(c) => finish(hwnd, Some(c)),
        Err(e) => {
            if let Some(s) = DIALOG.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                s.error = Some(e);
            }
            show_error(hwnd);
        }
    }
}

fn show_error(hwnd: HWND) {
    let e = DIALOG.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|s| s.error.take());
    if let Some(e) = e {
        // SAFETY: a message box owned by our dialog.
        unsafe { MessageBoxW(hwnd, wide(&e).as_ptr(), wide("Save editor").as_ptr(), MB_OK | MB_ICONWARNING) };
    }
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            static BG_BRUSH: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
            // SAFETY: GDI DC provided by Windows for painting our controls.
            unsafe {
                let sub = (1..=4).contains(&GetDlgCtrlID(l as HWND)) && msg == WM_CTLCOLORSTATIC;
                SetTextColor(w as HDC, colour(if sub { SUB_RGB } else { INK_RGB }));
                SetBkColor(w as HDC, colour(BG_RGB));
                *BG_BRUSH.get_or_init(|| CreateSolidBrush(colour(BG_RGB)) as usize) as LRESULT
            }
        }
        WM_CTLCOLOREDIT => {
            static EDIT_BRUSH: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
            // SAFETY: GDI DC provided by Windows for painting the EDIT control.
            unsafe {
                SetTextColor(w as HDC, colour(INK_RGB));
                SetBkColor(w as HDC, colour(FIELD_RGB));
                *EDIT_BRUSH.get_or_init(|| CreateSolidBrush(colour(FIELD_RGB)) as usize) as LRESULT
            }
        }
        WM_COMMAND => {
            let id = (w & 0xffff) as i32;
            if ((w >> 16) & 0xffff) as u32 != BN_CLICKED {
                return 0;
            }
            let values = DIALOG.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.values.clone()).unwrap_or_default();
            match id {
                ID_SAVE => submit(hwnd),
                ID_CANCEL => finish(hwnd, None),
                ID_ALL => {
                    for k in 0..OPTS.len() as i32 {
                        // SAFETY: our own checkboxes; disabled ones stay unticked.
                        unsafe {
                            let chk = GetDlgItem(hwnd, ID_CHECK + k);
                            if IsWindowEnabled(chk) != 0 {
                                SendMessageW(chk, BM_SETCHECK, 1, 0);
                            }
                        }
                    }
                    for (i, &(_, max)) in values.iter().enumerate() {
                        // SAFETY: our own child EDIT control.
                        set_text(unsafe { GetDlgItem(hwnd, ID_MONEY + i as i32) }, &max.to_string());
                    }
                }
                _ if (ID_MAX..ID_MAX + 10).contains(&id) => {
                    if let Some(&(_, max)) = values.get((id - ID_MAX) as usize) {
                        // SAFETY: our own child EDIT control.
                        set_text(unsafe { GetDlgItem(hwnd, ID_MONEY + id - ID_MAX) }, &max.to_string());
                    }
                }
                _ if (ID_ZERO..ID_ZERO + 10).contains(&id) => {
                    // SAFETY: our own child EDIT control.
                    set_text(unsafe { GetDlgItem(hwnd, ID_MONEY + id - ID_ZERO) }, "0");
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            finish(hwnd, None);
            0
        }
        // SAFETY: standard default window procedure.
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

/// Shows the editor for `l` (a save of `profile`); the changes picked, or
/// `None` when it is closed without saving.
pub(super) fn edit(parent: HWND, l: &Loaded, profile: &str) -> Option<Choices> {
    static REGISTERED: std::sync::Once = std::sync::Once::new();
    let class = wide("LarpSaveEditor");
    // SAFETY: standard Win32 class registration, child controls and modal loop.
    unsafe {
        let instance = GetModuleHandleW(null());
        REGISTERED.call_once(|| {
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(dlg_proc),
                hInstance: instance,
                hIcon: LoadImageW(
                    instance,
                    std::ptr::without_provenance(1),
                    IMAGE_ICON,
                    GetSystemMetrics(SM_CXICON),
                    GetSystemMetrics(SM_CYICON),
                    LR_DEFAULTCOLOR,
                ),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: CreateSolidBrush(colour(BG_RGB)),
                lpszClassName: class.as_ptr(),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        });

        *DIALOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(DialogState {
            values: l.money.iter().map(|m| (m.value, m.max)).collect(),
            result: None,
            done: false,
            error: None,
        });

        let w = 690;
        let rows = l.money.len() as i32;
        let h = 150 + rows * 36 + OPTS.len() as i32 * 28 + 120;
        let mut pr = RECT::default();
        GetWindowRect(parent, &mut pr);
        let x = pr.left + ((pr.right - pr.left) - w) / 2;
        let y = (pr.top + ((pr.bottom - pr.top) - h) / 2).max(0);

        EnableWindow(parent, 0);
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            class.as_ptr(),
            wide("Save editor").as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w,
            h,
            parent,
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            EnableWindow(parent, 1);
            *DIALOG.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return None;
        }

        let font = CreateFontW(-15, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        let font_bold = CreateFontW(-17, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        let add = |ex: u32, cls: &str, text: &str, style: u32, at: [i32; 4], id: i32, f| {
            let c = CreateWindowExW(
                ex,
                wide(cls).as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                at[0],
                at[1],
                at[2],
                at[3],
                hwnd,
                id as usize as _,
                instance,
                null(),
            );
            SendMessageW(c, WM_SETFONT, f as usize, 1);
            c
        };

        let pct = if l.title.is_empty() { String::new() } else { format!("\"{}\"  ", l.title) };
        add(0, "STATIC", &format!("{pct}{}", l.slot), 0, [20, 14, w - 56, 24], 5, font_bold);
        add(
            0,
            "STATIC",
            &format!(
                "Profile \"{}\". Saving zips the profile into backups\\saves first, then writes the edited save as its newest version.",
                crate::profiles::display_name(profile)
            ),
            0,
            [20, 40, w - 56, 38],
            1,
            font,
        );

        let mut y = 88;
        add(0, "STATIC", "MONEY", 0, [20, y, 200, 20], 2, font);
        y += 24;
        if l.money.is_empty() {
            add(0, "STATIC", "This save has no money account the editor can change.", 0, [20, y, w - 56, 22], 3, font);
            y += 30;
        }
        for (i, m) in l.money.iter().enumerate() {
            let i = i as i32;
            add(0, "STATIC", &format!("{}  (max {})", m.label(), money(m.max)), 0, [20, y + 5, 270, 22], ID_MONEY + 20 + i, font);
            let e = add(
                WS_EX_CLIENTEDGE,
                "EDIT",
                &m.value.to_string(),
                WS_TABSTOP | ES_AUTOHSCROLL as u32 | ES_NUMBER as u32,
                [296, y, 150, 28],
                ID_MONEY + i,
                font,
            );
            SendMessageW(e, EM_SETLIMITTEXT, 12, 0);
            add(0, "BUTTON", "Max", WS_TABSTOP, [456, y, 64, 28], ID_MAX + i, font);
            add(0, "BUTTON", "Zero", WS_TABSTOP, [528, y, 64, 28], ID_ZERO + i, font);
            y += 36;
        }

        y += 6;
        add(0, "STATIC", "PLAYER AND WORLD", 0, [20, y, 300, 20], 4, font);
        y += 24;
        for (k, o) in OPTS.iter().enumerate() {
            let (text, on) = option(l, *o);
            let style = WS_TABSTOP | BS_AUTOCHECKBOX as u32 | if on { 0 } else { WS_DISABLED };
            let chk = add(0, "BUTTON", &text, style, [20, y, w - 56, 26], ID_CHECK + k as i32, font);
            // Unthemed, so the dark colours apply to its text.
            SetWindowTheme(chk, wide("").as_ptr(), wide("").as_ptr());
            y += 28;
        }

        y += 14;
        add(0, "BUTTON", "Max everything", WS_TABSTOP, [20, y, 150, 32], ID_ALL, font);
        add(0, "BUTTON", "Save into profile", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, [w - 330, y, 170, 32], ID_SAVE, font);
        add(0, "BUTTON", "Cancel", WS_TABSTOP, [w - 150, y, 110, 32], ID_CANCEL, font);

        let mut msg = MSG::default();
        while !DIALOG.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_none_or(|s| s.done) {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                break;
            }
            if msg.message == WM_KEYDOWN && msg.wParam == usize::from(VK_ESCAPE) {
                finish(hwnd, None);
                continue;
            }
            if IsDialogMessageW(hwnd, &msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        DeleteObject(font);
        DeleteObject(font_bold);
        EnableWindow(parent, 1);
        SetForegroundWindow(parent);
        DIALOG.lock().unwrap_or_else(|e| e.into_inner()).take().and_then(|s| s.result)
    }
}
