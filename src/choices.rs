//! What the launcher's window chooses, and what a run of larp gets for it:
//! the environment `bin\launch.ps1` sets (plus the switches it leaves out),
//! the command line, `options.ini`, and larp's `settings.ini` (the F10 menu's).

use std::collections::BTreeMap;

use crate::gpu::{AdapterInfo, GpuVendor};

/// Upscaler tiers (`upscaler_mode`), index 0 meaning the game's own upscaler
/// (`upscaler = off`), with the part of each side rendered.
pub const TIERS: [(&str, &str, f32); 7] = [
    ("off", "Game's own upscaler", 2.0 / 3.0),
    ("native", "Native AA (100%)", 1.0),
    ("ultra quality", "Ultra Quality (77%)", 0.77),
    ("quality", "Quality (67%)", 2.0 / 3.0),
    ("balanced", "Balanced (58%)", 0.58),
    ("performance", "Performance (50%)", 0.5),
    ("ultra performance", "Ultra Performance (33%)", 1.0 / 3.0),
];
/// Frame-rate caps; "1000" is larp's highest (`LARP_FRAME_RATE` takes 1 to
/// 1000), so in practice no cap: the card sets the rate.
pub const CAPS: [(&str, &str); 4] = [("30", "30 fps"), ("40", "40 fps"), ("60", "60 fps"), ("1000", "Unlimited")];
/// larp's own output sizes (`resolution` in settings.ini).
pub const OUTPUT_RESOLUTIONS: [(&str, &str); 6] = [
    ("default", "Game default (3840\u{00d7}2160)"),
    ("3840x2160", "3840\u{00d7}2160 (4K)"),
    ("2560x1440", "2560\u{00d7}1440 (1440p)"),
    ("1920x1080", "1920\u{00d7}1080 (1080p)"),
    ("1664x936", "1664\u{00d7}936"),
    ("1280x720", "1280\u{00d7}720 (720p)"),
];
pub const DISPLAY_MODES: [(&str, &str); 3] =
    [("windowed", "Windowed"), ("borderless", "Borderless fullscreen"), ("fullscreen", "Exclusive fullscreen")];
pub const THREAD_PROFILES: [(&str, &str); 5] =
    [("", "Auto (High, 75%)"), ("low", "Low"), ("medium", "Medium"), ("high", "High"), ("max", "Max (all cores)")];
pub const STREAM_BUDGETS: [(&str, &str); 6] = [
    ("default", "Game's own (6236 MB)"),
    ("5000", "5000 MB"),
    ("4000", "4000 MB"),
    ("3000", "3000 MB"),
    ("2500", "2500 MB"),
    ("2000", "2000 MB"),
];
pub const PROMPT_STYLES: [(&str, &str); 4] =
    [("auto", "Auto (by controller)"), ("xbox", "Xbox"), ("playstation", "PlayStation"), ("keys", "Keyboard keys")];
pub const CONTROL_MODES: [(&str, &str); 3] =
    [("auto", "Auto (KB+M until a pad)"), ("mnk", "Mouse & keyboard"), ("pad", "Gamepad only")];
/// The add-ons the game sees as owned (`LARP_OWNED`, store ids; `none`
/// owns nothing and keeps larp from reading options.ini `licenses`).
pub const BONUSES: [(&str, &str); 4] = [
    ("none", "Off"),
    ("all", "All (Ultimate + Vice City Pack)"),
    ("ultimate", "Ultimate Edition Upgrade"),
    ("vcp", "Vice City Pack"),
];

