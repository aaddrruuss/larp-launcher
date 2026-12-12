//! The launcher's window, drawn by us (GDI+ for artwork, matte panels,
//! dropdown popups and vector shapes; GDI for ClearType text). Ported from
//! ReVIctory's launcher (its Tactical Slate look and layout) to larp's
//! options: Play hub, Settings (Display, Upscaling, Engine, Game & Cache and
//! an Advanced page with every key of larp's settings.ini), and Save Profiles.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use anyhow::Result;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::EM_SETCUEBANNER;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OPENFILENAMEW,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_SYSTEM_AWARE, GetDpiForSystem, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, ReleaseCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::Shell::{SHCreateMemStream, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::choices::{
    BONUSES, CAPS, CONTROL_MODES, Choices, DISPLAY_MODES, KEY_FG, KEY_FG_BY, KEY_MODE, KEY_RESOLUTION, KEY_SHARPEN,
    KEY_TEXTURES, KEY_UPSCALER, OUTPUT_RESOLUTIONS, PROMPT_STYLES, RT_KEYS, RT_PRESETS, SAFE_WAIT_MS, STREAM_BUDGETS,
    ONLINE_KEYS, ONLINE_MODES, THREAD_PROFILES, TIERS, extra, is_non_16_9, primary_monitor_size,
};
use crate::gpu::{AdapterInfo, GpuVendor};
use crate::ini::IniKey;
use crate::pagefile::{self, PagefileHealth, PagefileInfo};
use crate::profile_dialog;
use crate::profiles::{self, ProfileInfo};
use crate::{
    BUSY, CANCELLED_CODE, CacheHealth, Job, Progress, TITLE, cancel, detected_gpus, fmt_bytes, fmt_num, home, keep,
    kept, load_save_profiles, probe_cache, selected_gpu, start, wide,
};

/// A job is over: its exit code, and what it was.
pub(crate) const DONE: u32 = WM_APP + 1;
/// Background cache-clearing finished.
const CACHE_CLEAR_DONE: u32 = WM_APP + 4;
static CACHE_CLEAR_RESULT: Mutex<Option<CacheClearReport>> = Mutex::new(None);
/// Background `larp zip-logs` finished.
const ZIP_DONE: u32 = WM_APP + 5;
static ZIP_RESULT: Mutex<Option<Result<String, String>>> = Mutex::new(None);
/// APPLY BONUS SUPPORT: a step (its text in BONUS_STEP_TEXT), then the end.
const BONUS_STEP: u32 = WM_APP + 6;
const BONUS_DONE: u32 = WM_APP + 7;
static BONUS_STEP_TEXT: Mutex<String> = Mutex::new(String::new());
static BONUS_RESULT: Mutex<Option<Result<String, String>>> = Mutex::new(None);

/// larp's AMD branch, opened in the browser by its button (no network
/// access from the launcher itself).
const LARP_PAGE: &str = "https://github.com/gamingwithhomie/larp/commits/amd-test";

struct CacheClearReport {
    freed_bytes: u64,
    failed: Vec<&'static str>,
}
const MOUSE_LEAVE: u32 = 0x2a3;
const EXE: i32 = 100;
const EXTRA: i32 = 101;
/// The Online page's fields.
const ONLINE_NAME: i32 = 102;
const ONLINE_PEER: i32 = 103;
const ONLINE_PORT: i32 = 104;

const WIDTH: i32 = 1152;
const HEIGHT: i32 = 648;
const TOP_H: i32 = 46;
const DOCK_Y: i32 = 572;
const DOCK_H: i32 = HEIGHT - DOCK_Y;

// Embedded waterfront background.
const BACKGROUND_BYTES: &[u8] = include_bytes!("../assets/background.jpg");

// Tactical Slate palette. 0xRRGGBB for GDI text; 0xAARRGGBB for GDI+ fills.
const NIGHT_RGB: u32 = 0x0b0c0f;
const STAGE_RGB: u32 = 0x0e1014;
const FIELD_RGB: u32 = 0x101319;
const INK: u32 = 0xeef1f6;
const SUBTEXT: u32 = 0xaeb7c6;
const DIM: u32 = 0x7c8696;
const FAINT: u32 = 0x5c6475;
const INK_DARK: u32 = 0x0b0c0f;

const ACCENT: u32 = 0xf0b23a;
const ACCENT_HOT: u32 = 0xf7c35c;
const GOOD: u32 = 0x4bc27b;
const AMBER: u32 = 0xf0b23a;
const CLOSE_HOT: u32 = 0xb8323c;
const DANGER_FG: u32 = 0xe05b66;
const AMD_RED: u32 = 0xe35461;
const NVIDIA_GREEN: u32 = 0x5cc96e;
const INTEL_BLUE: u32 = 0x5ca8f0;

const TOP_BAR_ARGB: u32 = 0xff0b0c0f;
const DOCK_BAR_ARGB: u32 = 0xff0b0c0f;
const STAGE_BG_ARGB: u32 = 0xff0e1014;
const SIDEBAR_BG_ARGB: u32 = 0xff0b0c0f;
const PANEL_BG_ARGB: u32 = 0xff13161d;
const PANEL_HOVER_ARGB: u32 = 0xff191d27;
const INPUT_BG_ARGB: u32 = 0xff101319;
const DROPDOWN_BG_ARGB: u32 = 0xf8101319;
const HAIRLINE_ARGB: u32 = 0xff22252d;
const HAIRLINE_SOFT_ARGB: u32 = 0xff1b1e26;
const BORDER_CRISP_ARGB: u32 = 0xff2e3442;
const BORDER_HOT_ARGB: u32 = 0xff4c5569;

// Profiles list geometry inside Tab::Profiles.
const PROF_LIST_X: i32 = 76;
const PROF_LIST_Y: i32 = 128;
const PROF_LIST_W: i32 = 1000;
const PROF_ROW_H: i32 = 56;
const PROF_ROW_GAP: i32 = 6;
const PROF_VISIBLE_ROWS: usize = 5;

// Advanced (settings.ini) list geometry.
const ADV_X: i32 = 260;
const ADV_Y: i32 = 104;
const ADV_W: i32 = 856;
const ADV_ROW_H: i32 = 34;
const ADV_ROWS: usize = 12;

// Dropdown popup layout constants.
const DROP_ITEM_H: i32 = 30;
const DROP_MAX_VISIBLE: usize = 8;
const DROP_PAD: i32 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Play,
    Settings,
    Profiles,
    Mods,
    Online,
}

impl Tab {
    const ALL: [Tab; 5] = [Tab::Play, Tab::Settings, Tab::Profiles, Tab::Mods, Tab::Online];

