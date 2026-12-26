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
  <a href="https://github.com/pleechka/peace-rs/releases/latest"><img src="docs/download.svg" alt="Download for Windows" width="340"></a>
</p>

<p align="center">
  <a href="#better-than-a-port">What's better</a> ·
  <a href="#getting-it">Getting it</a> ·
  <a href="#compared-with-peace">Compared with Peace</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#how-it-is-tested">Tests</a>
</p>

**peace-rs is a free equalizer for everything you hear on your PC.** Give small speakers more bass, make voices in films clearer, or take the harshness out of your headphones. Pick a preset or move the sliders, and the browser, games and music players all follow. There are ready-made settings for about 9000 headphones, too.

The sound itself is changed by [Equalizer APO](https://sourceforge.net/projects/equalizerapo/), a free program that works in the background and has no sliders of its own. peace-rs is the part you see and click. If Equalizer APO is missing, the setup gets it for you.

**Already know [Peace](https://sourceforge.net/projects/peace-equalizer-apo-extension/) by Peter Verbeek?** Then you know this window: same buttons, same `.peace` files, and your presets show up by themselves. The icon is red so that you can tell the two apart.

<p align="center">
  <img src="https://raw.githubusercontent.com/pleechka/peace-rs/main/docs/peace-rs.png" alt="The main window switching between four presets while the level meter moves" width="831">
</p>

> [!NOTE]
> This is an unofficial version. All windows of Peace are there, but it's young and has been tried on few computers so far. If something is off, [tell me](https://github.com/pleechka/peace-rs/issues).

## Better than a port

peace-rs isn't just Peace in another programming language. It started that way: on my PC the level meter of Peace stuttered and presets sometimes took a moment to kick in, and the PC isn't to blame, so I rewrote it from AutoIt in Rust. Since then it has become an improved version, and many of the improvements are things people have been asking for:

- **It finds out why you hear no difference.** That's the question most people have with Equalizer APO. Click *No effect?* and peace-rs goes through everything that can be in the way: is Equalizer APO there, is it connected to the device you are listening on, did a Windows update get in between? You get the reason and a button that takes care of it. *New in 1.1*
- **One setup for everything.** It downloads Equalizer APO from its official page and starts its installer. peace-rs itself doesn't need administrator rights. *New in 1.1*
- **Dark when Windows is dark.** It switches along with Windows, all windows included. If you prefer it light, untick it under *Settings* → *Appearance*. *New in 1.1*
- **Nothing blocks the window.** While Equalizer APO is reading `config.txt`, Peace waits for it, for up to three seconds, and the whole window waits too. In peace-rs the files have their own thread.
- **A smooth meter.** In Peace everything takes turns in one thread, and the meter gets its turn at most once every 80 ms. In peace-rs it moves about 60 times a second.
- **It leaves your PC alone.** The window only wakes up when there is something new to draw. Minimised, it needs no CPU at all.
- **A complete Russian translation**, and a few bugs less. The [details](#things-that-behave-differently) are below.

<p align="center">
  <img src="docs/dark.png" alt="The main window in its dark look" width="620">
</p>

## Compared with Peace

### Speed

| | Peace 1.7.0.12 | peace-rs |
|---|---:|---:|
| Window while `config.txt` is locked | waits up to 3 s | **keeps running** |
| CPU while the meter moves (one core) | 4.7–16.9 % | **0.6–1.6 %** |
| Meter updates per second | 18 | **58** |
| Longest gap between two updates | 656 ms | **68 ms** |
| Typical gap | 44 ms | **17 ms** |
| Memory (working set) | 46 MB | **23–40 MB** |
| Size of the program | 26.4 MB | **5 MB**, plus 8.5 MB for themes and headphones |
| Start, until everything is drawn | not measured | **0.2 s** |
| CPU while minimised | not measured | **0 %** |

<details>
<summary>How these numbers were measured</summary>

All on the same Windows 11 PC (2560×1440), over 12 to 20 seconds. Peace was measured with music playing. peace-rs was measured with its built-in test signal (`--demo`), which moves the bars in almost every frame, so that's its worst case. When it's quiet the CPU use drops to almost nothing. The numbers for peace-rs are from 1.0.0. I compared 1.1 with the version before it in the same way: it starts in about 0.2 instead of 0.24 seconds, needs 1.5 MB less memory and just as little CPU. Themes and headphones are in a file of their own, because Windows checks the whole program at every start. The runs were not made at the same moment, so read the table as "roughly this much", not as a lab result.

</details>

### Features

| | Peace | peace-rs |
|---|:---:|:---:|
| **Finds the reason when nothing changes** | – | ✅ |
| **Setup brings Equalizer APO** | – | ✅ |
| **Dark look that follows Windows** | – | ✅ |
| **Complete Russian translation** | about two thirds | ✅ |
| Your existing presets and settings | ✅ | ✅ |
| Up to 31 sliders, all 18 filter types, graphic EQ mode | ✅ | ✅ |
| AutoEQ browser with about 9000 headphones | ✅ | ✅ |
| Pre amplifying, delay, choice of device | ✅ | ✅ |
| Save, rename, delete, tray icon | ✅ | ✅ |
| Main window, long preset list, small view | ✅ | ✅ |
| Level meter, Windows volume, clipping prevention, taskbar meter | ✅ | ✅ |
| Effects, surround, upmix, mid/side | ✅ | ✅ |
| Automation by device or program, several configurations at once | ✅ | ✅ |
| Hotkeys, shortcuts, start with Windows | ✅ | ✅ |
| Import of Equalizer APO, AutoEq, REW and Audacity files, plugins and configurations | ✅ | ✅ |
| Speakers: add, change, copy, switch off, Copy command | ✅ | ✅ |
| Graph window with measurements and overlays | ✅ | ✅ |
| Setup | ✅ | ✅ no administrator rights needed |
| 15 languages | ✅ | ✅ |
| Settings, simple interface, export | ✅ | ✅ |
| Test tones and hearing test | ✅ | ✅ |
| Extra Equalizer APO commands | ✅ | ✅ |
| Themes | ✅ | ✅ without the two *Retro-Modern* ones, see below |
| MIDI controllers | ✅ | ✅ not yet tried with a real one |

### Things that behave differently

- The donation link in the window is gone. If you want to thank Peter, there is a link [at the end](#credits-and-license).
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

1. [Download the setup](https://github.com/pleechka/peace-rs/releases/latest) (`peace-rs-…-setup.exe`) and start it.
2. If it says that Equalizer APO isn't installed, press **Install Equalizer APO**. Its installer opens and shows a list of your sound devices: tick the headphones and speakers you use.
3. Press **Install** and restart Windows once if Equalizer APO is new.
4. Start peace-rs, play some music and click *Bass Boost* in the list.

You don't hear a difference? Click **No effect?** at the top right.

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

The program ends up in `target\release\peace-rs.exe`, with `peace-rs.dat` beside it. That file holds the themes and the headphones, so keep the two together. The program is also the setup: start it with `--setup`. To get a single file like the one in the releases, join them: `copy /b peace-rs.exe+peace-rs.dat peace-rs-setup.exe`.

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
- **Same window.** The position and size of all 152 visible controls were read from a running Peace. A test checks every one of them, except the donation link and its pictures. The only thing that was added is *No effect?*.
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

When you press *Install Equalizer APO*, it also gets that installer from SourceForge. It only starts the file if its SHA-256 is the one I checked.

As with any download, these sites see your IP address (privacy statements of [GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-privacy-statement) and [SourceForge](https://slashdotmedia.com/privacy-statement/)). Untick *Check for a newer Peace-rs version* in the settings and the first two stop.

## Code signing policy

**No release is signed yet.** The plan is to apply to the SignPath Foundation, which signs open source programs for free. If they accept peace-rs, this will apply: free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **Who:** [pleechka](https://github.com/pleechka) writes and reviews the code, and approves every signature by hand.
- **What:** only the setup, which contains the program. After 1.0.0, [GitHub builds it](.github/workflows/release.yml) from the source in this repository.
- **Your data:** see [Privacy](#privacy).

## Credits and license

Peace is the work of **Peter Verbeek** (P.E. Verbeek), including the design of the window, the pictures and the presets used here. The translations come with Peace too. About two thirds of the Russian texts are by I. Tikhonov, the rest was translated for peace-rs. Equalizer APO is by Jonas Thedering. Neither of them has anything to do with peace-rs, so please don't send them bug reports about it. If Peace has been useful to you, [consider supporting it](https://sourceforge.net/projects/peace-equalizer-apo-extension/).

The equalizations for headphones come from [AutoEq](https://github.com/jaakkopasanen/AutoEq) by Jaakko Pasanen (MIT), its [fork](https://github.com/iwalton3/AutoEq) by Ian Walton, and [OPRA](https://github.com/opra-project/OPRA) by Roon Labs and its contributors ([CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)). They are included in the short form Peter Verbeek made of them for Peace.

Licensed under the [GPLv2](LICENSE), like the original.
