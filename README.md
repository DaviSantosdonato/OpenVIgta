# LNX-victory: one port, everything merged

> ⚠️ **Unstable branch.** New features land here first: expect glitches and crashes.
> For the older, more stable version use [`main`](https://github.com/Linox-IDK/LNX-victory/tree/main).

LNX-victory runs an Xbox Series title natively on Windows from files you supply.
It is a compatibility layer (console AMD wave64 shaders translated to DXIL, the console's
runtime rebuilt on Direct3D 12). This branch, `one`, merges the active forks into a single
port and adds **LNX-VI**, a small launcher, plus a preload step that compiles shaders
before you play. It is tuned for **8 GB NVIDIA cards**. It was tested on an RTX 5060 Ti 8 GB
with a Ryzen 5 9600X, 32 GB RAM and Windows 11.

Discord: [LNX-Victory](https://discord.gg/fgyJvAacxV)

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
| **LNX (this fork)** | `VICTORY_RESIDENT_AT_CREATE=1`: new memory is resident when made (no `MakeResident` stalls, which took 160 s in one 8 GB run); the preload must finish before the game starts; 8 GB texture settings (below); the LNX-VI launcher |
| **[foxhound](https://github.com/readmet3xt-lab/foxhound)** | planned next: batched card compares, exact NVIDIA max/min/med3, particle emitters |

**Graphics cards:** NVIDIA comes first. AMD and FSR support stays in, so RTX 20/30 owners
without DLSS frame generation can use FSR frame generation (`-FgType fsr4` / F1). Radeon
cards are **not** optimised or tested.

## Where it stands (2026-11-30)

| | |
| --- | --- |
| Story | prologue and city intro done, free roam reached |
| Rendering | ray tracing on: lights, shadows, skin. Some shadow/geometry glitches (see below) |
| FPS (RTX 5060 Ti 8 GB, Series S, RT on) | DLSS Performance: 8-14 fps (16-28 with frame gen 2x). **DLSS Ultra Performance: ~17 fps (33 with frame gen)** |
| Stability | long sessions work; video memory runs full on 8 GB |

Known issues:
- **Black patches and broken bits on characters** that come and go. The log shows
  shaders reading memory whose copy is not on the card yet ("pages that had no copy"), so
  they read zeros. This is being worked on.
- **White textures on 8 GB cards** come from VIctory-NVIDIA's automatic "levels on demand"
  mode, which turns off the small-texture fallback. Fix: `VICTORY_LEVELS_ON_DEMAND=0`
  (the recommended settings below include it).
- Pause menu and map render the full world with RT behind them. Making them faster is planned.

## Recommended settings for 8 GB cards

```powershell
$env:VICTORY_BVH_BUILDER = '1'            # console ray tracing on
$env:VICTORY_WATER_LIGHT = '1'
$env:VICTORY_RESIDENT_AT_CREATE = '1'     # no residency stalls
$env:VICTORY_LEVELS_ON_DEMAND = '0'       # small textures instead of white ones when memory is full
$env:VICTORY_TEXTURE_ROOM_PERCENT = '90'
$env:VICTORY_PIPELINE_WORKERS = '4'       # keeps RAM in check while shaders compile in game
$env:VICTORY_PRELOAD_JOBS = [Environment]::ProcessorCount   # preload on every thread
.\scripts\play-nvidia.ps1 -Exe <your game folder>\<game exe> -SeriesS -Dlss ultra-performance -Preload
```

Series S with DLSS Ultra Performance gives the best frame rate so far. Use frame gen 2x on
RTX 40/50. Use `-FgType fsr4` on older cards.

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
