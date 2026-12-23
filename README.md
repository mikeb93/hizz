<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="160" height="160" alt="Hizz app icon: a snake made of rounded frequency bars">

# Hizz

**See what is in an audio file.**

Drop in a file, get its spectrogram, spot what your ears missed.<br>
A small desktop app for macOS, Windows and Linux.

[![Website](https://img.shields.io/badge/website-hizz.mike--sommer.de-f8d13a?style=flat-square)](https://hizz.mike-sommer.de)
![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-5fdccb?style=flat-square)
[![Release](https://img.shields.io/github/v/release/mikeb93/hizz?style=flat-square&color=f0883e)](https://github.com/mikeb93/hizz/releases/latest)

[Website](https://hizz.mike-sommer.de) · [Download](#get-hizz) · [Features](#features) · [Formats](#formats) · [Shortcuts](#shortcuts) · [Build it yourself](#build-it-yourself)

<br>

<img src=".github/images/overview.webp" width="900" alt="Hizz showing the spectrogram of a stereo FLAC file, left and right channel stacked, with a colour scale from 0 to −160 dBFS">

</div>

## What is it for?

A spectrogram is a picture of sound: time runs from left to right, frequency from bottom to top, and the brighter the colour, the louder it is. Some things are much easier to see than to hear:

- **Is this lossless file really lossless?** Many MP3s cut off the highest frequencies, and turning them into a FLAC does not bring those back.
- **What is that noise?** Hum shows up as a horizontal line, a click as a vertical one.
- **Are both channels fine?** Left and right sit on top of each other, so differences stand out.

Hizz shows and measures. The verdict is up to you: a sharp edge at 16 kHz is a strong hint, not proof.

<div align="center">
<br>
<img src=".github/images/lossless.webp" width="900" alt="Spectrogram of a FLAC file in which everything above roughly 16 kHz is missing">
<br>
<sub>Looks lossless on paper: FLAC, 24 bit, 2075 kbit/s. The picture has some questions.</sub>
</div>

## Features

### Open and look

- Drag a file in, use the dialog, or choose "Open with" in your file manager
- The picture builds up from left to right while the file is being read
- Files that are several hours long are fine, memory use stays limited
- Damaged files are shown as far as they can be read

### Measure

- Point at the picture to read time, frequency and level
- Click to set two points and see the difference between them
- Zoom into time and frequency. Hizz recalculates the section with more detail
- Levels are in dBFS. A full-scale sine reads 0 dBFS, whatever the FFT size and window

<div align="center">
<br>
<img src=".github/images/measure.webp" width="900" alt="Zoomed in to less than two seconds, with two points A and B and the difference in time, frequency and level between them">
<br><br>
</div>

### Adjust

- FFT size from 512 to 32768, with Hann, Hamming or Blackman-Harris window
- Never heard of any of that? Hizz explains it, right next to the setting
- Channels stacked, one by one or averaged
- Linear or logarithmic frequency axis
- Four colour maps (Inferno, Magma, Viridis, greyscale) and a free level range

<div align="center">
<br>
<img src=".github/images/options.webp" width="900" alt="Light theme with the Viridis colour map and the open Display panel, which explains the FFT size in plain words">
<br><br>
</div>

### Export

- Save a PNG with axes, colour scale and file details, or copy it to the clipboard
- As large as the window, 1920 × 1080 or 3840 × 2160, drawn anew instead of scaled up

### Feel at home

- Light and dark, English and German, following your system or your choice
- Everything works with the keyboard, too

## Formats

| Kind | Formats |
| --- | --- |
| **Lossless** | WAV, AIFF, FLAC, ALAC (M4A) |
| **Lossy** | MP2 (from version 1.1), MP3, Vorbis, Opus |
| **Containers** | Matroska audio (MKA, from version 1.1) with any of these formats |

Hizz looks at the content, not just at the file extension. AAC and copy-protected files are not supported, and the app tells you so. An AAC file, which most M4A files are, can be converted to WAV first. Its spectrogram stays the same.

## Get Hizz

Download the package for your system from the [latest release](https://github.com/mikeb93/hizz/releases/latest). It is free. A version for the Mac App Store is planned.

| System | Requires | Package |
| --- | --- | --- |
| **macOS** | macOS 12 or later, Intel or Apple Silicon | DMG |
| **Windows** | Windows 10 (22H2) or later, x64 | Installer |
| **Linux** | Ubuntu 22.04, Debian 12 or comparable, x64 | DEB |

The installer for Windows is not signed, so Windows shows a warning at the first start: choose "More info", then "Run anyway". `SHA256SUMS` in the release contains the checksums of all downloads.

## Your files stay yours

Hizz analyses everything on your computer. Your audio is never uploaded, and there is no account and no tracking.

The downloaded version can look for updates once a day, but it asks you first. Say no, and it only looks when you click "Check for updates". The request contains nothing about you or your files, and every update has to carry a valid signature before it is installed.

From version 1.1, it also asks whether your installation may be counted. If you agree, it reports your operating system once a month, and whether it is new. Only sums are stored, without an ID number, and you can change your mind under "Display".

The version for the Mac App Store does neither.

## Shortcuts

| Keys | What they do |
| --- | --- |
| <kbd>⌘</kbd>/<kbd>Ctrl</kbd> + <kbd>O</kbd> | Open a file |
| <kbd>⌘</kbd>/<kbd>Ctrl</kbd> + <kbd>E</kbd> | Export |
| <kbd>⌘</kbd>/<kbd>Ctrl</kbd> + <kbd>C</kbd> | Copy the image |
| <kbd>⌘</kbd>/<kbd>Ctrl</kbd> + <kbd>,</kbd> | Show the Display panel |
| <kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd> | Move the crosshair |
| <kbd>Enter</kbd> | Set a point |
| <kbd>Esc</kbd> | Remove the points |
| <kbd>+</kbd> <kbd>−</kbd> | Zoom time |
| <kbd>Shift</kbd> + <kbd>↑</kbd> <kbd>↓</kbd> | Zoom frequency |
| <kbd>Alt</kbd> + <kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd> | Move the visible section |
| <kbd>0</kbd> | Show everything again |

With the mouse: the wheel zooms time, with <kbd>Shift</kbd> it zooms frequency. Drag to move around.

## Under the hood

Decoding and analysis are written in Rust, the window is [Tauri 2](https://tauri.app) and the interface [Svelte 5](https://svelte.dev) with TypeScript. Decoding is mostly the work of [Symphonia](https://github.com/pdeljanov/Symphonia), and Hizz uses the web view of the system instead of bringing a browser along.

```
crates/engine/   decoding, FFT, cache, colours
src-tauri/       window, menus, dialogs, settings
ui/              axes, controls, export
testdata/        script that creates synthetic test files
website/         pages of hizz.mike-sommer.de
```

Is it fast? On a Mac with Apple Silicon, five minutes of stereo FLAC take about 0.3 seconds and three hours about 9 seconds, with the whole app staying below 270 MB of memory.

### Build it yourself

You need:

- [Rust](https://rustup.rs) 1.94 or later
- [Node.js](https://nodejs.org) 24 or later
- [CMake](https://cmake.org) for the Opus decoder
- the [system packages Tauri asks for](https://v2.tauri.app/start/prerequisites/)

```bash
git clone https://github.com/mikeb93/hizz.git
cd hizz
npm ci
npm run tauri dev
```

<details>
<summary><b>Tests and checks</b></summary>
<br>

```bash
npm run check             # types and style of the interface
npm test                  # tests of the interface
npm run testdata          # create the test files, needs ffmpeg
cargo test --workspace    # tests of the Rust parts
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo deny check          # licences and security advisories of all packages
```

`npm run build:e2e` followed by `npm run test:e2e` starts the real app and lets it operate itself: open, measure, zoom, export. It overwrites the clipboard, and the window has to stay visible.

</details>

## Made with AI

Hizz was developed with the help of AI. Large parts of the code, the tests and the texts, this page included, were written by AI tools. Mike decides what gets built and what is released.

Automated tests run on macOS, Windows and Linux, but like any software, Hizz can still contain mistakes. If something looks wrong, please [open an issue](https://github.com/mikeb93/hizz/issues).

The app itself contains no AI. The spectrogram and all readings are calculated from your file, on your computer.

## Licence

The code is available under the [Mozilla Public License 2.0](LICENSE). In short: you can use, change and share it, also commercially. If you pass on a version with changes to files from this project, those files have to stay open under the same licence.

**The name "Hizz" and the app icon are not included.** All rights to them are reserved. You can build Hizz with them for yourself, but if you publish a changed version, please give it a name and an icon of its own.

The packages Hizz is built with have their own licences. The app lists them in the "Display" panel.

## Why "Hizz"?

Hiss + Hz. And who hisses? Exactly.

<img src="src-tauri/icons/128x128@2x.png" width="128" alt="Hizz icon, large"> <img src="src-tauri/icons/128x128.png" width="64" alt="Hizz icon, medium"> <img src="src-tauri/icons/64x64.png" width="32" alt="Hizz icon, small">

<div align="center">
<br>

Made by [Mike](https://github.com/mikeb93) · [hizz.mike-sommer.de](https://hizz.mike-sommer.de)

<sub>All music in the screenshots is synthetic. No real songs were harmed.</sub>

</div>
