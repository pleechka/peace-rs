<p align="center">
  <img src="docs/banner.svg" alt="peace-rs: the Peace equalizer, rewritten in Rust" width="100%">
</p>

<p align="center">
  <a href="https://github.com/pleechka/peace-rs/actions/workflows/ci.yml"><img src="https://github.com/pleechka/peace-rs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/platform-Windows-0078D4" alt="Windows">
  <img src="https://img.shields.io/badge/Rust-2021-c43b2d?logo=rust" alt="Rust 2021">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPLv2-8a2be2" alt="GPLv2"></a>
  <a href="https://github.com/pleechka/peace-rs/releases/latest"><img src="https://img.shields.io/github/v/release/pleechka/peace-rs?label=release&color=c43b2d" alt="Latest release"></a>
  <a href="https://github.com/pleechka/peace-rs/releases/latest"><img src="https://img.shields.io/github/downloads/pleechka/peace-rs/total?label=&labelColor=555&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxNiAxNiIgZmlsbD0ibm9uZSIgc3Ryb2tlPSIjZmZmIiBzdHJva2Utd2lkdGg9IjIiIHN0cm9rZS1saW5lY2FwPSJyb3VuZCIgc3Ryb2tlLWxpbmVqb2luPSJyb3VuZCI%2BPHBhdGggZD0iTTggMnY4TTQuNSA3IDggMTAuNSAxMS41IDdNMi41IDEzLjVoMTEiLz48L3N2Zz4%3D&color=2ea44f" alt="Downloads" title="Downloads"></a>
</p>

<p align="center">
  <a href="#why">Why</a> ·
  <a href="#compared-with-peace">Compared with Peace</a> ·
  <a href="#getting-it">Getting it</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#how-it-is-tested">Tests</a>
</p>