    fn prev(self) -> Tab {
        let i = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL[(i + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    fn next(self) -> Tab {
        let i = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SettingsSub {
    Display,
    Upscaling,
    Engine,
    Game,
    Advanced,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scope {
    Global,
    /// Bottom launch dock shared by Settings and Profiles.
    Dock,
    Tab(Tab),
    Settings(SettingsSub),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    // Top bar & window controls
    TabPlay,
    TabSettings,
    TabProfiles,
    TabMods,
    TabOnline,
    GpuSelect,
    Minimize,
    Close,
    // Play hub
    HomeProfileManage,
    HomeProfile,
    HomeDisplayCard,
    HomeHealthCard,
    HomeStatusArea,
    HomePlay,
    // Shared Settings/Profiles bottom command bar
    DockStatusArea,
    DockPlay,
    // Settings left sub-navigation
    SubDisplay,
    SubUpscaling,
    SubEngine,
    SubGame,
    SubAdvanced,
    // Settings -> Display & Output
    Resolution,
    Hdr,
    Cap,
    DisplayMode,
    Console,
    Tune,
    // Settings -> Upscaling & Quality
    Fsr,
    FsrVersion,
    Sharpen,
    Framegen,
    FramegenVersion,
    RayTracing,
    Quality,
    Textures,
    // Settings -> Engine & Memory
    PresetFast,
    Safe,
    Defaults,
    Threads,
    Budget,
    AdvancedToggle,
    PipelineWait,
    TwoQueues,
    Mods,
    HeapTables,
    Log,
    ToolsLogs,
    ToolsPagefile,
    ZipLogs,
    OpenCache,
    // Settings -> Game & Cache
    Browse,
    SkipIntro,
    Prepare,
    Prompts,
    PerfOverlay,
    Controls,
    DsTriggers,
    Bonus,
    BonusApply,
    EditIni,
    Warm,
    EditControls,
    ClearCaches,
    LarpPage,
    OpenData,
    // Settings -> Advanced: one of the settings.ini rows (not a widget).
    AdvRow,
    // Profiles tab
    ProfileNew,
    ProfileDuplicate,
    ProfileRename,
    ProfileFolder,
    ProfileImportPs5,
    ProfileSaveGarage,
    ProfileEditSave,
    ProfileReplay,
    ProfileDelete,
    // Mods tab
    ModAdd,
    ModFolder,
    ModRefresh,
    ModUp,
    ModDown,
    ModToggle,
    ModConfig,
    ModRemove,
    // Kerosene (local build, not in git)
    Kerosene,
    KeroseneKey,
    // Online tab
    OnlineMode,
    OnlineKey,
    OnlineCopy,
    OnlineLog,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Tab,
    SubTab,
    GpuPill,
    WinBtn,
    HomeCard,
    HomeCardLink,
    /// Compact inline dropdown button (Play telemetry strip).
    CompactDropdown,
    /// Settings row: label (+ description) left, flat dropdown right.
    Dropdown,
    /// Settings row: label (+ description) left, `OFF | ON` toggle right.
    Switch,
    Button,
    BottomLink,
}

struct Widget {
    what: What,
    scope: Scope,
    kind: Kind,
    label: &'static str,
    help: &'static str,
    at: [i32; 4],
}

const fn disp_row(what: What, kind: Kind, label: &'static str, y: i32, help: &'static str) -> Widget {
    Widget { what, scope: Scope::Settings(SettingsSub::Display), kind, label, help, at: [260, y, 856, 56] }
}

const fn upsc_row(what: What, kind: Kind, label: &'static str, y: i32, help: &'static str) -> Widget {
    Widget { what, scope: Scope::Settings(SettingsSub::Upscaling), kind, label, help, at: [260, y, 856, 52] }
}

const fn eng_left(what: What, kind: Kind, label: &'static str, y: i32, h: i32, help: &'static str) -> Widget {
    Widget { what, scope: Scope::Settings(SettingsSub::Engine), kind, label, help, at: [260, y, 416, h] }
}

const fn game_cell(what: What, kind: Kind, label: &'static str, x: i32, y: i32, help: &'static str) -> Widget {
    Widget { what, scope: Scope::Settings(SettingsSub::Game), kind, label, help, at: [x, y, 418, 40] }
}

const fn button(what: What, scope: Scope, label: &'static str, at: [i32; 4], help: &'static str) -> Widget {
    Widget { what, scope, kind: Kind::Button, label, help, at }
}

const ENG: Scope = Scope::Settings(SettingsSub::Engine);
const GAME: Scope = Scope::Settings(SettingsSub::Game);

const WIDGETS: &[Widget] = &[
    // --- Global top bar ---
    Widget { what: What::TabPlay, scope: Scope::Global, kind: Kind::Tab, label: "PLAY", help: "Launch hub: save profile, display summary, cache state and LAUNCH.", at: [192, 0, 114, 46] },
    Widget { what: What::TabSettings, scope: Scope::Global, kind: Kind::Tab, label: "SETTINGS", help: "Display, upscaling, engine switches, game options, caches and every settings.ini key.", at: [306, 0, 124, 46] },
    Widget { what: What::TabProfiles, scope: Scope::Global, kind: Kind::Tab, label: "PROFILES", help: "Separate save folders for separate playthroughs (swapped into data\\7952987A\\saves).", at: [430, 0, 124, 46] },
    Widget { what: What::TabMods, scope: Scope::Global, kind: Kind::Tab, label: "MODS", help: "The mods larp loads from mods\\: turn them on or off, set their load order, add or remove them.", at: [554, 0, 104, 46] },
    Widget { what: What::TabOnline, scope: Scope::Global, kind: Kind::Tab, label: "ONLINE", help: "Play together: host a game or join a friend's. The other player only needs this launcher (any larp build), not the same one.", at: [658, 0, 118, 46] },
    Widget { what: What::GpuSelect, scope: Scope::Global, kind: Kind::GpuPill, label: "GPU", help: "Detected graphics card (vendor defaults follow it; click to switch on multi-GPU PCs).", at: [794, 0, 270, 46] },
    Widget { what: What::Minimize, scope: Scope::Global, kind: Kind::WinBtn, label: "\u{2014}", help: "Minimize launcher.", at: [1064, 0, 44, 46] },
    Widget { what: What::Close, scope: Scope::Global, kind: Kind::WinBtn, label: "\u{2715}", help: "Save settings and close launcher.", at: [1108, 0, 44, 46] },
    // --- Play tab ---
    Widget { what: What::HomeProfileManage, scope: Scope::Tab(Tab::Play), kind: Kind::HomeCardLink, label: "Save profile", help: "Click to open the Save Profiles manager.", at: [0, 478, 336, 36] },
    Widget { what: What::HomeProfile, scope: Scope::Tab(Tab::Play), kind: Kind::CompactDropdown, label: "Save profile", help: "Switch the save profile larp will find in data\\7952987A\\saves.", at: [22, 518, 292, 34] },
    Widget { what: What::HomeDisplayCard, scope: Scope::Tab(Tab::Play), kind: Kind::HomeCard, label: "Display & Upscaling", help: "Click to set resolution, frame rate, upscaler, frame generation and ray-traced shadows.", at: [336, 478, 346, 94] },
    Widget { what: What::HomeHealthCard, scope: Scope::Tab(Tab::Play), kind: Kind::HomeCard, label: "Shader & Pipeline Cache", help: "Click to inspect the shader and pipeline cache, the game executable, or pagefile setup.", at: [682, 478, 280, 94] },
    Widget { what: What::HomeStatusArea, scope: Scope::Tab(Tab::Play), kind: Kind::BottomLink, label: "System status", help: "Click to open Game & Cache or fix a pending setup alert.", at: [24, 578, 850, 64] },
    button(What::HomePlay, Scope::Tab(Tab::Play), "LAUNCH", [896, 587, 228, 46], "Starts larp with these settings (Enter). Everything stays in this folder."),
    // --- Shared bottom command bar ---
    Widget { what: What::DockStatusArea, scope: Scope::Dock, kind: Kind::BottomLink, label: "System status", help: "Click to open Game & Cache or locate the game executable.", at: [24, 578, 850, 64] },
    button(What::DockPlay, Scope::Dock, "LAUNCH", [896, 587, 228, 46], "Starts larp with these settings (Enter)."),
    // --- Settings navigation rail ---
    Widget { what: What::SubDisplay, scope: Scope::Tab(Tab::Settings), kind: Kind::SubTab, label: "Display & Output", help: "Output resolution, HDR10, frame rate, display mode and console target.", at: [0, 86, 226, 40] },
    Widget { what: What::SubUpscaling, scope: Scope::Tab(Tab::Settings), kind: Kind::SubTab, label: "Upscaling & Quality", help: "Upscaler tier and engine, sharpening, frame generation, ray-traced shadows and texture detail.", at: [0, 126, 226, 40] },
    Widget { what: What::SubEngine, scope: Scope::Tab(Tab::Settings), kind: Kind::SubTab, label: "Engine & Memory", help: "Presets, compile threads, stream budget, renderer switches, logs, pagefile and overrides.", at: [0, 166, 226, 40] },
    Widget { what: What::SubGame, scope: Scope::Tab(Tab::Settings), kind: Kind::SubTab, label: "Game & Cache", help: "Game executable, startup and input options, pipeline preload and caches.", at: [0, 206, 226, 40] },
    Widget { what: What::SubAdvanced, scope: Scope::Tab(Tab::Settings), kind: Kind::SubTab, label: "Advanced (.ini)", help: "Every key of larp's settings.ini (what the F10 menu writes), with its allowed values.", at: [0, 246, 226, 40] },
    // --- Settings -> Display & Output ---
    disp_row(What::Resolution, Kind::Dropdown, "Output resolution", 106, "The size larp makes the game's window, back buffers and output targets (settings.ini resolution). Takes effect at the next start. The render size is a part of it while an upscaler runs."),
    disp_row(What::Hdr, Kind::Switch, "HDR10 output", 164, "Native HDR10 (PQ, Rec.2020) when Windows HDR is on (LARP_HDR=1). Peak and paper-white nits can be set in the overrides (LARP_HDR_MAX_NITS, LARP_HDR_PAPER_WHITE)."),
    disp_row(What::Cap, Kind::Dropdown, "Frame rate", 222, "Frames a second the game aims for: 30, 40, 60 or Unlimited (options.ini frame_rate and LARP_FRAME_RATE; Unlimited is larp's top cap, 1000). The game's own is 30; wins over the F10 menu's. Above 60 the game's clock steps faster than it was made for: if physics or animations look wrong, go back to 60."),
    disp_row(What::DisplayMode, Kind::Dropdown, "Display mode", 280, "Window, borderless fullscreen or exclusive fullscreen at start (LARP_DISPLAY_MODE). Alt+Enter switches in game."),
    disp_row(What::Console, Kind::Dropdown, "Console target", 338, "The console the game believes it runs on (--console): Series X renders more, Series S less (and looks worse)."),
    button(What::Tune, Scope::Settings(SettingsSub::Display), "TUNE FOR THE FRAME RATE (BENCHMARK)", [260, 400, 856, 36], "Finds the most world detail that holds the Frame rate above (30, 40 or 60; Unlimited aims for 60) on this PC: the game starts and closes by itself up to 6 times (about 4 minutes each), presses through to your active profile's newest save and turns the camera, uncapped. It lowers draw distance, grass, small objects, then sun shadows and reflections; resolution, upscaler and frame generation stay as you set them. Your saves are copied first and put back after. Close the game first."),
    // --- Settings -> Upscaling & Quality ---
    upsc_row(What::Fsr, Kind::Dropdown, "Upscaler tier", 104, "Render size while the upscaler runs (settings.ini upscaler_mode), or the game's own upscaler (two thirds of the output). Lower tiers ease the card."),
    upsc_row(What::FsrVersion, Kind::Dropdown, "Upscaler engine", 158, "AMD FSR 4, FSR 3.1 (LARP_FSR_VERSION=3: RDNA 3 has no FP8, FSR 4 costs it 2-3 ms a frame), DittoSR when installed, or NVIDIA DLSS on NVIDIA cards."),
    upsc_row(What::Sharpen, Kind::Dropdown, "Sharpening", 212, "Sharpening of the upscaled picture (FSR's own, or NVIDIA Image Scaling under DLSS). FSR 3.1 looks softer than FSR 4: 0.5 or more helps edges."),
    upsc_row(What::Framegen, Kind::Switch, "Frame generation", 266, "Generated frames between the game's (settings.ini frame_generation). Needs an upscaler. Leave off when Lossless Scaling makes the frames."),
    upsc_row(What::FramegenVersion, Kind::Dropdown, "Generated by", 320, "AMD FSR (2x), larp's own MVFG (any card, 2x to 4x), DittoSR, or NVIDIA DLSS frame generation."),
    upsc_row(What::RayTracing, Kind::Dropdown, "Ray-traced shadows", 374, "larp always ray-traces when the card has DXR 1.1; these set its four rt_* shadow keys. Low turns the LOD-light and dynamic ones off for a cheaper frame."),
    upsc_row(What::Quality, Kind::Dropdown, "Graphics quality", 482, "Sets every graphics-detail key of settings.ini at once: shadows, lighting, volumetrics, reflections, water, vegetation, ray-traced shadows, draw distance. Never the resolution, upscaler, sharpening, frame rate or frame generation. Game default puts them all back to the game's own. Fine-tune single keys on the Advanced page."),
    upsc_row(What::Textures, Kind::Dropdown, "Texture detail", 428, "Streamed textures one or two levels coarser than the game asks for: about three quarters less card memory per level. For cards whose memory fills (F9 panel, VRAM row)."),
    // --- Settings -> Engine & Memory (left column) ---
    button(What::PresetFast, ENG, "RECOMMENDED", [260, 112, 140, 34], "larp's defaults: two GPU queues, fast heap tables, mods loaded, no pipeline wait."),
    button(What::Safe, ENG, "SAFE MODE", [408, 112, 126, 34], "One GPU queue, no mods, no fast heap tables, an 8 ms pipeline wait: the first thing to try when something breaks."),
    button(What::Defaults, ENG, "DEFAULTS", [542, 112, 134, 34], "Restores everything to what suits your card (keeps the game path and save profile)."),
    eng_left(What::Threads, Kind::Dropdown, "Compile threads", 158, 48, "Worker threads making shaders and pipelines in the background (LARP_PRELOAD_THREADS). Auto takes 75% of the cores."),
    eng_left(What::Budget, Kind::Dropdown, "Stream budget", 210, 48, "The game's budget for streamed textures and geometry (--stream-budget, options.ini). Lower only, for a card whose memory fills: the game drops texture detail to fit."),
    button(What::AdvancedToggle, ENG, "Individual renderer switches", [260, 270, 416, 34], "Show or hide larp's individual renderer switches."),
    eng_left(What::PipelineWait, Kind::Switch, "Pipeline wait budget (8 ms)", 312, 42, "Waits up to 8 ms a frame for pipelines still being made, so fewer objects are missing for a frame (LARP_PIPELINE_WAIT_MS). Off by default."),
    eng_left(What::TwoQueues, Kind::Switch, "Two GPU queues", 356, 42, "Copies and compute on their own queue. Off: everything on one queue (LARP_ONE_QUEUE=1), for faults."),
    eng_left(What::Mods, Kind::Switch, "Load mods folder", 400, 42, "Loads .dll/.asi files from mods\\. Off: LARP_NO_MODS=1."),
    eng_left(What::HeapTables, Kind::Switch, "Fast heap tables", 444, 42, "larp's fast path for descriptor heap lookups. Off: LARP_FAST_HEAP_TABLES=0."),
    // --- Settings -> Engine & Memory (right column) ---
    Widget { what: What::Log, scope: ENG, kind: Kind::Switch, label: "Keep a log per run", help: "Writes logs\\play-<time>.log for each run instead of one play.log written anew.", at: [700, 112, 416, 48] },
    button(What::ToolsLogs, ENG, "OPEN LOGS FOLDER", [700, 172, 202, 34], "Opens logs\\ beside this launcher."),
    button(What::ToolsPagefile, ENG, "PAGEFILE SETUP", [914, 172, 202, 34], "Checks your Windows pagefile (32 GB+ recommended against streaming stutter and out-of-memory crashes) and helps set it."),
    button(What::ZipLogs, ENG, "ZIP LOGS (BUG REPORT)", [700, 410, 202, 34], "Runs larp zip-logs: the latest logs and settings in one .zip in logs\\, with your Windows user name taken out."),
    button(What::OpenCache, ENG, "OPEN CACHE FOLDER", [914, 410, 202, 34], "Opens cache\\ (shaders, pipelines, images, DirectStorage)."),
    // --- Settings -> Game & Cache ---
    button(What::Browse, GAME, "BROWSE", [1004, 116, 112, 38], "Locate game_scarlett_master.exe. Its folder is written to game-dir.txt (as configure.cmd does)."),
    game_cell(What::SkipIntro, Kind::Switch, "Skip starting intro", 260, 160, "Skips the intro movie and logos at start (-skipToIIS and LARP_SKIP_INTRO=1). Later movies still play."),
    game_cell(What::Prepare, Kind::Switch, "Auto-preload before playing", 698, 160, "Runs a pipeline preload before each start: larp makes every pipeline earlier runs listed, then the game starts with no menu hold."),
    game_cell(What::Prompts, Kind::Dropdown, "Button prompts", 260, 202, "Button icons in game (LARP_PROMPTS): by controller, Xbox, PlayStation, or keyboard key caps."),
    game_cell(What::PerfOverlay, Kind::Switch, "Performance overlay", 698, 202, "larp's frame-time overlay from the start (LARP_PERF_OVERLAY=1). F9 shows the panel any time."),
    game_cell(What::Controls, Kind::Dropdown, "Controls", 260, 244, "LARP_CONTROLS: mouse & keyboard until a pad is used, mouse & keyboard only, or pad only (no raw mouse capture)."),
    game_cell(What::DsTriggers, Kind::Switch, "DualSense adaptive triggers", 698, 244, "Adaptive triggers on a DualSense over USB or Bluetooth (LARP_DS_TRIGGERS)."),
    game_cell(What::Bonus, Kind::Dropdown, "Bonus add-ons", 260, 286, "Add-ons the game sees as owned (LARP_OWNED): the Ultimate Edition Upgrade and/or the Vice City Pack. Needs a larp.exe with bonus support (APPLY BONUS SUPPORT)."),
    button(What::BonusApply, GAME, "APPLY BONUS SUPPORT", [698, 286, 418, 40], "Downloads larp's source of this build (BUILD.txt) from GitHub, adds bonus support and rebuilds bin\\larp.exe; the build log goes to logs\\bonus-build.log (the old one is kept as larp.exe.original). Needs internet, Git, Rust and the VS C++ Build Tools. Not needed when the readout says SUPPORTED."),
    button(What::EditIni, GAME, "EDIT SETTINGS.INI", [260, 452, 274, 40], "Opens larp's settings.ini for the game (the F10 menu's options with their comments)."),
    button(What::Warm, GAME, "PRELOAD PIPELINES", [551, 452, 274, 40], "A preload run (LARP_PRELOAD=1): the game window opens, larp makes every pipeline earlier runs listed, saves them and closes. The next start's menu hold is short."),
    button(What::EditControls, GAME, "EDIT CONTROLS.INI", [842, 452, 274, 40], "Opens controls.ini (mouse sensitivity, inversion, key binds); made from controls.example.ini when missing."),
    button(What::ClearCaches, GAME, "CLEAR CACHES", [260, 500, 274, 40], "Deletes shaders, pipelines, cached images and DirectStorage data. Saves and settings stay; the next start makes them again (slow)."),
    button(What::LarpPage, GAME, "LARP UPDATES (WEB)", [551, 500, 274, 40], "Opens larp's amd-test commits on GitHub in your browser. The launcher itself never goes online."),
    button(What::OpenData, GAME, "OPEN DATA FOLDER", [842, 500, 274, 40], "Opens data\\ (saves, settings.ini, the game's own settings)."),
    // --- Profiles tab ---
    button(What::ProfileSaveGarage, Scope::Tab(Tab::Profiles), "SAVE GARAGE", [484, 68, 116, 34], "Save Garage (NotHGM, GPL-3.0): downloads and decrypts your saves from a PS5 on your home network."),
    button(What::ProfileImportPs5, Scope::Tab(Tab::Profiles), "IMPORT PS5", [606, 68, 110, 34], "New profile from PS5 saves: Save Garage exports (several zips at once) or a decrypted PS5 save zip."),
    button(What::ProfileEditSave, Scope::Tab(Tab::Profiles), "EDIT SAVE", [722, 68, 110, 34], "Edit a save of the selected profile: money, ammo, guns, health, armour, skills, map fog, cheats."),
    button(What::ProfileReplay, Scope::Tab(Tab::Profiles), "REPLAY", [838, 68, 110, 34], "Play a story mission again: pick it and a new profile starts there. Other profiles stay as they are."),
    button(What::ProfileNew, Scope::Tab(Tab::Profiles), "+ NEW", [960, 68, 116, 34], "Creates a new save profile (empty for a fresh game, or copied from the active one)."),
    button(What::ProfileDuplicate, Scope::Tab(Tab::Profiles), "DUPLICATE", [564, 493, 116, 36], "Copies the active profile's saves into a new profile."),
    button(What::ProfileRename, Scope::Tab(Tab::Profiles), "RENAME", [688, 493, 110, 36], "Renames the selected custom save profile. The Default profile is protected."),
    button(What::ProfileFolder, Scope::Tab(Tab::Profiles), "OPEN FOLDER", [806, 493, 134, 36], "Opens the active save profile's folder."),
    button(What::ProfileDelete, Scope::Tab(Tab::Profiles), "DELETE", [948, 493, 112, 36], "Permanently deletes the selected custom save profile. The Default profile is protected."),
    // --- Mods tab ---
    button(What::ModRefresh, Scope::Tab(Tab::Mods), "REFRESH", [664, 68, 124, 34], "Reads mods\\ again (after adding or changing files by hand)."),
    button(What::ModFolder, Scope::Tab(Tab::Mods), "OPEN FOLDER", [796, 68, 132, 34], "Opens mods\\ (disabled mods wait in mods\\disabled\\)."),
    button(What::ModAdd, Scope::Tab(Tab::Mods), "+ ADD MOD", [936, 68, 140, 34], "Copies a .dll or .asi mod (and its files of the same name, such as its .ini) into mods\\."),
    button(What::ModUp, Scope::Tab(Tab::Mods), "MOVE UP", [520, 493, 104, 36], "Loads the selected mod earlier. larp loads mods in name order: the enabled ones are numbered 01-, 02-, ..."),
    button(What::ModDown, Scope::Tab(Tab::Mods), "MOVE DOWN", [632, 493, 116, 36], "Loads the selected mod later."),
    button(What::ModToggle, Scope::Tab(Tab::Mods), "ON / OFF", [756, 493, 96, 36], "Turns the selected mod on or off (off: moved to mods\\disabled\\, which larp does not load)."),
    button(What::ModConfig, Scope::Tab(Tab::Mods), "SETTINGS", [860, 493, 100, 36], "Opens the selected mod's settings file (its .ini / .json / .txt; the TV mod: its channels)."),
    button(What::ModRemove, Scope::Tab(Tab::Mods), "REMOVE", [968, 493, 96, 36], "Sends the selected mod and its files to the Recycle Bin."),
    // Kerosene (local build, not in git)
    Widget { what: What::Kerosene, scope: Scope::Tab(Tab::Mods), kind: Kind::Switch, label: "Kerosene mod menu", help: "Kerosene, the story-mode menu (built here from ACDevkit/Kerosene and ACDevkit/vicehook). On: ViceHook.dll and Kerosene.asi go into mods\\, its data into mods\\Kerosene\\. Off: the two files come out; your Kerosene settings, outfits and bookmarks stay. Needs Load mods folder on. On a pad: RB + d-pad left.", at: [76, 392, 488, 48] },
    Widget { what: What::KeroseneKey, scope: Scope::Tab(Tab::Mods), kind: Kind::Dropdown, label: "Kerosene menu key", help: "The key that opens and closes Kerosene's menu (menu_key in mods\\Kerosene\\settings.ini). larp keeps F2 and F5 to F10, so they are not offered. Also changeable in game: Settings > Hotkeys.", at: [588, 392, 488, 48] },
    // --- Online tab ---
    Widget { what: What::OnlineMode, scope: Scope::Tab(Tab::Online), kind: Kind::Dropdown, label: "Online mode", help: "Off: larp runs alone (the co-op mod is taken out of bin\\mods). Host: your game waits for a friend on the UDP port. Join: your game connects to the host's address.", at: [76, 124, 560, 48] },
    Widget { what: What::OnlineKey, scope: Scope::Tab(Tab::Online), kind: Kind::Dropdown, label: "Co-op menu key", help: "The key that opens the co-op menu in game (status, your friend, teleport to them). larp already uses F5 to F10 (F7: first person), so F11 is the default. Each player picks their own.", at: [76, 174, 560, 48] },
    button(What::OnlineCopy, Scope::Tab(Tab::Online), "COPY MY ADDRESS", [76, 392, 272, 36], "Copies this PC's home-network address and port, to send to the friend who joins (over the internet: your public IP, or your VPN address)."),
    button(What::OnlineLog, Scope::Tab(Tab::Online), "OPEN CO-OP LOG", [364, 392, 272, 36], "Opens logs\\coop.log: what the co-op mod did in the last online run (found the game, connected, why not)."),
];

// Mods list geometry inside Tab::Mods (as the profiles list).
const MOD_VISIBLE_ROWS: usize = 4; // Kerosene: was 5, its row sits below

/// Decoded GDI+ bitmaps kept for the process's life.
struct Assets {
    background: usize,
}

static ASSETS: OnceLock<Assets> = OnceLock::new();

fn decode_bitmap(bytes: &[u8]) -> usize {
    // SAFETY: `SHCreateMemStream` copies `bytes` into a COM IStream; GDI+
    // decodes it and keeps its own reference, then ours is released.
    unsafe {
        let stream = SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
        if stream.is_null() {
            return 0;
        }
        let mut bmp: *mut GpBitmap = null_mut();
        let ok = GdipCreateBitmapFromStream(stream, &mut bmp) == Ok && !bmp.is_null();
        let vtbl = *(stream as *const *const *const c_void);
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
        release(stream);
        if ok { bmp as usize } else { 0 }
    }
}

fn assets() -> &'static Assets {
    ASSETS.get_or_init(|| Assets { background: decode_bitmap(BACKGROUND_BYTES) })
}

#[derive(Clone, Debug)]
struct OpenDropdown {
    what: What,
    /// For [`What::AdvRow`]: the settings.ini key's index.
    key: Option<usize>,
    popup_rect: [i32; 4],
    items: Vec<String>,
    selected: usize,
    hot_item: Option<usize>,
    scroll: usize,
}

impl OpenDropdown {
    fn visible_count(&self) -> usize {
        self.items.len().min(DROP_MAX_VISIBLE)
    }

    fn max_scroll(&self) -> usize {
        self.items.len().saturating_sub(self.visible_count())
    }

    fn item_at(&self, x: i32, y: i32) -> Option<usize> {
        let [px, py, pw, ph] = self.popup_rect;
        if !(px..px + pw).contains(&x) || !(py..py + ph).contains(&y) {
            return None;
        }
        let rel_y = y - (py + DROP_PAD);
        if rel_y < 0 {
            return None;
        }
        let idx = self.scroll + (rel_y / DROP_ITEM_H) as usize;
        (idx < self.items.len() && idx < self.scroll + self.visible_count()).then_some(idx)
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        let [px, py, pw, ph] = self.popup_rect;
        (px..px + pw).contains(&x) && (py..py + ph).contains(&y)
    }
}

struct State {
    choices: Choices,
    tab: Tab,
    settings_sub: SettingsSub,
    advanced_engine: bool,
    hot: Option<usize>,
    hot_profile_row: Option<usize>,
    profile_scroll: usize,
    mods: Vec<crate::modlist::ModInfo>,
    mod_scroll: usize,
    hot_mod_row: Option<usize>,
    mod_selected: Option<usize>,
    open_dropdown: Option<OpenDropdown>,
    /// Last focused/hovered setting on the active settings sub-tab (help panel).
    selected: Option<usize>,
    status: String,
    cache: CacheHealth,
    progress: Option<Progress>,
    gpu: Option<AdapterInfo>,
    gpus: Vec<AdapterInfo>,
    pagefile: PagefileInfo,
    title_data_dir: Option<PathBuf>,
    profiles: Vec<ProfileInfo>,
    /// settings.ini's keys with their names and values (Advanced page).
    ini_keys: Vec<IniKey>,
    /// The game's own value of each settings.ini key, as larp read it at the
    /// last start: Series X's, then Series S's (`title-defaults-*.ini`).
    title_defaults: [BTreeMap<String, String>; 2],
    adv_scroll: usize,
    hot_adv_row: Option<usize>,
    selected_adv: Option<usize>,
    dittosr: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static DPI: AtomicU32 = AtomicU32::new(96);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(f)
}

fn px(v: i32) -> i32 {
    v * DPI.load(Ordering::Relaxed) as i32 / 96
}

fn colour(rgb: u32) -> COLORREF {
    (rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16
}

fn is_advanced_flag(what: What) -> bool {
    matches!(what, What::PipelineWait | What::TwoQueues | What::Mods | What::HeapTables)
}

fn widget_visible(w: &Widget, s: &State) -> bool {
    if w.what == What::GpuSelect && s.gpu.is_none() {
        return false;
    }
    if is_advanced_flag(w.what) && !s.advanced_engine {
        return false;
    }
    match w.scope {
        Scope::Global => true,
        Scope::Dock => s.tab != Tab::Play,
        Scope::Tab(t) => s.tab == t,
        Scope::Settings(sub) => s.tab == Tab::Settings && s.settings_sub == sub,
    }
}

fn first_inspectable(sub: SettingsSub) -> Option<usize> {
    WIDGETS.iter().position(|w| {
        w.scope == Scope::Settings(sub) && matches!(w.kind, Kind::Dropdown | Kind::Switch | Kind::Button)
    })
}

fn aspect_label(w: u32, h: u32) -> &'static str {
    let ratio = w as f64 / h.max(1) as f64;
    if (ratio - 16.0 / 9.0).abs() < 0.03 {
        "16:9 Standard"
    } else if (ratio - 16.0 / 10.0).abs() < 0.03 {
        "16:10 Widescreen"
    } else if (ratio - 21.0 / 9.0).abs() < 0.12 {
        "21:9 Ultrawide"
    } else if ratio > 16.0 / 9.0 {
        "Ultrawide"
    } else {
        "Custom"
    }
}

/// How a settings.ini value of `key` reads: `default` with the game's own
/// value when larp has recorded it for the chosen console.
fn pretty_ini(s: &State, key: &str, v: &str) -> String {
    match s.title_defaults[usize::from(s.choices.series_s)].get(key) {
        Some(game) if v == "default" => format!("Default ({})", pretty(game)),
        _ => pretty(v),
    }
}

/// How a settings.ini value reads.
fn pretty(v: &str) -> String {
    match v {
        "default" => "Default".into(),
        "off" => "Off".into(),
        "on" => "On".into(),
        _ => {
            let mut s = v.to_owned();
            if let Some(f) = s.get_mut(..1) {
                f.make_ascii_uppercase();
            }
            s
        }
    }
}

/// Upscaler engines offered: (key, label).
fn engines(c: &Choices, dittosr: bool) -> Vec<(&'static str, &'static str)> {
    let mut out = vec![("fsr4", "AMD FSR 4"), ("fsr3", "AMD FSR 3.1")];
    if dittosr {
        out.push(("dittosr", "DittoSR"));
    }
    if c.nvidia {
        out.push(("dlss", "NVIDIA DLSS"));
    }
    out
}

fn engine_key(c: &Choices) -> &'static str {
    match c.engine.as_str() {
        "dlss" => "dlss",
        "dittosr" => "dittosr",
        _ if c.fsr3 => "fsr3",
        _ => "fsr4",
    }
}

/// Frame generators offered: (generator, multiplier, label).
fn generators(c: &Choices, dittosr: bool) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut out = vec![
        ("fsr", "2x", "AMD FSR FG (2x)"),
        ("mvfg", "2x", "larp MVFG (2x)"),
        ("mvfg", "3x", "larp MVFG (3x)"),
        ("mvfg", "4x", "larp MVFG (4x)"),
    ];
    if dittosr {
        out.push(("ditto", "2x", "DittoSR FG (2x)"));
    }
    if c.nvidia {
        out.extend([("dlss", "2x", "DLSS FG (2x)"), ("dlss", "3x", "DLSS FG (3x)"), ("dlss", "4x", "DLSS FG (4x)")]);
    }
    // VODKA has no MVFG or DittoSR (crate::port).
    let exe = crate::larp_exe();
    out.retain(|(g, _, _)| crate::port::has_generator(&exe, g));
    out
}

/// The values of a settings.ini key the file lists (else its value now).
fn ini_values(keys: &[IniKey], c: &Choices, key: &str) -> Vec<String> {
    keys.iter()
        .find(|k| k.key == key)
        .map(|k| k.values.clone())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| vec![c.get(key).to_owned()])
}

/// The texts a dropdown offers, and which index is active.
fn values_for(what: What, s: &State) -> (Vec<String>, usize) {
    let c = &s.choices;
    let fixed = |names: Vec<String>, at: usize| (names, at);
    let from = |list: &[(&str, &str)], at: usize| fixed(list.iter().map(|(_, n)| (*n).to_owned()).collect(), at.min(list.len() - 1));
    if what == What::OnlineMode {
        return from(&ONLINE_MODES, c.online);
    }
    if what == What::OnlineKey {
        return from(&ONLINE_KEYS, c.online_key);
    }
    if what == What::KeroseneKey {
        return from(&crate::kerosene::KEYS, crate::kerosene::KEY.load(Ordering::Acquire));
    }
    let with_custom = |mut names: Vec<String>, at: Option<usize>, now: &str| match at {
        Some(at) => (names, at),
        None => {
            names.push(format!("{} (now)", pretty(now)));
            let at = names.len() - 1;
            (names, at)
        }
    };
    match what {
        What::Fsr => {
            let out = c.effective_output();
            let names = TIERS
                .iter()
                .enumerate()
                .map(|(i, (_, label, f))| {
                    if i == 0 {
                        (*label).to_owned()
                    } else {
                        let name = label.split(" (").next().unwrap_or(label);
                        format!("{name} ({}\u{00d7}{})", crate::choices::round16(out.0 as f32 * f), crate::choices::round16(out.1 as f32 * f))
                    }
                })
                .collect();
            with_custom(names, c.tier(), c.get(KEY_MODE))
        }
        What::FsrVersion => {
            let list = engines(c, s.dittosr);
            let at = list.iter().position(|(k, _)| *k == engine_key(c)).unwrap_or(0);
            fixed(list.iter().map(|(_, n)| (*n).to_owned()).collect(), at)
        }
        What::FramegenVersion => {
            let list = generators(c, s.dittosr);
            let (by, mult) = (c.get(KEY_FG_BY), c.get(KEY_FG));
            let at = list.iter().position(|(g, m, _)| *g == by && (*m == mult || !c.framegen()));
            with_custom(list.iter().map(|(_, _, n)| (*n).to_owned()).collect(), at, by)
        }
        What::Sharpen | What::Textures => {
            let key = if what == What::Sharpen { KEY_SHARPEN } else { KEY_TEXTURES };
            let vals = ini_values(&s.ini_keys, c, key);
            let at = vals.iter().position(|v| v == c.get(key));
            with_custom(vals.iter().map(|v| pretty_ini(s, key, v)).collect(), at, c.get(key))
        }
        What::Quality => {
            let mut names: Vec<String> = crate::quality::NAMES.iter().map(|n| (*n).to_owned()).collect();
            match crate::quality::current(&s.ini_keys, |k| c.get(k)) {
                Some(at) => (names, at),
                None => {
                    names.push("Custom (mixed)".into());
                    let at = names.len() - 1;
                    (names, at)
                }
            }
        }
        What::RayTracing => {
            let names = RT_PRESETS.iter().map(|p| p.0.to_owned()).collect();
            match c.rt_preset() {
                Some(at) => (names, at),
                None => {
                    let mut names: Vec<String> = names;
                    names.push("Custom (Advanced page)".into());
                    let at = names.len() - 1;
                    (names, at)
                }
            }
        }
        What::Resolution => {
            let monitor = primary_monitor_size().map(|(w, h)| format!("{w}x{h}"));
            let names = OUTPUT_RESOLUTIONS
                .iter()
                .map(|(k, label)| {
                    if monitor.as_deref() == Some(*k) { format!("{label} \u{00b7} Monitor") } else { (*label).to_owned() }
                })
                .collect();
            let at = OUTPUT_RESOLUTIONS.iter().position(|(k, _)| *k == c.get(KEY_RESOLUTION));
            with_custom(names, at, c.get(KEY_RESOLUTION))
        }
        What::Console => fixed(vec!["Xbox Series X".into(), "Xbox Series S".into()], usize::from(c.series_s)),
        What::DisplayMode => from(&DISPLAY_MODES, c.display_mode),
        What::Budget => {
            let names = STREAM_BUDGETS.iter().map(|(_, n)| (*n).to_owned()).collect();
            let at = STREAM_BUDGETS.iter().position(|(k, _)| k.eq_ignore_ascii_case(c.stream_budget.trim()));
            with_custom(names, at, &format!("{} MB", c.stream_budget))
        }
        What::Threads => from(&THREAD_PROFILES, c.threads),
        What::Prompts => from(&PROMPT_STYLES, c.prompts),
        What::Controls => from(&CONTROL_MODES, c.controls),
        What::Bonus => from(&BONUSES, c.bonus),
        What::HomeProfile => {
            if s.profiles.is_empty() {
                return (vec!["Default".to_owned()], 0);
            }
            let names: Vec<String> = s.profiles.iter().map(|p| p.name.clone()).collect();
            let active = profiles::display_name(&c.save_profile);
            let at = s.profiles.iter().position(|p| p.name.eq_ignore_ascii_case(&active)).unwrap_or(0);
            (names, at)
        }
        What::Cap => {
            let at = CAPS.iter().position(|(v, _)| *v == c.cap);
            with_custom(CAPS.iter().map(|(_, n)| (*n).to_owned()).collect(), at, &c.cap)
        }
        _ => (Vec::new(), 0),
    }
}

fn choose_for(what: What, at: usize, s: &mut State) {
    let dittosr = s.dittosr;
    let keys = s.ini_keys.clone();
    let profiles_now = s.profiles.clone();
    let c = &mut s.choices;
    if what == What::OnlineMode {
        c.online = at.min(ONLINE_MODES.len() - 1);
        s.status = match c.online {
            0 => "Online off: larp runs alone.".to_owned(),
            1 => "Online: you host. Send your address to your friend, then LAUNCH.".to_owned(),
            _ => "Online: you join. Type the host's address, then LAUNCH.".to_owned(),
        };
        return;
    }
    if what == What::KeroseneKey {
        let Result::Ok(h) = home() else { return };
        let at = at.min(crate::kerosene::KEYS.len() - 1);
        let key = crate::kerosene::key_name(at);
        s.status = match crate::kerosene::set_key(&h, at) {
            Result::Ok(()) if key.eq_ignore_ascii_case(c.online_key_name()) => {
                format!("Kerosene's menu: {key}. The co-op menu is on {key} too: both open.")
            }
            Result::Ok(()) => format!("Kerosene's menu opens and closes with {key}."),
            Err(e) => format!("Could not set Kerosene's key: {e}"),
        };
        return;
    }
    if what == What::OnlineKey {
        c.online_key = at.min(ONLINE_KEYS.len() - 1);
        let key = ONLINE_KEYS[c.online_key];
        s.status = if key.1.contains("larp:") {
            format!("{} also does something in larp: both happen when you press it.", key.0)
        } else {
            format!("{} opens the co-op menu in game.", key.0)
        };
        return;
    }
    match what {
        What::Fsr => {
            if at == 0 {
                c.set(KEY_UPSCALER, "off");
            } else if let Some((k, _, _)) = TIERS.get(at) {
                let e = c.engine.clone();
                c.set(KEY_UPSCALER, &e);
                c.set(KEY_MODE, k);
            }
        }
        What::FsrVersion => {
            if let Some((k, _)) = engines(c, dittosr).get(at) {
                match *k {
                    "fsr4" | "fsr3" => {
                        c.engine = "fsr".into();
                        c.fsr3 = *k == "fsr3";
                    }
                    other => c.engine = other.into(),
                }
                if c.upscaling() {
                    let e = c.engine.clone();
                    c.set(KEY_UPSCALER, &e);
                }
            }
        }
        What::FramegenVersion => {
            if let Some((g, m, _)) = generators(c, dittosr).get(at) {
                c.set(KEY_FG_BY, g);
                if c.framegen() {
                    c.set(KEY_FG, m);
                }
            }
        }
        What::Sharpen | What::Textures => {
            let key = if what == What::Sharpen { KEY_SHARPEN } else { KEY_TEXTURES };
            if let Some(v) = ini_values(&keys, c, key).get(at) {
                c.set(key, v);
            }
        }
        What::Quality => {
            if at < crate::quality::NAMES.len() {
                for (k, v) in crate::quality::plan(&keys, at) {
                    c.set(&k, &v);
                }
            }
        }
        What::RayTracing => {
            if let Some((_, d, l, lod, dy)) = RT_PRESETS.get(at) {
                for (k, v) in RT_KEYS.iter().zip([d, l, lod, dy]) {
                    c.set(k, v);
                }
            }
        }
        What::Resolution => {
            if let Some((k, _)) = OUTPUT_RESOLUTIONS.get(at) {
                c.set(KEY_RESOLUTION, k);
            }
        }
        What::Console => c.series_s = at == 1,
        What::DisplayMode => c.display_mode = at.min(DISPLAY_MODES.len() - 1),
        What::Budget => {
            if let Some((k, _)) = STREAM_BUDGETS.get(at) {
                c.stream_budget = (*k).to_owned();
            }
        }
        What::Threads => c.threads = at.min(THREAD_PROFILES.len() - 1),
        What::Prompts => c.prompts = at.min(PROMPT_STYLES.len() - 1),
        What::Controls => c.controls = at.min(CONTROL_MODES.len() - 1),
        What::Bonus => c.bonus = at.min(BONUSES.len() - 1),
        What::HomeProfile => {
            if let Some(p) = profiles_now.get(at) {
                c.save_profile = if p.is_default { String::new() } else { p.name.clone() };
            }
        }
        What::Cap => {
            if let Some((v, _)) = CAPS.get(at) {
                c.cap = (*v).to_owned();
            }
        }
        _ => {}
    }
}

fn active_profile<'a>(c: &Choices, save_profiles: &'a [ProfileInfo]) -> Option<&'a ProfileInfo> {
    let want = profiles::display_name(&c.save_profile);
    save_profiles.iter().find(|p| p.name.eq_ignore_ascii_case(&want)).or_else(|| save_profiles.first())
}

/// The state of a switch (a copy; [`toggle`] changes it).
fn switch_of(what: What, c: &Choices) -> Option<bool> {
    Some(match what {
        What::Framegen => c.framegen(),
        What::Hdr => c.hdr,
        What::PipelineWait => c.pipeline_wait,
        What::TwoQueues => c.two_queues,
        What::Mods => c.mods,
        What::HeapTables => c.heap_tables,
        What::Log => c.log,
        What::Prepare => c.prepare,
        What::SkipIntro => c.skip_intro,
        What::PerfOverlay => c.perf_overlay,
        What::DsTriggers => c.ds_triggers,
        What::Kerosene => crate::kerosene::ON.load(Ordering::Acquire),
        _ => return None,
    })
}

fn toggle(what: What, c: &mut Choices) {
    match what {
        What::Framegen => {
            if c.framegen() {
                c.set(KEY_FG, "off");
            } else {
                if !matches!(c.get(KEY_FG_BY), "dlss" | "fsr" | "mvfg" | "ditto") {
                    c.set(KEY_FG_BY, "fsr");
                }
                c.set(KEY_FG, "2x");
            }
        }
        What::Hdr => c.hdr = !c.hdr,
        What::PipelineWait => c.pipeline_wait = !c.pipeline_wait,
        What::TwoQueues => c.two_queues = !c.two_queues,
        What::Mods => c.mods = !c.mods,
        What::HeapTables => c.heap_tables = !c.heap_tables,
        What::Log => c.log = !c.log,
        What::Prepare => c.prepare = !c.prepare,
        What::SkipIntro => c.skip_intro = !c.skip_intro,
        What::PerfOverlay => c.perf_overlay = !c.perf_overlay,
        What::DsTriggers => c.ds_triggers = !c.ds_triggers,
        _ => {}
    }
}

fn is_play(what: What) -> bool {
    matches!(what, What::HomePlay | What::DockPlay)
}

fn usable(what: What, c: &Choices, has_progress: bool) -> bool {
    let busy = BUSY.load(Ordering::Acquire);
    match what {
        What::FsrVersion | What::Framegen | What::Sharpen => c.upscaling(),
        What::FramegenVersion => c.upscaling() && c.framegen(),
        What::GpuSelect => !busy,
        What::HomeProfile | What::ProfileNew | What::ProfileDuplicate | What::ProfileImportPs5 | What::ProfileSaveGarage => !busy,
        What::ProfileEditSave | What::ProfileReplay => !busy,
        What::ProfileRename | What::ProfileDelete => !busy && !profiles::is_default_name(&c.save_profile),
        What::HomePlay | What::DockPlay => !busy || has_progress,
        What::OnlineMode | What::OnlineKey => !busy,
        What::Kerosene | What::KeroseneKey => !busy && crate::kerosene::READY.load(Ordering::Acquire),
        What::Warm | What::ClearCaches | What::ZipLogs | What::Tune => !busy,
        What::ModUp | What::ModDown | What::ModToggle | What::ModConfig | What::ModRemove => {
            with_mods_selection(what)
        }
        _ => true,
    }
}

fn cache_summary(health: CacheHealth) -> (String, u32) {
    match health {
        CacheHealth::Checking => ("Checking cache...".into(), SUBTEXT),
        CacheHealth::Cold => ("Cache empty \u{2014} first start compiles at the menu".into(), AMBER),
        CacheHealth::Warm(c) => (
            format!("Warm \u{00b7} {} pipelines \u{00b7} {}", fmt_num(c.pipelines), fmt_bytes(c.bytes)),
            GOOD,
        ),
    }
}

