# Launch overrides: every `LARP_*` variable

These are the environment variables **[larp](https://github.com/gamingwithhomie/larp)** reads, plus those of the mods built for this launcher. Type them in *Settings → Engine & Memory → LAUNCH OVERRIDES*:

```
LARP_HDR_MAX_NITS=800; LARP_CORES=title
LARP_DLSS_PRESET=K
```

- One per line, or several separated by `;`. Quotes around a value are optional.
- Overrides are applied **last**: they win over anything the launcher sets from its own switches.
- Names are not case sensitive. Only `LARP_*` names are accepted.
- ★ = the launcher already sets this one from a switch or a list. Use the switch unless you need a value it does not offer.
- 🔧 = diagnostics: for bug hunting, not for playing. Many cost performance or fill the disk, and some work only in a *diagnostics* build of larp.

The list was gathered from larp's source (v1.1.6-amd, updated for v1.2.4-amd; game build 1.0.2.1) and its `docs/environment-variables.md`. A newer larp may add, rename or drop variables: if one seems to do nothing, check the log in `logs\`.

---

## Contents

1. [Display & output](#1-display--output)
2. [Upscaling](#2-upscaling)
3. [Frame generation & latency](#3-frame-generation--latency)
4. [HDR & image](#4-hdr--image)
5. [Game options](#5-game-options)
6. [Controls, mouse & keyboard](#6-controls-mouse--keyboard)
7. [Controllers & DualSense](#7-controllers--dualsense)
8. [Map mouse](#8-map-mouse)
9. [Audio](#9-audio)
10. [CPU, threads & streaming](#10-cpu-threads--streaming)
11. [Pipelines & shader cache](#11-pipelines--shader-cache)
12. [GPU memory & compatibility](#12-gpu-memory--compatibility)
13. [Engine optimizations](#13-engine-optimizations)
14. [Mods & external tools](#14-mods--external-tools)
15. [Mods built for this launcher](#15-mods-built-for-this-launcher)
16. [Logging & diagnostics 🔧](#16-logging--diagnostics-)
17. [Capture & recording 🔧](#17-capture--recording-)
18. [Shader translation & developer tools 🔧](#18-shader-translation--developer-tools-)
19. [Not usable as overrides](#19-not-usable-as-overrides)

---

## 1. Display & output

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_DARK_TITLE` | `auto`, `1`, `0` | `auto` | Dark Windows title bar. `auto` follows the system theme. |
| `LARP_DISPLAY_MODE` ★ | `windowed`, `borderless`, `fullscreen` | `windowed` | Window mode entered at start. |
| `LARP_RESOLUTION` | `WxH` (e.g. `2560x1440`) | game default | Output resolution at start. On build 1.0.2.1, `3440x1440` gives native ultrawide. |
| `LARP_SKIP_BINK` | `0`, `1`, `all` | `0` | Skips Bink movies. `1`: those that play once (logos, intros). `all`: also the looping ones (menu backgrounds, which then stay dark). |
| `LARP_SKIP_INTRO` ★ | `0`, `1` | `0` | Skips the intro movie and goes straight to the menu. |
| `LARP_STRETCH` | `0`, `1` | `0` | Stretches the picture to fill the window instead of keeping 16:9 with black bars. |

## 2. Upscaling

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_UPSCALER` | `off`, `dlss`, `fsr`, `dittosr` | from `settings.ini` | Upscaler. `off` uses the game's own. |
| `LARP_UPSCALER_SCALE` | `native`, `ultra quality`, `quality`, `balanced`, `performance`, `ultra performance` (or `1`, `0.77`, `0.667`, `0.58`, `0.5`, `0.333`) | from `settings.ini` | Render size as a part of the output. `native` = anti-aliasing only. |
| `LARP_SHARPENING` | `off`, `0.1` … `1` | from `settings.ini` | Sharpening after upscaling: FSR's own under FSR, NVIDIA Image Scaling under DLSS. DittoSR uses its own `dittosr.ini`. |
| `LARP_FSR_VERSION` ★ | `3`, or a version | newest available | Picks the FSR version. `3` forces FSR 3.1 instead of FSR 4: needed on RDNA 3 and older (e.g. RX 7600 XT), which have no FP8. |
| `LARP_FSR_PATH` | folder | beside `larp.exe` | Folder with `amd_fidelityfx_loader_dx12.dll`. |
| `LARP_FSR_AUTO_EXPOSURE` | `0` | on | `0` turns off FSR's auto exposure. Fixes too-dark, half-brightness shadows with FSR 4 INT8 on RDNA 3 / 4. |
| `LARP_FSR_PRE_EXPOSURE` | float (e.g. `0.25`) | game's value | Overrides FSR's pre-exposure. Use with `LARP_FSR_AUTO_EXPOSURE=0` to recover dark shadows. |
| `LARP_DITTOSR_PATH` | folder | `dittosr\` beside `larp.exe` | Folder with DittoSR's `amd_fidelityfx_dx12.dll` and `dittosr.ini`. |
| `LARP_DLSS_PATH` | folder | beside `larp.exe` | Folder with the DLSS DLLs (`nvngx_dlss.dll`…). NGX writes its own logs there. |
| `LARP_DLSS_PRESET` | `A` … `O`, or a number | `M` | DLSS model preset. |
| `LARP_DLSS_JITTER` | `negate` | normal | Flips the sign of the camera jitter passed to DLSS. Try it only if DLSS looks shaky or blurry. |

## 3. Frame generation & latency

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_FRAME_GENERATION` | `off`, `2x`, `3x`, `4x` | from `settings.ini` | Generated frames per real frame. |
| `LARP_FRAME_GENERATOR` | `dlss`, `fsr`, `mvfg`, `ditto` | from `settings.ini` | Which frame generator. `dlss` needs an RTX 40+ (or MFG Unlocker on RTX 30). `fsr` / `mvfg` / `ditto` run on any GPU. |
| `LARP_FG_HUDLESS` | `0` to turn off | on | Generates frames from the picture **without** the HUD, then puts the HUD back. `0` only if that capture misbehaves. |
| `LARP_FG_PACE_MADE` | `0` to turn off | on | Paces shown frames from when the first generated frame is ready. Fixes uneven frame times. `0` restores the old timing. |
| `LARP_FSR_FG_VERSION` | `default`, or a version (`3.1`, `4.0`, `3.1.6`) | newest | Pins the FSR frame generation version, if the card offers it. Also `fsr_fg_version` in `options.ini` (the launcher passes it). larp v1.2.3-amd.2+. |
| `LARP_FG_BACKEND` | `ngx`, `streamline` | `ngx` | Backend for DLSS frame generation. `streamline` loads NVIDIA Streamline (needs its DLLs). |
| `LARP_STREAMLINE_DIR` | folder | `streamline\`, `dlss\` or `LARP_DLSS_PATH` | Folder with `sl.interposer.dll`. Streamline only. |
| `LARP_STREAMLINE_VERIFY` | `0` to skip | on | Checks Streamline's signature before loading it. Streamline only. |
| `LARP_STREAMLINE_LOG` | folder | unset | Streamline's verbose log, written there. Streamline only. |
| `LARP_SL_BUFFERS` | `2` … `8` | `4` | Swap chain back buffers while Streamline owns it. Streamline only. |
| `LARP_REFLEX` | `off`, `on`, `boost` | from `settings.ini` | NVIDIA Reflex low latency. NVIDIA only. |
| `LARP_ANTILAG2` | `0`, `1` | `0` | AMD Radeon Anti-Lag 2 (lower input latency). Also `antilag2` in F10. AMD builds, larp v1.1.11-amd+. |
| `LARP_EVEN_PACING` | `0`, `1` | `0` | Frames start at least one frame interval apart and never rush to catch up: steadier frame times, at the cost of the odd dropped frame. larp v1.2.3-amd+. |
| `LARP_MFG_UNLOCKER` | `0`, `1` | `0` | Loads MFG Unlocker (`mfg\winmm.dll`) before D3D12 starts, for DLSS frame generation on RTX 30. |
| `LARP_MFG_UNLOCKER_DLL` | path | `mfg\winmm.dll` | Explicit path to MFG Unlocker's DLL. |

## 4. HDR & image

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_HDR` ★ | `0`, `1` | `0` | Native HDR10 output when Windows HDR is on. |
| `LARP_HDR_MAX_NITS` | `200` … `10000` | from the monitor (EDID) | Peak brightness the game is told, in HDR. |
| `LARP_HDR_PAPER_WHITE` | `80` … `500` | `150` | Brightness of the HUD and menus in nits, in HDR. |
| `LARP_EXPOSURE` | `-2.0` … `+2.0` | `0.0` | Brightness offset in EV. Also live in the F10 menu. |
| `LARP_TEXTURE_DETAIL` | `full`, `1 level down`, `2 levels down` (or `0`, `1`, `2`) | `full` | Texture quality. Lower it to save VRAM on 8 GB cards. |

## 5. Game options

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_FRAME_RATE` ★ | `30`, `40`, `60`, `120`, `240` | from `settings.ini` | Frame rate cap. |
| `LARP_FIRST_PERSON` | `0`, `1` | `0` | The game's own first-person view. Also F7 in game and F10 → `first_person`. Build 1.0.2.1 only. |
| `LARP_HUD_PLACEMENT` | `centered`, `screen edges` (or `0`, `1`) | `centered` | Where the HUD sits on wide screens. |
| `LARP_HUD_SCALE` | `0.5`, `0.75`, `1`, `1.25`, `1.5` | `1` | HUD size. |
| `LARP_LANGUAGE` | `auto`, `en`, `de`, `fr`, `es`, `pl`, `pt-BR`, `tr`, `zh-CN`, `zh-TW` | `auto` | Language of larp's own overlay, F10 menu and messages (not the game's). |
| `LARP_PERF_OVERLAY` ★ | `0`, `1` | `0` | Performance overlay (fps, frame time). |
| `LARP_EXPERIMENTAL_VIRTUAL_HUD` | `1` | off | Experimental HUD path that reads the old settings layout. May break the HUD. |

## 6. Controls, mouse & keyboard

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_CONTROLS` ★ | `auto`, `mnk`, `pad` | `auto` | `mnk` forces mouse and keyboard. `pad` turns off mouse capture. `auto` uses mouse and keyboard until a controller is used. |
| `LARP_CONTROLS_INI` | path | `controls.ini` in larp's folder | Another key binding file. |
| `LARP_PROMPTS` ★ | `auto`, `xbox`, `playstation`, `keys` | `auto` | Button icons shown in game. |
| `LARP_MOUSE_SENS` | float (e.g. `1.5`) | `1.0` | Mouse look sensitivity. Also in `controls.ini`. |
| `LARP_MOUSE_INVERT_Y` | `0`, `1` | `0` | Inverts vertical mouse look. |
| `LARP_MOUSE_CAMERA` | `direct` (or `1`, `native`) | unset (mouse acts as right stick) | Direct 1:1 mouse camera: no stick dead zone or smoothing. |
| `LARP_MOUSE_CAMERA_SENS` | float | `0.0015` | Radians per mouse count for `LARP_MOUSE_CAMERA=direct`. |
| `LARP_WHEEL_SCROLL_INVERT` | `0`, `1` | `0` | Inverts the mouse wheel for weapon and radio selection. |
| `LARP_KEYBOARD_DRIVING` | `0`, `1` | `0` | Keyboard driving: W / S gas and brake, Shift / Ctrl lean, mouse buttons = LB / RB. Build 1.0.2.1. |
| `LARP_VEHICLE_AUTO_CENTER` | `0`, `1` | `1` | `0` keeps the vehicle camera where you leave it. Build 1.0.2.1. |
| `LARP_IME_DETACH` | `0` to turn off | on | Detaches the Windows IME (Chinese / Japanese / Korean input) so it does not grab WASD or Shift. |
| `LARP_INPUT_SCRIPT` | file | unset | Plays a scripted input file on controller 1 (automation and testing). |

## 7. Controllers & DualSense

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_DUALSENSE` | `0`, `1`, other | only when no Xbox pad | PlayStation pads (DualSense and DualShock 4). `0`: never read. `1`: read beside Xbox pads. Anything else: only while no Xbox pad is connected. |
| `LARP_DS_TRIGGERS` ★ | `0`, `1` | `0` | DualSense adaptive triggers, over USB and Bluetooth. |
| `LARP_DS_LIGHTBAR` | `RRGGBB` or `off` | blue | DualSense light bar colour (e.g. `FF0080`). |
| `LARP_SDL_PATH` | folder | larp's folder | Folder with `SDL3.dll`, used for controllers. |
| `LARP_TRAINER` ★ | `0`, `1` | `0` | Shared controller page for trainers and mods. The launcher always turns it on: the phone mod needs it. |

## 8. Map mouse

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_MAP_MOUSE` | `0` to turn off | on (mouse and keyboard) | Mouse on the world map: click = waypoint, drag = pan, wheel = zoom, right click = back. |
| `LARP_MAP_DRAG_INVERT` | `0`, `1` | `0` | Inverts map dragging. |
| `LARP_MAP_DRAG_SENS` | float | `1.0` | Map drag speed. |
| `LARP_MAP_WHEEL_INVERT` | `0`, `1` | `0` | Inverts map zoom with the wheel. |

## 9. Audio

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_XMA_PRIORITY` | `-2` … `2` | above normal | Thread priority of the audio decoder. Raise it if audio stutters under load; `0` keeps it out of the way on many-core CPUs. |
| `LARP_AUDIO_LOCK` | `0`, `1` | `0` | Keeps the game's audio memory in RAM (at most 1 GiB) so long sessions do not crackle when Windows pages it out. |
| `LARP_VOICE_LOG` 🔧 | milliseconds | off | Logs every active audio voice at that interval. |

## 10. CPU, threads & streaming

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_CORES` | `fast`, `ccd`, `title`, `free` | `fast` | Where the game's threads run. `fast`: on the fastest cores (good for X3D and hybrid CPUs). `ccd` (AMD builds, v1.2.3-amd+): on one CCD of a two-CCD Ryzen (e.g. 7950X3D); no effect on one-CCD CPUs such as the 7800X3D. `title`: the game's own placement. `free`: no binding, Windows decides. |
| `LARP_SUBRENDER_WORKERS` | number | game's own | Game render-recording threads, above what the game ships with (up to your core count). Can help on CPUs with many cores. |
| `LARP_DSTORAGE_WORKERS` | `1` … `64` | logical cores | DirectStorage decompression threads. |
| `LARP_DSTORAGE_STAGING_MB` | `16` … `512` | `32` | DirectStorage staging buffer, in MiB. Raise it for fast NVMe drives. |
| `LARP_DSTORAGE_CACHE_GB` | GB | built-in limit | Size cap of the cache of decoded assets kept between runs. |
| `LARP_WORKER_STACK_MB` | `0`, `1` … `1024` | `64` under Wine, Rust default on Windows | Stack size of the pipeline worker threads. `0` = Rust default (2 MiB). |
| `LARP_GUARD_HOT` | ms, `0` | `20` under Wine, `0` on Windows | Memory blocks the game rewrites within this time stay unguarded. Fewer faults; mainly for Wine / Proton. |
| `LARP_ONE_QUEUE` ★ | `0`, `1` | `0` | Runs the game's compute work on the graphics queue too. Slower but more stable on some drivers (the launcher's "Safe mode"). |

## 11. Pipelines & shader cache

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_PRELOAD` ★ | `0`, `1` | `0` | Preload run: builds every pipeline earlier runs listed, saves them and exits. The next start's wait at the menu is short. |
| `LARP_PRELOAD_FLUSH_S` | seconds | `10` | How long a preload run waits for the cache writer before exiting. |
| `LARP_PRELOAD_THREADS` ★ | `low`, `medium`, `high`, `max`, `1` … `32` | `high` (75 % of threads) | Threads compiling shaders and pipelines in the background. |
| `LARP_PRELOAD_CPU` | same as above | — | Alias of `LARP_PRELOAD_THREADS`. |
| `LARP_PIPELINE_WAIT_MS` ★ | ms (e.g. `8`) | `0` | Each frame waits up to this long for pipelines still compiling. Fewer pop-ins and hitches, at a small fps cost. |
| `LARP_DEFER_CACHED_COMPUTE` | `1` | off | Loads cached compute pipelines only when first used. Faster start, less RAM, maybe brief hitches. |
| `LARP_LEAVE_OUT` | `hash1,hash2` | unset | 16-hex-digit shader hashes whose pipelines are skipped. To dodge a shader that crashes. |
| `LARP_SKIP_PIPELINES` | hash list | unset | Pipelines using these shaders are skipped. |
| `LARP_PIPELINE_CACHE_DIR` | folder | `cache\pipelines` | Keeps compiled pipelines in another folder (e.g. a faster drive). Also `pipeline_cache_dir` in `settings.ini`. |
| `LARP_COMPILER_GUARD` | `0` to turn off | on | Survives crashes of AMD's shader compiler (`amdxc64.dll`) on a pipeline worker: the bad pipeline is noted in `warm-bad.txt` and skipped instead of closing the game. |

## 12. GPU memory & compatibility

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_AMD_GLASS_PREPASS` | `0`, `1` | `0` | `1` keeps the breakable-glass shader on AMD GPUs. It is skipped by default because it crashes the AMD driver (`amdxc64`). |
| `LARP_BVH_FENCES` | `0`, `1` | `1` on AMD, `0` on NVIDIA | Memory fences in the ray tracing structure builder. Fixes RT corruption on AMD. |
| `LARP_LOOP_EXIT` | `0`, `1` | `1` on Windows, `0` under Wine | Shader translation: loops that hit their limit exit cleanly. Uses fewer GPU registers on AMD (faster). Part of the cache key: changing it rebuilds shaders. |
| `LARP_JOIN_EDGES` | `0`, `1` | `1` on Windows, `0` under Wine | Shader translation: drops empty blocks. Fewer registers on AMD. Part of the cache key. |
| `LARP_VIEW_HEAP` | `uncapped` | capped (1,000,000) | Larger descriptor heap. **Breaks lighting and RT shadows on AMD** (pitch black); only if a log asks for it. |
| `LARP_ALIAS_SHARE` | `0`, `1` | automatic (by VRAM) | `1` shares GPU memory between overlapping game resources (saves VRAM on small cards). `0` gives each its own copy. |
| `LARP_RT_POSITIONS_MB` | `1` … `4095` | built-in size | Size of the ray tracing positions pool, in MiB. Raise it if the log says it ran out. |
| `LARP_RT_WHOLE` | set | off | Ray tracing structures use whole buffers instead of reserved (tiled) ones. |
| `LARP_WINE_NO_SPARSE` | `0`, `1` | `1` under Wine, `0` on Windows | No reserved (tiled) buffers. Avoids an NVIDIA driver crash under Proton. |
| `LARP_CVV` | `0`, `1`, `off`, `on` | `off` | NVIDIA only: CPU-visible VRAM through NVAPI, for RTX 20 / Windows 10 with Resizable BAR. Also in F10. |
| `LARP_MESH_EDGE_FLAGS` | `1` | off | Reads mesh shader edge flags the way the console does. For missing-triangle bugs. |
| `LARP_BCPACK_OLD_BC7` | `1` | off | Old BC7 texture decoding, to compare against. Off matches the console. |
| `LARP_HOST_WAVE` | `32`, `64` | the GPU's | Wave width larp translates shaders for. |
| `LARP_HEAP_FIRST_LANE` | `0`, `1` | `1` on AMD under Windows | Shader translation fix for `0x887A0006` crashes on RDNA 2/3/4 (view-heap index miscompiled by the AMD driver). Part of the cache key. |
| `LARP_NO_LIVE_QUADS` | `0`, `1`, or shader hashes | on for AMD under Windows | Shader translation fix for rainbow glass / glow on AMD. Part of the cache key. |
| `LARP_ALLOW_NO_RT` | set | off | Starts even on a GPU without DXR 1.1 ray tracing (RX 5000, many integrated GPUs). Lighting is then wrong; unsupported. |

## 13. Engine optimizations

All are **on** by default. `0` (or `off`) turns one off; this takes effect on the next start. Turn one off only to test whether it causes a problem.

| Variable | What it does |
|---|---|
| `LARP_FAST_HEAP_TABLES` ★ | Fast path for descriptor heap lookups. |
| `LARP_OPT_COPY_BATCH` | Merges and sorts GPU copies into fewer, larger batches. |
| `LARP_OPT_LIST_REUSE` | Skips redundant command list clears and batches list recycling. |
| `LARP_OPT_RELEASE_HELD` | Lock-free release of held resources and a background cleanup thread. |
| `LARP_OPT_VIEW_MIRROR` | Skips redundant D3D12 descriptor writes. |

## 14. Mods & external tools

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_NO_MODS` ★ | `0`, `1` | `0` | `1` loads no mods from `mods\`. Use it to check whether a mod causes a problem. |
| `LARP_HOST_NAME` | file name (e.g. `host.exe`) | unset | While mods load, the process says it is this file. For mods that only start inside a program they know. |
| `LARP_NO_ADVISOR` | `0`, `1` | `0` | Silences the start-up warnings (NVIDIA shader heap, RAM speed). |

## 15. Mods built for this launcher

| Variable | Values | Default | What it does |
|---|---|---|---|
| `LARP_PHONE_WEB` ★ | `0`, `1` | `1` (set by the launcher) | Turns on `larp_phone_web.dll` (YouTube and browser on the phone). The launcher always sets it: turn the mod off in the **Mods** tab instead. |
| `LARP_PHONE_WEB_KEY` | `F1` … `F12` | `F11` | Key that opens and closes the phone's web apps. Avoid `F7` (first person) and `F12` (TV). |
| `LARP_PHONE_RT` | `WxH` | auto-detected | Size of the phone screen texture, if detection fails on another game build. |
| `LARP_TV` | `0` | on | `0` turns off `larp_tv.dll` (TV channels) without removing it. |
| `LARP_TV_RT` | `WxH` | `1920x1088` | Size of the TV screen texture, if another game build uses another size. |

The TV channels are listed in `tv-channels.txt` (`Name = URL`, one per line). The volume is kept in `tv-volume.txt`.

## 16. Logging & diagnostics 🔧

| Variable | Values | What it does |
|---|---|---|
| `LARP_LOG` | filter (e.g. `debug`, `info,larp=debug`) | Log detail. Default `info`. `debug` makes large logs. |
| `LARP_STALL_S` | seconds, `0` | Seconds without a new frame before a freeze is logged. Default `20`; `0` = never. |
| `LARP_STACKS` | `s1,s2,…` | Prints every thread's stack at those seconds after start. For freezes. |
| `LARP_D3D12_DEBUG` | `0`, `1` | Windows D3D12 debug layer (needs the Graphics Tools optional feature). Very slow. |
| `LARP_D3D12_GBV` | set | GPU-based validation: bad descriptor reads become messages instead of crashes. Very slow. |
| `LARP_D3D12_DRED` | set | On a GPU crash (device removed), logs the command and address that failed. Small cost. **The most useful one for GPU crash reports.** |
| `LARP_NAME_OBJECTS` | set | Gives D3D12 objects names, so crash tools can show them. |
| `LARP_AFTERMATH` | folder | NVIDIA Nsight Aftermath GPU crash dumps, written there. NVIDIA only. |
| `LARP_AFTERMATH_PATH` | path | Path of the Aftermath DLL. |
| `LARP_BYTE_VIEWS` | `0` | Builds every buffer view by element. For bisecting `0x887A0005` crashes. |
| `LARP_SHADER_REPLACE` | folder, `0` | Folder of replacement shaders (default `bin\shader-replace`). `0` runs every shader as translated. For bisecting `0x887A0005`. |
| `LARP_GPU_TIMING` | set | Times every command list and logs slow ones. Slow. |
| `LARP_CARD_TIMES` | not `0` | Sums GPU time by what ran (shaders, passes). |
| `LARP_SHADER_NAMES` | file | `hash<TAB>name` lines, to put names on shaders in the GPU time report. |
| `LARP_DLSS_LOG` | `1` | NGX / DLSS verbose log. |
| `LARP_NOTE_BUFFERS` | `1` | Logs every GPU buffer or texture of 1 MiB or more as it is created and freed. |
| `LARP_HEAP_CHECK` | `1` | Checks uploaded data against the game's memory each frame. Slow. |
| `LARP_KEPT_CHECK` | `1` | Checks texture mip levels kept across changes. |
| `LARP_STREAMED_FINAL_CHECK` | `1` | Checks streamed chunks byte by byte. |
| `LARP_WCHEAP_FINAL_CHECK` | `1` | Checks the write-combined heap byte by byte. |
| `LARP_DSTORAGE_CACHE_CHECK` | `1` | Decodes cache hits again and compares them. |
| `LARP_WRITERS` | `1` | Logs which code writes guarded memory. Ruins frame time. |
| `LARP_ASK_WHY` | `1` | Keeps a table of why each resource was made. |
| `LARP_ALIAS_POOL_DUMP` | `1` | Dumps the alias pool layout. |
| `LARP_LOOP_REPORT` | not `0` | Reports shader loops that hit their limit. Part of the cache key. |
| `LARP_WATCH_PICKS` | `hash:u<n>:s<slot>+<dword>:<offset>` | Logs which descriptor slots a shader picks. |
| `LARP_MVFG_OFF` | `nogap,noedge,noshade,nocore,noboth,nofringe,mvflip` | Turns off parts of the `mvfg` frame generator, to compare. |
| `LARP_TRACY_FINE` | `1` | Fine-grained zones for the Tracy profiler. |
| `LARP_TRACY_WAIT` | seconds | Waits for the Tracy profiler to connect before starting. |
| `LARP_PIX` | set | Loads Microsoft PIX capture libraries. |
| `LARP_WARP` | `1` | Uses WARP (software D3D12) instead of the GPU. Extremely slow. |

## 17. Capture & recording 🔧

| Variable | Values | What it does |
|---|---|---|
| `LARP_CAPTURE` | folder | Saves captured frames there. |
| `LARP_CAPTURE_FRAMES` | number | Frames per capture (default `1`). |
| `LARP_CAPTURE_WORLD` | set | Captures the world picture before the HUD. |
| `LARP_CAPTURE_WORLD_EVERY` | number | Captures every nth frame instead. |
| `LARP_DUMP_TARGETS` | set | Dumps every render target. Huge. |
| `LARP_DUMP_DRAW_BYTES` | `hash[:follow…][,…]` | Dumps the raw bytes of the draws using those shaders. |
| `LARP_MENU_SHOT` | `.ppm` file | Saves a picture of the F10 menu's look. |
| `LARP_RECORD` | `hash[:c],…` | Records the render passes of those shaders (`:c` without textures). |
| `LARP_RECORD_BACKLOG_MB` | MiB | Pass recorder backlog (default `1536`). |
| `LARP_RECORD_CHUNK_MB` | MiB | Pass recorder chunk size (default `128`). |
| `LARP_RECORD_CONSTANTS` | number | Constants kept per pass (default `512`). |
| `LARP_RECORD_COPIES` | number | Copies kept per pass (default `64`). |
| `LARP_RECORD_CROP` | rectangle | Records only that part of the frame. |
| `LARP_RECORD_DEPTH` | `0`, `1` | Also records depth (default `1`). |
| `LARP_RECORD_FIRST` | number | Passes recorded first (default `4`). |
| `LARP_RECORD_FLASH` | `1` | Flashes the recorded passes on screen. |
| `LARP_RECORD_POOL_MB` | MiB | Pass recorder pool (default `1024`). |
| `LARP_RECORD_RING_MB` | MiB | Pass recorder ring (default `2048`). |
| `LARP_RECORD_TOGGLE_GB` | GB | Size cap of one recording session (default `40`). |
| `LARP_XMA_DUMP` | folder | Saves the first 32 audio streams for decoder testing. |

## 18. Shader translation & developer tools 🔧

These change how shaders are translated. Most are part of the shader cache key: changing one **rebuilds every shader** (a long first start).

| Variable | Values | What it does |
|---|---|---|
| `LARP_SHADER_OPT` | list of passes | Which optimization passes run on translated shaders. Default: all. |
| `LARP_SHADER_LOOP_LIMIT` | number | Iteration limit of shader loops (diagnostics builds). |
| `LARP_SHADER_SAVE` | folder | Saves every shader as the game gave it (`.cdxil`) and as translated (`.dxil`). |
| `LARP_NATIVE_SHADERS` | list | Keeps the translated game shaders for replacements that do not fit their layout. |
| `LARP_DXIL` | path | Where `dxil.dll` (the shader validator) is loaded from. |
| `LARP_EMIT_DUMP` | folder | Offline translator (`--list`): writes every emitted shader. |
| `LARP_HOST_MAX_WAVE` | `32` | Offline translator: translates as for a GPU with 32-lane waves. |
| `LARP_VIEW_LIMIT` | number | Offline translator: translates as for a capped descriptor heap. |
| `LARP_LIST_BENCH_DIR` | folder | Saves created pipelines for benchmarking. |

## 19. Not usable as overrides

| Variable | Why |
|---|---|
| `LARP_CACHE_DIR`, `LARP_DATA_DIR` | Refused by the launcher: they would move the cache and data out of the portable folder. |
| `LARP_GAME_DIR` | The launcher sets it from the game executable chosen in *Game & Cache*. Change it there. |
| `LARP_RELAUNCHED_FROM` | Internal: set by larp itself when it restarts. |
| `LARP_TEST_INI`, `LARP_XMA_REFERENCE`, `LARP_XMA_STREAMS` | Used only by larp's automated tests. |

Variables in larp's own docs that this larp build no longer reads: `LARP_NATIVE_OUTPUT`, `LARP_NATIVE_SIZE`, `LARP_DISPLAY_REFRESH` and `LARP_DS_TRIGGER_RUMBLE`.

---

*Source: [larp](https://github.com/gamingwithhomie/larp) (GPL-3.0) and its `docs/environment-variables.md`. Launcher based on [ReVIctory](https://github.com/ReTerryDavis/ReVIctory) (GPL-3.0).*