[Peace](https://sourceforge.net/projects/peace-equalizer-apo-extension/) by Peter Verbeek is the interface most people use for [Equalizer APO](https://sourceforge.net/projects/equalizerapo/). It can do almost anything, but on my PC the level meter stuttered and presets sometimes took a moment to kick in, and the PC isn't to blame. So I ported it from AutoIt to Rust.

It should feel like the Peace you already know: same window, same buttons, same `.peace` files. Two things look different on purpose: the icon is red, so you can tell the two apart, and the donation link in the window is gone. If you want to thank Peter, there is a link [at the end](#credits-and-license).

<p align="center">
  <img src="docs/peace-rs.png" alt="The main window switching between four presets while the level meter moves" width="831">
</p>

> [!NOTE]
> This is an unofficial port. All windows of Peace are there, but it's young and has been tried on few computers so far. If something is off, [tell me](https://github.com/pleechka/peace-rs/issues).

## Why

Two things made the original feel slow, and both are easy to find in its source:

- **Everything runs in one thread.** The meter gets its turn at most once every 80 ms, and only if nothing else is busy.
- **Saving blocks the window.** While Equalizer APO is reading `config.txt`, Peace waits for it, for up to three seconds, and the whole window waits too.

In peace-rs the sound level and the files each have their own thread. The window only wakes up when there is something new to draw.

## Compared with Peace

### Speed

| | Peace 1.7.0.12 | peace-rs 1.0.0 |
|---|---:|---:|
| Meter updates per second | 18 | **58** |
| Typical gap between two updates | 44 ms | **17 ms** |
| Longest gap | 656 ms | **68 ms** |
| CPU while the meter moves (one core) | 4.7–16.9 % | **0.6–1.6 %** |
| CPU while minimised | not measured | **0 %** |
| Memory (working set) | 46 MB | **23–40 MB** |
| Size of the program | 26.4 MB | **13.4 MB** |
| Window while `config.txt` is locked | waits up to 3 s | **keeps running** |

<details>
<summary>How these numbers were measured</summary>

All on the same Windows 11 PC (2560×1440), over 12 to 20 seconds. Peace was measured with music playing. peace-rs was measured with its built-in test signal (`--demo`), which moves the bars in almost every frame, so that's its worst case. When it's quiet the CPU use drops to almost nothing. Most of the program file is data: themes, equalizations for headphones, translations and pictures. The runs were not made at the same moment, so read the table as "roughly this much", not as a lab result.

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
| Graph window with measurements and overlays | ✅ | ✅ |
| Effects, surround, upmix, mid/side | ✅ | ✅ |
| Extra Equalizer APO commands | ✅ | ✅ |
| Hotkeys, shortcuts, start with Windows | ✅ | ✅ |
| Automation by device or program, several configurations at once | ✅ | ✅ |
| Test tones and hearing test | ✅ | ✅ |
| MIDI controllers | ✅ | ✅ not yet tried with a real one |
| Settings, simple interface, export | ✅ | ✅ |
| Themes | ✅ | ✅ without the two *Retro-Modern* ones, see below |
| Setup | ✅ | ✅ no administrator rights needed |

### Things that behave differently

- Peace saves the quality of the *Mid* filter but loads the one of *Side* in its place. peace-rs loads the right one.
- In the Russian and German translations two checkboxes of the speaker window have labels from an older version. peace-rs shows what they really do.
- If Peace is running, peace-rs doesn't write anything. Both use the same files, and two programs fighting over your sound is no fun.
- Starting Peace while peace-rs is running brings peace-rs to the front instead.
- The two *Retro-Modern* themes are big, so they aren't included. Unpack them into the `Theme` folder and they work.
- The Russian translation is complete. In Peace, about a third of the texts are still in English.

<table align="center">
  <tr>
    <td><img src="docs/graph.png" alt="The graph window with the curve of the preset Rock" width="480"></td>
    <td><img src="docs/effects.png" alt="The effects panel with its knobs and switches" width="480"></td>
  </tr>
  <tr>
    <td><img src="docs/autoeq.png" alt="The list of headphones" width="480"></td>
    <td align="center"><img src="docs/filters.png" alt="The list of filter types" width="200"></td>
  </tr>
</table>

## Getting it

1. Install [Equalizer APO](https://sourceforge.net/projects/equalizerapo/) and tick your sound device in its Device Selector. Restart Windows.
2. Download `peace-rs-…-setup.exe` from the [latest release](https://github.com/pleechka/peace-rs/releases/latest) and start it.
3. Press **Install**, then **Start Peace-rs**.

If you already use Peace, close it first. Your presets and settings show up in peace-rs by themselves, and Peace stays installed.

<p align="center"><img src="docs/setup.png" alt="The setup with its basic settings" width="560"></p>

> [!IMPORTANT]
> The setup isn't signed yet (see the [code signing policy](#code-signing-policy)). Windows may say that it protected your PC. If you trust the file, choose *More info* and then *Run anyway*. Every release lists its SHA-256, and the source is right here.

To get rid of it again, use *Installed apps* in Windows or the *Uninstall* page of the setup. Your presets stay unless you tick them.

<details>
<summary>Building it yourself</summary>

You need Rust with the `x86_64-pc-windows-gnu` toolchain, and MinGW-w64 in your `PATH` (its `windres` adds the icon and the manifest).

```
git clone https://github.com/pleechka/peace-rs
cd peace-rs
cargo build --release
```

The program ends up in `target\release\peace-rs.exe`. It is also the setup: rename it to something with "setup" in it, or start it with `--setup`.

</details>

<details>
<summary>Command line options</summary>

| Option | What it does |
|---|---|
| `--config-dir <folder>` | Works on a copy of the Equalizer APO `config` folder, so you can try things without touching your sound |
| `--language <name>` | Uses another language than the one set in Peace, for example `German` |
| `--fps <n>` | How often the meter may move, 60 by default. Less needs less CPU |
| `--setup` | Opens the setup. `--setup uninstall` opens its second page |
| `--demo` | Moves the meter without sound |
| `--measure <seconds> <file>` | Writes down how smoothly the window ran, then exits |

</details>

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
| [`crates/peace-app`](crates/peace-app) | The windows, sound level, files, tray and the setup |
| [`examples/oracle`](crates/peace-core/examples/oracle) | Compares peace-rs with the original source |

The first version drew its own interface with OpenGL. It was smooth, but it needed 12–14 % of a core and 84 MB just to show a meter. Using the same Windows controls as Peace turned out to be both closer to the original and far lighter.

## How it is tested

- **Same output.** `oracle` contains a small AutoIt interpreter. It runs the functions from Peace's own source and compares the results: 2,000 random presets, 198,199 lines, no difference.
- **Same window.** The position and size of all 152 visible controls were read from a running Peace. A test checks every one of them, except the donation link and its pictures.
- **Real use.** Tests open the actual window, click its buttons, type into its fields and look at the files afterwards. One of them does 1,500 random things in a row and checks after each that the window still shows the truth.
- **Your files.** Opening and closing writes nothing as long as Equalizer APO already has what the window shows, editing never touches the preset file, and saving over an existing preset always asks first.

```
cargo test --workspace
cargo run --release -p peace-core --example oracle
```

`oracle` needs `Peace17012.au3` from the [Peace downloads](https://sourceforge.net/projects/peace-equalizer-apo-extension/files/) in `reference/au3/`.

## Helping out

Found something that looks or sounds different from Peace? [Open an issue](https://github.com/pleechka/peace-rs/issues), ideally with the preset that shows it. Pull requests are welcome too. It would help a lot if somebody with a MIDI controller tried that part.

## Privacy

peace-rs has no accounts, telemetry or ads. It never sends your presets, your settings or anything about your devices. There are only two things it asks for on its own:

- **GitHub**, at the start (or once a day, if you prefer): is there a newer version? It gets downloaded only when you press the button.
- **SourceForge**, when you open the list of headphones: are there newer equalizations? If so, they are downloaded.

As with any download, these sites see your IP address (privacy statements of [GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-privacy-statement) and [SourceForge](https://slashdotmedia.com/privacy-statement/)). Untick *Check for a newer Peace-rs version* in the settings and both stop.

## Code signing policy

**No release is signed yet.** The plan is to apply to the SignPath Foundation, which signs open source programs for free. If they accept peace-rs, this will apply: free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **Who:** [pleechka](https://github.com/pleechka) writes and reviews the code, and approves every signature by hand.
- **What:** only the setup, which is also the program. After 1.0.0, [GitHub builds it](.github/workflows/release.yml) from the source in this repository.
- **Your data:** see [Privacy](#privacy).

## Credits and license

Peace is the work of **Peter Verbeek** (P.E. Verbeek), including the design of the window, the pictures and the presets used here. The translations come with Peace too. About two thirds of the Russian texts are by I. Tikhonov, the rest was translated for peace-rs. Equalizer APO is by Jonas Thedering. Neither of them has anything to do with this port, so please don't send them bug reports about it. If Peace has been useful to you, [consider supporting it](https://sourceforge.net/projects/peace-equalizer-apo-extension/).

The equalizations for headphones come from [AutoEq](https://github.com/jaakkopasanen/AutoEq) by Jaakko Pasanen (MIT), its [fork](https://github.com/iwalton3/AutoEq) by Ian Walton, and [OPRA](https://github.com/opra-project/OPRA) by Roon Labs and its contributors ([CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)). They are included in the short form Peter Verbeek made of them for Peace.

Licensed under the [GPLv2](LICENSE), like the original.