/// The dropdown popup anchored to a widget rect.
fn build_dropdown(w: &Widget, s: &State) -> Option<OpenDropdown> {
    let (items, selected) = values_for(w.what, s);
    let (anchor_x, anchor_w) = match w.kind {
        Kind::CompactDropdown => (w.at[0], w.at[2].max(240)),
        Kind::Dropdown => {
            let box_w = if w.at[2] >= 600 { 248 } else { 224 };
            (w.at[0] + w.at[2] - box_w, box_w)
        }
        _ => (w.at[0], w.at[2]),
    };
    popup(w.what, None, [anchor_x, w.at[1], anchor_w, w.at[3]], items, selected)
}

fn popup(what: What, key: Option<usize>, anchor: [i32; 4], items: Vec<String>, selected: usize) -> Option<OpenDropdown> {
    if items.is_empty() {
        return None;
    }
    let [ax, ay, aw, ah] = anchor;
    let vis = items.len().min(DROP_MAX_VISIBLE);
    let pop_h = vis as i32 * DROP_ITEM_H + DROP_PAD * 2;
    let x = ax.clamp(12, WIDTH - aw - 12);
    let below_y = ay + ah + 2;
    let y = if below_y + pop_h <= HEIGHT - 12 { below_y } else { (ay - pop_h - 2).max(TOP_H + 6) };
    let scroll = if selected >= vis { (selected + 1 - vis).min(items.len().saturating_sub(vis)) } else { 0 };
    Some(OpenDropdown { what, key, popup_rect: [x, y, aw, pop_h], items, selected, hot_item: Some(selected), scroll })
}

/// The Advanced page's row rect for visible row `vis`.
fn adv_row_rect(vis: usize) -> [i32; 4] {
    [ADV_X, ADV_Y + vis as i32 * ADV_ROW_H, ADV_W, ADV_ROW_H]
}

/// The settings.ini key under `(x, y)` on the Advanced page.
fn adv_row_at(s: &State, x: i32, y: i32) -> Option<usize> {
    if s.tab != Tab::Settings || s.settings_sub != SettingsSub::Advanced {
        return None;
    }
    let count = s.ini_keys.len().saturating_sub(s.adv_scroll).min(ADV_ROWS);
    (0..count).find_map(|vis| {
        let [rx, ry, rw, rh] = adv_row_rect(vis);
        ((rx..rx + rw).contains(&x) && (ry..ry + rh).contains(&y)).then_some(s.adv_scroll + vis)
    })
}

fn adv_dropdown(s: &State, idx: usize) -> Option<OpenDropdown> {
    let k = s.ini_keys.get(idx)?;
    let now = s.choices.get(&k.key).to_owned();
    let mut values = k.values.clone();
    if !values.contains(&now) {
        values.push(now.clone());
    }
    let selected = values.iter().position(|v| *v == now).unwrap_or(0);
    let vis = idx.saturating_sub(s.adv_scroll);
    let r = adv_row_rect(vis);
    let items = values.iter().map(|v| pretty_ini(s, &k.key, v)).collect();
    popup(What::AdvRow, Some(idx), [r[0] + r[2] - 240, r[1], 240, r[3]], items, selected)
}

/// The shapes and text of one painting pass.
struct Canvas {
    graphics: *mut GpGraphics,
    dc: HDC,
}

impl Canvas {
    fn path(&self, at: [i32; 4], radius: i32, f: impl FnOnce(*mut GpPath)) {
        let [x, y, w, h] = at.map(|v| px(v) as f32);
        let r = (px(radius) as f32).min(w / 2.0).min(h / 2.0);
        let mut path = null_mut();
        // SAFETY: a path of ours, closed, used and released.
        unsafe {
            GdipCreatePath(FillModeAlternate, &mut path);
            if r <= 0.5 {
                let rect = RectF { X: x, Y: y, Width: w, Height: h };
                GdipAddPathRectangle(path, rect.X, rect.Y, rect.Width, rect.Height);
            } else {
                let d = r * 2.0;
                GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
                GdipClosePathFigure(path);
            }
            f(path);
            GdipDeletePath(path);
        }
    }

    fn fill_rect_argb(&self, at: [i32; 4], argb: u32) {
        let [x, y, w, h] = at.map(|v| px(v) as f32);
        let mut brush = null_mut();
        // SAFETY: a brush of ours on a live canvas.
        unsafe {
            GdipCreateSolidFill(argb, &mut brush);
            GdipFillRectangle(self.graphics, brush.cast(), x, y, w, h);
            GdipDeleteBrush(brush.cast());
        }
    }

    fn round_argb(&self, at: [i32; 4], radius: i32, argb: u32) {
        self.path(at, radius, |path| {
            let mut brush = null_mut();
            // SAFETY: a brush of ours on a live canvas.
            unsafe {
                GdipCreateSolidFill(argb, &mut brush);
                GdipFillPath(self.graphics, brush.cast(), path);
                GdipDeleteBrush(brush.cast());
            }
        });
    }

    fn stroke_round_argb(&self, at: [i32; 4], radius: i32, width: f32, argb: u32) {
        self.path(at, radius, |path| {
            let mut pen = null_mut();
            // SAFETY: a pen of ours on a live canvas.
            unsafe {
                GdipCreatePen1(argb, width * DPI.load(Ordering::Relaxed) as f32 / 96.0, UnitPixel, &mut pen);
                GdipDrawPath(self.graphics, pen, path);
                GdipDeletePen(pen);
            }
        });
    }

    fn line_argb(&self, x1: i32, y1: i32, x2: i32, y2: i32, width: f32, argb: u32) {
        let mut pen = null_mut();
        // SAFETY: a pen of ours on a live canvas.
        unsafe {
            GdipCreatePen1(argb, width * DPI.load(Ordering::Relaxed) as f32 / 96.0, UnitPixel, &mut pen);
            GdipDrawLine(self.graphics, pen, px(x1) as f32, px(y1) as f32, px(x2) as f32, px(y2) as f32);
            GdipDeletePen(pen);
        }
    }

    fn gradient_v_argb(&self, at: [i32; 4], top: u32, bottom: u32) {
        let [x, y, w, h] = at.map(|v| px(v) as f32);
        let (from, to) = (PointF { X: x, Y: y - 0.5 }, PointF { X: x, Y: y + h + 0.5 });
        let mut brush = null_mut();
        // SAFETY: a brush of ours on a live canvas.
        unsafe {
            GdipCreateLineBrush(&from, &to, top, bottom, WrapModeTileFlipXY, &mut brush);
            GdipFillRectangle(self.graphics, brush.cast(), x, y, w, h);
            GdipDeleteBrush(brush.cast());
        }
    }

    fn triangle_argb(&self, pts: [(f32, f32); 3], argb: u32) {
        let scale = DPI.load(Ordering::Relaxed) as f32 / 96.0;
        let poly = pts.map(|(x, y)| PointF { X: x * scale, Y: y * scale });
        let mut brush = null_mut();
        // SAFETY: 3-point polygon on a live canvas.
        unsafe {
            GdipCreateSolidFill(argb, &mut brush);
            GdipFillPolygon(self.graphics, brush.cast(), poly.as_ptr(), 3, FillModeAlternate);
            GdipDeleteBrush(brush.cast());
        }
    }

    /// Draws a sharp matte Tactical Slate panel with `1px` architectural hairline border.
    fn slate_panel(&self, at: [i32; 4], fill: u32, border: u32) {
        self.round_argb(at, 2, fill);
        self.stroke_round_argb(at, 2, 1.0, border);
    }

    fn image(&self, bitmap: usize, at: [i32; 4]) {
        if bitmap == 0 {
            return;
        }
        let [x, y, w, h] = at.map(px);
        // SAFETY: valid process-lifetime GpBitmap drawn onto a live GpGraphics.
        unsafe {
            GdipDrawImageRectI(self.graphics, bitmap as *mut GpImage, x, y, w, h);
        }
    }

    fn text(&self, text: &str, at: [i32; 4], size: i32, weight: i32, rgb: u32, format: DRAW_TEXT_FORMAT) {
        let [x, y, w, h] = at.map(px);
        let mut rect = RECT { left: x, top: y, right: x + w, bottom: y + h };
        let mut line = wide(text);
        line.pop();
        // SAFETY: a font of ours, restored and deleted; `line` has `line.len()` UTF-16 units.
        unsafe {
            let font = CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, colour(rgb));
            DrawTextW(self.dc, line.as_mut_ptr(), line.len() as i32, &mut rect, format | DT_NOPREFIX);
            SelectObject(self.dc, old);
            DeleteObject(font);
        }
    }
}

const LINE: DRAW_TEXT_FORMAT = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;

fn tab_of(what: What) -> Option<Tab> {
    match what {
        What::TabPlay => Some(Tab::Play),
        What::TabSettings => Some(Tab::Settings),
        What::TabProfiles => Some(Tab::Profiles),
        What::TabMods => Some(Tab::Mods),
        What::TabOnline => Some(Tab::Online),
        _ => None,
    }
}

fn sub_of(what: What) -> Option<SettingsSub> {
    match what {
        What::SubDisplay => Some(SettingsSub::Display),
        What::SubUpscaling => Some(SettingsSub::Upscaling),
        What::SubEngine => Some(SettingsSub::Engine),
        What::SubGame => Some(SettingsSub::Game),
        What::SubAdvanced => Some(SettingsSub::Advanced),
        _ => None,
    }
}

fn gpu_accent(gpu: Option<&AdapterInfo>) -> (&'static str, u32) {
    match gpu.map(|g| g.vendor) {
        Some(GpuVendor::Nvidia) => ("NVIDIA", NVIDIA_GREEN),
        Some(GpuVendor::Amd) => ("AMD", AMD_RED),
        Some(GpuVendor::Intel) => ("INTEL", INTEL_BLUE),
        _ => ("GPU", SUBTEXT),
    }
}

/// larp's build line (`BUILD.txt` beside the launcher), e.g. "v1.1.6-amd".
fn larp_version() -> &'static str {
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(|| {
        let text = home().ok().and_then(|h| std::fs::read_to_string(h.join("BUILD.txt")).ok()).unwrap_or_default();
        text.split_whitespace().find(|w| w.starts_with('v') && w[1..].starts_with(|c: char| c.is_ascii_digit())).unwrap_or("").to_owned()
    })
}

fn draw_top_bar(c: &Canvas, s: &State) {
    c.fill_rect_argb([0, 0, WIDTH, TOP_H], TOP_BAR_ARGB);
    c.line_argb(0, TOP_H, WIDTH, TOP_H, 1.0, HAIRLINE_ARGB);

    c.fill_rect_argb([18, 15, 3, 16], 0xff00_0000 | ACCENT);
    c.text("LARP", [30, 0, 60, TOP_H], 14, 800, INK, LINE);
    let ver = larp_version();
    c.text(if ver.is_empty() { "launcher" } else { ver }, [82, 1, 108, TOP_H], 10, 600, FAINT, LINE);
    c.line_argb(192, 0, 192, TOP_H, 1.0, HAIRLINE_SOFT_ARGB);

    if let Some(gpu) = &s.gpu {
        let (vendor_lbl, col) = gpu_accent(Some(gpu));
        let pill_idx = WIDGETS.iter().position(|w| w.what == What::GpuSelect);
        let hot = pill_idx.is_some() && s.hot == pill_idx;
        let multi = s.gpus.len() > 1;
        let cell = [794, 0, 270, TOP_H];
        if hot && multi {
            c.fill_rect_argb(cell, 0xff14171f);
        }
        c.line_argb(cell[0], 0, cell[0], TOP_H, 1.0, HAIRLINE_SOFT_ARGB);
        c.fill_rect_argb([cell[0] + 14, 20, 6, 6], 0xff00_0000 | col);
        let short = gpu.short_name();
        let text = if short.is_empty() { vendor_lbl.to_owned() } else { format!("{vendor_lbl} \u{00b7} {short}") };
        let right_pad = if multi { 28 } else { 12 };
        c.text(&text, [cell[0] + 28, 0, cell[2] - 28 - right_pad, TOP_H], 11, 600, if hot && multi { INK } else { SUBTEXT }, LINE);
        if multi {
            c.text("\u{21c4}", [cell[0] + cell[2] - 26, 0, 20, TOP_H], 12, 700, if hot { ACCENT } else { DIM }, LINE | DT_CENTER);
        }
    }

    for (n, w) in WIDGETS.iter().enumerate() {
        if w.scope != Scope::Global {
            continue;
        }
        let hot = s.hot == Some(n);
        match w.kind {
            Kind::Tab => {
                let selected = tab_of(w.what) == Some(s.tab);
                if selected {
                    c.fill_rect_argb(w.at, 0xff14171e);
                    c.fill_rect_argb([w.at[0], w.at[1] + w.at[3] - 2, w.at[2], 2], 0xff00_0000 | ACCENT);
                    c.text(w.label, w.at, 12, 700, INK, LINE | DT_CENTER);
                } else {
                    if hot {
                        c.fill_rect_argb(w.at, 0xff12151c);
                    }
                    c.text(w.label, w.at, 12, 600, if hot { INK } else { DIM }, LINE | DT_CENTER);
                }
                c.line_argb(w.at[0] + w.at[2], 0, w.at[0] + w.at[2], TOP_H, 1.0, HAIRLINE_SOFT_ARGB);
            }
            Kind::WinBtn => {
                c.line_argb(w.at[0], 0, w.at[0], TOP_H, 1.0, HAIRLINE_SOFT_ARGB);
                if hot {
                    let bg = if w.what == What::Close { 0xff00_0000 | CLOSE_HOT } else { 0xff1b1f27 };
                    c.fill_rect_argb(w.at, bg);
                }
                c.text(w.label, w.at, 13, 600, if hot { 0xffffff } else { DIM }, LINE | DT_CENTER);
            }
            _ => {}
        }
    }
}

fn draw_play_button(c: &Canvas, s: &State, idx: usize, w: &Widget) {
    let has_progress = s.progress.is_some();
    let busy = BUSY.load(Ordering::Acquire);
    let exe_ok = Path::new(&s.choices.exe).is_file();
    let on = usable(w.what, &s.choices, has_progress);
    let hot = on && s.hot == Some(idx);

    if has_progress {
        let (fill, border, fg) = if hot {
            (0xff00_0000 | CLOSE_HOT, 0xff00_0000 | DANGER_FG, INK)
        } else {
            (0x2800_0000 | CLOSE_HOT, 0xff00_0000 | CLOSE_HOT, DANGER_FG)
        };
        c.slate_panel(w.at, fill, border);
        c.text("CANCEL", w.at, 14, 700, fg, LINE | DT_CENTER);
    } else if !exe_ok && !busy {
        let (fill, border, fg) = if hot {
            (0xff00_0000 | ACCENT_HOT, 0xff00_0000 | ACCENT_HOT, INK_DARK)
        } else {
            (0x2200_0000 | ACCENT, 0xff00_0000 | ACCENT, ACCENT)
        };
        c.slate_panel(w.at, fill, border);
        c.text("LOCATE GAME", w.at, 13, 700, fg, LINE | DT_CENTER);
    } else if on {
        let fill = if hot { ACCENT_HOT } else { ACCENT };
        c.round_argb(w.at, 2, 0xff00_0000 | fill);
        let tx = w.at[0] as f32 + 64.0;
        let ty = w.at[1] as f32 + (w.at[3] as f32) * 0.5;
        c.triangle_argb([(tx, ty - 6.0), (tx, ty + 6.0), (tx + 10.0, ty)], 0xff00_0000 | INK_DARK);
        c.text("LAUNCH", [w.at[0] + 16, w.at[1], w.at[2] - 16, w.at[3]], 15, 800, INK_DARK, LINE | DT_CENTER);
    } else {
        c.slate_panel(w.at, PANEL_BG_ARGB, HAIRLINE_ARGB);
        c.text("RUNNING...", w.at, 13, 700, FAINT, LINE | DT_CENTER);
    }
}

fn draw_status_strip(c: &Canvas, s: &State, idx: usize, area: [i32; 4]) {
    if let Some(p) = &s.progress {
        let x = area[0] + 4;
        let w = area[2] - 12;
        let row1_y = area[1] + 5;
        c.fill_rect_argb([x, row1_y + 4, 3, 12], 0xff00_0000 | ACCENT);
        let heading = if p.steps > 1 {
            format!("STEP {}/{} \u{00b7} {}", p.step, p.steps, p.title.to_ascii_uppercase())
        } else {
            p.title.to_ascii_uppercase()
        };
        c.text(&heading, [x + 12, row1_y, w - 106, 20], 12, 700, INK, LINE);
        c.text("WORKING", [x + w - 92, row1_y, 92, 20], 12, 700, ACCENT, LINE | DT_RIGHT);
        let bar = [x, area[1] + 30, w, 6];
        c.fill_rect_argb(bar, 0xff1b1f29);
        // An indeterminate bar that sweeps with the elapsed time.
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let span = (w / 4).max(40);
        let pos = ((t / 16) as i32) % (w + span) - span;
        let (l, r) = (pos.max(0), (pos + span).min(w));
        if r > l {
            c.fill_rect_argb([bar[0] + l, bar[1], r - l, bar[3]], 0xff00_0000 | ACCENT);
        }
        c.text(&p.detail, [x, area[1] + 41, w, 20], 11, 400, DIM, LINE);
        return;
    }

    let hot = s.hot == Some(idx);
    if hot {
        c.round_argb(area, 2, 0xff12151c);
    }

    let exe_ok = Path::new(&s.choices.exe).is_file();
    let larp_ok = crate::larp_exe().is_file();
    let busy = BUSY.load(Ordering::Acquire);
    let is_error = s.status.starts_with("Ended with") || s.status.starts_with("Not started");
    let (bar_col, state_label, state_col) = if busy {
        (ACCENT, "RUNNING", ACCENT)
    } else if !larp_ok {
        (DANGER_FG, "LARP.EXE MISSING", DANGER_FG)
    } else if !exe_ok {
        (AMBER, "GAME EXECUTABLE MISSING", AMBER)
    } else if is_error {
        (DANGER_FG, "LAST RUN ERROR", DANGER_FG)
    } else if s.pagefile.needs_attention() {
        (AMBER, "PAGEFILE ATTENTION", AMBER)
    } else {
        (GOOD, "READY TO LAUNCH", INK)
    };

    c.fill_rect_argb([area[0] + 4, area[1] + 14, 3, 36], 0xff00_0000 | bar_col);
    c.text(state_label, [area[0] + 18, area[1] + 11, 220, 20], 12, 700, state_col, LINE);

    if s.tab != Tab::Play {
        let prof_name = profiles::display_name(&s.choices.save_profile);
        let tag_lbl = format!("SAVE: {}", prof_name.to_ascii_uppercase());
        let pw = (tag_lbl.len() as i32 * 6 + 18).clamp(84, 190);
        let chip = [area[0] + 226, area[1] + 11, pw, 20];
        c.slate_panel(chip, PANEL_BG_ARGB, BORDER_CRISP_ARGB);
        c.text(&tag_lbl, chip, 10, 700, SUBTEXT, LINE | DT_CENTER);
    }

    let has_live_msg = !s.status.is_empty() && s.status != "Ready." && !s.status.starts_with("Choose the game");
    let hovered_help = s
        .hot
        .map(|i| &WIDGETS[i])
        .filter(|w| {
            !matches!(w.what, What::HomeStatusArea | What::DockStatusArea)
                && (w.scope == Scope::Global || matches!(s.tab, Tab::Play | Tab::Profiles | Tab::Mods | Tab::Online))
        })
        .map(|w| w.help);

    let (detail, detail_col): (String, u32) = if let Some(help) = hovered_help {
        (help.to_owned(), SUBTEXT)
    } else if busy {
        (s.status.clone(), ACCENT)
    } else if is_error {
        (s.status.clone(), DANGER_FG)
    } else if has_live_msg {
        (s.status.clone(), GOOD)
    } else if !larp_ok {
        ("Put this launcher in larp's folder (beside bin\\larp.exe).".to_owned(), DANGER_FG)
    } else if !exe_ok {
        (format!("Select {TITLE} to enable launching."), AMBER)
    } else if s.pagefile.health() == PagefileHealth::Low {
        (
            format!("Windows pagefile is {} (32 GB+ recommended) \u{00b7} Click for setup helper", s.pagefile.live_gb_text()),
            AMBER,
        )
    } else if s.pagefile.health() == PagefileHealth::PendingReboot {
        (
            format!("Pagefile set to {} \u{00b7} Restart Windows before playing so it takes effect", s.pagefile.configured_text()),
            AMBER,
        )
    } else {
        let (cache_lbl, _) = cache_summary(s.cache);
        let overrides = extra(&s.choices.extra).len();
        if overrides > 0 {
            (format!("{cache_lbl} \u{00b7} F10 menu synced \u{00b7} {overrides} override{}", if overrides == 1 { "" } else { "s" }), DIM)
        } else {
            (format!("{cache_lbl} \u{00b7} F10 menu & F9 panel synced"), DIM)
        }
    };
    c.text(&detail, [area[0] + 18, area[1] + 34, area[2] - 26, 20], 11, 400, detail_col, LINE);
}

/// "FSR 3.1 Quality · FG 2x · RT Low" for the current choices.
fn upscale_line(ch: &Choices) -> String {
    let up = if !ch.upscaling() {
        "Game's own upscaler".to_owned()
    } else {
        let tier = ch.tier().map_or_else(|| pretty(ch.get(KEY_MODE)), |t| TIERS[t].1.split(" (").next().unwrap_or("").to_owned());
        format!("{} {tier}", ch.engine_label())
    };
    let fg = if ch.framegen() && ch.upscaling() {
        format!(" \u{00b7} FG {} {}", ch.get(KEY_FG_BY).to_uppercase(), ch.get(KEY_FG))
    } else {
        String::new()
    };
    let rt = match ch.rt_preset() {
        Some(0) => String::new(),
        Some(i) => format!(" \u{00b7} RT {}", RT_PRESETS[i].0.split(' ').next().unwrap_or("")),
        None => " \u{00b7} RT custom".into(),
    };
    format!("{up}{fg}{rt}")
}