/// `LARP_OWNED` for a [`BONUSES`] index: the Ultimate Edition Upgrade is
/// 9PN4LLBR8RCH, the Vice City Pack 9PLVSSH8849X.
pub fn owned_ids(bonus: usize) -> &'static str {
    match BONUSES.get(bonus).map_or("none", |(k, _)| *k) {
        "all" => "9PN4LLBR8RCH,9PLVSSH8849X",
        "ultimate" => "9PN4LLBR8RCH",
        "vcp" => "9PLVSSH8849X",
        _ => "none",
    }
}
/// The Online page's modes: off, host a game, or join a host's.
pub const ONLINE_MODES: [(&str, &str); 3] = [("off", "Off (play alone)"), ("host", "Host a game"), ("join", "Join a friend")];
/// Co-op's UDP port when none is typed.
pub const ONLINE_PORT: &str = "7790";
/// The keys that can open co-op's menu in game (`LARPCOOP_MENU_KEY`; the mod's
/// `coop/src/keys.rs` knows the same names), with what larp already does with some.
pub const ONLINE_KEYS: [(&str, &str); 35] = [
    ("F11", "F11 (free)"),
    ("F12", "F12 (free)"),
    ("F1", "F1"),
    ("F2", "F2"),
    ("F3", "F3"),
    ("F4", "F4"),
    ("F5", "F5 (larp: on-foot mode)"),
    ("F6", "F6 (larp: mouse capture)"),
    ("F7", "F7 (larp: first person)"),
    ("F8", "F8 (larp: wheel auto-center)"),
    ("F9", "F9 (larp: performance panel)"),
    ("F10", "F10 (larp: settings menu)"),
    ("Insert", "Insert"),
    ("Delete", "Delete"),
    ("Home", "Home"),
    ("End", "End"),
    ("PageUp", "Page Up"),
    ("PageDown", "Page Down"),
    ("Pause", "Pause"),
    ("ScrollLock", "Scroll Lock"),
    ("NumPad0", "Numpad 0"),
    ("NumPad1", "Numpad 1"),
    ("NumPad2", "Numpad 2"),
    ("NumPad3", "Numpad 3"),
    ("NumPad4", "Numpad 4"),
    ("NumPad5", "Numpad 5"),
    ("NumPad6", "Numpad 6"),
    ("NumPad7", "Numpad 7"),
    ("NumPad8", "Numpad 8"),
    ("NumPad9", "Numpad 9"),
    ("NumPadMultiply", "Numpad *"),
    ("NumPadAdd", "Numpad +"),
    ("NumPadSubtract", "Numpad -"),
    ("NumPadDecimal", "Numpad ."),
    ("NumPadDivide", "Numpad /"),
];
/// The longest name co-op sends (bytes).
pub const ONLINE_NAME_MAX: usize = 16;

/// Ray-traced shadow presets over the four `rt_*` keys:
/// (label, directional, local, lod lights, dynamic).
pub const RT_PRESETS: [(&str, &str, &str, &str, &str); 4] = [
    ("Console (game default)", "default", "default", "default", "default"),
    ("Low (cheaper)", "low", "low", "off", "off"),
    ("High", "high", "high", "on", "on"),
    ("Ultra", "ultra", "ultra", "on", "on"),
];
pub const RT_KEYS: [&str; 4] = ["rt_directional_shadows", "rt_local_shadows", "rt_lod_light_shadows", "rt_dynamic_shadows"];
pub const SAFE_WAIT_MS: &str = "8";

/// The settings.ini keys the Display and Upscaling pages show; the
/// Advanced page has every key.
pub const KEY_RESOLUTION: &str = "resolution";
pub const KEY_UPSCALER: &str = "upscaler";
pub const KEY_MODE: &str = "upscaler_mode";
pub const KEY_SHARPEN: &str = "upscaler_sharpening";
pub const KEY_FG: &str = "frame_generation";
pub const KEY_FG_BY: &str = "frame_generator";
pub const KEY_TEXTURES: &str = "texture_detail";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choices {
    /// The game's `game_scarlett_master.exe` (its folder goes to game-dir.txt).
    pub exe: String,
    pub series_s: bool,
    /// Index of [`DISPLAY_MODES`] (`LARP_DISPLAY_MODE`).
    pub display_mode: usize,
    pub hdr: bool,
    /// Frames a second (`options.ini` frame_rate, `LARP_FRAME_RATE`).
    pub cap: String,
    /// Upscaler used when one is on: `fsr`, `dlss` or `dittosr`.
    pub engine: String,
    /// `LARP_FSR_VERSION=3`: FSR 3.1 in place of FSR 4 (RDNA 3 has no FP8).
    pub fsr3: bool,
    /// `options.ini` stream_budget (`default` or MB).
    pub stream_budget: String,
    /// Index of [`THREAD_PROFILES`] (`LARP_PRELOAD_THREADS`).
    pub threads: usize,
    /// `LARP_PIPELINE_WAIT_MS`: wait a little for pipelines being made.
    pub pipeline_wait: bool,
    /// Off: `LARP_ONE_QUEUE=1`.
    pub two_queues: bool,
    /// Off: `LARP_NO_MODS=1`.
    pub mods: bool,
    /// Off: `LARP_FAST_HEAP_TABLES=0`.
    pub heap_tables: bool,
    pub nvidia: bool,
    pub adapter: String,
    /// A log per run (`logs\play-<time>.log`) instead of one `play.log`.
    pub log: bool,
    pub skip_intro: bool,
    /// Preload pipelines (`LARP_PRELOAD=1` run) before each start.
    pub prepare: bool,
    pub prompts: usize,
    pub perf_overlay: bool,
    pub controls: usize,
    pub ds_triggers: bool,
    /// Index of [`BONUSES`] (`LARP_OWNED`).
    pub bonus: usize,
    pub save_profile: String,
    /// `LARP_NAME=value` settings with `;` between them, over all others.
    pub extra: String,
    /// larp's settings.ini as it is to be (key -> value).
    pub ini: BTreeMap<String, String>,
    /// Index of [`ONLINE_MODES`].
    pub online: usize,
    /// The name the other player sees.
    pub online_name: String,
    /// Join: the host's address (`IP`, `IP:port` or a host name).
    pub online_peer: String,
    /// Host: the UDP port to open; join: the host's when the address has none.
    pub online_port: String,
    /// Index of [`ONLINE_KEYS`]: the key that opens co-op's menu in game.
    pub online_key: usize,
}

