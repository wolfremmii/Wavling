# Wavling

A small desktop widget that draws the music your computer is playing. It listens to the sound of the
system, so it works with any player, browser or game.

![Rust 2024](https://img.shields.io/badge/rust-2024-b7410e)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

| | |
|---|---|
| ![Bars of different height, from low tones on the left to high tones on the right](assets/bars.png) | ![Three smooth lines crossing each other](assets/wave.png) |
| ![Short rays around a circle](assets/circle.png) | ![Dots flying away from a glowing center](assets/particles.png) |

## Features

- **Four pictures.** Bars, a smooth wave, a circle and particles. Space switches between them.
- **Four calm colors.** Mist, Sage, Rose and Sand.
- **Widget or full screen.** Double-click the card to fill the screen, and again to go back.
- **No microphone.** Windows gives a copy of the sound that goes to your speakers or headphones.
  Nothing is recorded or sent anywhere.
- **Follows your headphones.** When the sound moves to another device, Wavling moves too.
- **Any volume.** Quiet music fills the picture as well as loud music.
- **Light.** The picture is drawn by the graphics card, and it rests while nothing plays.
- **English and Russian menu.** The language is chosen by the regional format of Windows.

## Installation

There is nothing to install. Download `wavling-<version>-win64.zip` from the
[Releases](../../releases) page, extract it and run `wavling.exe`. Windows 10 or 11 and a graphics
card with OpenGL 3.3 are required.

The program is not signed, so Windows may warn about an unknown publisher the first time. Choose
*More info*, then *Run anyway*, or [build it yourself](#building).

## Usage

Start Wavling and play some music. Drag the card to move it, pull its edge to change its size, and
click it with the right button to open the menu.

| Key | Action |
|---|---|
| Space, → | Next picture |
| ← | Previous picture |
| C | Next color |
| F11, F, Enter, double click | Full screen |
| Esc | Leave the full screen |
| T | Always on top |

The widget remembers its place, size, picture and color.

**The picture is ahead of the sound?** Wireless headphones play a little later than the computer.
Choose a delay in the menu: 200 ms suits most of them.

| Option | Meaning |
|---|---|
| `--visual <bars\|wave\|circle\|particles>` | Start with this picture |
| `--palette <mist\|sage\|rose\|sand>` | Start with this color |
| `--full-screen` | Start on the full screen |
| `--lang <en\|ru>` | Language of the menu |

## If nothing moves

- Check that you can hear the music on this computer. Wavling listens to the output device chosen in
  the sound settings of Windows.
- A player that takes the sound device for itself (exclusive mode) leaves nothing to listen to. Turn
  that mode off in the settings of the player.

## Building

Install [Rust](https://rust-lang.org/tools/install), then:

```
cargo build --release
```

The program appears in `target/release`. `.\build.ps1` also packs the archive for a release into
`dist`.

Run the checks with `cargo test` and `cargo clippy --all-targets`.

| Path | Contents |
|---|---|
| `src/audio.rs` | Listening to the output device |
| `src/spectrum.rs` | Turning sound into loudness of tones and beats |
| `src/visuals.rs` | The four pictures, made of simple shapes |
| `src/render.rs` | Drawing the shapes with OpenGL |
| `src/screen.rs` | A window that OpenGL can draw in |
| `src/app.rs` | The widget: mouse, keyboard and menu |
| `src/windows.rs` | System calls of Windows |
| `src/settings.rs` | Remembered settings |
| `src/locale.rs` | Texts of the menu in English and Russian |
| `src/snapshot.rs` | Pictures for this page |

## License

[MIT](LICENSE)