fn draw_play_hub(c: &Canvas, s: &State) {
    let strip_y = 478;
    c.fill_rect_argb([0, TOP_H, WIDTH, strip_y - TOP_H], 0x420b0c0f);
    c.gradient_v_argb([0, TOP_H, WIDTH, 68], 0x700b0c0f, 0x000b0c0f);
    c.gradient_v_argb([0, 300, WIDTH, strip_y - 300], 0x000b0c0f, 0xe80b0c0f);

    // Wordmark in place of an emblem.
    let ly = 150;
    c.text("LARP", [0, ly + 3, WIDTH, 120], 104, 900, 0x0b0c0f, LINE | DT_CENTER);
    c.text("LARP", [0, ly, WIDTH, 120], 104, 900, INK, LINE | DT_CENTER);
    c.fill_rect_argb([(WIDTH - 220) / 2, ly + 128, 220, 3], 0xff00_0000 | ACCENT);
    let target_name = if s.choices.series_s { "XBOX SERIES S" } else { "XBOX SERIES X" };
    let ver = larp_version();
    let subtitle = format!(
        "{target_name}  \u{00b7}  LARP {}  \u{00b7}  F10 MENU  \u{00b7}  F9 PANEL  \u{00b7}  F7 FIRST PERSON",
        if ver.is_empty() { "AMD" } else { ver }
    );
    c.text(&subtitle, [80, ly + 146, WIDTH - 160, 20], 11, 600, SUBTEXT, LINE | DT_CENTER);

    let strip_h = DOCK_Y - strip_y;
    c.fill_rect_argb([0, strip_y, WIDTH, strip_h], 0xf00d0e12);
    c.line_argb(0, strip_y, WIDTH, strip_y, 1.0, 0xff272b34);

    // --- Column 1: SAVE PROFILE ---
    let manage_idx = WIDGETS.iter().position(|w| w.what == What::HomeProfileManage);
    let drop_idx = WIDGETS.iter().position(|w| w.what == What::HomeProfile);
    c.text("SAVE PROFILE", [22, strip_y + 12, 130, 16], 10, 700, DIM, LINE);
    let prof_meta = match active_profile(&s.choices, &s.profiles) {
        Some(p) if p.files > 0 => format!("{} \u{00b7} {} files", profiles::format_size(p.bytes), p.files),
        _ => "Empty save".to_owned(),
    };
    c.text(&prof_meta, [118, strip_y + 12, 128, 16], 10, 600, FAINT, LINE);
    c.text("Manage \u{203a}", [244, strip_y + 12, 70, 16], 11, 600, if s.hot == manage_idx { ACCENT_HOT } else { ACCENT }, LINE | DT_RIGHT);
    if let Some(di) = drop_idx {
        let dw = &WIDGETS[di];
        let open = s.open_dropdown.as_ref().is_some_and(|d| d.what == What::HomeProfile);
        let hot = s.hot == Some(di) || open;
        c.slate_panel(
            dw.at,
            if hot { PANEL_HOVER_ARGB } else { INPUT_BG_ARGB },
            if open { 0xff00_0000 | ACCENT } else if hot { BORDER_HOT_ARGB } else { BORDER_CRISP_ARGB },
        );
        let (all, at) = values_for(What::HomeProfile, s);
        let label = all.get(at).map_or("Default", String::as_str);
        c.text(label, [dw.at[0] + 10, dw.at[1], dw.at[2] - 32, dw.at[3]], 12, 600, INK, LINE);
        c.text(if open { "\u{25b4}" } else { "\u{25be}" }, [dw.at[0] + dw.at[2] - 24, dw.at[1], 18, dw.at[3]], 12, 700, if hot { ACCENT } else { DIM }, LINE | DT_CENTER);
    }
    c.line_argb(336, strip_y, 336, DOCK_Y, 1.0, HAIRLINE_ARGB);

    // --- Column 2: DISPLAY & UPSCALING ---
    if let Some((n, w)) = WIDGETS.iter().enumerate().find(|(_, w)| w.what == What::HomeDisplayCard) {
        let hot = s.hot == Some(n);
        if hot {
            c.fill_rect_argb([w.at[0] + 1, w.at[1] + 1, w.at[2] - 2, w.at[3] - 2], 0xff14171f);
        }
        c.text("DISPLAY & UPSCALING", [w.at[0] + 22, w.at[1] + 14, 190, 16], 10, 700, DIM, LINE);
        c.text("Configure \u{203a}", [w.at[0] + w.at[2] - 94, w.at[1] + 14, 72, 16], 11, 600, if hot { ACCENT } else { FAINT }, LINE | DT_RIGHT);
        let (out_w, out_h) = s.choices.effective_output();
        let (caps, cap_i) = values_for(What::Cap, s);
        let cap_lbl = caps.get(cap_i).map_or("60 fps", String::as_str);
        let hdr = if s.choices.hdr { "  \u{00b7}  HDR" } else { "" };
        c.text(&format!("{out_w}\u{00d7}{out_h}  \u{00b7}  {cap_lbl}{hdr}"), [w.at[0] + 22, w.at[1] + 36, w.at[2] - 44, 22], 14, 700, INK, LINE);
        c.text(&upscale_line(&s.choices), [w.at[0] + 22, w.at[1] + 61, w.at[2] - 44, 18], 11, 400, DIM, LINE);
    }
    c.line_argb(682, strip_y, 682, DOCK_Y, 1.0, HAIRLINE_ARGB);

    // --- Column 3: SHADER & PIPELINE CACHE ---
    if let Some((n, w)) = WIDGETS.iter().enumerate().find(|(_, w)| w.what == What::HomeHealthCard) {
        let hot = s.hot == Some(n);
        if hot {
            c.fill_rect_argb([w.at[0] + 1, w.at[1] + 1, w.at[2] - 2, w.at[3] - 2], 0xff14171f);
        }
        let exe_ok = Path::new(&s.choices.exe).is_file();
        let has_warn = !exe_ok || matches!(s.cache, CacheHealth::Cold) || s.pagefile.needs_attention();
        c.text("SHADER & CACHE", [w.at[0] + 22, w.at[1] + 14, 150, 16], 10, 700, DIM, LINE);
        let action_hint = if !exe_ok {
            "Browse \u{203a}"
        } else if s.pagefile.needs_attention() {
            "Fix \u{203a}"
        } else {
            "Inspect \u{203a}"
        };
        c.text(action_hint, [w.at[0] + w.at[2] - 86, w.at[1] + 14, 64, 16], 11, 600, if has_warn { AMBER } else if hot { GOOD } else { FAINT }, LINE | DT_RIGHT);
        let (headline, hcol) = if !exe_ok {
            ("Game executable missing".to_owned(), AMBER)
        } else if s.pagefile.health() == PagefileHealth::Low {
            (format!("Low pagefile ({})", s.pagefile.live_gb_text()), AMBER)
        } else if s.pagefile.health() == PagefileHealth::PendingReboot {
            ("Restart Windows for pagefile".to_owned(), AMBER)
        } else {
            match s.cache {
                CacheHealth::Warm(cc) => (format!("{} pipelines warm", fmt_num(cc.pipelines)), GOOD),
                other => cache_summary(other),
            }
        };
        c.text(&headline, [w.at[0] + 22, w.at[1] + 36, w.at[2] - 40, 22], 14, 700, hcol, LINE);
        let mode_lbl = if s.choices.safe() {
            "Safe Mode"
        } else if s.choices.recommended() {
            "Recommended engine"
        } else {
            "Custom engine"
        };
        let sub_line = format!(
            "{mode_lbl}{}{}",
            if s.choices.skip_intro { " \u{00b7} Skip Intro" } else { "" },
            if s.choices.prepare { " \u{00b7} Auto-Preload" } else { "" }
        );
        c.text(&sub_line, [w.at[0] + 22, w.at[1] + 61, w.at[2] - 40, 18], 11, 400, DIM, LINE);
    }
    c.line_argb(962, strip_y, 962, DOCK_Y, 1.0, HAIRLINE_ARGB);

    // --- Column 4: TARGET ---
    c.text("TARGET", [984, strip_y + 14, 146, 16], 10, 700, DIM, LINE);
    c.text(if s.choices.series_s { "Xbox Series S" } else { "Xbox Series X" }, [984, strip_y + 36, 146, 22], 14, 700, INK, LINE);
    let mode = DISPLAY_MODES[s.choices.display_mode.min(2)].1.split(' ').next().unwrap_or("");
    c.text(&format!("{mode} \u{00b7} F10"), [984, strip_y + 61, 146, 18], 11, 400, DIM, LINE);

    c.fill_rect_argb([0, DOCK_Y, WIDTH, DOCK_H], DOCK_BAR_ARGB);
    c.line_argb(0, DOCK_Y, WIDTH, DOCK_Y, 1.0, HAIRLINE_ARGB);
    if let Some((n, w)) = WIDGETS.iter().enumerate().find(|(_, w)| w.what == What::HomeStatusArea) {
        draw_status_strip(c, s, n, w.at);
    }
    if let Some((n, w)) = WIDGETS.iter().enumerate().find(|(_, w)| w.what == What::HomePlay) {
        draw_play_button(c, s, n, w);
    }
}

/// The line under a wide settings row's name.
fn short_row_desc(what: What) -> Option<&'static str> {
    Some(match what {
        What::Resolution => "Window, back buffers and output targets; takes effect at the next start.",
        What::Hdr => "HDR10 output when Windows HDR is on.",
        What::Cap => "Frames a second the game aims for, or Unlimited (wins over the F10 menu).",
        What::DisplayMode => "Window, borderless or exclusive fullscreen at start.",
        What::Console => "The console the game sees: Series X renders more than Series S.",
        What::Fsr => "Render size while the upscaler runs, or the game's own upscaler.",
        What::FsrVersion => "FSR 4, FSR 3.1 (cheaper on RDNA 3), DittoSR or DLSS.",
        What::Sharpen => "Sharpening of the upscaled picture: more for crisper edges.",
        What::Framegen => "Generated frames between real ones (off if Lossless Scaling does it).",
        What::FramegenVersion => "FSR FG, larp's MVFG (up to 4x), DittoSR or DLSS FG.",
        What::RayTracing => "larp's four rt_* shadow keys; Low is the cheapest.",
        What::Quality => "Every graphics-detail key at once: Ultra to Very low, or the game's own.",
        What::Textures => "Coarser streamed textures for cards whose memory fills.",
        _ => return None,
    })
}

fn draw_row_switch(c: &Canvas, w: &Widget, set: bool, on: bool, hot: bool) {
    let [x, y, wide, h] = w.at;
    if hot && on {
        c.fill_rect_argb([x - 8, y, wide + 16, h], PANEL_BG_ARGB);
    }
    c.line_argb(x, y + h, x + wide, y + h, 1.0, HAIRLINE_SOFT_ARGB);

    let fg = if !on { FAINT } else if hot { 0xffffff } else { INK };
    let desc = (h >= 50).then(|| short_row_desc(w.what)).flatten();
    if let Some(sub) = desc {
        c.text(w.label, [x + 2, y + 7, wide - 120, 20], 13, 600, fg, LINE);
        c.text(sub, [x + 2, y + 28, wide - 120, 18], 11, 400, if on { DIM } else { FAINT }, LINE);
    } else {
        c.text(w.label, [x + 2, y, wide - 112, h], 13, if hot && on { 600 } else { 400 }, fg, LINE);
    }

    // Sharp rectangular `OFF | ON` segmented toggle (`96 × 26`, 2px corner radius).
    let seg_w = 96;
    let seg_h = 26;
    let seg = [x + wide - seg_w, y + (h - seg_h) / 2, seg_w, seg_h];
    let half = seg_w / 2;
    let border = if !on { HAIRLINE_SOFT_ARGB } else if hot { BORDER_HOT_ARGB } else { BORDER_CRISP_ARGB };
    c.slate_panel(seg, INPUT_BG_ARGB, border);
    if set {
        let on_fill = if on { 0xff00_0000 | ACCENT } else { 0xff3b3526 };
        c.fill_rect_argb([seg[0] + half, seg[1] + 1, half - 1, seg_h - 2], on_fill);
    } else {
        let off_fill = if on { 0xff222733 } else { 0xff161922 };
        c.fill_rect_argb([seg[0] + 1, seg[1] + 1, half - 1, seg_h - 2], off_fill);
    }
    c.line_argb(seg[0] + half, seg[1] + 1, seg[0] + half, seg[1] + seg_h - 1, 1.0, HAIRLINE_ARGB);
    c.text(
        "OFF",
        [seg[0], seg[1], half, seg_h],
        10,
        700,
        if !on { FAINT } else if !set { INK } else { FAINT },
        LINE | DT_CENTER,
    );
    c.text(
        "ON",
        [seg[0] + half, seg[1], half, seg_h],
        10,
        700,
        if !on { FAINT } else if set { INK_DARK } else { FAINT },
        LINE | DT_CENTER,
    );
}

fn draw_row_dropdown(c: &Canvas, w: &Widget, value: &str, on: bool, hot: bool, open: bool) {
    let [x, y, wide, h] = w.at;
    if (hot || open) && on {
        c.fill_rect_argb([x - 8, y, wide + 16, h], PANEL_BG_ARGB);
    }
    c.line_argb(x, y + h, x + wide, y + h, 1.0, HAIRLINE_SOFT_ARGB);

    let box_w = if wide >= 600 { 248 } else { 224 };
    let box_h = 30;
    let fg = if !on { FAINT } else if hot || open { 0xffffff } else { INK };
    let desc = (h >= 50).then(|| short_row_desc(w.what)).flatten();
    if let Some(sub) = desc {
        c.text(w.label, [x + 2, y + 7, wide - box_w - 20, 20], 13, 600, fg, LINE);
        c.text(sub, [x + 2, y + 28, wide - box_w - 20, 18], 11, 400, if on { DIM } else { FAINT }, LINE);
    } else {
        c.text(w.label, [x + 2, y, wide - box_w - 16, h], 13, if (hot || open) && on { 600 } else { 400 }, fg, LINE);
    }

    // Flat rectangular dropdown trigger on the right.
    let bx = [x + wide - box_w, y + (h - box_h) / 2, box_w, box_h];
    let bg = if !on {
        0xff0d0f14
    } else if open || hot {
        PANEL_HOVER_ARGB
    } else {
        INPUT_BG_ARGB
    };
    let border = if !on {
        HAIRLINE_SOFT_ARGB
    } else if open {
        0xff00_0000 | ACCENT
    } else if hot {
        BORDER_HOT_ARGB
    } else {
        BORDER_CRISP_ARGB
    };
    c.slate_panel(bx, bg, border);
    c.text(value, [bx[0] + 10, bx[1], bx[2] - 32, bx[3]], 12, 600, if on { INK } else { FAINT }, LINE);
    c.text(
        if open { "\u{25b4}" } else { "\u{25be}" },
        [bx[0] + bx[2] - 24, bx[1], 18, bx[3]],
        12,
        700,
        if !on { FAINT } else if open || hot { ACCENT } else { DIM },
        LINE | DT_CENTER,
    );
}

fn draw_button(c: &Canvas, w: &Widget, s: &State, on: bool, hot: bool) {
    let is_primary = w.what == What::ProfileNew;
    let is_danger = w.what == What::ProfileDelete;
    let is_active_preset =
        (w.what == What::PresetFast && s.choices.recommended()) || (w.what == What::Safe && s.choices.safe());
    let needs_action = on
        && ((w.what == What::Warm && matches!(s.cache, CacheHealth::Warm(cc) if cc.listed) && s.choices.prepare)
            || (w.what == What::ToolsPagefile && s.pagefile.needs_attention()));

    if w.what == What::AdvancedToggle {
        let bg = if hot { PANEL_HOVER_ARGB } else { PANEL_BG_ARGB };
        let border = if s.advanced_engine { 0xff00_0000 | ACCENT } else if hot { BORDER_HOT_ARGB } else { BORDER_CRISP_ARGB };
        c.slate_panel(w.at, bg, border);
        if s.advanced_engine {
            c.fill_rect_argb([w.at[0], w.at[1], 2, w.at[3]], 0xff00_0000 | ACCENT);
        }
        let chevron = if s.advanced_engine { "\u{25be}" } else { "\u{25b8}" };
        c.text(w.label, [w.at[0] + 12, w.at[1], w.at[2] - 40, w.at[3]], 12, 600, if hot || s.advanced_engine { INK } else { SUBTEXT }, LINE);
        c.text(chevron, [w.at[0] + w.at[2] - 28, w.at[1], 20, w.at[3]], 13, 700, if s.advanced_engine { ACCENT } else { DIM }, LINE | DT_CENTER);
        return;
    }

    if is_primary && on {
        let fill = if hot { ACCENT_HOT } else { ACCENT };
        c.round_argb(w.at, 2, 0xff00_0000 | fill);
        c.text(w.label, w.at, 11, 700, INK_DARK, LINE | DT_CENTER);
        return;
    }

    let (fill, border, fg) = if !on {
        (0xff0d0f14, HAIRLINE_SOFT_ARGB, FAINT)
    } else if is_danger {
        if hot {
            (0xff00_0000 | CLOSE_HOT, 0xff00_0000 | DANGER_FG, INK)
        } else {
            (0x2200_0000 | CLOSE_HOT, 0xff00_0000 | CLOSE_HOT, DANGER_FG)
        }
    } else if is_active_preset {
        let col = if w.what == What::Safe { AMBER } else { GOOD };
        (if hot { 0x3000_0000 | col } else { 0x1c00_0000 | col }, 0xff00_0000 | col, col)
    } else if needs_action {
        if hot {
            (0xff00_0000 | ACCENT_HOT, 0xff00_0000 | ACCENT_HOT, INK_DARK)
        } else {
            (0x2000_0000 | ACCENT, 0xff00_0000 | ACCENT, ACCENT)
        }
    } else if hot {
        (PANEL_HOVER_ARGB, BORDER_HOT_ARGB, 0xffffff)
    } else {
        (PANEL_BG_ARGB, BORDER_CRISP_ARGB, INK)
    };
    c.slate_panel(w.at, fill, border);
    c.text(w.label, w.at, 11, 700, fg, LINE | DT_CENTER);
}

/// The left rail's help: a title, its text, and one live readout.
fn draw_help_block(c: &Canvas, title: &str, help: &str, readout: (&str, String, u32)) {
    c.line_argb(20, 304, 206, 304, 1.0, HAIRLINE_ARGB);
    let (x, w, y) = (20, 186, 318);
    c.fill_rect_argb([x, y + 3, 2, 12], 0xff00_0000 | ACCENT);
    c.text(&title.to_ascii_uppercase(), [x + 8, y, w - 8, 18], 10, 700, ACCENT, LINE);
    c.text(help, [x, y + 26, w, 162], 11, 400, SUBTEXT, DT_WORDBREAK | DT_END_ELLIPSIS);
    let (k, v, col) = readout;
    c.line_argb(x, 512, x + w, 512, 1.0, HAIRLINE_SOFT_ARGB);
    c.text(k, [x, 520, w, 16], 10, 700, FAINT, LINE);
    c.text(&v, [x, 536, w, 18], 11, 600, col, LINE);
}

fn draw_settings_help(c: &Canvas, s: &State, active_idx: Option<usize>) {
    if s.settings_sub == SettingsSub::Advanced {
        let idx = s.hot_adv_row.or(s.selected_adv);
        if let Some(k) = idx.and_then(|i| s.ini_keys.get(i)) {
            let help = if k.help.is_empty() { "No description in settings.ini." } else { k.help.as_str() };
            let now = s.choices.get(&k.key);
            draw_help_block(c, &k.label, help, ("KEY", format!("{} = {}", k.key, pretty_ini(s, &k.key, now)), if now == "default" { DIM } else { GOOD }));
        } else {
            draw_help_block(
                c,
                "settings.ini",
                "Every option larp reads for this game, as the F10 menu writes them. [untested] keys are the game's own settings larp passes on but has not checked one by one.",
                ("FILE", "data\\7952987A\\settings.ini".into(), DIM),
            );
        }
        return;
    }
    let Some(wgt) = active_idx.and_then(|i| WIDGETS.get(i)) else {
        c.line_argb(20, 304, 206, 304, 1.0, HAIRLINE_ARGB);
        return;
    };
    let ch = &s.choices;
    let readout = match wgt.what {
        What::Resolution | What::Hdr | What::DisplayMode => {
            let (ow, oh) = ch.effective_output();
            ("ASPECT", format!("{} ({:.2}:1)", aspect_label(ow, oh), ow as f64 / oh.max(1) as f64), GOOD)
        }
        What::Fsr | What::FsrVersion | What::Sharpen | What::Framegen | What::FramegenVersion => {
            if ch.upscaling() {
                let (rw, rh) = ch.render_size();
                ("RENDER", format!("{rw}\u{00d7}{rh} \u{2192} {}", ch.engine_label()), GOOD)
            } else {
                ("RENDER", "Game's own (2/3 of output)".into(), DIM)
            }
        }
        What::Quality => {
            let n = crate::quality::plan(&s.ini_keys, 1).len();
            let set = crate::quality::plan(&s.ini_keys, 1).iter().filter(|(k, _)| ch.get(k) != "default").count();
            ("KEYS", format!("{set} of {n} detail keys changed"), if set == 0 { DIM } else { ACCENT })
        }
        What::RayTracing => {
            let v: Vec<&str> = RT_KEYS.iter().map(|k| ch.get(k)).collect();
            ("RT_*", v.join(" \u{00b7} "), ACCENT)
        }
        What::Threads => ("CPU", format!("{} logical cores", std::thread::available_parallelism().map_or(0, usize::from)), GOOD),
        What::Budget => ("CARD", s.gpu.as_ref().map_or("Unknown".into(), |g| format!("{} MB VRAM", fmt_num(g.vram_mb as usize))), GOOD),
        What::PipelineWait => ("ENV", format!("LARP_PIPELINE_WAIT_MS={}", if ch.pipeline_wait { SAFE_WAIT_MS } else { "0" }), DIM),
        What::Prompts => ("ENV", format!("LARP_PROMPTS={}", PROMPT_STYLES[ch.prompts.min(3)].0), GOOD),
        What::Controls => ("ENV", format!("LARP_CONTROLS={}", CONTROL_MODES[ch.controls.min(2)].0), GOOD),
        What::Bonus | What::BonusApply => {
            if bonus_support() {
                ("LARP.EXE", "Bonus support: SUPPORTED".into(), GOOD)
            } else {
                ("LARP.EXE", "No bonus support: APPLY first".into(), AMBER)
            }
        }
        What::ToolsPagefile => (
            "ACTIVE",
            format!("{} / 32 GB+ rec.", s.pagefile.live_gb_text()),
            if s.pagefile.needs_attention() { AMBER } else { GOOD },
        ),
        _ => ("SHORTCUT", "Q/E tabs \u{00b7} Esc Home".into(), DIM),
    };
    draw_help_block(c, wgt.label, wgt.help, readout);
}

fn draw_advanced(c: &Canvas, s: &State) {
    c.text("ADVANCED \u{00b7} SETTINGS.INI", [260, 62, 400, 22], 12, 700, ACCENT, LINE);
    let changed = s.ini_keys.iter().filter(|k| s.choices.get(&k.key) != "default").count();
    c.text(
        &format!("{} keys \u{00b7} {changed} set \u{00b7} scroll for more \u{00b7} right-click resets to default", s.ini_keys.len()),
        [560, 62, 556, 22],
        11,
        400,
        DIM,
        LINE | DT_RIGHT,
    );
    c.line_argb(260, 94, 1116, 94, 1.0, HAIRLINE_ARGB);
    if s.ini_keys.is_empty() {
        c.text(
            "No settings.ini yet: larp writes data\\7952987A\\settings.ini at its first start.",
            [260, 120, 856, 22],
            12,
            400,
            AMBER,
            LINE,
        );
        return;
    }
    let visible = s.ini_keys.len().saturating_sub(s.adv_scroll).min(ADV_ROWS);
    for vis in 0..visible {
        let idx = s.adv_scroll + vis;
        let k = &s.ini_keys[idx];
        let r = adv_row_rect(vis);
        let open = s.open_dropdown.as_ref().is_some_and(|d| d.key == Some(idx));
        let hot = s.hot_adv_row == Some(idx) || open;
        if hot {
            c.fill_rect_argb([r[0] - 8, r[1], r[2] + 16, r[3]], PANEL_BG_ARGB);
        }
        c.line_argb(r[0], r[1] + r[3], r[0] + r[2], r[1] + r[3], 1.0, HAIRLINE_SOFT_ARGB);
        c.text(&k.label, [r[0] + 2, r[1], 330, r[3]], 12, if hot { 600 } else { 400 }, INK, LINE);
        c.text(&k.key, [r[0] + 340, r[1], 230, r[3]], 10, 400, FAINT, LINE);
        if k.section == "untested" {
            let chip = [r[0] + 572, r[1] + 9, 66, 16];
            c.slate_panel(chip, INPUT_BG_ARGB, BORDER_CRISP_ARGB);
            c.text("UNTESTED", chip, 8, 700, DIM, LINE | DT_CENTER);
        }
        let now = s.choices.get(&k.key);
        let bx = [r[0] + r[2] - 210, r[1] + 3, 210, r[3] - 6];
        c.slate_panel(
            bx,
            if hot { PANEL_HOVER_ARGB } else { INPUT_BG_ARGB },
            if open { 0xff00_0000 | ACCENT } else if hot { BORDER_HOT_ARGB } else { BORDER_CRISP_ARGB },
        );
        c.text(&pretty_ini(s, &k.key, now), [bx[0] + 10, bx[1], bx[2] - 32, bx[3]], 12, 600, if now == "default" { SUBTEXT } else { ACCENT }, LINE);
        c.text(if open { "\u{25b4}" } else { "\u{25be}" }, [bx[0] + bx[2] - 24, bx[1], 18, bx[3]], 12, 700, if hot { ACCENT } else { DIM }, LINE | DT_CENTER);
    }
    if s.ini_keys.len() > ADV_ROWS {
        let track = [1122, ADV_Y, 3, ADV_ROWS as i32 * ADV_ROW_H];
        c.fill_rect_argb(track, 0xff1b1f29);
        let thumb_h = ((track[3] as f64 * ADV_ROWS as f64) / s.ini_keys.len() as f64).round().max(18.0) as i32;
        let max_s = s.ini_keys.len().saturating_sub(ADV_ROWS).max(1);
        let thumb_y = track[1] + ((track[3] - thumb_h) as f64 * s.adv_scroll as f64 / max_s as f64).round() as i32;
        c.fill_rect_argb([track[0], thumb_y, 3, thumb_h], 0xff5a6375);
    }
    let first = s.adv_scroll + 1;
    let last = s.adv_scroll + visible;
    c.text(
        &format!("Showing {first}-{last} of {} \u{00b7} the F10 menu in game changes the same file", s.ini_keys.len()),
        [260, 520, 856, 20],
        11,
        400,
        DIM,
        LINE | DT_CENTER,
    );
}