impl Default for Choices {
    fn default() -> Self {
        Choices {
            exe: String::new(),
            series_s: false,
            display_mode: 1,
            hdr: false,
            cap: "60".into(),
            engine: "fsr".into(),
            fsr3: true,
            stream_budget: "default".into(),
            threads: 0,
            pipeline_wait: false,
            two_queues: true,
            mods: true,
            heap_tables: true,
            nvidia: false,
            adapter: String::new(),
            log: false,
            skip_intro: true,
            prepare: false,
            prompts: 0,
            perf_overlay: false,
            controls: 0,
            ds_triggers: true,
            bonus: 0,
            save_profile: String::new(),
            extra: String::new(),
            ini: BTreeMap::new(),
            online: 0,
            online_name: String::new(),
            online_peer: String::new(),
            online_port: ONLINE_PORT.into(),
            online_key: 0,
        }
    }
}

/// To the nearest multiple of 16 pixels, as larp sizes the render.
pub fn round16(v: f32) -> u32 {
    ((v / 16.0).round() as u32) * 16
}

pub fn parse_output(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.trim().to_ascii_lowercase().split_once('x').map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned()))?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

pub fn is_non_16_9(w: u32, h: u32) -> bool {
    (w as f64 / h.max(1) as f64 - 16.0 / 9.0).abs() > 0.03
}

pub fn primary_monitor_size() -> Option<(u32, u32)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    // SAFETY: plain metric queries.
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    (w > 0 && h > 0).then_some((w as u32, h as u32))
}

impl Choices {
    pub fn get(&self, key: &str) -> &str {
        self.ini.get(key).map_or("default", String::as_str)
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.ini.insert(key.to_owned(), value.to_owned());
    }

    /// The output size the game renders at (larp's `resolution`).
    pub fn effective_output(&self) -> (u32, u32) {
        parse_output(self.get(KEY_RESOLUTION)).unwrap_or((3840, 2160))
    }

    /// Index of [`TIERS`] (0: the game's own upscaler); `None` for a mode not listed (`default`).
    pub fn tier(&self) -> Option<usize> {
        match self.get(KEY_UPSCALER) {
            "off" => Some(0),
            _ => TIERS.iter().skip(1).position(|(k, _, _)| *k == self.get(KEY_MODE)).map(|i| i + 1),
        }
    }

    pub fn upscaling(&self) -> bool {
        !matches!(self.get(KEY_UPSCALER), "off")
    }

    pub fn render_size(&self) -> (u32, u32) {
        let (w, h) = self.effective_output();
        let f = self.tier().map_or(2.0 / 3.0, |t| TIERS[t].2);
        (round16(w as f32 * f), round16(h as f32 * f))
    }

    pub fn framegen(&self) -> bool {
        matches!(self.get(KEY_FG), "2x" | "3x" | "4x")
    }

    /// The `rt_*` preset in force, if one of [`RT_PRESETS`].
    pub fn rt_preset(&self) -> Option<usize> {
        RT_PRESETS.iter().position(|(_, d, l, lod, dy)| {
            [*d, *l, *lod, *dy].iter().zip(RT_KEYS).all(|(want, k)| self.get(k) == *want)
        })
    }

