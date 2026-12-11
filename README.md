# LARP Launcher

A portable Windows launcher for **[larp](https://github.com/gamingwithhomie/larp)**, built on the launcher of **[ReVIctory](https://github.com/ReTerryDavis/ReVIctory)**.

It sets larp's start options (display, upscaling, engine switches, game options) without typing environment variables. It also manages save profiles and the mods larp loads.

> **Not affiliated with** Rockstar Games, Take-Two, Microsoft, the larp project or the ReVIctory project. You need your own legally obtained copy of the game. This repository contains **no game files**.

---

## Features

- **Play**: the active save profile, display and upscaling summary, shader and pipeline cache status, and **LAUNCH**.
- **Settings**
  - *Display & Output*: resolution, HDR10, frame rate, display mode, console target (Series X / S).
  - *Upscaling & Quality*: upscaler tier and engine (FSR 4 / FSR 3.1 / DittoSR / DLSS), sharpening, frame generation, ray-traced shadows, texture detail.
  - *Engine & Memory*: presets (Recommended / Safe mode / Defaults), compile threads, stream budget, renderer switches, logs, pagefile helper, and **launch overrides**: any `LARP_NAME=value` passed to larp. Every variable is explained in **[OVERRIDES.md](OVERRIDES.md)**.
  - *Game & Cache*: game executable, skip intro, auto-preload of pipelines, button prompts, controls, DualSense triggers, bonus add-ons (Ultimate Edition Upgrade, Vice City Pack: `LARP_OWNED`), cache tools. **APPLY BONUS SUPPORT** gives a larp.exe without it that support: on that click only, the launcher downloads larp's source of the build in `BUILD.txt` from GitHub and rebuilds `bin\larp.exe` (old one kept as `bin\larp.exe.original`; needs Rust and the VS C++ Build Tools, and Git, installed through WinGet when missing).
  - *Advanced (.ini)*: every key of larp's `settings.ini` (what the in-game F10 menu writes), with its allowed values.
- **Profiles**: separate save folders for separate playthroughs, swapped into the game's save folder.
  - **SAVE GARAGE / IMPORT PS5**: get a save off a normal PS5 over the home network with [Save Garage](https://github.com/NotHGM/save-garage) (built in), and import Save Garage exports or a decrypted PS5 save (a GarlicSaves zip) as a new profile. Every save is checked before it is written.
  - **EDIT SAVE**: the launcher's own save editor. Pick a story save of the selected profile and change it in a native window: money (bank, Family Savings, cash; max or zero), all ammo, pocket items, every gun, full health and armour, max skills and health/stamina/focus bars, Professional criminal profile, clear map fog, unlock all cheat codes. Save Garage's engine does the reading and writing in the background, with no window or browser; the profile is zipped into `backups\saves` first and the edited save becomes the slot's newest version.
  - **REPLAY**: a list of the story missions there is a save for, from every profile and larp's mission history; picking one makes a profile that starts there. The mission history needs a larp build that keeps it (`saves\_history`); without one, the list holds the profiles' own saves.
- **Mods**: the `.dll` / `.asi` mods larp loads from `mods\`.
  - Turn each mod **on or off**. A mod that is off waits in `mods\disabled\`, which larp does not load.
  - **Load order**: move a mod up or down. larp loads mods in file-name order, so the enabled ones get a `01-`, `02-`, … prefix.
  - **Add** a mod. Files beside it with the same name, such as its `.ini`, are copied too.
  - **Remove** a mod (to the Recycle Bin), and open its **settings** file.
- **Online** (two players, experimental): one player **hosts**, the other **joins** the host's address. Each needs only this launcher and their own copy of the game; the larp builds may differ. Pick the mode, your name, the host's address and the UDP port (7790 by default), then LAUNCH.
  - It is a mod, `larp-coop.dll`, carried inside the launcher: an online run puts it in `bin\mods\` and any other run takes it out, so larp is never changed. It needs **Load mods folder** on.
  - Each player keeps their own save and story (the one picked in Profiles, or with Y / triangle at the start screen); the other player is shown in your world, and the guest takes the host's clock and weather. F11 in game opens the co-op menu (the key can be changed on the Online page: larp already uses F5 to F10).
  - Over the internet the host forwards the UDP port on their router, or both use a VPN such as Tailscale or ZeroTier. What the mod did goes to `logs\coop.log`.
  - The mod (`coop/`) is ported from [jaxe](https://github.com/JaxeMaster/Jaxe)'s `jaxe-coop` (GPL-3.0-or-later), with a host of its own: it finds the game in larp's process, hooks it and reads its TLS index without help from larp. Its addresses are for the game's build 1.0.2.1.
- **Portable**: everything stays beside the executable (`launcher.txt`, `logs\`, `cache\`, `data\`). Nothing is written to `%LOCALAPPDATA%`, and the launcher never goes online by itself (only APPLY BONUS SUPPORT, when pressed, downloads larp's source).

## Getting started (with a normal larp install)

The launcher is a drop-in for larp's `series-x.cmd` / `series-s.cmd`. It uses the **same folders and files** as the stock larp package, so nothing has to be moved or renamed, and your saves, caches and settings are kept.

### Requirements

- Windows 10 or 11 (x64).
- A working larp package: the full `Larp\` folder (with `configure.cmd`, `series-x.cmd`, `options.ini` and `bin\`), not just `larp.exe`. See larp's [setup guide](https://github.com/gamingwithhomie/larp/blob/main/docs/setup-and-quickstart.md).
- Your own unpacked copy of the game (the folder with `game_scarlett_master.exe`).
- Tested with larp **v1.1.6-amd**, **v1.2.4-amd** and **v1.3.1-amd** (release/amd-v1.3.1) ([LarpCity](https://github.com/larpcity/larp)).
- Nothing to install and no administrator rights. The phone and TV mods also need the Microsoft Edge WebView2 Runtime, which Windows 11 already has.

### Steps

1. **Download** the `LARP-Launcher-vX.Y.Z.zip` of the latest release from the [Releases](https://github.com/aaddrruuss/larp-launcher/releases) page and extract `LARP Launcher.exe` from it, or build it yourself (see [Building](#building)).
2. **Put it in your `Larp\` folder**, beside `configure.cmd` and `series-x.cmd`. Not inside `bin\` (it also works from there, but the top folder is the intended place):

   ```
   Larp\
     LARP Launcher.exe   <- here
     configure.cmd
     series-s.cmd
     series-x.cmd
     options.ini
     game-dir.txt        (written by configure.cmd or by the launcher)
     bin\larp.exe
     cache\  data\  logs\  mods\
   ```

3. **Open it.** It finds `bin\larp.exe` by itself. If you already ran `configure.cmd`, it also reads your game folder from `game-dir.txt`.
4. **Game not found?** Go to *Settings → Game & Cache*, press **BROWSE** and pick `game_scarlett_master.exe`. The launcher writes `game-dir.txt` the same way `configure.cmd` does.
5. **Pick your settings.** If unsure, use *Settings → Engine & Memory → Recommended*. The **Console target** (Series X / Series S) replaces choosing between `series-x.cmd` and `series-s.cmd`: use Series S on GPUs with 8–12 GB of VRAM.
6. Press **LAUNCH** on the *Play* tab.

### What stays the same

| Thing | Where | With the launcher |
|---|---|---|
| Saves | `data\7952987A\saves` | Used as they are. They become the **Default** profile in the *Profiles* tab. |
| Shader and pipeline caches | `cache\` | Reused: no rebuild on the first start. |
| `options.ini` (`frame_rate`, `stream_budget`, `fsr_fg_version`) | `Larp\` | Read and written by the launcher, which passes them to larp as `launch.ps1` does. `series-x.cmd` keeps working with it. |
| `settings.ini` (the F10 menu) | `data\` | Shown and edited in *Settings → Advanced (.ini)*. |
| `controls.ini`, `mods\`, `mfg\`, `bin\dlss\`, `bin\fsr\` | as before | Used as before. |

- You can still start the game with `series-x.cmd` / `series-s.cmd` at any time; the two do not get in each other's way. Options that the launcher passes as variables (HDR, display mode, launch overrides…) only apply when the game is started from the launcher. Options stored in `settings.ini` apply both ways.
- **Updating larp:** replace `bin\larp.exe` as usual. The launcher does not need updating with it.
- **NVIDIA users:** larp's shader heap fix (`larp.exe nv-profile --mb 2048`, from an administrator PowerShell) is still needed. The launcher does not do it for you.
- **Removing the launcher:** delete `LARP Launcher.exe` and `launcher.txt`. Before that, switch back to the **Default** save profile so your main saves are in `data\7952987A\saves`. Other profiles stay in `data\7952987A\save-profiles\`.

### Folder layout after use

```
Larp\
  LARP Launcher.exe
  launcher.txt     <- the launcher's own settings
  bin\larp.exe
  mods\            <- mods larp loads (managed by the Mods tab)
  mods\disabled\   <- mods turned off
  data\  cache\  logs\
```

## Launch overrides

*Settings → Engine & Memory → LAUNCH OVERRIDES* takes larp environment variables, one per line or separated by `;`:

```
LARP_HDR_MAX_NITS=800; LARP_FSR_VERSION=3
LARP_CORES=title
```

- They are applied last, so they win over what the launcher sets itself.
- Only `LARP_*` names are accepted. `LARP_CACHE_DIR` and `LARP_DATA_DIR` are refused so the install stays portable.
- They are saved in `launcher.txt` and the Play tab shows how many are active.

The full list, grouped and explained: **[OVERRIDES.md](OVERRIDES.md)**.

## Building

Requires Rust (edition 2024) on Windows (x64, MSVC).

```
cargo build --release
```

The executable is `target\release\larp-launcher.exe`. Rename it to `LARP Launcher.exe` if you like.

```
cargo test --release
```

## Mods made for it

[larp-phone-mod](https://github.com/aaddrruuss/larp-phone-mod) builds two mods that the Mods tab manages:

- `larp_phone_web.dll`: YouTube and a web browser on the in-game phone.
- `larp_tv.dll`: live TV channels on the in-game TVs.

## Credits

- **[larp](https://github.com/gamingwithhomie/larp)** by gamingwithhomie and contributors: the runner this launcher starts and configures, and the source of the environment variables documented in [OVERRIDES.md](OVERRIDES.md). GPL-3.0.
- **[ReVIctory](https://github.com/ReTerryDavis/ReVIctory)** by ReTerryDavis and contributors: the launcher this one is based on (design, layout and code). GPL-3.0.
- **[Save Garage](https://github.com/NotHGM/save-garage)** by NotHGM: gets GTA VI saves off a normal PS5 over the home network, decrypts them through GarlicSaves, converts them, and its engine reads and writes saves for EDIT SAVE. Its official 1.54.0 release is built into the launcher unchanged (`vendor/save-garage`, SHA-256 checked when building and before unpacking; nothing is downloaded) and runs from `tools\SaveGarage` with its automatic updates off. GPL-3.0 with the additional terms in its NOTICE.
- **[gta6-ps5-to-victory](https://github.com/Noamb15/gta6-ps5-to-victory)** by Noamb15: `bin\gta6save.exe`, when present, converts decrypted PS5 saves (else Save Garage does). MIT.

The icon and background in `assets\` are original artwork, drawn by code (`assets\new\make_assets.py`).

## License

GPL-3.0-or-later (see [LICENSE](LICENSE)). It is a derivative of ReVIctory's launcher, which is GPL-3.0.