fn draw_settings(c: &Canvas, s: &State) {
    c.fill_rect_argb([0, TOP_H, WIDTH, DOCK_Y - TOP_H], STAGE_BG_ARGB);
    c.fill_rect_argb([0, TOP_H, 226, DOCK_Y - TOP_H], SIDEBAR_BG_ARGB);
    c.line_argb(226, TOP_H, 226, DOCK_Y, 1.0, HAIRLINE_ARGB);
    c.text("CONFIGURATION", [20, 62, 186, 16], 10, 700, FAINT, LINE);
    let ch = &s.choices;

    match s.settings_sub {
        SettingsSub::Display => {
            c.text("DISPLAY & OUTPUT", [260, 62, 360, 22], 12, 700, ACCENT, LINE);
            c.text("Output size, HDR, frame rate, display mode & console", [560, 62, 556, 22], 11, 400, DIM, LINE | DT_RIGHT);
            c.line_argb(260, 94, 1116, 94, 1.0, HAIRLINE_ARGB);

            let info_box = [260, 444, 856, 104];
            c.slate_panel(info_box, PANEL_BG_ARGB, HAIRLINE_ARGB);
            c.fill_rect_argb([info_box[0], info_box[1], 2, info_box[3]], 0xff00_0000 | ACCENT);
            c.text("ACTIVE OUTPUT SUMMARY", [info_box[0] + 16, info_box[1] + 12, 300, 16], 10, 700, DIM, LINE);
            c.line_argb(info_box[0] + 16, info_box[1] + 34, info_box[0] + info_box[2] - 16, info_box[1] + 34, 1.0, HAIRLINE_SOFT_ARGB);
            let (out_w, out_h) = ch.effective_output();
            let render = if ch.upscaling() {
                let (rw, rh) = ch.render_size();
                format!("{rw}\u{00d7}{rh}")
            } else {
                "2/3 of output".into()
            };
            let monitor = primary_monitor_size();
            let cols = [
                ("OUTPUT", format!("{out_w}\u{00d7}{out_h}"), aspect_label(out_w, out_h).to_owned(), INK),
                (
                    "MONITOR",
                    monitor.map_or("Unknown".into(), |(w, h)| format!("{w}\u{00d7}{h}")),
                    if monitor == Some((out_w, out_h)) {
                        "Output matches".to_owned()
                    } else if monitor.is_some_and(|(w, h)| is_non_16_9(w, h)) {
                        "Not 16:9: game stays 16:9".to_owned()
                    } else {
                        "Scaled to fit".to_owned()
                    },
                    if monitor == Some((out_w, out_h)) { GOOD } else { AMBER },
                ),
                ("RENDER", render, if ch.upscaling() { format!("{} input", ch.engine_label()) } else { "Game's own upscaler".into() }, GOOD),
                ("HDR10", if ch.hdr { "On".into() } else { "Off".into() }, "Needs Windows HDR on".into(), if ch.hdr { GOOD } else { DIM }),
            ];
            let col_w = info_box[2] / 4;
            for (i, (k, v, sub, col)) in cols.into_iter().enumerate() {
                let cx = info_box[0] + i as i32 * col_w;
                if i > 0 {
                    c.line_argb(cx, info_box[1] + 44, cx, info_box[1] + info_box[3] - 14, 1.0, HAIRLINE_SOFT_ARGB);
                }
                c.text(k, [cx + 16, info_box[1] + 44, col_w - 24, 16], 10, 700, FAINT, LINE);
                c.text(&v, [cx + 16, info_box[1] + 64, col_w - 24, 22], 14, 700, col, LINE);
                c.text(&sub, [cx + 16, info_box[1] + 88, col_w - 24, 16], 11, 400, DIM, LINE);
            }
        }
        SettingsSub::Upscaling => {
            c.text("UPSCALING & QUALITY", [260, 62, 360, 22], 12, 700, ACCENT, LINE);
            c.text("FSR / DLSS, sharpening, frame generation, RT, textures & graphics quality", [520, 62, 596, 22], 11, 400, DIM, LINE | DT_RIGHT);
            c.line_argb(260, 94, 1116, 94, 1.0, HAIRLINE_ARGB);
        }
        SettingsSub::Engine => {
            c.text("ENGINE & MEMORY", [260, 62, 340, 22], 12, 700, ACCENT, LINE);
            c.text("Presets, compile threads, stream budget, pagefile & overrides", [520, 62, 596, 22], 11, 400, DIM, LINE | DT_RIGHT);
            c.line_argb(260, 94, 1116, 94, 1.0, HAIRLINE_ARGB);
            c.line_argb(688, 108, 688, 544, 1.0, HAIRLINE_SOFT_ARGB);

            if !s.advanced_engine {
                let sum = [260, 318, 416, 160];
                c.slate_panel(sum, PANEL_BG_ARGB, HAIRLINE_ARGB);
                c.text("ACTIVE ENGINE PROFILE", [sum[0] + 14, sum[1] + 12, 240, 16], 10, 700, DIM, LINE);
                c.line_argb(sum[0] + 14, sum[1] + 34, sum[0] + sum[2] - 14, sum[1] + 34, 1.0, HAIRLINE_SOFT_ARGB);
                let items = [
                    ("Pipeline wait budget", ch.pipeline_wait),
                    ("Two GPU queues", ch.two_queues),
                    ("Load mods folder", ch.mods),
                    ("Fast heap tables", ch.heap_tables),
                ];
                let mut ry = sum[1] + 42;
                for (name, on) in items {
                    c.fill_rect_argb([sum[0] + 16, ry + 7, 6, 6], 0xff00_0000 | if on { GOOD } else { FAINT });
                    c.text(name, [sum[0] + 30, ry, 250, 22], 12, 400, if on { INK } else { DIM }, LINE);
                    c.text(if on { "ON" } else { "OFF" }, [sum[0] + 300, ry, 100, 22], 11, 700, if on { GOOD } else { FAINT }, LINE | DT_RIGHT);
                    ry += 27;
                }
            }

            let pf_box = [700, 220, 416, 62];
            let pf_warn = s.pagefile.needs_attention();
            c.slate_panel(pf_box, PANEL_BG_ARGB, if pf_warn { 0xff00_0000 | AMBER } else { HAIRLINE_ARGB });
            c.fill_rect_argb([pf_box[0], pf_box[1], 2, pf_box[3]], 0xff00_0000 | if pf_warn { AMBER } else { GOOD });
            let pf_status = match s.pagefile.health() {
                PagefileHealth::Ok => ("Pagefile OK (32 GB+)", GOOD),
                PagefileHealth::PendingReboot => ("Restart Windows to apply", AMBER),
                PagefileHealth::Low => ("Below 32 GB recommended", AMBER),
            };
            c.text("WINDOWS PAGEFILE", [pf_box[0] + 14, pf_box[1] + 10, 150, 16], 10, 700, DIM, LINE);
            c.text(pf_status.0, [pf_box[0] + 168, pf_box[1] + 10, pf_box[2] - 182, 16], 11, 700, pf_status.1, LINE | DT_RIGHT);
            let pf_detail = format!(
                "Active {} \u{00b7} RAM {} \u{00b7} Free {} on {}",
                s.pagefile.live_gb_text(),
                pagefile::fmt_gb(s.pagefile.phys_mb),
                pagefile::fmt_gb(s.pagefile.free_mb),
                s.pagefile.drive
            );
            c.text(&pf_detail, [pf_box[0] + 14, pf_box[1] + 33, pf_box[2] - 28, 18], 11, 400, SUBTEXT, LINE);

            c.text("LAUNCH OVERRIDES", [700, 296, 416, 18], 10, 700, DIM, LINE);
            c.slate_panel([700, 318, 416, 36], INPUT_BG_ARGB, BORDER_CRISP_ARGB);
            c.text(
                "Semicolon-separated LARP_* variables (see docs\\environment-variables.md), applied over everything else.",
                [700, 360, 416, 40],
                11,
                400,
                DIM,
                DT_WORDBREAK,
            );
            c.text("TOOLS", [700, 456, 416, 18], 10, 700, DIM, LINE);
            c.text(
                "Logs, settings and the cache all stay in this folder: nothing goes to %LOCALAPPDATA%.",
                [700, 476, 416, 40],
                11,
                400,
                FAINT,
                DT_WORDBREAK,
            );
        }
        SettingsSub::Game => {
            c.text("GAME EXECUTABLE & STARTUP", [260, 62, 360, 22], 12, 700, ACCENT, LINE);
            let found = Path::new(&ch.exe).is_file();
            let (st_lbl, st_col) = if found { ("BINARY FOUND", GOOD) } else { ("NOT SELECTED", AMBER) };
            c.slate_panel([982, 61, 134, 22], PANEL_BG_ARGB, 0xff00_0000 | st_col);
            c.text(st_lbl, [982, 61, 134, 22], 10, 700, st_col, LINE | DT_CENTER);
            c.line_argb(260, 94, 1116, 94, 1.0, HAIRLINE_ARGB);
            c.slate_panel([260, 116, 732, 38], INPUT_BG_ARGB, BORDER_CRISP_ARGB);

            c.line_argb(260, 334, 1116, 334, 1.0, HAIRLINE_ARGB);
            c.text("SHADERS & PIPELINE CACHE", [260, 338, 340, 22], 12, 700, ACCENT, LINE);
            let (csum, ccol) = cache_summary(s.cache);
            c.text(&csum, [610, 338, 506, 22], 12, 700, ccol, LINE | DT_RIGHT);
            let (sh_val, sh_sub, sh_col, pl_val, pl_sub, pl_col) = match s.cache {
                CacheHealth::Checking => (
                    "Counting...".to_owned(),
                    "cache\\shaders".to_owned(),
                    SUBTEXT,
                    "Counting...".to_owned(),
                    "cache\\pipelines".to_owned(),
                    SUBTEXT,
                ),
                CacheHealth::Cold => (
                    "None yet".to_owned(),
                    "larp translates them as the game asks".to_owned(),
                    AMBER,
                    "None yet".to_owned(),
                    "The first start holds at the menu to make them".to_owned(),
                    AMBER,
                ),
                CacheHealth::Warm(cc) => (
                    format!("{} shaders", fmt_num(cc.shaders)),
                    "Translated DXIL kept in cache\\shaders".to_owned(),
                    GOOD,
                    format!("{} pipelines", fmt_num(cc.pipelines)),
                    if cc.listed {
                        "List kept: PRELOAD makes them all ahead".to_owned()
                    } else {
                        "No list yet: play once to make one".to_owned()
                    },
                    if cc.listed { GOOD } else { AMBER },
                ),
            };
            for (bx, title, val, sub, col) in [
                ([260, 364, 418, 82], "SHADER CACHE", sh_val, sh_sub, sh_col),
                ([698, 364, 418, 82], "PIPELINE CACHE", pl_val, pl_sub, pl_col),
            ] {
                c.slate_panel(bx, PANEL_BG_ARGB, HAIRLINE_ARGB);
                c.fill_rect_argb([bx[0], bx[1], 2, bx[3]], 0xff00_0000 | col);
                c.text(title, [bx[0] + 18, bx[1] + 12, bx[2] - 32, 16], 10, 700, DIM, LINE);
                c.text(&val, [bx[0] + 18, bx[1] + 32, bx[2] - 32, 26], 16, 700, col, LINE);
                c.text(&sub, [bx[0] + 18, bx[1] + 62, bx[2] - 32, 18], 11, 400, SUBTEXT, LINE);
            }
        }
        SettingsSub::Advanced => draw_advanced(c, s),
    }

    let active_idx = s
        .hot
        .filter(|&i| WIDGETS[i].scope == Scope::Settings(s.settings_sub))
        .or_else(|| s.selected.filter(|&i| WIDGETS[i].scope == Scope::Settings(s.settings_sub)))
        .or_else(|| first_inspectable(s.settings_sub));

    let has_progress = s.progress.is_some();
    let adv_count = s.ini_keys.len().to_string();
    for (n, w) in WIDGETS.iter().enumerate() {
        if !widget_visible(w, s) || !matches!(w.scope, Scope::Tab(Tab::Settings) | Scope::Settings(_)) {
            continue;
        }
        let on = usable(w.what, &s.choices, has_progress);
        let hot = s.hot == Some(n);
        match w.kind {
            Kind::SubTab => {
                let selected = sub_of(w.what) == Some(s.settings_sub);
                let count = match w.what {
                    What::SubDisplay => "5",
                    What::SubUpscaling => "7",
                    What::SubEngine => "10",
                    What::SubGame => "12",
                    What::SubAdvanced => adv_count.as_str(),
                    _ => "",
                };
                if selected {
                    c.fill_rect_argb(w.at, 0xff151922);
                    c.fill_rect_argb([w.at[0], w.at[1], 2, w.at[3]], 0xff00_0000 | ACCENT);
                    c.text(w.label, [w.at[0] + 20, w.at[1], w.at[2] - 46, w.at[3]], 13, 600, INK, LINE);
                    c.text(count, [w.at[0] + w.at[2] - 40, w.at[1], 24, w.at[3]], 10, 700, ACCENT, LINE | DT_RIGHT);
                } else {
                    if hot {
                        c.fill_rect_argb(w.at, 0xff12151c);
                    }
                    c.text(w.label, [w.at[0] + 20, w.at[1], w.at[2] - 46, w.at[3]], 13, 400, if hot { INK } else { SUBTEXT }, LINE);
                    c.text(count, [w.at[0] + w.at[2] - 40, w.at[1], 24, w.at[3]], 10, 600, FAINT, LINE | DT_RIGHT);
                }
            }
            Kind::Switch => draw_row_switch(c, w, switch_of(w.what, &s.choices).unwrap_or(false), on, hot),
            Kind::Dropdown => {
                let (all, at) = values_for(w.what, s);
                let val = all.get(at).map_or("", String::as_str);
                let open = s.open_dropdown.as_ref().is_some_and(|d| d.what == w.what);
                draw_row_dropdown(c, w, val, on, hot, open);
            }
            Kind::Button => draw_button(c, w, s, on, hot),
            _ => {}
        }
    }

    draw_settings_help(c, s, active_idx);
}

fn profile_row_rect(visible_idx: usize) -> [i32; 4] {
    [PROF_LIST_X, PROF_LIST_Y + visible_idx as i32 * (PROF_ROW_H + PROF_ROW_GAP), PROF_LIST_W, PROF_ROW_H]
}

fn profile_row_at(s: &State, x: i32, y: i32) -> Option<usize> {
    if s.tab != Tab::Profiles || s.profiles.is_empty() {
        return None;
    }
    let count = s.profiles.len().saturating_sub(s.profile_scroll).min(PROF_VISIBLE_ROWS);
    for vis in 0..count {
        let [rx, ry, rw, rh] = profile_row_rect(vis);
        if (rx..rx + rw).contains(&x) && (ry..ry + rh).contains(&y) {
            return Some(s.profile_scroll + vis);
        }
    }
    None
}

fn draw_profiles(c: &Canvas, s: &State) {
    c.fill_rect_argb([0, TOP_H, WIDTH, DOCK_Y - TOP_H], STAGE_BG_ARGB);

    c.text("SAVE PROFILES", [76, 66, 310, 22], 13, 700, ACCENT, LINE);
    c.text(
        "Separate save folders for separate runs",
        [76, 90, 310, 18],
        12,
        400,
        DIM,
        LINE,
    );
    c.line_argb(76, 114, 1076, 114, 1.0, HAIRLINE_ARGB);

    // Scrollable sharp profile rows.
    let active_name = profiles::display_name(&s.choices.save_profile);
    let visible = s.profiles.len().saturating_sub(s.profile_scroll).min(PROF_VISIBLE_ROWS);
    for vis in 0..visible {
        let idx = s.profile_scroll + vis;
        let p = &s.profiles[idx];
        let is_active = p.name.eq_ignore_ascii_case(&active_name);
        let hot = s.hot_profile_row == Some(idx);
        let r = profile_row_rect(vis);
        let bg = if is_active {
            0xff161a24
        } else if hot {
            PANEL_HOVER_ARGB
        } else {
            PANEL_BG_ARGB
        };
        let border = if is_active {
            BORDER_HOT_ARGB
        } else if hot {
            BORDER_CRISP_ARGB
        } else {
            HAIRLINE_ARGB
        };
        c.slate_panel(r, bg, border);
        if is_active {
            c.fill_rect_argb([r[0], r[1], 3, r[3]], 0xff00_0000 | ACCENT);
        }

        // Sharp rectangular initial badge.
        let av = [r[0] + 14, r[1] + 10, 36, 36];
        c.slate_panel(av, if is_active { 0xff00_0000 | ACCENT } else { INPUT_BG_ARGB }, if is_active { 0xff00_0000 | ACCENT } else { BORDER_CRISP_ARGB });
        let initial = p.name.chars().next().unwrap_or('P').to_ascii_uppercase().to_string();
        c.text(&initial, av, 14, 700, if is_active { INK_DARK } else { INK }, LINE | DT_CENTER);

        // Name + sharp status tags.
        c.text(&p.name, [r[0] + 64, r[1] + 9, 320, 20], 14, 700, INK, LINE);
        let mut bx = r[0] + 64 + (p.name.len() as i32 * 8 + 16).min(240);
        if is_active {
            let chip = [bx, r[1] + 10, 62, 18];
            c.slate_panel(chip, 0x2000_0000 | GOOD, 0xff00_0000 | GOOD);
            c.text("ACTIVE", chip, 9, 700, GOOD, LINE | DT_CENTER);
            bx += 70;
        }
        if p.is_default {
            let chip = [bx, r[1] + 10, 76, 18];
            c.slate_panel(chip, INPUT_BG_ARGB, BORDER_CRISP_ARGB);
            c.text("PROTECTED", chip, 9, 600, DIM, LINE | DT_CENTER);
        }

        // Subtitle with gamertag + save count/size.
        let save_desc = if p.files == 0 {
            "Empty (new game)".to_owned()
        } else {
            format!("{} \u{00b7} {} file{}", profiles::format_size(p.bytes), p.files, if p.files == 1 { "" } else { "s" })
        };
        let sub = format!("In-game: {} \u{00b7} {save_desc}", p.gamertag);
        c.text(&sub, [r[0] + 64, r[1] + 31, 600, 18], 11, 400, SUBTEXT, LINE);

        // Right-side indicator.
        c.text(
            if is_active { "SELECTED" } else { "CLICK TO SWITCH" },
            [r[0] + r[2] - 150, r[1], 134, r[3]],
            10,
            700,
            if is_active { ACCENT } else if hot { INK } else { FAINT },
            LINE | DT_RIGHT,
        );
    }

    if s.profiles.len() > PROF_VISIBLE_ROWS {
        let hint = format!(
            "Showing {}-{} of {} profiles (scroll wheel to browse)",
            s.profile_scroll + 1,
            (s.profile_scroll + visible).min(s.profiles.len()),
            s.profiles.len()
        );
        c.text(&hint, [76, 446, 1000, 18], 11, 400, DIM, LINE | DT_CENTER);
    }

    // Bottom selected profile action bar.
    let bar = [76, 480, 1000, 62];
    c.slate_panel(bar, SIDEBAR_BG_ARGB, HAIRLINE_ARGB);
    if let Some(p) = active_profile(&s.choices, &s.profiles) {
        c.text(&format!("Selected: {}", p.name), [bar[0] + 18, bar[1] + 11, 420, 18], 13, 700, INK, LINE);
        let storage = if p.is_default {
            r"data\7952987A\saves (protected)"
        } else {
            r"Swapped into saves\ when active (parked in save-profiles\)"
        };
        c.text(storage, [bar[0] + 18, bar[1] + 33, 420, 16], 11, 400, DIM, LINE);
    }

    // Draw Profile action buttons.
    let has_progress = s.progress.is_some();
    for (n, w) in WIDGETS.iter().enumerate() {
        if w.scope != Scope::Tab(Tab::Profiles) {
            continue;
        }
        let on = usable(w.what, &s.choices, has_progress);
        draw_button(c, w, s, on, s.hot == Some(n));
    }
}

fn mod_row_rect(visible_idx: usize) -> [i32; 4] {
    profile_row_rect(visible_idx)
}

/// The ON / OFF switch on a mod's row.
fn mod_switch_rect(visible_idx: usize) -> [i32; 4] {
    let r = mod_row_rect(visible_idx);
    [r[0] + r[2] - 96, r[1] + 15, 76, 26]
}

fn mod_row_at(s: &State, x: i32, y: i32) -> Option<usize> {
    if s.tab != Tab::Mods || s.mods.is_empty() || s.open_dropdown.is_some() {
        return None;
    }
    let count = s.mods.len().saturating_sub(s.mod_scroll).min(MOD_VISIBLE_ROWS);
    (0..count).find_map(|vis| {
        let [rx, ry, rw, rh] = mod_row_rect(vis);
        ((rx..rx + rw).contains(&x) && (ry..ry + rh).contains(&y)).then_some(s.mod_scroll + vis)
    })
}

/// The Mods tab's buttons that have a mod to act on (bits: selected, up,
/// down, settings), kept apart from `STATE` (read while it is held).
static MOD_BUTTONS: AtomicU32 = AtomicU32::new(0);

/// Notes which Mods buttons apply to the selection (call holding `STATE`).
fn note_mod_buttons(s: &State) {
    let bits = s.mod_selected.and_then(|i| s.mods.get(i).map(|m| (i, m))).map_or(0, |(i, m)| {
        let enabled_count = s.mods.iter().filter(|m| m.enabled).count();
        let mut b = 1;
        if m.enabled && i > 0 {
            b |= 2;
        }
        if m.enabled && i + 1 < enabled_count {
            b |= 4;
        }
        if home().ok().and_then(|h| crate::modlist::config_file(&h, m)).is_some() {
            b |= 8;
        }
        b
    });
    MOD_BUTTONS.store(bits, Ordering::Relaxed);
}

/// Whether the Mods tab's `what` button has a mod to act on.
fn with_mods_selection(what: What) -> bool {
    let bits = MOD_BUTTONS.load(Ordering::Relaxed);
    match what {
        What::ModUp => bits & 2 != 0,
        What::ModDown => bits & 4 != 0,
        What::ModConfig => bits & 8 != 0,
        _ => bits & 1 != 0,
    }
}

fn draw_mods(c: &Canvas, s: &State) {
    c.fill_rect_argb([0, TOP_H, WIDTH, DOCK_Y - TOP_H], STAGE_BG_ARGB);

    c.text("MODS", [76, 66, 360, 22], 13, 700, ACCENT, LINE);
    let (sub, sub_col) = if s.choices.mods {
        ("Loaded by larp from mods\\ at start, top to bottom \u{00b7} turned-off mods wait in mods\\disabled\\", DIM)
    } else {
        ("Mods are off: larp loads none (Settings \u{203a} Engine & Memory \u{203a} Load mods folder)", AMBER)
    };
    c.text(sub, [76, 90, 580, 18], 12, 400, sub_col, LINE);
    c.line_argb(76, 114, 1076, 114, 1.0, HAIRLINE_ARGB);

    if s.mods.is_empty() {
        c.text("No mods in mods\\ yet. + ADD MOD copies one in (.dll or .asi).", [76, 220, 1000, 24], 13, 400, SUBTEXT, LINE | DT_CENTER);
    }

    let mut order = 0;
    let visible = s.mods.len().saturating_sub(s.mod_scroll).min(MOD_VISIBLE_ROWS);
    for (idx, m) in s.mods.iter().enumerate() {
        if m.enabled {
            order += 1;
        }
        if idx < s.mod_scroll || idx >= s.mod_scroll + visible {
            continue;
        }
        let vis = idx - s.mod_scroll;
        let selected = s.mod_selected == Some(idx);
        let hot = s.hot_mod_row == Some(idx);
        let r = mod_row_rect(vis);
        let bg = if selected { 0xff161a24 } else if hot { PANEL_HOVER_ARGB } else { PANEL_BG_ARGB };
        let border = if selected { BORDER_HOT_ARGB } else if hot { BORDER_CRISP_ARGB } else { HAIRLINE_ARGB };
        c.slate_panel(r, bg, border);
        if selected {
            c.fill_rect_argb([r[0], r[1], 3, r[3]], 0xff00_0000 | ACCENT);
        }

        // Load order badge (a dash when off).
        let av = [r[0] + 14, r[1] + 10, 36, 36];
        let badge = if m.enabled { format!("{order}") } else { "\u{2013}".to_owned() };
        c.slate_panel(av, if m.enabled { INPUT_BG_ARGB } else { PANEL_BG_ARGB }, BORDER_CRISP_ARGB);
        c.text(&badge, av, 13, 700, if m.enabled { INK } else { FAINT }, LINE | DT_CENTER);

        c.text(&m.name, [r[0] + 64, r[1] + 9, 520, 20], 14, 700, if m.enabled { INK } else { DIM }, LINE);
        let mut parts = vec![m.file.clone(), crate::modlist::format_size(m.bytes)];
        if let Some(v) = &m.version {
            parts.push(format!("v{v}"));
        }
        let date = crate::modlist::format_date(m.modified);
        if !date.is_empty() {
            parts.push(date);
        }
        if !m.companions.is_empty() {
            parts.push(format!("+ {}", m.companions.join(", ")));
        }
        c.text(&parts.join(" \u{00b7} "), [r[0] + 64, r[1] + 31, 780, 18], 11, 400, SUBTEXT, LINE);

        // ON / OFF switch.
        let sw = mod_switch_rect(vis);
        let (fill, edge, label, fg) = if m.enabled {
            (0x2000_0000 | GOOD, 0xff00_0000 | GOOD, "ON", GOOD)
        } else {
            (INPUT_BG_ARGB, BORDER_CRISP_ARGB, "OFF", DIM)
        };
        c.slate_panel(sw, fill, edge);
        c.text(label, sw, 11, 700, fg, LINE | DT_CENTER);
    }

    if s.mods.len() > MOD_VISIBLE_ROWS {
        let hint = format!(
            "Showing {}-{} of {} mods (scroll wheel to browse)",
            s.mod_scroll + 1,
            (s.mod_scroll + visible).min(s.mods.len()),
            s.mods.len()
        );
        c.text(&hint, [76, 372, 1000, 16], 11, 400, DIM, LINE | DT_CENTER);
    }

    let bar = [76, 480, 1000, 62];
    c.slate_panel(bar, SIDEBAR_BG_ARGB, HAIRLINE_ARGB);
    if let Some(m) = s.mod_selected.and_then(|i| s.mods.get(i)) {
        c.text(&format!("Selected: {}", m.name), [bar[0] + 18, bar[1] + 11, 420, 18], 13, 700, INK, LINE);
        let state = if m.enabled { "On \u{00b7} loaded at the next start" } else { "Off \u{00b7} in mods\\disabled\\" };
        c.text(state, [bar[0] + 18, bar[1] + 33, 420, 16], 11, 400, DIM, LINE);
    } else {
        c.text("Click a mod to select it; its switch turns it on or off.", [bar[0] + 18, bar[1], 420, bar[3]], 12, 400, DIM, LINE);
    }

    let has_progress = s.progress.is_some();
    for (n, w) in WIDGETS.iter().enumerate() {
        if w.scope != Scope::Tab(Tab::Mods) {
            continue;
        }
        let on = usable(w.what, &s.choices, has_progress);
        let hot = s.hot == Some(n);
        // Kerosene (local build, not in git)
        match w.kind {
            Kind::Switch => draw_row_switch(c, w, switch_of(w.what, &s.choices).unwrap_or(false), on, hot),
            Kind::Dropdown => {
                let (all, at) = values_for(w.what, s);
                let val = all.get(at).map_or("", String::as_str);
                let open = s.open_dropdown.as_ref().is_some_and(|d| d.what == w.what);
                draw_row_dropdown(c, w, val, on, hot, open);
            }
            _ => draw_button(c, w, s, on, hot),
        }
    }
    let (k_line, k_col) = if !crate::kerosene::READY.load(Ordering::Acquire) {
        ("Kerosene: local build not found in kerosene\\ (ViceHook.dll, Kerosene.asi, data\\)".to_owned(), AMBER)
    } else if crate::kerosene::ON.load(Ordering::Acquire) {
        let key = crate::kerosene::key_name(crate::kerosene::KEY.load(Ordering::Acquire));
        (format!("Kerosene on \u{00b7} {key} opens and closes the menu in game \u{00b7} pad: RB + d-pad left"), GOOD)
    } else {
        ("Kerosene off \u{00b7} larp starts without it".to_owned(), DIM)
    };
    c.text(&k_line, [76, 446, 1000, 18], 11, 400, k_col, LINE | DT_CENTER);
}