    pub fn engine_label(&self) -> &'static str {
        match self.engine.as_str() {
            "dlss" => "DLSS",
            "dittosr" => "DittoSR",
            _ if self.fsr3 => "FSR 3.1",
            _ => "FSR 4",
        }
    }

    pub fn recommended(&self) -> bool {
        !self.pipeline_wait && self.two_queues && self.mods && self.heap_tables
    }

    pub fn safe(&self) -> bool {
        self.pipeline_wait && !self.two_queues && !self.mods && !self.heap_tables
    }

    pub fn apply_recommended(&mut self) {
        (self.pipeline_wait, self.two_queues, self.mods, self.heap_tables) = (false, true, true, true);
    }

    pub fn apply_safe(&mut self) {
        (self.pipeline_wait, self.two_queues, self.mods, self.heap_tables) = (true, false, false, false);
    }

    /// What suits the card: DLSS on NVIDIA; FSR 4 on RDNA 4 (RX 9000), FSR 3.1
    /// on older AMD cards, where FSR 4 has no FP8 and costs 2-3 ms a frame.
    pub fn apply_vendor_defaults(&mut self, gpu: &AdapterInfo) {
        self.nvidia = gpu.vendor.is_nvidia();
        match gpu.vendor {
            GpuVendor::Nvidia => {
                self.engine = "dlss".into();
                self.fsr3 = false;
            }
            _ => {
                if self.engine == "dlss" {
                    self.engine = "fsr".into();
                }
                self.fsr3 = !gpu.name.contains("RX 9");
            }
        }
        if self.upscaling() && self.get(KEY_UPSCALER) != "default" {
            let e = self.engine.clone();
            self.set(KEY_UPSCALER, &e);
        }
    }

    /// The graphics a fresh start is given (the Defaults button): the monitor's
    /// size where larp offers it, the card's upscaler at Quality, no frame
    /// generation, full textures, the game's own ray-traced shadows.
    pub fn apply_picture_defaults(&mut self) {
        let native = primary_monitor_size().map(|(w, h)| format!("{w}x{h}"));
        let res = native
            .filter(|n| OUTPUT_RESOLUTIONS.iter().any(|(k, _)| k == n))
            .unwrap_or_else(|| "default".into());
        self.set(KEY_RESOLUTION, &res);
        let e = self.engine.clone();
        self.set(KEY_UPSCALER, &e);
        self.set(KEY_MODE, "quality");
        self.set(KEY_SHARPEN, "default");
        self.set(KEY_FG, "off");
        self.set(KEY_TEXTURES, "full");
        for k in RT_KEYS {
            self.set(k, "default");
        }
    }
}

