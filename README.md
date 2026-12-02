# LNX-victory: one port, everything merged

> ⚠️ New features land in [`one`](https://github.com/Linox-IDK/LNX-victory/tree/one) first;
> [`main`](https://github.com/Linox-IDK/LNX-victory/tree/main) gets them once they have been played. Since
> 2026-12-01 `main` is `one` (the older `main`, stable but far slower and rougher, is commit `541f07ea6`).

LNX-victory runs an Xbox Series title natively on Windows from files you supply.
It is a compatibility layer (console AMD wave64 shaders translated to DXIL, the console's
runtime rebuilt on Direct3D 12). This branch, `one`, merges the active forks into a single
port and adds **LNX-VI**, a small launcher, plus a preload step that compiles shaders
before you play. It is tuned for **8 GB NVIDIA cards**. It was tested on an RTX 5060 Ti 8 GB
with a Ryzen 5 9600X, 32 GB RAM and Windows 11.

Discord: [LNX-Victory](https://discord.gg/fgyJvAacxV)

> 🙋 **Looking for testers with stronger PCs.** Every number here comes from one mid-range PC
> (RTX 5060 Ti 8 GB on PCIe 4.0 x8, Ryzen 5 9600X, 32 GB RAM). Both the CPU and the card are near
> their limit, so I need to see how the port runs on better hardware: a card with more memory
> (12 GB or more, RTX 4070/4080/4090/5070/5080/5090), a faster CPU (more cores or X3D) or a full
> PCIe x16 slot. Join the Discord and post your specs, the fps on the overlay and the log.

## Download (no build needed)

A ready `victory.exe` is on the [Releases](https://github.com/Linox-IDK/LNX-victory/releases) page.
It holds the port only: **no game files** (use your own copy) and **no NVIDIA DLLs**.

1. Unzip the release anywhere and open **`LNX-VI.exe`**.
2. It asks for your game folder once, and offers **GET DLSS FILES** (NVIDIA's files, about 70 MB, once).
3. Press **PLAY**. The first profile is picked for your card (RTX 20 to 50): ray tracing, DLSS mode and
   frame gen set for it.
4. Crash or bug? Press **COPY LOG**: it saves one report (your user name taken out) to send on the Discord.
5. New version out? SETTINGS > the game > **UPDATE** downloads it and restarts the launcher.

By hand instead: see [Recommended settings for 8 GB cards](#recommended-settings-for-8-gb-cards).

The first start translates the shaders and builds the pipelines (long, once). Logs are in
`%LOCALAPPDATA%\victory\logs`: post them on the Discord when something breaks.

Settings tested on the RTX 5060 Ti 8 GB (2026-12-02, native RT on, geometry shaders on):

| Console | DLSS | fps (frame gen off) | Card memory |
| --- | --- | --- | --- |
| Series S | Quality | about 15 (30 with frame gen 2x): clean picture, **recommended** | 6.0 GB, fits |
| Series S | Balanced | 22-23 (45 with frame gen 2x) | 6.2 GB |
| Series X | Balanced | 15-16 | 7.2 GB, over the 8 GB card's budget |
| Series X | Quality | 13 (27 with frame gen 2x): looks best, stable | 7.9 GB, over the budget |

Faces are clean by default now (F1 > "Face pass and heat haze": faces on, haze off).

## At a glance: PortWatch test (2026-12-01)

Run to [PortWatch](https://portwatch-vi.xyz)'s test rules: **render 2560x1440, output 3840x2160**
(Series X profile), **DLSS Quality**, **no frame generation**, no driver upscaling (RSR/NIS). New
game, the prologue. Click a test to switch:

<details open>
<summary><b>RT ON</b> (native, RT cores): 7 fps, out of memory after 7 min</summary>
<br>
<table>
<tr><td colspan="3"><b>LNX-victory</b> &nbsp; <code>Windows</code> <code>NVIDIA</code> <code>AMD: runs, not tuned</code>
&nbsp; <code>1440p → 4K</code> <code>DLSS Quality</code> <code>no FG</code> <code>RT ON</code> &nbsp; <b>Not playable on 8 GB</b></td></tr>
<tr><td>Frame rate</td><td><code>██░░░░░░░░░░░░░░░░░░</code></td><td><b>~7 fps</b> in the prologue (median frame 137 ms);
26 on the opening titles</td></tr>
<tr><td>Image</td><td><code>██████░░░░░░░░░░░░░░</code></td><td>sharp when loaded, but textures missing on
every scene change (20,000 uploads refused for want of room)</td></tr>
<tr><td>Memory use</td><td><code>████████████████████</code> ▲</td><td><b>12.5 GB</b> VRAM wanted against a budget of 6.6
(the rest spilled to PC memory), <b>32 GB</b> committed</td></tr>
<tr><td>Stutter</td><td><code>██░░░░░░░░░░░░░░░░░░</code></td><td>730 frames over 100 ms in 2 minutes</td></tr>
<tr><td>Stability</td><td><code>█░░░░░░░░░░░░░░░░░░░</code></td><td>stopped after 7 min: out of memory
(<code>0x8007000E</code>)</td></tr>
</table>
</details>

<details>
<summary><b>RT OFF</b>: 9-15 fps, stopped at a cutscene movie after 4 min</summary>
<br>
<table>
<tr><td colspan="3"><b>LNX-victory</b> &nbsp; <code>Windows</code> <code>NVIDIA</code> <code>AMD: runs, not tuned</code>
&nbsp; <code>1440p → 4K</code> <code>DLSS Quality</code> <code>no FG</code> <code>RT OFF</code> &nbsp; <b>Not playable on 8 GB</b></td></tr>
<tr><td>Frame rate</td><td><code>█████░░░░░░░░░░░░░░░</code></td><td><b>9-15 fps</b> in the prologue (median frame 72 ms)</td></tr>
<tr><td>Image</td><td><code>████████░░░░░░░░░░░░</code></td><td>close to RT on (the title's own shadow maps,
screen-space reflections and baked light), textures still missing (82,000 uploads refused)</td></tr>
<tr><td>Memory use</td><td><code>████████████████████</code> ▲</td><td><b>8.9 GB</b> VRAM wanted against a budget of 6.8,
<b>27 GB</b> committed: about 4 GB less than RT on</td></tr>
<tr><td>Stutter</td><td><code>████░░░░░░░░░░░░░░░░</code></td><td>349 frames over 100 ms in 2.5 minutes</td></tr>
<tr><td>Stability</td><td><code>█░░░░░░░░░░░░░░░░░░░</code></td><td>stopped after 4 min when a cutscene movie began:
an invalid command (<code>0x80070057</code>), not memory; not looked at yet</td></tr>
</table>
</details>

Measured on one PC: RTX 5060 Ti 8 GB (PCIe 4.0 x8), Ryzen 5 9600X, 32 GB RAM, Windows 11, both
tests with ray tracing as named. Bars: fps out of 60, memory out of the 8 GB card (▲ = over it);
image, stutter and stability are rough marks. **These settings need a 12 GB card or more**: testers
with one, see above.

How it plays on 8 GB with the recommended settings instead (Series S, DLSS Ultra Performance or
Performance, RT on, frame gen 2x): 22-23 fps standing and 14-21 driving (45-47 / 28-41 with frame
gen), 6.4 GB VRAM, no pipeline freezes after `-WarmAll`, 20-minute sessions without a crash.

**This repository contains no game files, code or art.** You need your own legally obtained
copy. Not affiliated with or endorsed by the title's publisher, Microsoft, NVIDIA or AMD.
No online play.

## What is in `one`

`one` is built on **[VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)**,
the fastest-moving trunk, with the following on top:

| From | What |
| --- | --- |
| **VIctory-NVIDIA** (base) | hardware ray tracing (`VICTORY_HW_RT=1`, off by default), shader and pipeline preload with a progress window, pipeline book (`victory warm --used`), DLSS / DLSS frame generation through Streamline, FSR 3 frame generation, F1 menu |
| **[fxceless](https://github.com/fxceless/victory-gta6)** | the console's own ray tracing **on by default** (`VICTORY_BVH_BUILDER=1`): RT lighting, shadows, lit skin; water light (`VICTORY_WATER_LIGHT=1`) |
| **[Yorivel's native DXR](https://github.com/Yorivel/VIctory-NVIDIA/tree/native-rt-wip)** | **ray tracing on the card's RT cores** (`VICTORY_BVH_NATIVE=1`, `VICTORY_RT_NATIVE_TRACE=3`, `VICTORY_BVH_CONSOLE=0`): the title's structures built as DXR, its traversal loops as ray queries. About twice the frame rate of the console walk, and no zero reads from title memory |
| **[foxhound](https://github.com/readmet3xt-lab/foxhound)** (picks) | exact NVIDIA forms of max/min/med3 and the legacy product (`VICTORY_HOST_FLOAT`, faster lighting); the last particle emitter widened |
| **LNX (this fork)** | `VICTORY_RESIDENT_AT_CREATE=1`: new memory is resident when made (no `MakeResident` stalls, which took 160 s in one 8 GB run); the preload must finish before the game starts; 8 GB texture settings (below); the LNX-VI launcher |

**Graphics cards:** NVIDIA comes first. AMD and FSR support stays in, so RTX 20/30 owners
without DLSS frame generation can use FSR frame generation (`-FgType fsr4` / F1). Radeon
cards are **not** optimised or tested.

## Where it stands (2026-12-01)

| | |
| --- | --- |
| Story | prologue and city intro done, free roam reached |
| Rendering | ray tracing on, **native (RT cores)**: lights, shadows, skin |
| FPS (RTX 5060 Ti 8 GB, Series S, DLSS Ultra Performance preset L) | **native RT: 22-23 fps (45-47 with frame gen 2x)**. Console RT walk: 8-13 fps |
| Limit now | both sides at once: the submitting thread is busy all frame (about 34 ms: refreshes 11, card copies 7, write watch 4) and the card is about 90 % busy (33-35 ms in the title's 235 lists, spread thin: the largest is 2.5 ms) |
| Stability | long sessions work |

Known issues:
- **Black patches on characters** with the console RT walk: rays read title memory the
  write watch could not answer for, and got zeros. Native RT does not read it that way;
  for the console walk `VICTORY_RT_FAULT_UNWATCHED=1` takes those pages.
- A new cache folder needs the **pipeline book** (`pipelines\known-*.bin`,
  `early-pipelines.txt`, `slow-pipelines.txt`) from an older cache, or the first run builds
  thousands of pipelines in game and stays black.
- **White textures on 8 GB cards** come from VIctory-NVIDIA's automatic "levels on demand"
  mode, which turns off the small-texture fallback. Fix: `VICTORY_LEVELS_ON_DEMAND=0`
  (the recommended settings below include it).
- Pause menu and map render the full world with RT behind them. Making them faster is planned.
- **Geometry shaders** (the title's 195 voxelizing programs, port of ReVIctory's work) now
  translate: 25,984 of 25,985 shaders; one lane-mask shadow-ray shader is left. It is only
  preloaded, never used in play (8 runs checked); why it stops is in `docs/PLAN.md`.
- **Speckled car paint at night** (red/teal grain, a checkered strip on the sill) and some
  billboards drawn black or grey: seen in a DLSS Performance drive, not yet looked at.

Tried on the 8 GB 5060 Ti (PCIe 4.0 x8) with native RT, no gain, so you need not try them again:
`VICTORY_CARD_BUFFERS_MB=2048` (all 3,420 title buffers, 947 MB, are on the card already),
the same with `VICTORY_TEXTURE_ROOM_PERCENT=70`, and `VICTORY_CARD_WINDOWS_MB=768` (windows
of title memory on the card: 770 MB moved, the card's time stayed at 35 ms). Before that:
`VICTORY_RANGE_MEMO`, `VICTORY_REFRESH_FRONT`, `VICTORY_WIDE_THREADS=6`.

## Recommended settings for 8 GB cards

**Easiest: the LNX-VI launcher** (in the release zip) picks these for your card (every RTX 20 to
50) and turns them on for you.

By hand, the switches go **in `-More`**. `play-nvidia.ps1` clears every `$env:VICTORY_...` left in
the window before it starts, so setting them with `$env:` first does nothing (ray tracing stays
off and the light looks flat and pale). Paste this whole block in one PowerShell window, in the
unzipped folder, with your own game path:

```powershell
$rt = @{
    VICTORY_BVH_BUILDER = '1'            # the title's ray tracing on
    VICTORY_BVH_NATIVE = '1'             # ... built as DXR on the RT cores
    VICTORY_RT_NATIVE_TRACE = '3'        # ... traced with ray queries
    VICTORY_BVH_CONSOLE = '0'            # ... the console builder off
    VICTORY_FILL_TITLE = '1'; VICTORY_PLACED_READS = '1'; VICTORY_RELAXED_CAST = '0'
    VICTORY_ASK_FIRST = '1'; VICTORY_OFF_LINE = '1'   # +3% (less submit work)
    VICTORY_DLSS_PRESET = 'k'
    VICTORY_WATER_LIGHT = '1'
    VICTORY_RESIDENT_AT_CREATE = '1'     # no residency stalls
    VICTORY_LEVELS_ON_DEMAND = '0'       # small textures instead of white ones when memory is full
}
.\scripts\play-nvidia.ps1 -Exe 'D:\your\game\game_scarlett_master.exe' -SeriesS -Dlss balanced -FrameGen -Preload -More $rt
```

The log's first line lists the switches the game got: `VICTORY_BVH_BUILDER=1` must be in it.
Series S with DLSS Balanced: 22-23 fps on the RTX 5060 Ti (45 with frame gen 2x). Frame gen
needs an RTX 40/50: leave `-FrameGen` out on RTX 20/30. Use `-FgType fsr4` on older cards.

## Precompiling with a visible window (preload)

Compiling shaders while you play causes stutter and missing objects. With `-Preload` (or
F1 > PRELOAD SHADERS) the port does all of it **before** the game starts:

1. **Shaders:** every shader of the title is translated.
2. **Pipelines:** the pipelines the game made in earlier runs (the pipeline book) are built.
3. **Library:** what the game needs while loading is stored where it loads from at start.

A progress window over the game's own splash screen shows the stage, a progress bar and an
estimate of the time left. The console window shows the full log.

- The game **only starts when the preload is finished** (or you choose to skip it).
  Closing the window keeps what is done, and the next preload goes on from there.
- It runs on all CPU threads (`VICTORY_PRELOAD_JOBS`, like `nproc` on Linux).
- The first preload of a build takes a long time (about 70,000 pipelines; over an hour on a
  6-core CPU). After that it only builds what is new. A new build or graphics driver may need
  a new preload.

### Full warm-up against freezes (`-WarmAll`, optional)

A normal preload builds only the pipelines **earlier runs drew with** (about 2,400 of the
83,500 the title creates). Every other one is compiled the first time a draw needs it, which
freezes the game for 0.5 to 5 seconds (and longer while the PC is short of memory). Once:

```powershell
.\scripts\play-nvidia.ps1 -Exe <your game folder>\<game exe> -SeriesS -Dlss performance -WarmAll
```

It builds every known pipeline and exits; then play as usual. Measured on a Ryzen 5 9600X with
an RTX 5060 Ti: 21 minutes, 72,061 pipelines, the NVIDIA shader cache grew by 1.5 GB. In the
next run at the same spot: **no in-play pipeline waits** (before: a 4-5 s freeze in nearly every
run), longest frame 131 ms against 4,000-5,400. Use the same switches as when you play (they
are part of the shaders' keys), and run it again after a new build or graphics driver.

### Driving test after `-WarmAll` (2026-12-01)

DLSS Performance (preset K), frame gen 2x, native RT, borderless fullscreen
(`VICTORY_FULLSCREEN=1`), and short pipeline waits so a missing pipeline costs a frame instead of a freeze:

```powershell
$env:VICTORY_PIPELINE_WAIT_MS = '30'   # default 500 a frame
$env:VICTORY_SCREEN_WAIT_MS = '60'     # default 10,000 for passes over the screen
$env:VICTORY_MEMORY_FLOOR_MB = '0'     # compiles not held one at a time when free RAM is low
```

A 19-minute run with a recorded drive at night (side streets, a main road, a parking garage, on foot):

| | |
| --- | --- |
| fps (overlay) | driving 14-21 (28-41 with frame gen), in the garage 14-17, phone open 26 (52) |
| In-play pipeline waits | **0** in the whole run (before `-WarmAll`: 0.8-5 s freezes when driving into new areas) |
| Frames over 100 ms | 10 in the 4 minutes around the drive, longest 233 ms (one 583 ms when the clip was being saved) |
| Whole run | 28 frames over 100 ms in 18 minutes; the longest (2.3 s) was while loading in |

### PortWatch settings on 8 GB (2026-12-01): too much

PortWatch's test (2560x1440 rendered, 3840x2160 output, DLSS Quality, no frame generation), new
game, native RT, same PC: the opening titles ran at 26 fps, the prologue at about **7 fps**
(median frame 137 ms, 730 frames over 100 ms in 2 minutes) with textures missing on scene changes.
The card had **12.5 GB in use against a budget of 6.6 GB** (the rest in shared PC memory), 20,000
texture uploads refused for want of room, 10,700 waiting. After 7 minutes it stopped: "a host
command list did not close (0x8007000E)", out of memory. 

The same with **ray tracing off** (`VICTORY_BVH_BUILDER=0`), new game again: it looks close
(the title falls back to its own shadow maps, screen-space reflections and baked light; at night
lamps and headlights do most of the lighting), **about 4 GB less card memory** (8.9 GB at most against
12.5, budget 6.8) and 27 GB committed against 32. Still too slow: the prologue at **9-15 fps**
(median frame 72 ms, 349 frames over 100 ms in 2.5 minutes), 82,000 texture uploads refused. After
4 minutes it stopped when a cutscene movie started: "a host command list did not close
(0x80070057)", an invalid command, not memory (not looked at yet).

A 4K output needs a 12 GB card or more, with or without ray tracing; on 8 GB use Series S with
DLSS Performance or Ultra Performance.

Seen in the clip: grainy speckles on car paint at night (worst on the sides, a checkered
strip along the sill), and some billboards and overhead signs drawn as plain black or grey
panels. Both still to look at.

The preload system is VIctory-NVIDIA's (GPL-3.0), credited below.

## LNX-VI launcher (`launcher/`)

A small launcher for this port, written in Rust (egui, OpenGL renderer, about 150 MB of RAM).

- **Library:** one game. Its name, icon and splash are read **from your installed copy at
  start**, so none of them are in this repository.
- **Profiles:** your own launch profiles. **Every port built on the PC is detected
  automatically** (any folder with `target\release\victory.exe` and a `scripts` folder), so
  other people's ports start from it too.
- **Auto update:** fetches the port folder's branch from LNX-victory. When there are new
  commits, it pulls them (fast-forward only, never over local changes) and rebuilds. It
  waits while the game runs.
- **Verify integrity:** checks the game folder against a reference list (SHA-256 of every
  small file, sampled SHA-256 of the large packs). A different version, a modified exe or
  extra files are reported as not supported. The reference list is made on the maintainer's
  PC (`launcher --make-reference`) and is not published.
- **Tabs:** GAMES, UPDATE LOG (coming), SETTINGS, with smooth, light animations. The
  progress panel (`progress.txt`) shows how far the port is.
- **Legal page:** not affiliated with anyone, no game files, bring your own copy, no
  warranty.

Build it:

```powershell
cd launcher
cargo build --release
```

### Art: bring your own

**No art is shipped.** Game art and logos belong to their owners, and publishing them would get
this repository taken down. You set the art up yourself:

1. **From your game files (automatic).** Set the game folder in SETTINGS > BROWSE. At every
   start the launcher reads these images from it, and they never leave your PC:
   - `xbs_logo_150.png`: the game icon in the library
   - `xbs_splash.png`: the big background picture (it already holds the title, so no
     separate title is drawn)
   - the game's name, from `MicrosoftGame.Config`
2. **Your own images (optional).** Put PNG files in `launcher\assets\` (next to the exe, or
   in the launcher folder). You can make them from your game files, crop and edit them with
   any image editor, or use anything you like:

   | File | Where it shows |
   | --- | --- |
   | `icon.png` | the launcher's mark, top left, and the taskbar icon |
   | `icon.ico` | the icon built into `launcher.exe` (needed at build time) |
   | `gameicon.png` | the library icon, used when `xbs_logo_150.png` is not found |
   | `background.png` | the background, used when `xbs_splash.png` is not found |
   | `title.png` | a title logo drawn over the background (only without the splash) |
   | `pfp.png` | your profile picture, top right |

   Any file left out simply isn't drawn. `assets\` is in `.gitignore`, so your art stays
   out of commits.

## Building the port

```powershell
cargo build --release
```

You need the Rust toolchain, a recent NVIDIA driver, and the NVIDIA Streamline SDK
binaries (`VICTORY_STREAMLINE_DIR`) for DLSS.

## Credits

This is a tree of other people's work with a little on top. The history is kept.

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors: the
  loader, runtime services, Direct3D 12 back end and shader recompiler.
- **[VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** by trustno1-coder
  and contributors: the base of `one`, including hardware RT, the preload and its window,
  and DLSS.
- **[Yorivel](https://github.com/Yorivel/VIctory-NVIDIA/tree/native-rt-wip)**: native DXR
  ray tracing (structures, ray-query traversal, SNORM16 vertices, back-face culling).
- **[fxceless/victory-gta6](https://github.com/fxceless/victory-gta6)** by fxceless:
  console ray tracing on by default, water light, builder fixes.
- **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by readmet3xt-lab, and the
  forks its README names: avatarmanz, codec-d/cool_fox, DexNom, Belobug, Zettrox, VItoriaBr.
- NVIDIA Streamline, DLSS and Reflex belong to NVIDIA and are loaded at run time from a
  folder you supply. FSR belongs to AMD.
- Much of this fork's code was written with [Claude Code](https://claude.com/claude-code).

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE). The one file that is not covered is
named in [docs/asset-policy.md](docs/asset-policy.md).