/// The Online page: the mode, the name, the host's address and port, and how to play.
fn draw_online(c: &Canvas, s: &State) {
    c.fill_rect_argb([0, TOP_H, WIDTH, DOCK_Y - TOP_H], STAGE_BG_ARGB);
    let ch = &s.choices;

    c.text("ONLINE", [76, 66, 360, 22], 13, 700, ACCENT, LINE);
    let (sub, sub_col) = match ch.online_problem() {
        Some(problem) => (problem.to_owned(), AMBER),
        None if !ch.online_on() => ("Off: larp runs alone. Pick Host or Join to play with a friend.".to_owned(), DIM),
        None if ch.online_hosts() => ("LAUNCH starts your game and waits for your friend.".to_owned(), GOOD),
        None => (format!("LAUNCH starts your game and joins {}.", ch.online_peer.trim()), GOOD),
    };
    c.text(&sub, [76, 90, 1000, 18], 12, 400, sub_col, LINE);
    c.line_argb(76, 114, 1076, 114, 1.0, HAIRLINE_ARGB);

    let has_progress = s.progress.is_some();
    for (n, w) in WIDGETS.iter().enumerate() {
        if w.scope != Scope::Tab(Tab::Online) {
            continue;
        }
        let on = usable(w.what, ch, has_progress);
        let hot = s.hot == Some(n);
        match w.kind {
            Kind::Dropdown => {
                let (all, at) = values_for(w.what, s);
                let val = all.get(at).map_or("", String::as_str);
                let open = s.open_dropdown.as_ref().is_some_and(|d| d.what == w.what);
                draw_row_dropdown(c, w, val, on, hot, open);
            }
            Kind::Button => draw_button(c, w, s, on, hot),
            _ => {}
        }
    }

    // The fields (the EDIT controls sit inside these boxes).
    let joining = ch.online_on() && !ch.online_hosts();
    c.text("YOUR NAME", [76, 234, 560, 18], 10, 700, DIM, LINE);
    c.slate_panel([76, 256, 560, 40], INPUT_BG_ARGB, BORDER_CRISP_ARGB);
    c.text(
        if joining { "HOST'S ADDRESS (JOIN)" } else { "HOST'S ADDRESS (only to join)" },
        [76, 310, 400, 18],
        10,
        700,
        if joining { DIM } else { FAINT },
        LINE,
    );
    let peer_border = if joining && ch.online_peer.trim().is_empty() { 0xff00_0000 | AMBER } else { BORDER_CRISP_ARGB };
    c.slate_panel([76, 332, 400, 40], INPUT_BG_ARGB, peer_border);
    c.text("UDP PORT", [492, 310, 144, 18], 10, 700, DIM, LINE);
    let port_border =
        if crate::choices::online_port(&ch.online_port).is_none() { 0xff00_0000 | AMBER } else { BORDER_CRISP_ARGB };
    c.slate_panel([492, 332, 144, 40], INPUT_BG_ARGB, port_border);

    // What the last online run did.
    let last = online_last_line();
    c.text("LAST ONLINE RUN", [76, 444, 560, 18], 10, 700, FAINT, LINE);
    c.text(
        last.as_deref().unwrap_or("No online run yet."),
        [76, 464, 560, 92],
        11,
        400,
        SUBTEXT,
        DT_WORDBREAK | DT_END_ELLIPSIS,
    );

    // How to play: the right column.
    let panel = [676, 128, 400, 424];
    c.slate_panel(panel, PANEL_BG_ARGB, HAIRLINE_ARGB);
    let (x, w) = (panel[0] + 18, panel[2] - 36);
    c.fill_rect_argb([x, panel[1] + 20, 2, 12], 0xff00_0000 | ACCENT);
    c.text("HOW TO PLAY TOGETHER", [x + 8, panel[1] + 16, w - 8, 20], 10, 700, ACCENT, LINE);
    let port = crate::choices::online_port(&ch.online_port).unwrap_or(crate::choices::ONLINE_PORT);
    let address = online_address().map_or_else(|| "not connected".to_owned(), |ip| format!("{ip}:{port}"));
    c.text("THIS PC", [x, panel[1] + 46, w, 16], 10, 700, FAINT, LINE);
    c.text(&address, [x, panel[1] + 62, w, 22], 14, 700, INK, LINE);
    let steps = format!(
        "1. Both of you: this launcher, your own copy of the game. The larp build may differ.\n\
         2. One HOSTS and sends their address. Same house: the address above. Over the internet: \
         forward UDP {port} on the host's router and send the public IP, or use a VPN such as \
         Tailscale or ZeroTier and send that address.\n\
         3. The other picks JOIN and types it. Both press LAUNCH.\n\
         4. Each of you plays your own save (the one picked in Profiles, or with Y / triangle at the \
         start screen): the story is your own, the host's clock and weather are shared.\n\
         In game: {} opens the co-op menu (status, teleport to your friend).",
        ch.online_key_name()
    );
    c.text(&steps, [x, panel[1] + 96, w, panel[3] - 110], 11, 400, SUBTEXT, DT_WORDBREAK | DT_END_ELLIPSIS);
}

/// This PC's address on its network, looked up once a launcher run.
fn online_address() -> Option<std::net::IpAddr> {
    static FOUND: OnceLock<Option<std::net::IpAddr>> = OnceLock::new();
    *FOUND.get_or_init(crate::coop::lan_address)
}

/// The last line of co-op's log, read again at most every 2 seconds.
fn online_last_line() -> Option<String> {
    static LAST: Mutex<Option<(std::time::Instant, Option<String>)>> = Mutex::new(None);
    let mut last = LAST.lock().ok()?;
    if let Some((at, line)) = last.as_ref()
        && at.elapsed() < std::time::Duration::from_secs(2)
    {
        return line.clone();
    }
    let line = home().ok().and_then(|h| crate::coop::last_log_line(&h)).map(|l| match l.find("coop:") {
        Some(i) => l[i + 5..].trim().to_owned(),
        None => l,
    });
    *last = Some((std::time::Instant::now(), line.clone()));
    line
}

/// Puts `text` on the clipboard.
fn copy_to_clipboard(window: HWND, text: &str) -> bool {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    let wide = wide(text);
    // SAFETY: the clipboard opened for our window; a global block of the text's size,
    // handed to the system on success.
    unsafe {
        if OpenClipboard(window) == 0 {
            return false;
        }
        EmptyClipboard();
        let block = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
        let mut ok = false;
        if !block.is_null() {
            let at = GlobalLock(block) as *mut u16;
            if !at.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), at, wide.len());
                GlobalUnlock(block);
                ok = !SetClipboardData(CF_UNICODETEXT, block as _).is_null();
            }
            if !ok {
                GlobalFree(block);
            }
        }
        CloseClipboard();
        ok
    }
}

fn draw_bottom_dock(c: &Canvas, s: &State) {
    c.fill_rect_argb([0, DOCK_Y, WIDTH, DOCK_H], DOCK_BAR_ARGB);
    c.line_argb(0, DOCK_Y, WIDTH, DOCK_Y, 1.0, HAIRLINE_ARGB);

    if let Some((n, w)) = WIDGETS.iter().enumerate().find(|(_, w)| w.what == What::DockStatusArea) {
        draw_status_strip(c, s, n, w.at);
    }
    if let Some((n, w)) = WIDGETS.iter().enumerate().find(|(_, w)| w.what == What::DockPlay) {
        draw_play_button(c, s, n, w);
    }
}

fn draw_dropdown_popup(c: &Canvas, d: &OpenDropdown) {
    // Crisp Tactical Slate dropdown menu with subtle drop shadow & 1px amber border.
    let shadow = [d.popup_rect[0] - 1, d.popup_rect[1] + 3, d.popup_rect[2] + 2, d.popup_rect[3] + 3];
    c.round_argb(shadow, 2, 0x80050608);
    c.slate_panel(d.popup_rect, DROPDOWN_BG_ARGB, 0xff00_0000 | ACCENT);

    let vis = d.visible_count();
    for row_i in 0..vis {
        let idx = d.scroll + row_i;
        let Some(label) = d.items.get(idx) else { break };
        let item_rect = [
            d.popup_rect[0] + 4,
            d.popup_rect[1] + DROP_PAD + row_i as i32 * DROP_ITEM_H,
            d.popup_rect[2] - 8,
            DROP_ITEM_H - 2,
        ];
        let is_sel = idx == d.selected;
        let is_hot = d.hot_item == Some(idx);
        if is_hot {
            c.fill_rect_argb(item_rect, 0xff1e2432);
        } else if is_sel {
            c.fill_rect_argb(item_rect, 0xff171b24);
        }
        if is_sel {
            c.fill_rect_argb([item_rect[0], item_rect[1] + 3, 2, item_rect[3] - 6], 0xff00_0000 | ACCENT);
        }
        let fg = if is_hot || is_sel { INK } else { SUBTEXT };
        c.text(label, [item_rect[0] + 12, item_rect[1], item_rect[2] - 20, item_rect[3]], 12, if is_sel { 700 } else { 400 }, fg, LINE);
    }

    // Minimal rectangular scrollbar thumb when list exceeds visible height.
    if d.items.len() > vis {
        let track_x = d.popup_rect[0] + d.popup_rect[2] - 4;
        let track_y = d.popup_rect[1] + DROP_PAD;
        let track_h = d.popup_rect[3] - DROP_PAD * 2;
        let thumb_h = ((track_h as f64 * vis as f64) / d.items.len() as f64).round().max(18.0) as i32;
        let max_s = d.max_scroll().max(1);
        let thumb_y = track_y + ((track_h - thumb_h) as f64 * d.scroll as f64 / max_s as f64).round() as i32;
        c.fill_rect_argb([track_x, thumb_y, 2, thumb_h], 0xff5a6375);
    }
}

fn draw(c: &Canvas, s: &State) {
    let a = assets();
    if s.tab == Tab::Play && a.background != 0 {
        c.image(a.background, [0, 0, WIDTH, HEIGHT]);
    } else {
        c.fill_rect_argb([0, 0, WIDTH, HEIGHT], 0xff00_0000 | STAGE_RGB);
    }

    match s.tab {
        Tab::Play => draw_play_hub(c, s),
        Tab::Settings => {
            draw_settings(c, s);
            draw_bottom_dock(c, s);
        }
        Tab::Profiles => {
            draw_profiles(c, s);
            draw_bottom_dock(c, s);
        }
        Tab::Mods => {
            draw_mods(c, s);
            draw_bottom_dock(c, s);
        }
        Tab::Online => {
            draw_online(c, s);
            draw_bottom_dock(c, s);
        }
    }

    draw_top_bar(c, s);

    if let Some(drop) = &s.open_dropdown {
        draw_dropdown_popup(c, drop);
    }

    // Crisp 1px outer border around the frameless window.
    c.stroke_round_argb([0, 0, WIDTH - 1, HEIGHT - 1], 0, 1.0, 0xff292d36);
}

fn paint(window: HWND) {
    let mut p = PAINTSTRUCT::default();
    // SAFETY: one off-screen painting of our window, blitted once to prevent flicker.
    unsafe {
        let dc = BeginPaint(window, &mut p);
        let (w, h) = (px(WIDTH), px(HEIGHT));
        let memory = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(memory, bitmap);
        let night = CreateSolidBrush(colour(NIGHT_RGB));
        FillRect(memory, &RECT { left: 0, top: 0, right: w, bottom: h }, night);
        DeleteObject(night);
        SetBkMode(memory, TRANSPARENT as i32);
        let mut graphics = null_mut();
        if GdipCreateFromHDC(memory, &mut graphics) == Ok {
            GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
            GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
            let canvas = Canvas { graphics, dc: memory };
            with(|s| draw(&canvas, s));
            GdipDeleteGraphics(graphics);
        }
        BitBlt(dc, 0, 0, w, h, memory, 0, 0, SRCCOPY);
        SelectObject(memory, old);
        DeleteObject(bitmap);
        DeleteDC(memory);
        EndPaint(window, &p);
    }
}

fn again(window: HWND) {
    // SAFETY: our window.
    unsafe { InvalidateRect(window, null(), 0) };
}

fn sync_edits(window: HWND, tab: Tab, sub: SettingsSub) {
    // SAFETY: child EDIT controls of our window; only shown on the sub-tab that hosts them.
    unsafe {
        let exe = GetDlgItem(window, EXE);
        let extra = GetDlgItem(window, EXTRA);
        if !exe.is_null() {
            ShowWindow(exe, if tab == Tab::Settings && sub == SettingsSub::Game { SW_SHOW } else { SW_HIDE });
        }
        if !extra.is_null() {
            ShowWindow(extra, if tab == Tab::Settings && sub == SettingsSub::Engine { SW_SHOW } else { SW_HIDE });
        }
        for id in [ONLINE_NAME, ONLINE_PEER, ONLINE_PORT] {
            let edit = GetDlgItem(window, id);
            if !edit.is_null() {
                ShowWindow(edit, if tab == Tab::Online { SW_SHOW } else { SW_HIDE });
            }
        }
    }
}

fn flush_extra_if_leaving_engine(window: HWND, was_engine: bool) {
    if !was_engine {
        return;
    }
    let typed = text(window, EXTRA).trim().to_owned();
    let changed = with(|s| {
        if s.choices.extra != typed {
            s.choices.extra = typed;
            true
        } else {
            false
        }
    })
    .unwrap_or(false);
    if changed {
        refresh_cache(window);
    }
}

fn switch_tab(window: HWND, tab: Tab) {
    let was_engine = with(|s| s.tab == Tab::Settings && s.settings_sub == SettingsSub::Engine).unwrap_or(false);
    let sub = with(|s| {
        if s.tab == tab {
            return None;
        }
        s.tab = tab;
        s.hot = None;
        s.hot_profile_row = None;
        s.hot_mod_row = None;
        s.open_dropdown = None;
        if tab == Tab::Settings {
            s.selected = first_inspectable(s.settings_sub);
        }
        Some(s.settings_sub)
    })
    .flatten();
    if tab == Tab::Mods {
        refresh_mods(window);
    }
    if let Some(sub) = sub {
        flush_extra_if_leaving_engine(window, was_engine);
        sync_edits(window, tab, sub);
        // SAFETY: return focus to main window so Q/E/Enter/Esc keep working cleanly.
        unsafe { SetFocus(window) };
        again(window);
    }
}

fn switch_settings_sub(window: HWND, sub: SettingsSub) {
    let was_engine = with(|s| s.tab == Tab::Settings && s.settings_sub == SettingsSub::Engine).unwrap_or(false);
    let changed = with(|s| {
        if s.tab == Tab::Settings && s.settings_sub == sub {
            return false;
        }
        s.tab = Tab::Settings;
        s.settings_sub = sub;
        s.hot = None;
        s.open_dropdown = None;
        s.selected = first_inspectable(sub);
        true
    })
    .unwrap_or(false);
    if changed {
        flush_extra_if_leaving_engine(window, was_engine && sub != SettingsSub::Engine);
        sync_edits(window, Tab::Settings, sub);
        // SAFETY: keep keyboard shortcuts active.
        unsafe { SetFocus(window) };
        again(window);
    }
}

fn text(window: HWND, id: i32) -> String {
    let mut buffer = vec![0u16; 4096];
    // SAFETY: a control of our window, and the buffer's length.
    let n = unsafe { GetWindowTextW(GetDlgItem(window, id), buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..n.max(0) as usize])
}

fn set_text(window: HWND, id: i32, text: &str) {
    // SAFETY: a control of our window, a NUL-terminated text.
    unsafe { SetWindowTextW(GetDlgItem(window, id), wide(text).as_ptr()) };
}

pub(super) fn status(window: HWND, text: &str) {
    with(|s| s.status = text.to_owned());
    again(window);
}

pub(super) fn progress(window: HWND, p: Option<Progress>) {
    with(|s| s.progress = p);
    again(window);
}

pub(super) fn cache_updated(window: HWND, health: CacheHealth) {
    with(|s| s.cache = health);
    again(window);
}

fn refresh_cache(window: HWND) {
    with(|s| s.cache = CacheHealth::Checking);
    again(window);
    probe_cache(window);
}

pub(super) fn say(window: HWND, text: &str) {
    // SAFETY: NUL-terminated texts.
    unsafe { MessageBoxW(window, wide(text).as_ptr(), wide("LARP Launcher").as_ptr(), MB_OK | MB_ICONWARNING) };
}

pub(super) fn hide(window: HWND) {
    // SAFETY: our window.
    unsafe { ShowWindow(window, SW_HIDE) };
}

pub(super) fn done(window: HWND, code: u32, job: Job) {
    // SAFETY: a message to our window (gone: not delivered).
    unsafe { PostMessageW(window, DONE, code as WPARAM, job as LPARAM) };
}

fn chosen(window: HWND) -> Choices {
    let (exe, extra) = (text(window, EXE), text(window, EXTRA));
    let (name, peer, port) = (text(window, ONLINE_NAME), text(window, ONLINE_PEER), text(window, ONLINE_PORT));
    with(|s| {
        s.choices.exe = exe.trim().trim_matches('"').to_owned();
        s.choices.extra = extra.trim().to_owned();
        s.choices.online_name = crate::choices::online_name(&name);
        s.choices.online_peer = peer.trim().to_owned();
        s.choices.online_port = port.trim().to_owned();
        s.choices.clone()
    })
    .unwrap_or_default()
}

fn show(window: HWND, c: Choices) {
    set_text(window, EXE, &c.exe);
    set_text(window, EXTRA, &c.extra);
    set_text(window, ONLINE_NAME, &c.online_name);
    set_text(window, ONLINE_PEER, &c.online_peer);
    set_text(window, ONLINE_PORT, &c.online_port);
    with(|s| s.choices = c);
    again(window);
}

fn browse(window: HWND) {
    let mut file = vec![0u16; 1024];
    let filter = wide(&format!("The game ({TITLE})\0{TITLE}\0Programs\0*.exe\0"));
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: a filled description whose buffers outlive the call.
    if unsafe { GetOpenFileNameW(&mut dialog) } != 0 {
        let n = file.iter().position(|&c| c == 0).unwrap_or(0);
        let picked = String::from_utf16_lossy(&file[..n]);
        set_text(window, EXE, &picked);
        with(|s| {
            s.choices.exe = picked;
            if s.status.starts_with("Choose the game") {
                s.status = "Ready.".to_owned();
            }
        });
        refresh_profiles(window);
        refresh_cache(window);
        again(window);
    }
}

/// The visible widget at `(x, y)` (96-DPI logical coordinates) for `s`.
fn under(s: &State, x: i32, y: i32) -> Option<usize> {
    WIDGETS.iter().position(|w| {
        widget_visible(w, s) && (w.at[0]..w.at[0] + w.at[2]).contains(&x) && (w.at[1]..w.at[1] + w.at[3]).contains(&y)
    })
}

fn open_pagefile_helper(window: HWND) {
    let info = with(|s| {
        s.pagefile = pagefile::probe();
        s.pagefile.clone()
    });
    let Some(info) = info else { return };
    let msg = pagefile::assist(window, &info);
    let refreshed = pagefile::probe();
    with(|s| {
        s.pagefile = refreshed;
        if let Some(m) = msg {
            s.status = m;
        }
    });
    again(window);
}

fn apply_dropdown_choice(window: HWND, what: What, key: Option<usize>, idx: usize) {
    let save_now = with(|s| {
        if what == What::AdvRow {
            if let Some(k) = key.and_then(|i| s.ini_keys.get(i)).cloned() {
                let now = s.choices.get(&k.key).to_owned();
                let mut values = k.values.clone();
                if !values.contains(&now) {
                    values.push(now);
                }
                if let Some(v) = values.get(idx) {
                    s.choices.set(&k.key, v);
                    s.status = format!("{} = {v}", k.key);
                }
            }
        } else {
            choose_for(what, idx, s);
        }
        s.open_dropdown = None;
        if what == What::HomeProfile {
            let active = profiles::display_name(&s.choices.save_profile);
            s.status = format!("Active save profile: {active}");
            Some(s.choices.clone())
        } else {
            None
        }
    })
    .flatten();
    if let Some(c) = save_now {
        match keep(&c) {
            Result::Ok(Some(note)) => status(window, &note),
            Result::Ok(None) => {}
            Err(e) => say(window, &format!("The save profile could not be switched: {e:#}")),
        }
        refresh_profiles(window);
    }
    again(window);
}

fn pressed(window: HWND, n: usize, back: bool) {
    let w = &WIDGETS[n];
    if !with(|s| usable(w.what, &s.choices, s.progress.is_some())).unwrap_or(false) {
        return;
    }
    match w.kind {
        Kind::Tab => {
            if let Some(tab) = tab_of(w.what) {
                switch_tab(window, tab);
            }
            return;
        }
        Kind::SubTab => {
            if let Some(sub) = sub_of(w.what) {
                switch_settings_sub(window, sub);
            }
            return;
        }
        Kind::GpuPill => {
            let switched = with(|s| {
                s.open_dropdown = None;
                if s.gpus.len() < 2 {
                    return None;
                }
                let cur = s
                    .gpu
                    .as_ref()
                    .and_then(|g| s.gpus.iter().position(|a| a.name == g.name && a.device_id == g.device_id))
                    .unwrap_or(0);
                let len = s.gpus.len();
                let next_i = if back { (cur + len - 1) % len } else { (cur + 1) % len };
                let next = s.gpus[next_i].clone();
                s.gpu = Some(next.clone());
                s.choices.adapter = next.name.clone();
                s.choices.apply_vendor_defaults(&next);
                s.status = format!("Selected GPU: {} \u{2014} vendor defaults applied.", next.name);
                Some(s.choices.clone())
            })
            .flatten();
            if let Some(c) = switched {
                let _ = keep(&c);
                again(window);
            }
            return;
        }
        Kind::WinBtn => {
            // SAFETY: our own window.
            unsafe {
                match w.what {
                    What::Minimize => {
                        ShowWindow(window, SW_MINIMIZE);
                    }
                    What::Close => {
                        PostMessageW(window, WM_CLOSE, 0, 0);
                    }
                    _ => {}
                }
            }
            return;
        }
        Kind::HomeCardLink => {
            switch_tab(window, Tab::Profiles);
            return;
        }
        Kind::HomeCard | Kind::BottomLink => {
            if w.kind == Kind::BottomLink && with(|s| s.progress.is_some()).unwrap_or(false) {
                return;
            }
            if w.what == What::HomeDisplayCard {
                switch_settings_sub(window, SettingsSub::Display);
                return;
            }
            let missing = with(|s| !Path::new(&s.choices.exe).is_file()).unwrap_or(false);
            if missing {
                browse(window);
            } else if with(|s| s.pagefile.needs_attention()).unwrap_or(false) {
                open_pagefile_helper(window);
            } else {
                switch_settings_sub(window, SettingsSub::Game);
            }
            return;
        }
        Kind::Dropdown | Kind::CompactDropdown => {
            if back {
                // Right-click steps backward.
                let next_idx = with(|s| {
                    let (all, at) = values_for(w.what, s);
                    let len = all.len().max(1);
                    (at + len - 1) % len
                })
                .unwrap_or(0);
                apply_dropdown_choice(window, w.what, None, next_idx);
                return;
            }
            with(|s| {
                s.selected = Some(n);
                if s.open_dropdown.as_ref().is_some_and(|d| d.what == w.what) {
                    s.open_dropdown = None;
                } else {
                    s.open_dropdown = build_dropdown(w, s);
                }
            });
            again(window);
            return;
        }
        Kind::Switch if w.what == What::Kerosene => {
            with(|s| {
                s.selected = Some(n);
                s.open_dropdown = None;
            });
            toggle_kerosene(window);
            return;
        }
        Kind::Switch => {
            with(|s| {
                s.selected = Some(n);
                s.open_dropdown = None;
                toggle(w.what, &mut s.choices);
            });
        }
        Kind::Button => {
            with(|s| s.open_dropdown = None);
            act(window, w.what);
        }
    }
    again(window);
}

fn open_folder_in_explorer(window: HWND, dir: &Path, label: &str) {
    if let Err(e) = std::fs::create_dir_all(dir) {
        say(window, &format!("Could not create {label} folder {}: {e:#}", dir.display()));
        return;
    }
    let path = dir.to_string_lossy().replace('/', "\\");
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    let verb = wide("open");
    let target = wide(path);
    // SAFETY: STA COM init + standard Win32 ShellExecuteW on an existing directory.
    let rc = unsafe {
        let _ = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        ShellExecuteW(window, verb.as_ptr(), target.as_ptr(), null(), null(), SW_SHOWNORMAL) as isize
    };
    if rc > 32 {
        status(window, &format!("Opened {label} folder: {path}"));
        return;
    }
    match std::process::Command::new("explorer.exe").arg(path).spawn() {
        Result::Ok(_) => status(window, &format!("Opened {label} folder: {path}")),
        Err(e) => say(window, &format!("Could not open {label} folder ({path}): ShellExecuteW={rc}, explorer={e}")),
    }
}

fn open_logs_folder(window: HWND) {
    let logs = match home() {
        Result::Ok(h) => h.join("logs"),
        Err(e) => {
            say(window, &format!("Could not locate the logs folder: {e:#}"));
            return;
        }
    };
    open_folder_in_explorer(window, &logs, "logs");
}

/// Kerosene (local build, not in git): on or off.
fn toggle_kerosene(window: HWND) {
    let Result::Ok(h) = home() else { return };
    let on = !crate::kerosene::enabled(&h);
    match crate::kerosene::set_enabled(&h, on) {
        Result::Ok(()) if on => {
            let key = crate::kerosene::key_name(crate::kerosene::KEY.load(Ordering::Acquire));
            let mods_off = with(|s| !s.choices.mods).unwrap_or(false);
            if mods_off {
                status(window, "Kerosene on, but Load mods folder is off (Settings \u{203a} Engine & Memory): larp will not load it.");
            } else {
                status(window, &format!("Kerosene on: {key} opens and closes the menu at the next start."));
            }
        }
        Result::Ok(()) => status(window, "Kerosene off: larp starts without it."),
        Err(e) => say(window, &format!("Kerosene: {e}")),
    }
    refresh_mods(window);
}

fn refresh_mods(window: HWND) {
    let mut list = home().map(|h| crate::modlist::list(&h)).unwrap_or_default();
    // Kerosene (local build, not in git): its files have their own switch.
    list.retain(|m| !crate::kerosene::is_own_file(&m.file));
    if let Result::Ok(h) = home() {
        crate::kerosene::refresh(&h);
    }
    with(|s| {
        let keep = s.mod_selected.and_then(|i| s.mods.get(i)).map(|m| m.name.to_ascii_lowercase());
        s.mods = list;
        s.mod_selected = keep.and_then(|k| s.mods.iter().position(|m| m.name.to_ascii_lowercase() == k));
        let max_s = s.mods.len().saturating_sub(MOD_VISIBLE_ROWS);
        s.mod_scroll = s.mod_scroll.min(max_s);
        if let Some(i) = s.mod_selected {
            if i < s.mod_scroll {
                s.mod_scroll = i;
            } else if i >= s.mod_scroll + MOD_VISIBLE_ROWS {
                s.mod_scroll = i + 1 - MOD_VISIBLE_ROWS;
            }
        }
        note_mod_buttons(s);
    });
    again(window);
}

fn selected_mod() -> Option<crate::modlist::ModInfo> {
    with(|s| s.mod_selected.and_then(|i| s.mods.get(i)).cloned()).flatten()
}

fn mod_result(window: HWND, done: Result<(), String>, ok: &str) {
    match done {
        Result::Ok(()) => status(window, ok),
        Err(e) => say(window, &format!("Not done: {e}")),
    }
    refresh_mods(window);
}

fn toggle_mod(window: HWND) {
    let (Some(m), Result::Ok(h)) = (selected_mod(), home()) else { return };
    let on = !m.enabled;
    let done = crate::modlist::set_enabled(&h, &m, on);
    let word = if on { "on" } else { "off" };
    mod_result(window, done, &format!("{} turned {word} (at the next start).", m.name));
}

fn move_mod(window: HWND, up: bool) {
    let (Some(m), Result::Ok(h)) = (selected_mod(), home()) else { return };
    let done = crate::modlist::move_mod(&h, &m.file, up);
    mod_result(window, done, &format!("{} moved {} in the load order.", m.name, if up { "up" } else { "down" }));
}