/// `key=value` lines.
pub fn lines(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

impl Choices {
    /// From the launcher's own file, starting from the defaults.
    pub fn read_own(own: &str) -> Choices {
        let own = lines(own);
        let mut c = Choices::default();
        let on = |key: &str, unset: bool| own.get(key).map_or(unset, |v| v == "1");
        let idx = |key: &str, list: &[(&str, &str)], unset: usize| {
            own.get(key).and_then(|v| list.iter().position(|(k, _)| k.eq_ignore_ascii_case(v))).unwrap_or(unset)
        };
        c.exe = own.get("exe").cloned().unwrap_or_default();
        c.series_s = on("series_s", c.series_s);
        c.display_mode = idx("display_mode", &DISPLAY_MODES, c.display_mode);
        c.hdr = on("hdr", c.hdr);
        if let Some(e) = own.get("engine").filter(|e| matches!(e.as_str(), "fsr" | "dlss" | "dittosr")) {
            c.engine = e.clone();
        }
        c.fsr3 = on("fsr3", c.fsr3);
        c.threads = idx("threads", &THREAD_PROFILES, c.threads);
        c.pipeline_wait = on("pipeline_wait", c.pipeline_wait);
        c.two_queues = on("two_queues", c.two_queues);
        c.mods = on("mods", c.mods);
        c.heap_tables = on("heap_tables", c.heap_tables);
        c.adapter = own.get("adapter").cloned().unwrap_or_default();
        c.log = on("log", c.log);
        c.skip_intro = on("skip_intro", c.skip_intro);
        c.prepare = on("prepare", c.prepare);
        c.prompts = idx("prompts", &PROMPT_STYLES, c.prompts);
        c.perf_overlay = on("perf_overlay", c.perf_overlay);
        c.controls = idx("controls", &CONTROL_MODES, c.controls);
        c.ds_triggers = on("ds_triggers", c.ds_triggers);
        c.bonus = idx("bonus", &BONUSES, c.bonus);
        c.save_profile = own.get("save_profile").cloned().unwrap_or_default();
        c.extra = own.get("extra").cloned().unwrap_or_default();
        c.online = idx("online", &ONLINE_MODES, c.online);
        c.online_name = own.get("online_name").map(|n| online_name(n)).unwrap_or_default();
        c.online_peer = own.get("online_peer").map(|p| p.trim().to_owned()).unwrap_or_default();
        c.online_key = idx("online_key", &ONLINE_KEYS, c.online_key);
        if let Some(p) = own.get("online_port").filter(|p| online_port(p).is_some()) {
            c.online_port = p.trim().to_owned();
        }
        c
    }

    /// Whether this run plays online (host or join).
    pub fn online_on(&self) -> bool {
        self.online > 0
    }

    /// The name of the key that opens co-op's menu (`F11`, `PageUp`, ...).
    pub fn online_key_name(&self) -> &'static str {
        ONLINE_KEYS.get(self.online_key).map_or(ONLINE_KEYS[0].0, |(k, _)| *k)
    }

    /// Whether this run hosts.
    pub fn online_hosts(&self) -> bool {
        ONLINE_MODES.get(self.online).is_some_and(|(k, _)| *k == "host")
    }

    /// Why the online choices cannot start a run, if they cannot.
    pub fn online_problem(&self) -> Option<&'static str> {
        if !self.online_on() {
            return None;
        }
        if !self.mods {
            return Some("Online play is a mod: turn Mods on (Settings > Engine & Memory) or turn Online off.");
        }
        if online_port(&self.online_port).is_none() {
            return Some("The online port must be a number from 1 to 65535.");
        }
        if !self.online_hosts() && self.online_peer.trim().is_empty() {
            return Some("Type the host's address on the Online page (the IP your friend gives you).");
        }
        None
    }

    /// The co-op mod's settings for this run (`LARPCOOP_*`; not `LARP_*`, which larp
    /// counts in its shader cache's key). Empty when online is off.
    pub fn online_env(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        if !self.online_on() {
            return out;
        }
        let mut set = |k: &str, v: &str| {
            out.insert(k.to_owned(), v.to_owned());
        };
        set("LARPCOOP", "on");
        set("LARPCOOP_ROLE", if self.online_hosts() { "host" } else { "guest" });
        set("LARPCOOP_PORT", online_port(&self.online_port).unwrap_or(ONLINE_PORT));
        if !self.online_hosts() {
            set("LARPCOOP_PEER", self.online_peer.trim());
        }
        set("LARPCOOP_MENU_KEY", self.online_key_name());
        let name = online_name(&self.online_name);
        if !name.is_empty() {
            set("LARPCOOP_NAME", &name);
        }
        out
    }

    /// The launcher's own file.
    pub fn own(&self) -> String {
        let bit = |b: bool| if b { "1" } else { "0" };
        let key = |list: &[(&'static str, &'static str)], i: usize| list.get(i).map_or("", |(k, _)| *k);
        let all = [
            ("exe", self.exe.as_str()),
            ("series_s", bit(self.series_s)),
            ("display_mode", key(&DISPLAY_MODES, self.display_mode)),
            ("hdr", bit(self.hdr)),
            ("engine", self.engine.as_str()),
            ("fsr3", bit(self.fsr3)),
            ("threads", key(&THREAD_PROFILES, self.threads)),
            ("pipeline_wait", bit(self.pipeline_wait)),
            ("two_queues", bit(self.two_queues)),
            ("mods", bit(self.mods)),
            ("heap_tables", bit(self.heap_tables)),
            ("adapter", self.adapter.as_str()),
            ("log", bit(self.log)),
            ("skip_intro", bit(self.skip_intro)),
            ("prepare", bit(self.prepare)),
            ("prompts", key(&PROMPT_STYLES, self.prompts)),
            ("perf_overlay", bit(self.perf_overlay)),
            ("controls", key(&CONTROL_MODES, self.controls)),
            ("ds_triggers", bit(self.ds_triggers)),
            ("bonus", key(&BONUSES, self.bonus)),
            ("save_profile", self.save_profile.as_str()),
            ("extra", self.extra.as_str()),
            ("online", key(&ONLINE_MODES, self.online)),
            ("online_name", self.online_name.as_str()),
            ("online_peer", self.online_peer.as_str()),
            ("online_port", self.online_port.as_str()),
            ("online_key", key(&ONLINE_KEYS, self.online_key)),
        ];
        all.iter().map(|(k, v)| format!("{k}={}\n", v.replace(['\r', '\n'], " "))).collect()
    }

    /// The environment of a run (over the system's, every inherited `LARP_*`
    /// taken out first, as `launch.ps1` does). Paths are set by the caller.
    pub fn settings(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut set = |k: &str, v: &str| {
            out.insert(k.to_owned(), v.to_owned());
        };
        set("LARP_FRAME_RATE", &self.cap);
        set("LARP_DS_TRIGGERS", if self.ds_triggers { "1" } else { "0" });
        set("LARP_PROMPTS", PROMPT_STYLES[self.prompts.min(PROMPT_STYLES.len() - 1)].0);
        set("LARP_CONTROLS", CONTROL_MODES[self.controls.min(CONTROL_MODES.len() - 1)].0);
        set("LARP_TRAINER", "1");
        set("LARP_OWNED", owned_ids(self.bonus));
        set("LARP_DISPLAY_MODE", DISPLAY_MODES[self.display_mode.min(2)].0);
        if self.fsr3 {
            set("LARP_FSR_VERSION", "3");
        }
        if self.hdr {
            set("LARP_HDR", "1");
        }
        if let Some((k, _)) = THREAD_PROFILES.get(self.threads)
            && !k.is_empty()
        {
            set("LARP_PRELOAD_THREADS", k);
        }
        if self.pipeline_wait {
            set("LARP_PIPELINE_WAIT_MS", SAFE_WAIT_MS);
        }
        if !self.two_queues {
            set("LARP_ONE_QUEUE", "1");
        }
        if !self.mods {
            set("LARP_NO_MODS", "1");
        }
        if !self.heap_tables {
            set("LARP_FAST_HEAP_TABLES", "0");
        }
        if self.skip_intro {
            set("LARP_SKIP_INTRO", "1");
        }
        if self.perf_overlay {
            set("LARP_PERF_OVERLAY", "1");
        }
        // The phone & TV mod starts only with this: it is on or off as its
        // DLL is (the Mods tab).
        set("LARP_PHONE_WEB", "1");
        out.extend(extra(&self.extra));
        out
    }
}

