<p align="center">
  <img src="docs/banner.svg" alt="peace-rs: the Peace equalizer, rewritten in Rust" width="100%">
</p>

<p align="center">
  <a href="https://github.com/pleechka/peace-rs/actions/workflows/ci.yml"><img src="https://github.com/pleechka/peace-rs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/platform-Windows-0078D4" alt="Windows">
  <img src="https://img.shields.io/badge/Rust-2021-c43b2d?logo=rust" alt="Rust 2021">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPLv2-8a2be2" alt="GPLv2"></a>
  <img src="https://img.shields.io/badge/status-work%20in%20progress-e0a100" alt="Work in progress">
</p>

<p align="center">
  <a href="#why">Why</a> ·
  <a href="#compared-with-peace">Compared with Peace</a> ·
  <a href="#getting-it">Getting it</a> ·
  <a href="#roadmap">Roadmap</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#how-it-is-tested">Tests</a>
</p>

[Peace](https://sourceforge.net/projects/peace-equalizer-apo-extension/) by Peter Verbeek is the interface most people use for [Equalizer APO](https://sourceforge.net/projects/equalizerapo/). It can do almost anything, but on my PC the level meter stuttered and presets sometimes took a moment to kick in, and the PC isn't to blame. So I'm porting it from AutoIt to Rust, one part at a time.

It should feel like the Peace you already know: same window, same buttons, same `.peace` files. The only thing I changed on purpose is the icon. It's red now, so you can tell the two apart.

<p align="center">
  <img src="docs/peace-rs.png" alt="The main window switching between four presets while the level meter moves" width="831">
</p>

> [!NOTE]
> This is an unofficial port and it isn't finished. The main window works, but several of Peace's extra windows are still missing. The [table below](#compared-with-peace) shows what you can count on today.

## Why

Two things made the original feel slow, and both are easy to find in its source:

- **Everything runs in one thread.** The meter gets its turn at most once every 80 ms, and only if nothing else is busy.
- **Saving blocks the window.** While Equalizer APO is reading `config.txt`, Peace waits for it, for up to three seconds, and the whole window waits too.

In peace-rs the sound level and the files each have their own thread. The window only wakes up when there is something new to draw.

## Compared with Peace

### Speed

| | Peace 1.7.0.12 | peace-rs 0.2.0 |
|---|---:|---:|
| Meter updates per second | 18 | **56** |
| Typical gap between two updates | 44 ms | **17 ms** |
| Longest gap | 656 ms | **69 ms** |
| CPU while the meter moves (one core) | 4.7–16.9 % | **0.6–1.7 %** |
| CPU while minimised | not measured | **0 %** |
| Memory (working set) | 46 MB | **22 MB** |
| Size of the program | 26.4 MB | **2.1 MB** |
| Window while `config.txt` is locked | waits up to 3 s | **keeps running** |

<details>
<summary>How these numbers were measured</summary>

All on the same Windows 11 PC (2560×1440), over 12 to 20 seconds. Peace was measured with music playing. peace-rs was measured with its built-in test signal (`--demo`), which moves the bars in almost every frame, so that's its worst case. When it's quiet the CPU use drops to almost nothing. The runs were not made at the same moment, so read the table as "roughly this much", not as a lab result.

</details>

### Features

| | Peace | peace-rs |
|---|:---:|:---:|
| Main window, long preset list, small view | ✅ | ✅ |
| Your existing presets and settings | ✅ | ✅ |
| Up to 31 sliders, all 18 filter types, graphic EQ mode | ✅ | ✅ |
| Speakers: add, change, copy, switch off, Copy command | ✅ | ✅ |
| Pre amplifying, delay, choice of device | ✅ | ✅ |
| Level meter, Windows volume, clipping prevention, taskbar meter | ✅ | ✅ |
| Save, rename, delete, tray icon | ✅ | ✅ |
| Import of Equalizer APO, AutoEq, REW and Audacity files, plugins and configurations | ✅ | ✅ |
| AutoEQ browser with about 9000 headphones | ✅ | ✅ |
| 15 languages | ✅ | ✅ |
| Graph window | ✅ | view only |
| Effects, surround, upmix, mid/side | ✅ | stored ones play, no editor yet |
| Extra Equalizer APO commands | ✅ | stored ones play, no editor yet |
| Hotkeys, start with Windows, automation | ✅ | ❌ |
| MIDI, test tones, settings window, skins, export | ✅ | ❌ |

### Things that behave differently

- Peace saves the quality of the *Mid* filter but loads the one of *Side* in its place. peace-rs loads the right one.
- In the Russian and German translations two checkboxes of the speaker window have labels from an older version. peace-rs shows what they really do.
- If Peace is running, peace-rs doesn't write anything. Both use the same files, and two programs fighting over your sound is no fun.

<table align="center">
  <tr>
    <td><img src="docs/graph.png" alt="The graph window with the curve of the preset Rock" width="560"></td>
    <td><img src="docs/filters.png" alt="The list of filter types" width="220"></td>
  </tr>
</table>

## Getting it

You need [Equalizer APO](https://sourceforge.net/projects/equalizerapo/), and Peace should have run at least once so its settings exist. **Close Peace first**, then start `peace-rs.exe`. There is nothing to install.

There is no release yet. Every push builds a fresh `peace-rs.exe`: open the latest green run under [Actions](https://github.com/pleechka/peace-rs/actions/workflows/ci.yml) and download it from *Artifacts* (you have to be signed in to GitHub).

<details>
<summary>Building it yourself</summary>

You need Rust with the `x86_64-pc-windows-gnu` toolchain, and MinGW-w64 in your `PATH` (its `windres` adds the icon and the manifest).

```
git clone https://github.com/pleechka/peace-rs
cd peace-rs
cargo build --release
```

The program ends up in `target\release\peace-rs.exe`.

</details>

<details>
<summary>Command line options</summary>

| Option | What it does |
|---|---|
| `--config-dir <folder>` | Works on a copy of the Equalizer APO `config` folder, so you can try things without touching your sound |
| `--language <name>` | Uses another language than the one set in Peace, for example `German` |
| `--fps <n>` | How often the meter may move, 60 by default. 30 needs about half the CPU |
| `--demo` | Moves the meter without sound |
| `--measure <seconds> <file>` | Writes down how smoothly the window ran, then exits |

</details>

## Roadmap

- [x] Read and write `.peace` files, produce the same output for Equalizer APO
- [x] The main window
- [x] Tray icon and small view
- [ ] Hotkeys and start with Windows
- [ ] Effects, surround, upmix and mid/side windows
- [ ] Commands window
- [x] AutoEQ browser and export
- [ ] Settings window and skins
- [ ] Automation, test tones, MIDI

## How it works

```mermaid
flowchart LR
    W["Window<br>(plain Win32 controls)"] -- "new settings" --> F["File thread"]
    F -- "peace.txt" --> E["Equalizer APO"]
    E -- "sound" --> S["Windows audio"]
    S -- "level, 60 times a second" --> A["Audio thread"]
    A -- "only when a bar moves<br>by at least a pixel" --> W
```

| Folder | What's inside |
|---|---|
| [`crates/peace-core`](crates/peace-core) | Presets, all the maths, and the text for Equalizer APO. No window code and no dependencies |
| [`crates/peace-app`](crates/peace-app) | The window, sound level, files and tray |
| [`tools/oracle.py`](tools/oracle.py) | Compares peace-rs with the original source |

The first version drew its own interface with OpenGL. It was smooth, but it needed 12–14 % of a core and 84 MB just to show a meter. Using the same Windows controls as Peace turned out to be both closer to the original and far lighter.

## How it is tested

- **Same output.** `tools/oracle.py` translates functions from Peace's own source to Python and compares the results: 2,000 random presets, 202,850 lines, no difference.
- **Same window.** The position and size of all 152 visible controls were read from a running Peace. A test checks every one of them.
- **Real use.** Tests open the actual window, click its buttons, type into its fields and look at the files afterwards. One of them does 1,500 random things in a row and checks after each that the window still shows the truth.
- **Your files.** Opening and closing writes nothing, editing never touches the preset file, and saving over an existing preset always asks first.

```
cargo test --workspace
```

`oracle.py` needs `Peace17012.au3` from the [Peace downloads](https://sourceforge.net/projects/peace-equalizer-apo-extension/files/) in `reference/au3/`.

## Helping out

Found something that looks or sounds different from Peace? [Open an issue](https://github.com/pleechka/peace-rs/issues), ideally with the preset that shows it. Pull requests are welcome too, especially for anything on the roadmap.

## Credits and license

Peace is the work of **Peter Verbeek** (P.E. Verbeek), including the design of the window, the pictures and the presets used here. The translations come with Peace too; most of the Russian texts are by I. Tikhonov. Equalizer APO is by Jonas Thedering. Neither of them has anything to do with this port, so please don't send them bug reports about it. If Peace has been useful to you, [consider supporting it](https://sourceforge.net/projects/peace-equalizer-apo-extension/).

The equalizations for headphones come from [AutoEq](https://github.com/jaakkopasanen/AutoEq) by Jaakko Pasanen (MIT), its [fork](https://github.com/iwalton3/AutoEq) by Ian Walton, and [OPRA](https://github.com/opra-project/OPRA) by Roon Labs and its contributors ([CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)). They are included in the short form Peter Verbeek made of them for Peace.

Licensed under the [GPLv2](LICENSE), like the original.
