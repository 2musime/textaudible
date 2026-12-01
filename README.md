<div align="center">

<img src="branding/build/icon-1024.png" alt="Textaudible" width="128">

# Textaudible

**Offline text to speech for content creators.**\
Write a script, pick a voice, press one button, get audio. Nothing leaves your computer.

[![Latest release](https://img.shields.io/github/v/release/2musime/textaudible?label=latest&color=1f6feb)](https://github.com/2musime/textaudible/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/2musime/textaudible/total?color=1f6feb)](https://github.com/2musime/textaudible/releases)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux-555)
![Price](https://img.shields.io/badge/price-free-2ea043)
![Network](https://img.shields.io/badge/network-none-2ea043)

[Download](https://github.com/2musime/textaudible/releases/latest) ·
[Install guide](docs/INSTALL.md) ·
[Changelog](CHANGELOG.md)

<img src="docs/images/studio.png" alt="The Textaudible Studio page with a three-line script" width="820">

</div>

## Why Textaudible

- **Private.** Your text never leaves your computer. The app is granted no
  network permission at all, so it cannot send anything, whatever it is asked
  to do. You can check this in [its permissions file](src-tauri/capabilities/default.json).
- **Free.** No account, no subscription, no per-character billing. Make as
  much audio as you like.
- **Works offline.** On a plane, during a power cut, on bad hotel wifi.
- **Predictable.** Before it starts, it tells you how long the speech will be
  and how long making it will take on your computer.

## Features

- American and British English voices, with a sample of each
- Full script, or a sample of 1, 3 or 5 minutes that never runs over
- Hear any single line before you make the whole file
- Save one audio file (WAV), or a file per line, numbered in order
- Adjust speed and the pauses between lines
- Teach it how to say names and brands it gets wrong (**Pronunciations**)
- Play back everything you have made (**Recordings**)
- Built-in Help that works offline

## What it is not

Textaudible speaks in one register: steady, professional narration. It does
not do emotion on demand, character voices or dramatic delivery. It is English
only, and there is no macOS version.

## Install

| System | Download |
|---|---|
| Windows 10 and 11, 64-bit | `Textaudible_<version>_x64-setup.exe` |
| Fedora 40 and newer | `textaudible-<version>-1.x86_64.rpm` |
| Ubuntu 24.04 and newer | `Textaudible_<version>_amd64.deb` |
| Other Linux with glibc 2.39+ | `Textaudible_<version>_amd64.AppImage` |

Get the files from the [latest release](https://github.com/2musime/textaudible/releases/latest).
The [install guide](docs/INSTALL.md) has step-by-step instructions and how to
check the download. Ubuntu 22.04 is not supported.

16 GB of memory and 4 CPU cores are recommended; 8 GB works, more slowly. No
graphics card is needed. Windows on ARM is not supported.

## Building from source

```sh
scripts/fetch-models.sh        # speech model and voices, SHA-256 verified
scripts/fetch-onnxruntime.sh   # CPU-only ONNX Runtime, SHA-256 verified
scripts/fetch-kokoro-en.sh     # kokoro-en, verified and patched
npm install
npm run tauri build
```

Built with [Tauri](https://tauri.app), Rust and React. Speech comes from the
[Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) model (Apache 2.0),
running on the CPU with [ONNX Runtime](https://onnxruntime.ai). The Windows
build steps are in [docs/WINDOWS.md](docs/WINDOWS.md).

## Documentation

| Document | Purpose |
|---|---|
| [Install guide](docs/INSTALL.md) | Installing, updating and removing the app |
| [Requirements](docs/SRS.md) | What the app must do, and why |
| [Engine decision](docs/ADR-0001-synthesis-engine.md) | Why Kokoro, and the licence analysis |
| [Voice licences](docs/licences/voices.md) | Licence record for every voice |
| [Windows build](docs/WINDOWS.md) | Building and testing on Windows |

## Licence

Textaudible is free to use for personal and commercial work, and you own the
audio you make. The source is published here to read, but the app is not open
source: see the [Terms of Use](LICENSE.md), the
[Privacy Policy](docs/legal/PRIVACY.md) and the
[Acceptable Use Policy](docs/legal/ACCEPTABLE-USE.md). Third-party components
are listed in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

## Contact

David TUMUSIME, tumusimedavid14@gmail.com