fn open_mod_config(window: HWND) {
    let (Some(m), Result::Ok(h)) = (selected_mod(), home()) else { return };
    let Some(file) = crate::modlist::config_file(&h, &m) else {
        say(window, &format!("{} has no settings file.", m.name));
        return;
    };
    if !file.exists() {
        say(window, &format!("{} is made by the mod at its first start in game.", file.display()));
        return;
    }
    let path = file.to_string_lossy().into_owned();
    if !shell_open(window, &path) {
        let _ = std::process::Command::new("notepad.exe").arg(&path).spawn();
    }
}

fn remove_mod(window: HWND) {
    let (Some(m), Result::Ok(h)) = (selected_mod(), home()) else { return };
    let files = std::iter::once(m.file.clone()).chain(m.companions.iter().cloned()).collect::<Vec<_>>().join(", ");
    let prompt = format!("Send the mod \"{}\" to the Recycle Bin?\n\n{files}", m.name);
    // SAFETY: a standard Yes/No box over our window.
    let answer = unsafe {
        MessageBoxW(window, wide(&prompt).as_ptr(), wide("Remove Mod").as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2)
    };
    if answer != IDYES {
        return;
    }
    let done = crate::modlist::remove(&h, &m);
    with(|s| {
        s.mod_selected = None;
        note_mod_buttons(s);
    });
    mod_result(window, done, &format!("{} sent to the Recycle Bin.", m.name));
}

fn add_mod(window: HWND) {
    let Result::Ok(h) = home() else { return };
    let mut file = vec![0u16; 1024];
    let filter = wide("Mods (*.dll, *.asi)\0*.dll;*.asi\0");
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: a filled description whose buffers outlive the call.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return;
    }
    let n = file.iter().position(|&c| c == 0).unwrap_or(0);
    let picked = PathBuf::from(String::from_utf16_lossy(&file[..n]));
    match crate::modlist::add(&h, &picked) {
        Result::Ok(name) => {
            refresh_mods(window);
            with(|s| {
                s.mod_selected = s.mods.iter().position(|m| m.file == name);
                note_mod_buttons(s);
            });
            status(window, &format!("{name} added to mods\\ (loaded at the next start)."));
        }
        Err(e) => say(window, &format!("The mod was not added: {e}")),
    }
    again(window);
}

fn refresh_profiles(window: HWND) {
    let (title_dir, list) = load_save_profiles();
    with(|s| {
        s.title_data_dir = title_dir;
        if !profiles::is_default_name(&s.choices.save_profile)
            && !list.iter().any(|p| p.name.eq_ignore_ascii_case(&s.choices.save_profile))
        {
            s.choices.save_profile.clear();
        }
        s.profiles = list;
        let max_s = s.profiles.len().saturating_sub(PROF_VISIBLE_ROWS);
        s.profile_scroll = s.profile_scroll.min(max_s);
    });
    again(window);
}

/// Reads larp's settings.ini keys again (the Advanced page's list).
fn refresh_ini(window: HWND) {
    let keys = crate::settings_ini().map(|p| crate::ini::read(&p).0).unwrap_or_default();
    with(|s| {
        s.ini_keys = keys;
        s.title_defaults = crate::title_defaults();
        s.adv_scroll = s.adv_scroll.min(s.ini_keys.len().saturating_sub(ADV_ROWS));
        s.dittosr = crate::has_dittosr();
    });
    again(window);
}

/// Starts Save Garage (NotHGM, GPL-3.0) from `tools\SaveGarage`.
fn open_save_garage(window: HWND) {
    let Result::Ok(home) = home() else { return };
    match crate::ps5_import::start_save_garage(&home, true, false) {
        Result::Ok(()) => {
            status(window, "Save Garage started: its page opens in your browser.");
            say(
                window,
                "Save Garage (by NotHGM, github.com/NotHGM/save-garage) is starting; its page opens in your browser. \
                 Keep its console window open while you use it; closing it stops Save Garage.\n\n\
                 1. Pick PS5, then sign in to GarlicSaves (a free account).\n\
                 2. Start pairing; on the PS5: Settings > System > System Software > Data Transfer > Save Garage Pairing.\n\
                 3. Download save (the PS5 on its home screen, the game closed).\n\
                 4. For each save: Use this save on an Xbox, VIctory or Whiplash > Whiplash > Only its slot folder > Download the folder.\n\
                 5. Back here: IMPORT PS5 SAVE and pick those zips (several at once).",
            );
        }
        Err(e) => say(window, &e),
    }
}

/// Lists the selected profile's story saves, lets the player pick one and
/// edits it in the launcher's own editor window. Save Garage's engine
/// (NotHGM, GPL-3.0) does the reading and writing, with no window of its own.
fn edit_save(window: HWND) {
    let Some(title_dir) = require_title_data_dir(window) else { return };
    let Result::Ok(home) = home() else { return };
    let profile = with(|s| s.choices.save_profile.clone()).unwrap_or_default();
    status(window, "Reading the profile's saves...");
    let listed = match crate::save_editor::list(&home, &title_dir, &profile) {
        Result::Ok(l) => l,
        Err(e) => {
            status(window, "The saves could not be read.");
            crate::save_editor::finish();
            say(window, &e);
            return;
        }
    };
    status(window, "Pick the save to edit.");
    let Some(n) = pick_save(window, &listed.saves) else {
        status(window, "");
        crate::save_editor::finish();
        return;
    };
    let save = &listed.saves[n];
    status(window, &format!("Reading {}...", save.slot));
    let loaded = match crate::save_editor::load(&profile, &listed, save) {
        Result::Ok(l) => l,
        Err(e) => {
            status(window, "The save could not be read.");
            crate::save_editor::finish();
            say(window, &e);
            return;
        }
    };
    status(window, &format!("Editing {}.", save.slot));
    let Some(choices) = crate::editor_dialog::edit(window, &loaded, &profile) else {
        status(window, "Save editor closed; nothing changed.");
        crate::save_editor::finish();
        return;
    };
    status(window, &format!("Writing the edits into {}...", save.slot));
    let result = crate::save_editor::save(&home, &title_dir, &loaded, &choices);
    crate::save_editor::finish();
    match result {
        Result::Ok(done) => {
            refresh_profiles(window);
            status(window, &format!("Edited {} saved into \"{}\".", done.slot, done.profile));
            say(
                window,
                &format!(
                    "The edited save \"{}\" ({}) is now in the profile \"{}\" (version v{}).\n\n\
                     Backup of the profile before the change:\n{}\n\n\
                     Start the game and load that slot. To undo, unzip the backup over the profile's saves folder.",
                    done.title,
                    done.slot,
                    done.profile,
                    done.version,
                    done.backup.display()
                ),
            );
        }
        Err(e) => {
            status(window, "The edits were not saved.");
            say(window, &e);
        }
    }
}

/// A menu of the saves at the cursor; the index picked.
fn pick_save(window: HWND, saves: &[crate::save_editor::Save]) -> Option<usize> {
    let labels: Vec<String> = saves
        .iter()
        .map(|s| {
            let slot = if s.slot == "SARC0015" { "Autosave".to_owned() } else { s.slot.clone() };
            let mut label = format!("{slot}  \u{00b7}  {}  \u{00b7}  {}", s.title, crate::save_editor::when(s.time));
            if s.percent > 0.0 {
                label.push_str(&format!("  \u{00b7}  {:.1}%", s.percent));
            }
            if !s.supported {
                label.push_str("  (not supported)");
            }
            label
        })
        .collect();
    let enabled: Vec<bool> = saves.iter().map(|s| s.supported).collect();
    pick_from_menu(window, &labels, &enabled)
}

/// A popup menu of `labels` at the cursor; the index picked.
fn pick_from_menu(window: HWND, labels: &[String], enabled: &[bool]) -> Option<usize> {
    // SAFETY: a popup menu made, shown and destroyed here, owned by `window`.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (i, label) in labels.iter().enumerate() {
            let text = wide(label);
            let flags = if enabled.get(i).copied().unwrap_or(true) { MF_STRING } else { MF_STRING | MF_GRAYED };
            AppendMenuW(menu, flags, i + 1, text.as_ptr());
        }
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(window);
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y, 0, window, null());
        DestroyMenu(menu);
        (picked > 0).then(|| picked as usize - 1)
    }
}

/// Lists the missions there is a starting point for (from every profile's
/// saves and larp's mission history) and makes a new profile, made the
/// selected one, starting at the one picked.
fn replay_mission(window: HWND) {
    let Some(title_dir) = require_title_data_dir(window) else { return };
    let profile = with(|s| s.choices.save_profile.clone()).unwrap_or_default();
    let missions = crate::mission_replay::missions(&title_dir);
    if missions.is_empty() {
        say(window, "No story save in any profile yet: play on and larp keeps a starting point for each mission.");
        return;
    }
    let labels: Vec<String> = missions
        .iter()
        .enumerate()
        .map(|(i, p)| {
            format!(
                "{}.  {}   ({:.1}%)   \u{00b7}  {}{}",
                i + 1,
                p.title,
                p.percent,
                profiles::display_name(&p.source),
                if p.history { ", history" } else { "" }
            )
        })
        .collect();
    let Some(n) = pick_from_menu(window, &labels, &vec![true; labels.len()]) else { return };
    let point = &missions[n];
    let existing = with(|s| s.profiles.iter().map(|p| p.name.clone()).collect::<Vec<_>>()).unwrap_or_default();
    match crate::mission_replay::make_profile(&title_dir, &profile, point, &existing) {
        Result::Ok(name) => {
            let saved = with(|s| {
                s.choices.save_profile = name.clone();
                s.choices.clone()
            });
            refresh_profiles(window);
            if let Some(c) = saved {
                let _ = keep(&c);
            }
            status(window, &format!("Replay profile \"{name}\" made and selected."));
            say(
                window,
                &format!(
                    "The profile \"{name}\" starts at the mission \"{}\" ({:.1}% of the story) and is now the selected one.\n\n\
                     LAUNCH and choose Continue: the mission's marker is where the story left it. Your other profiles are \
                     untouched; switch back in Profiles when you are done.\n\n\
                     The list holds the missions there is a save for. From now on larp keeps one for every mission you play.",
                    point.title, point.percent
                ),
            );
        }
        Err(e) => say(window, &e),
    }
}

/// The files picked in a multi-select open dialog's buffer: a folder and
/// its file names, or one full path.
fn picked_files(buf: &[u16]) -> Vec<PathBuf> {
    let parts: Vec<String> =
        buf.split(|&c| c == 0).take_while(|p| !p.is_empty()).map(String::from_utf16_lossy).collect();
    match parts.as_slice() {
        [] => Vec::new(),
        [one] => vec![PathBuf::from(one)],
        [dir, names @ ..] => names.iter().map(|n| Path::new(dir).join(n)).collect(),
    }
}

/// Asks for Save Garage exports (or one decrypted PS5 save) and makes a new
/// save profile of them.
fn import_ps5_save(window: HWND) {
    let Some(title_dir) = require_title_data_dir(window) else { return };
    let Result::Ok(home) = home() else { return };
    let mut file = vec![0u16; 32 * 1024];
    let filter = wide("Save Garage exports or a decrypted PS5 save\0*.zip;SARC*;*.dat\0All files\0*.*\0");
    let dialog_title = wide("Choose the Save Garage export zips (or one decrypted PS5 save)");
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrTitle: dialog_title.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_ALLOWMULTISELECT | OFN_EXPLORER,
        ..Default::default()
    };
    // SAFETY: a filled description whose buffers outlive the call.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return;
    }
    let inputs = picked_files(&file);
    if inputs.is_empty() {
        return;
    }

    let (existing, active) = with(|s| {
        (s.profiles.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), profiles::display_name(&s.choices.save_profile))
    })
    .unwrap_or_else(|| (Vec::new(), profiles::DEFAULT_NAME.to_owned()));
    let suggested = (1..)
        .map(|i| if i == 1 { "PS5".to_owned() } else { format!("PS5 {i}") })
        .find(|n| !existing.iter().any(|e| e.eq_ignore_ascii_case(n)))
        .unwrap_or_default();
    let Some(res) = profile_dialog::prompt(
        window,
        "Import PS5 Saves",
        "Name of the new save profile for the PS5 saves:",
        &suggested,
        existing,
        None,
        false,
        "Import",
    ) else {
        return;
    };
    status(window, "Importing the PS5 saves...");
    match crate::ps5_import::import(&home, &title_dir, &inputs, &res.name, &active) {
        Result::Ok(done) => {
            refresh_profiles(window);
            status(window, &format!("Imported {} PS5 save(s) into \"{}\".", done.saves, done.profile));
            say(
                window,
                &format!(
                    "{} PS5 save(s) imported into the save profile \"{}\".\n\nPick it here (Profiles) before LAUNCH, or in the game with Y / triangle on the start screen.",
                    done.saves, done.profile
                ),
            );
        }
        Err(e) => {
            status(window, "The PS5 saves were not imported.");
            say(window, &e);
        }
    }
}

fn require_title_data_dir(window: HWND) -> Option<PathBuf> {
    refresh_profiles(window);
    let dir = with(|s| s.title_data_dir.clone()).flatten();
    if dir.is_none() {
        say(
            window,
            &format!("Locate {TITLE} first so the launcher knows which title's save folder to manage."),
        );
    }
    dir
}

fn create_save_profile(window: HWND, duplicate: bool) {
    let Some(title_dir) = require_title_data_dir(window) else { return };
    let (existing, active_name) = with(|s| {
        let names = s.profiles.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        let active = profiles::display_name(&s.choices.save_profile);
        (names, active)
    })
    .unwrap_or_else(|| (Vec::new(), profiles::DEFAULT_NAME.to_owned()));

    let (title, subtitle, initial, copy_label, copy_default) = if duplicate {
        let suggested = {
            let base = if active_name.len() + 5 <= profiles::MAX_NAME_LEN {
                format!("{active_name} Copy")
            } else {
                "Profile Copy".to_owned()
            };
            if existing.iter().any(|p| p.eq_ignore_ascii_case(&base)) {
                String::new()
            } else {
                base
            }
        };
        (
            "Duplicate Save Profile",
            format!("Copy all saves from \"{active_name}\" into a new profile:"),
            suggested,
            None,
            true,
        )
    } else {
        (
            "New Save Profile",
            "Create a separate save profile (Default saves stay untouched):".to_owned(),
            String::new(),
            Some(format!("Copy current saves from \"{active_name}\"")),
            false,
        )
    };

    let Some(res) = profile_dialog::prompt(
        window,
        title,
        &subtitle,
        &initial,
        existing,
        copy_label.as_deref(),
        copy_default,
        "Create",
    ) else {
        return;
    };

    let copy_from = (duplicate || res.copy_current).then_some(active_name.as_str());
    match profiles::create(&title_dir, &res.name, copy_from) {
        Result::Ok(created) => {
            let saved = with(|s| {
                s.choices.save_profile = created.name.clone();
                s.status = if copy_from.is_some() {
                    format!("Created \"{}\" (copied from \"{active_name}\").", created.name)
                } else {
                    format!("Created empty save profile \"{}\".", created.name)
                };
                s.choices.clone()
            });
            refresh_profiles(window);
            if let Some(c) = saved {
                let _ = keep(&c);
            }
        }
        Err(e) => say(window, &e),
    }
}

fn rename_save_profile(window: HWND) {
    let Some(title_dir) = require_title_data_dir(window) else { return };
    let (active_name, existing) = with(|s| {
        let active = profiles::display_name(&s.choices.save_profile);
        let others: Vec<String> = s
            .profiles
            .iter()
            .filter(|p| !p.name.eq_ignore_ascii_case(&active))
            .map(|p| p.name.clone())
            .collect();
        (active, others)
    })
    .unwrap_or_else(|| (profiles::DEFAULT_NAME.to_owned(), Vec::new()));

    if profiles::is_default_name(&active_name) {
        say(window, "The Default profile is protected and cannot be renamed.");
        return;
    }

    let subtitle = format!("Enter a new name for save profile \"{active_name}\":");
    let Some(res) = profile_dialog::prompt(
        window,
        "Rename Save Profile",
        &subtitle,
        &active_name,
        existing,
        None,
        false,
        "Rename",
    ) else {
        return;
    };

    if res.name == active_name {
        return;
    }

    match profiles::rename(&title_dir, &active_name, &res.name) {
        Result::Ok(renamed) => {
            let saved = with(|s| {
                s.choices.save_profile = renamed.name.clone();
                s.status = format!("Renamed save profile \"{active_name}\" to \"{}\".", renamed.name);
                s.choices.clone()
            });
            refresh_profiles(window);
            if let Some(c) = saved {
                let _ = keep(&c);
            }
        }
        Err(e) => say(window, &e),
    }
}

fn delete_save_profile(window: HWND) {
    let Some(title_dir) = require_title_data_dir(window) else { return };
    let (active_name, detail) = with(|s| {
        let name = profiles::display_name(&s.choices.save_profile);
        let detail = active_profile(&s.choices, &s.profiles).map(|p| {
            if p.files == 0 {
                "empty".to_owned()
            } else {
                format!("{}, {} files", profiles::format_size(p.bytes), p.files)
            }
        });
        (name, detail.unwrap_or_default())
    })
    .unwrap_or_else(|| (profiles::DEFAULT_NAME.to_owned(), String::new()));

    if profiles::is_default_name(&active_name) {
        say(window, "The Default profile is protected and cannot be deleted.");
        return;
    }

    let prompt = format!(
        "Permanently delete save profile \"{active_name}\" ({detail})?\n\n\
         Your Default saves and all other profiles will not be affected."
    );
    // SAFETY: standard Win32 Yes/No confirmation box over our window.
    let answer = unsafe {
        MessageBoxW(
            window,
            wide(&prompt).as_ptr(),
            wide("Delete Save Profile").as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        )
    };
    if answer != IDYES {
        return;
    }

    match profiles::delete(&title_dir, &active_name) {
        Result::Ok(()) => {
            let saved = with(|s| {
                s.choices.save_profile.clear();
                s.status = format!("Deleted save profile \"{active_name}\". Switched to Default.");
                s.choices.clone()
            });
            refresh_profiles(window);
            if let Some(c) = saved {
                let _ = keep(&c);
            }
        }
        Err(e) => say(window, &e),
    }
}

fn open_profile_folder(window: HWND) {
    let Some(title_dir) = require_title_data_dir(window) else { return };
    let active = with(|s| s.choices.save_profile.clone()).unwrap_or_default();
    let dir = profiles::saves_dir_for(&title_dir, &active);
    let label = format!("{} save profile", profiles::display_name(&active));
    open_folder_in_explorer(window, &dir, &label);
}

/// Deletes what larp makes again on demand (`cache\shaders`, `pipelines`,
/// `images`, `dstorage`) on a worker thread; saves and settings stay.
fn clear_caches(window: HWND) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    status(window, "Clearing caches...");
    let hwnd = window as usize;
    std::thread::spawn(move || {
        let report = clear_caches_worker();
        *CACHE_CLEAR_RESULT.lock().unwrap_or_else(|e| e.into_inner()) = Some(report);
        // SAFETY: our completion message to our own window.
        unsafe { PostMessageW(hwnd as HWND, CACHE_CLEAR_DONE, 0, 0) };
    });
}

fn clear_caches_worker() -> CacheClearReport {
    let mut freed_bytes = 0u64;
    let mut failed = Vec::new();
    let Result::Ok(home) = home() else { return CacheClearReport { freed_bytes, failed: vec!["cache"] } };
    for sub in ["shaders", "pipelines", "images", "dstorage"] {
        let dir = home.join("cache").join(sub);
        if !dir.exists() {
            continue;
        }
        let before = tree_bytes(&dir);
        match std::fs::remove_dir_all(&dir) {
            Result::Ok(()) => freed_bytes = freed_bytes.saturating_add(before),
            Result::Err(_) => {
                freed_bytes = freed_bytes.saturating_add(before.saturating_sub(tree_bytes(&dir)));
                failed.push(sub);
            }
        }
    }
    CacheClearReport { freed_bytes, failed }
}

/// Bytes of every file under `dir`.
fn tree_bytes(dir: &Path) -> u64 {
    let Result::Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Result::Ok(kind) if kind.is_dir() => total += tree_bytes(&path),
            Result::Ok(kind) if kind.is_file() => total += entry.metadata().map(|meta| meta.len()).unwrap_or(0),
            _ => {}
        }
    }
    total
}

/// Opens a file or web page with what Windows opens it with.
fn shell_open(window: HWND, target: &str) -> bool {
    let verb = wide("open");
    let t = wide(target);
    // SAFETY: STA COM init and ShellExecuteW with NUL-terminated strings.
    unsafe {
        let _ = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        ShellExecuteW(window, verb.as_ptr(), t.as_ptr(), null(), null(), SW_SHOWNORMAL) as isize > 32
    }
}

fn edit_settings_ini(window: HWND) {
    match crate::settings_ini() {
        Some(p) => {
            // Our choices first, so the file shows them.
            let _ = keep(&chosen(window));
            let _ = std::process::Command::new("notepad.exe").arg(&p).spawn();
            status(window, "settings.ini opened in Notepad: what you save there is read when the launcher regains focus or after the game ends.");
        }
        None => say(window, "There is no settings.ini yet: larp writes data\\7952987A\\settings.ini at its first start."),
    }
}

fn edit_controls_ini(window: HWND) {
    let Result::Ok(home) = home() else { return };
    let ini = home.join("controls.ini");
    if !ini.is_file() {
        let example = home.join("controls.example.ini");
        if example.is_file() {
            let _ = std::fs::copy(&example, &ini);
        } else {
            let _ = std::fs::write(&ini, "; larp controls (see controls.example.ini in larp's docs)\r\n");
        }
    }
    let _ = std::process::Command::new("notepad.exe").arg(&ini).spawn();
    status(window, "controls.ini opened in Notepad.");
}

/// Whether bin\larp.exe has bonus support (a scan of the file, kept until
/// its size or time changes).
fn bonus_support() -> bool {
    static SEEN: Mutex<Option<(u64, std::time::SystemTime, bool)>> = Mutex::new(None);
    let exe = crate::larp_exe();
    let Result::Ok(meta) = std::fs::metadata(&exe) else { return false };
    let stamp = (meta.len(), meta.modified().unwrap_or(std::time::UNIX_EPOCH));
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((len, time, ok)) = *seen
        && (len, time) == stamp
    {
        return ok;
    }
    let ok = crate::bonus::supported(&exe);
    *seen = Some((stamp.0, stamp.1, ok));
    ok
}

/// APPLY BONUS SUPPORT: rebuilds larp.exe after asking (crate::bonus).
fn apply_bonus(window: HWND) {
    if with(|s| s.progress.is_some()).unwrap_or(false) || BUSY.load(Ordering::Acquire) {
        return say(window, "Wait until what is running has ended.");
    }
    let (text, force) = if bonus_support() {
        ("This larp.exe already has bonus support: pick the add-ons in Bonus add-ons.\n\nRebuild it anyway?", true)
    } else {
        ("Add bonus support to bin\\larp.exe?\n\nThe launcher downloads larp's source of this build from GitHub, adds the support and rebuilds larp.exe (several minutes; Git is installed through WinGet when missing). The current larp.exe is kept as bin\\larp.exe.original.\n\nNeeds internet, Git, Rust (rustup) and the Visual Studio C++ Build Tools. Close the game first.", false)
    };
    // SAFETY: a Yes/No box over our window.
    let go = unsafe {
        MessageBoxW(
            window,
            wide(text).as_ptr(),
            wide("LARP Launcher - Bonus support").as_ptr(),
            MB_YESNO | MB_ICONQUESTION | if force { MB_DEFBUTTON2 } else { 0 },
        )
    } == IDYES;
    if go {
        run_bonus(window);
    }
}

/// crate::bonus::apply on a worker thread, its steps in the status line.
fn run_bonus(window: HWND) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let Result::Ok(home) = home() else {
        BUSY.store(false, Ordering::Release);
        return;
    };
    status(window, "Bonus support: starting...");
    let hwnd = window as usize;
    std::thread::spawn(move || {
        let step = |text: &str| {
            *BONUS_STEP_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = text.to_owned();
            // SAFETY: our progress message to our own window.
            unsafe { PostMessageW(hwnd as HWND, BONUS_STEP, 0, 0) };
        };
        let res = crate::bonus::apply(&home, &step);
        *BONUS_RESULT.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
        // SAFETY: our completion message to our own window.
        unsafe { PostMessageW(hwnd as HWND, BONUS_DONE, 0, 0) };
    });
}

/// `larp zip-logs` on a worker thread (its zip lands in logs\).
fn zip_logs(window: HWND) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    status(window, "Zipping logs...");
    let hwnd = window as usize;
    let c = chosen(window);
    std::thread::spawn(move || {
        let res = (|| -> Result<String, String> {
            let home = home().map_err(|e| e.to_string())?;
            let mut env: std::collections::BTreeMap<String, String> = std::env::vars()
                .filter(|(k, _)| !k.to_uppercase().starts_with("LARP_"))
                .collect();
            env.insert("LARP_CACHE_DIR".into(), home.join("cache").to_string_lossy().into_owned());
            env.insert("LARP_DATA_DIR".into(), home.join("data").to_string_lossy().into_owned());
            if let Some(dir) = Path::new(&c.exe).parent() {
                env.insert("LARP_GAME_DIR".into(), dir.to_string_lossy().into_owned());
            }
            use std::os::windows::process::CommandExt as _;
            let out = std::process::Command::new(crate::larp_exe())
                .arg("zip-logs")
                .env_clear()
                .envs(&env)
                .current_dir(&home)
                .creation_flags(0x0800_0000)
                .output()
                .map_err(|e| e.to_string())?;
            let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if out.status.success() {
                Result::Ok(text)
            } else {
                Err(format!("{text}\n{}", String::from_utf8_lossy(&out.stderr).trim()))
            }
        })();
        *ZIP_RESULT.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
        // SAFETY: our completion message to our own window.
        unsafe { PostMessageW(hwnd as HWND, ZIP_DONE, 0, 0) };
    });
}