/// A name as co-op sends it: at most [`ONLINE_NAME_MAX`] bytes, cut on a character's
/// edge, no control characters, no `=` (the launcher's file is `key=value`).
pub fn online_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().filter(|c| !c.is_control() && *c != '=') {
        if out.len() + c.len_utf8() > ONLINE_NAME_MAX {
            break;
        }
        out.push(c);
    }
    out.trim_end().to_owned()
}

/// The port typed, if it is one.
pub fn online_port(text: &str) -> Option<&str> {
    let t = text.trim();
    t.parse::<u16>().ok().filter(|&p| p != 0).map(|_| t)
}

/// The settings typed in: `LARP_` names only; split by `;`, a new line, or a
/// blank before another `LARP_NAME=`. One pair of quotes around a value is
/// taken off.
pub fn extra(text: &str) -> BTreeMap<String, String> {
    text.split([';', '\n'])
        .flat_map(|part| {
            let mut cuts = vec![0];
            let mut prev_blank = false;
            for (i, c) in part.char_indices() {
                if prev_blank && part[i..].get(..5).is_some_and(|p| p.eq_ignore_ascii_case("LARP_")) {
                    cuts.push(i);
                }
                prev_blank = c.is_whitespace();
            }
            cuts.push(part.len());
            cuts.windows(2).map(|w| part[w[0]..w[1]].to_owned()).collect::<Vec<_>>()
        })
        .filter_map(|part| part.split_once('=').map(|(k, v)| (k.trim().to_uppercase(), v.trim().to_owned())))
        .map(|(k, v)| {
            let v = v
                .strip_prefix('"')
                .and_then(|x| x.strip_suffix('"'))
                .map_or(v.clone(), str::to_owned);
            (k, v)
        })
        .filter(|(k, _)| {
            k.strip_prefix("LARP_").is_some_and(|n| {
                !n.is_empty()
                    && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    && !matches!(n, "CACHE_DIR" | "DATA_DIR")
            })
        })
        .collect()
}