fn act(window: HWND, what: What) {
    let jobs = match what {
        What::Browse => return browse(window),
        What::ProfileNew => return create_save_profile(window, false),
        What::ProfileDuplicate => return create_save_profile(window, true),
        What::ProfileRename => return rename_save_profile(window),
        What::ProfileDelete => return delete_save_profile(window),
        What::ProfileFolder => return open_profile_folder(window),
        What::ProfileImportPs5 => return import_ps5_save(window),
        What::ProfileSaveGarage => return open_save_garage(window),
        What::ProfileEditSave => return edit_save(window),
        What::ProfileReplay => return replay_mission(window),
        What::ModAdd => return add_mod(window),
        What::OnlineCopy => {
            let port = with(|s| crate::choices::online_port(&s.choices.online_port).unwrap_or(crate::choices::ONLINE_PORT).to_owned())
                .unwrap_or_else(|| crate::choices::ONLINE_PORT.to_owned());
            match crate::coop::lan_address() {
                Some(ip) => {
                    let text = format!("{ip}:{port}");
                    if copy_to_clipboard(window, &text) {
                        status(window, &format!("Copied {text}: send it to the friend who joins."));
                    } else {
                        say(window, &format!("Your address is {text} (it could not be copied)."));
                    }
                }
                None => say(window, "No network address found: is this PC connected?"),
            }
            return;
        }
        What::OnlineLog => {
            if let Result::Ok(h) = home() {
                let log = h.join("logs").join("coop.log");
                if log.is_file() {
                    shell_open(window, &log.to_string_lossy());
                } else {
                    say(window, "No co-op log yet: it is written by the first online run (logs\\coop.log).");
                }
            }
            return;
        }
        What::ModFolder => {
            if let Result::Ok(h) = home() {
                let dir = crate::modlist::mods_dir(&h);
                open_folder_in_explorer(window, &dir, "mods");
            }
            return;
        }
        What::ModRefresh => {
            refresh_mods(window);
            status(window, "Mods list read again.");
            return;
        }
        What::ModUp => return move_mod(window, true),
        What::ModDown => return move_mod(window, false),
        What::ModToggle => return toggle_mod(window),
        What::ModConfig => return open_mod_config(window),
        What::ModRemove => return remove_mod(window),
        What::AdvancedToggle => {
            with(|s| s.advanced_engine = !s.advanced_engine);
            again(window);
            return;
        }
        What::PresetFast => {
            with(|s| {
                s.choices.apply_recommended();
                s.status = "Applied the recommended engine switches.".to_owned();
            });
            again(window);
            return;
        }
        What::Safe => {
            with(|s| {
                s.choices.apply_safe();
                s.status = "Applied Safe Mode.".to_owned();
            });
            again(window);
            return;
        }
        What::Defaults => {
            let cur = chosen(window);
            let gpu = with(|s| s.gpu.clone()).flatten();
            let mut fresh = Choices {
                exe: cur.exe,
                adapter: cur.adapter,
                save_profile: cur.save_profile,
                ini: cur.ini,
                extra: String::new(),
                ..Choices::default()
            };
            if let Some(g) = &gpu {
                fresh.apply_vendor_defaults(g);
            }
            fresh.apply_picture_defaults();
            show(window, fresh);
            status(window, "Defaults restored for your card (not saved until you launch or close).");
            return;
        }
        What::ToolsLogs => return open_logs_folder(window),
        What::ToolsPagefile => return open_pagefile_helper(window),
        What::OpenCache => {
            if let Result::Ok(h) = home() {
                open_folder_in_explorer(window, &h.join("cache"), "cache");
            }
            return;
        }
        What::OpenData => {
            if let Result::Ok(h) = home() {
                open_folder_in_explorer(window, &h.join("data"), "data");
            }
            return;
        }
        What::ZipLogs => return zip_logs(window),
        What::EditIni => return edit_settings_ini(window),
        What::EditControls => return edit_controls_ini(window),
        What::BonusApply => return apply_bonus(window),
        What::LarpPage => {
            if shell_open(window, LARP_PAGE) {
                status(window, "Opened larp's amd-test commits in your browser.");
            }
            return;
        }
        What::ClearCaches => {
            if BUSY.load(Ordering::Acquire) {
                return;
            }
            // SAFETY: a Yes/No box over our window.
            let go = unsafe {
                MessageBoxW(
                    window,
                    wide("Delete the shader, pipeline, image and DirectStorage caches?\n\nSaves and settings are kept. larp makes them again on the next start, which holds at the menu for minutes and stutters at first.").as_ptr(),
                    wide("LARP Launcher - Clear caches").as_ptr(),
                    MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
                )
            } == IDYES;
            if go {
                clear_caches(window);
            }
            return;
        }
        What::Warm => vec![Job::Preload],
        What::Tune => {
            if BUSY.load(Ordering::Acquire) {
                return;
            }
            let cap = with(|s| s.choices.cap.clone()).unwrap_or_default();
            let target = match cap.trim().parse::<u32>() {
                Result::Ok(v) if (20..=240).contains(&v) => v,
                _ => 60,
            };
            let text = format!(
                "BENCHMARK: this runs the game as a test, not to play.\n\nThe game starts and closes by itself up to 6 times (about 4 minutes each, so up to 25 minutes). Each time it presses through the start screens, loads your active save profile's newest save and turns the camera, to find the most world detail that holds {target} fps on this PC.\n\nResolution, upscaler and frame generation stay as you set them; only draw distance, grass, small objects, sun shadows and reflections may go down. The frame rate cap becomes {target}. Your saves are copied first and put back afterwards.\n\nDo not touch the mouse or pad while it runs. LAUNCH (Cancel) stops it.\n\nStart?"
            );
            // SAFETY: a Yes/No box over our window.
            let go = unsafe {
                MessageBoxW(window, wide(&text).as_ptr(), wide("LARP Launcher - Tune for the frame rate").as_ptr(), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2)
            } == IDYES;
            if !go {
                return;
            }
            *crate::tune::TARGET.lock().unwrap_or_else(|e| e.into_inner()) = target;
            vec![Job::Tune]
        }
        w if is_play(w) && with(|s| s.progress.is_some()).unwrap_or(false) => {
            cancel();
            status(window, "Cancelling...");
            return;
        }
        w if is_play(w) => {
            let exe_ok = with(|s| Path::new(&s.choices.exe).is_file()).unwrap_or(false);
            if !exe_ok {
                browse(window);
                return;
            }
            let (prepare, listed) = with(|s| (s.choices.prepare, matches!(s.cache, CacheHealth::Warm(cc) if cc.listed)))
                .unwrap_or((false, false));
            if prepare && listed { vec![Job::Preload, Job::Play] } else { vec![Job::Play] }
        }
        _ => return,
    };
    let c = chosen(window);
    if !Path::new(&c.exe).is_file() {
        return say(window, &format!("Choose the game's {TITLE} first."));
    }
    if !crate::larp_exe().is_file() {
        return say(window, "There is no bin\\larp.exe beside this launcher: put the launcher in larp's package folder.");
    }
    match keep(&c) {
        Result::Ok(Some(note)) => status(window, &note),
        Result::Ok(None) => {}
        Err(e) => {
            say(window, &format!("The settings could not be saved: {e:#}"));
            return;
        }
    }
    start(window, jobs, c);
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let place = || {
        let dpi = DPI.load(Ordering::Relaxed) as i32;
        let [x, y] = [l & 0xffff, l >> 16 & 0xffff].map(|v| i32::from(v as u16 as i16) * 96 / dpi);
        (x, y)
    };
    match message {
        WM_PAINT => {
            paint(window);
            0
        }
        WM_ERASEBKGND => 1,
        WM_ACTIVATEAPP if w != 0 => {
            // Back from Notepad or the game: settings.ini may have changed.
            if !BUSY.load(Ordering::Acquire) && crate::ini_changed() {
                let fresh = crate::settings_ini().map(|p| crate::ini::read(&p).1);
                if let Some(ini) = fresh {
                    crate::remember_ini(&ini);
                    with(|s| {
                        for (k, v) in ini {
                            s.choices.ini.insert(k, v);
                        }
                    });
                    refresh_ini(window);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = place();
            let changed = with(|s| {
                if let Some(drop) = &mut s.open_dropdown {
                    let next_hot = drop.item_at(x, y);
                    let diff = drop.hot_item != next_hot;
                    drop.hot_item = next_hot;
                    return diff;
                }
                let now = under(s, x, y);
                let prev = std::mem::replace(&mut s.hot, now);
                if let Some(i) = now
                    && WIDGETS[i].scope == Scope::Settings(s.settings_sub)
                    && matches!(WIDGETS[i].kind, Kind::Dropdown | Kind::Switch | Kind::Button)
                {
                    s.selected = Some(i);
                }
                let prof_hot = profile_row_at(s, x, y);
                let prev_prof = std::mem::replace(&mut s.hot_profile_row, prof_hot);
                let mod_hot = mod_row_at(s, x, y);
                let prev_mod = std::mem::replace(&mut s.hot_mod_row, mod_hot);
                let adv_hot = adv_row_at(s, x, y);
                let prev_adv = std::mem::replace(&mut s.hot_adv_row, adv_hot);
                if adv_hot.is_some() {
                    s.selected_adv = adv_hot;
                }
                prev != now || prev_prof != prof_hot || prev_adv != adv_hot || prev_mod != mod_hot
            })
            .unwrap_or(false);
            if changed {
                again(window);
            }
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            // SAFETY: a filled description of our window.
            unsafe { TrackMouseEvent(&mut track) };
            0
        }
        MOUSE_LEAVE => {
            with(|s| {
                s.hot = None;
                s.hot_profile_row = None;
                s.hot_mod_row = None;
                s.hot_adv_row = None;
                if let Some(drop) = &mut s.open_dropdown {
                    drop.hot_item = None;
                }
            });
            again(window);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((w >> 16) as u16 as i16) as i32;
            let step: i32 = if delta > 0 { -1 } else { 1 };
            let changed = with(|s| {
                if let Some(drop) = &mut s.open_dropdown {
                    let max_s = drop.max_scroll();
                    if max_s == 0 {
                        return false;
                    }
                    let next = (drop.scroll as i32 + step).clamp(0, max_s as i32) as usize;
                    let diff = next != drop.scroll;
                    drop.scroll = next;
                    return diff;
                }
                if s.tab == Tab::Settings && s.settings_sub == SettingsSub::Advanced && s.ini_keys.len() > ADV_ROWS {
                    let max_s = s.ini_keys.len().saturating_sub(ADV_ROWS);
                    let next = (s.adv_scroll as i32 + step * 3).clamp(0, max_s as i32) as usize;
                    let diff = next != s.adv_scroll;
                    s.adv_scroll = next;
                    s.hot_adv_row = None;
                    return diff;
                }
                if s.tab == Tab::Mods && s.mods.len() > MOD_VISIBLE_ROWS {
                    let max_s = s.mods.len().saturating_sub(MOD_VISIBLE_ROWS);
                    let next = (s.mod_scroll as i32 + step).clamp(0, max_s as i32) as usize;
                    let diff = next != s.mod_scroll;
                    s.mod_scroll = next;
                    return diff;
                }
                if s.tab == Tab::Profiles && s.profiles.len() > PROF_VISIBLE_ROWS {
                    let max_s = s.profiles.len().saturating_sub(PROF_VISIBLE_ROWS);
                    let next = (s.profile_scroll as i32 + step).clamp(0, max_s as i32) as usize;
                    let diff = next != s.profile_scroll;
                    s.profile_scroll = next;
                    return diff;
                }
                false
            })
            .unwrap_or(false);
            if changed {
                again(window);
            }
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN => {
            let (x, y) = place();
            // SAFETY: our window.
            unsafe { SetFocus(window) };
            let back = message == WM_RBUTTONDOWN;

            let drop_hit = with(|s| {
                let drop = s.open_dropdown.as_ref()?;
                if let Some(idx) = drop.item_at(x, y) {
                    Some(Result::Ok((drop.what, drop.key, idx)))
                } else if drop.contains(x, y) {
                    Some(Err(true))
                } else {
                    s.open_dropdown = None;
                    Some(Err(false))
                }
            })
            .flatten();
            if let Some(res) = drop_hit {
                match res {
                    Result::Ok((what, key, idx)) => {
                        if !back {
                            apply_dropdown_choice(window, what, key, idx);
                        }
                        return 0;
                    }
                    Err(true) => return 0,
                    Err(false) => {
                        again(window);
                        return 0;
                    }
                }
            }

            // A row of the Advanced page: open its values (right-click: default).
            if let Some(row) = with(|s| adv_row_at(s, x, y)).flatten() {
                with(|s| {
                    s.selected_adv = Some(row);
                    if back {
                        if let Some(k) = s.ini_keys.get(row).cloned() {
                            s.choices.set(&k.key, "default");
                            s.status = format!("{} = default", k.key);
                        }
                    } else {
                        s.open_dropdown = adv_dropdown(s, row);
                    }
                });
                again(window);
                return 0;
            }

            if !back
                && let Some(row_idx) = with(|s| mod_row_at(s, x, y)).flatten()
            {
                let on_switch = with(|s| {
                    let vis = row_idx - s.mod_scroll;
                    let [sx, sy, sw, sh] = mod_switch_rect(vis);
                    s.mod_selected = Some(row_idx);
                    note_mod_buttons(s);
                    (sx..sx + sw).contains(&x) && (sy..sy + sh).contains(&y)
                })
                .unwrap_or(false);
                if on_switch {
                    toggle_mod(window);
                }
                again(window);
                return 0;
            }

            if !back
                && !BUSY.load(Ordering::Acquire)
                && let Some(row_idx) = with(|s| profile_row_at(s, x, y)).flatten()
            {
                let saved = with(|s| {
                    let p = s.profiles.get(row_idx)?;
                    s.choices.save_profile = if p.is_default { String::new() } else { p.name.clone() };
                    s.status = format!("Active save profile: {}", p.name);
                    Some(s.choices.clone())
                })
                .flatten();
                if let Some(c) = saved {
                    match keep(&c) {
                        Result::Ok(Some(note)) => status(window, &note),
                        Result::Ok(None) => {}
                        Err(e) => say(window, &format!("The save profile could not be switched: {e:#}")),
                    }
                    refresh_profiles(window);
                }
                again(window);
                return 0;
            }

            let hit = with(|s| under(s, x, y)).flatten();
            if let Some(n) = hit {
                if !back || matches!(WIDGETS[n].kind, Kind::Dropdown | Kind::CompactDropdown | Kind::GpuPill) {
                    pressed(window, n, back);
                }
            } else if message == WM_LBUTTONDOWN && y < TOP_H {
                // Drag the frameless window by the top bar.
                // SAFETY: standard title-bar drag for our window.
                unsafe {
                    ReleaseCapture();
                    SendMessageW(window, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
                }
            }
            0
        }
        WM_SETCURSOR if (l & 0xffff) as u32 == HTCLIENT => {
            if w as HWND != window {
                // SAFETY: child EDIT controls keep their I-beam.
                return unsafe { DefWindowProcW(window, message, w, l) };
            }
            let mut at = POINT::default();
            // SAFETY: pointer position in our window's client space.
            let hand = unsafe {
                GetCursorPos(&mut at);
                ScreenToClient(window, &mut at);
                let dpi = DPI.load(Ordering::Relaxed) as i32;
                let (cx, cy) = (at.x * 96 / dpi, at.y * 96 / dpi);
                with(|s| {
                    if let Some(drop) = &s.open_dropdown {
                        return drop.item_at(cx, cy).is_some();
                    }
                    if adv_row_at(s, cx, cy).is_some() {
                        return true;
                    }
                    if mod_row_at(s, cx, cy).is_some() {
                        return true;
                    }
                    if profile_row_at(s, cx, cy).is_some() && !BUSY.load(Ordering::Acquire) {
                        return true;
                    }
                    under(s, cx, cy).is_some_and(|n| {
                        let w = &WIDGETS[n];
                        if matches!(w.what, What::HomeStatusArea | What::DockStatusArea) && s.progress.is_some() {
                            return false;
                        }
                        if w.what == What::GpuSelect && s.gpus.len() < 2 {
                            return false;
                        }
                        usable(w.what, &s.choices, s.progress.is_some())
                    })
                })
                .unwrap_or(false)
            };
            // SAFETY: a standard system cursor.
            unsafe { SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW })) };
            1
        }
        WM_CTLCOLOREDIT => {
            static BRUSH: OnceLock<usize> = OnceLock::new();
            // SAFETY: the edit's own device context; a brush for the process's life.
            unsafe {
                SetTextColor(w as HDC, colour(INK));
                SetBkColor(w as HDC, colour(FIELD_RGB));
                *BRUSH.get_or_init(|| CreateSolidBrush(colour(FIELD_RGB)) as usize) as LRESULT
            }
        }
        WM_COMMAND if (w >> 16) as u32 == EN_CHANGE => {
            match (w & 0xffff) as i32 {
                EXE => {
                    let exe = text(window, EXE);
                    with(|s| s.choices.exe = exe.trim().trim_matches('"').to_owned());
                }
                ONLINE_NAME => {
                    let name = crate::choices::online_name(&text(window, ONLINE_NAME));
                    with(|s| s.choices.online_name = name);
                    again(window);
                }
                ONLINE_PEER => {
                    let peer = text(window, ONLINE_PEER).trim().to_owned();
                    with(|s| s.choices.online_peer = peer);
                    again(window);
                }
                ONLINE_PORT => {
                    let port = text(window, ONLINE_PORT).trim().to_owned();
                    with(|s| s.choices.online_port = port);
                    again(window);
                }
                _ => {}
            }
            0
        }
        WM_KEYDOWN if w == usize::from(VK_RETURN) => {
            if !BUSY.load(Ordering::Acquire) {
                act(window, What::HomePlay);
            }
            0
        }
        WM_KEYDOWN if w == usize::from(VK_ESCAPE) => {
            let closed_drop = with(|s| s.open_dropdown.take().is_some()).unwrap_or(false);
            if closed_drop {
                again(window);
                return 0;
            }
            if with(|s| s.tab == Tab::Play).unwrap_or(true) {
                // SAFETY: a message to our window.
                unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
            } else {
                switch_tab(window, Tab::Play);
            }
            0
        }
        WM_KEYDOWN if w == usize::from(b'Q') || w == usize::from(b'E') => {
            if let Some(cur) = with(|s| s.tab) {
                switch_tab(window, if w == usize::from(b'Q') { cur.prev() } else { cur.next() });
            }
            0
        }
        CACHE_CLEAR_DONE => {
            BUSY.store(false, Ordering::Release);
            if let Some(report) = CACHE_CLEAR_RESULT.lock().unwrap_or_else(|e| e.into_inner()).take() {
                if report.failed.is_empty() {
                    status(window, &format!("Caches cleared ({} MiB); the next start makes them again.", report.freed_bytes >> 20));
                } else {
                    let names = report.failed.join(", ");
                    status(window, &format!("Partly cleared ({} MiB freed); could not remove: {names}.", report.freed_bytes >> 20));
                    say(window, &format!("Some cache folders could not be removed ({names}).\n\nClose the game and try again."));
                }
            }
            refresh_cache(window);
            0
        }
        BONUS_STEP => {
            let text = BONUS_STEP_TEXT.lock().unwrap_or_else(|e| e.into_inner()).clone();
            status(window, &format!("Bonus support: {text}"));
            0
        }
        BONUS_DONE => {
            BUSY.store(false, Ordering::Release);
            if let Some(res) = BONUS_RESULT.lock().unwrap_or_else(|e| e.into_inner()).take() {
                match res {
                    Result::Ok(text) => {
                        status(window, "Bonus support added to larp.exe.");
                        say(window, &text);
                    }
                    Result::Err(e) => {
                        status(window, "Bonus support failed.");
                        say(window, &format!("Bonus support failed:\n{e}"));
                    }
                }
            }
            again(window);
            0
        }
        ZIP_DONE => {
            BUSY.store(false, Ordering::Release);
            if let Some(res) = ZIP_RESULT.lock().unwrap_or_else(|e| e.into_inner()).take() {
                match res {
                    Result::Ok(text) => {
                        let line = text.lines().last().unwrap_or("Logs zipped into logs\\.").to_owned();
                        status(window, &line);
                        open_logs_folder(window);
                    }
                    Result::Err(e) => {
                        status(window, "zip-logs failed.");
                        say(window, &format!("larp zip-logs failed:\n{e}"));
                    }
                }
            }
            again(window);
            0
        }
        DONE => {
            let (code, play) = (w as u32, l == Job::Play as LPARAM);
            show(window, kept());
            refresh_profiles(window);
            refresh_ini(window);
            refresh_cache(window);
            // SAFETY: our window.
            unsafe {
                ShowWindow(window, SW_SHOW);
                SetForegroundWindow(window);
            }
            let tune = l == Job::Tune as LPARAM;
            if tune && code == 0
                && let Some(report) = crate::tune::REPORT.lock().ok().and_then(|mut r| r.take())
            {
                // SAFETY: NUL-terminated texts.
                unsafe { MessageBoxW(window, wide(&report).as_ptr(), wide("LARP Launcher - Tune result").as_ptr(), MB_OK | MB_ICONINFORMATION) };
            }
            match code {
                0 if tune => status(window, "Tune done: the result is in logs\\tune-<time>.txt."),
                0 => status(window, if play { "The game has ended." } else { "Pipelines preloaded." }),
                CANCELLED_CODE => status(window, "Cancelled."),
                u32::MAX => status(window, "Not started."),
                _ => status(window, &format!("Ended with {code:#010X}. Check logs\\play.log (OPEN LOGS FOLDER).")),
            }
            0
        }
        WM_CLOSE => {
            if BUSY.load(Ordering::Acquire) {
                let msg = if with(|s| s.progress.is_some()).unwrap_or(false) {
                    "A preload is running. Click CANCEL first, or wait for it to finish."
                } else {
                    "Wait until what is running has ended."
                };
                say(window, msg);
                return 0;
            }
            if let Err(e) = keep(&chosen(window)) {
                say(window, &format!("The settings could not be saved: {e:#}"));
            }
            // SAFETY: our window.
            unsafe { DestroyWindow(window) };
            0
        }
        WM_DESTROY => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: as the system called us.
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

/// The two editable fields (shown only on the settings page that owns them).
fn edits(window: HWND) {
    for (id, [x, y, w, h], size, hint) in [
        (EXE, [272, 126, 708, 18], 13, "...\\game_scarlett_master.exe"),
        (EXTRA, [710, 327, 396, 18], 13, "LARP_NAME=value; LARP_OTHER=value"),
        (ONLINE_NAME, [88, 267, 536, 18], 13, "Your name in game (16 letters at most)"),
        (ONLINE_PEER, [88, 343, 372, 18], 13, "The host's address, e.g. 192.168.1.20 or 100.64.0.7"),
        (ONLINE_PORT, [504, 343, 120, 18], 13, "7790"),
    ] {
        // SAFETY: a control in our window, with a font for the process's life.
        unsafe {
            let edit = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                wide("").as_ptr(),
                WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                px(x),
                px(y),
                px(w),
                px(h),
                window,
                id as usize as _,
                GetModuleHandleW(null()),
                null(),
            );
            let font = CreateFontW(-px(size), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
            SendMessageW(edit, WM_SETFONT, font as usize, 1);
            SendMessageW(edit, EM_SETCUEBANNER, 1, wide(hint).as_ptr() as isize);
            EnableWindow(edit, 1);
        }
    }
}

/// Shows the launcher until it is closed.
pub(crate) fn run() -> Result<()> {
    let mut token = 0;
    let startup = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    // SAFETY: DPI awareness and GDI+ for the life of the process.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        DPI.store(GetDpiForSystem().max(96), Ordering::Relaxed);
        anyhow::ensure!(GdiplusStartup(&mut token, &startup, null_mut()) == Ok, "GDI+ could not be started");
    }
    let first = kept();
    let (title_data_dir, profiles) = load_save_profiles();
    let gpus = detected_gpus().to_vec();
    let gpu = selected_gpu(&first.adapter);
    let pf = pagefile::probe();
    let ini_keys = crate::settings_ini().map(|p| crate::ini::read(&p).0).unwrap_or_default();
    let ready = if first.exe.is_empty() { "Choose the game's executable to begin." } else { "Ready." };
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(State {
        choices: first.clone(),
        tab: Tab::Play,
        settings_sub: SettingsSub::Display,
        advanced_engine: false,
        hot: None,
        hot_profile_row: None,
        profile_scroll: 0,
        mods: Vec::new(),
        mod_scroll: 0,
        hot_mod_row: None,
        mod_selected: None,
        open_dropdown: None,
        selected: first_inspectable(SettingsSub::Display),
        status: ready.to_owned(),
        cache: CacheHealth::Checking,
        progress: None,
        gpu,
        gpus,
        pagefile: pf,
        title_data_dir,
        profiles,
        ini_keys,
        title_defaults: crate::title_defaults(),
        adv_scroll: 0,
        hot_adv_row: None,
        selected_adv: None,
        dittosr: crate::has_dittosr(),
    });
    let class = wide(crate::LAUNCHER_CLASS);
    // SAFETY: a window class and a frameless window; messages handled on this thread.
    unsafe {
        let instance = GetModuleHandleW(null());
        let icon_big = LoadImageW(instance, std::ptr::without_provenance(1), IMAGE_ICON, GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON), LR_DEFAULTCOLOR);
        let icon_small = LoadImageW(instance, std::ptr::without_provenance(1), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR);
        let description = WNDCLASSW {
            style: CS_DBLCLKS | CS_DROPSHADOW,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hIcon: icon_big,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        anyhow::ensure!(RegisterClassW(&description) != 0, "the launcher's window class was refused");
        let style = WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN;
        let (w, h) = (px(WIDTH), px(HEIGHT));
        let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2;
        let name = wide("LARP Launcher");
        let window = CreateWindowExW(0, class.as_ptr(), name.as_ptr(), style, x, y, w, h, null_mut(), null_mut(), instance, null());
        anyhow::ensure!(!window.is_null(), "the launcher's window could not be made");
        if !icon_big.is_null() {
            SendMessageW(window, WM_SETICON, ICON_BIG as WPARAM, icon_big as LPARAM);
        }
        if !icon_small.is_null() {
            SendMessageW(window, WM_SETICON, ICON_SMALL as WPARAM, icon_small as LPARAM);
        }
        let corner_round = 3i32;
        let border = colour(0x292d36);
        DwmSetWindowAttribute(window, 33, (&raw const corner_round).cast(), 4);
        DwmSetWindowAttribute(window, 34, (&raw const border).cast(), 4);
        edits(window);
        sync_edits(window, Tab::Play, SettingsSub::Display);
        show(window, first);
        refresh_cache(window);
        ShowWindow(window, SW_SHOW);
        let mut message = MSG::default();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if message.message == WM_KEYDOWN
                && message.hwnd != window
                && (message.wParam == usize::from(VK_RETURN) || message.wParam == usize::from(VK_ESCAPE))
            {
                SendMessageW(window, WM_KEYDOWN, message.wParam, message.lParam);
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Result::Ok(())
}
