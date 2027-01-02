<div align="center">
  <img src="assets/daphne-logo.png" alt="Daphne Logo" width="76" height="76" />
  <h1>Daphne</h1>
  <p>A lightweight Windows multi-output audio router written in Rust using <strong>WASAPI Loopback</strong>.</p>

  <p>
    <a href="https://opensource.org/licenses/Apache-2.0"><img src="https://img.shields.io/badge/License-Apache_2.0-blue.svg" alt="License: Apache 2.0" /></a>
    <a href="https://github.com/aelthrin/daphne/releases/latest"><img src="https://img.shields.io/github/v/release/aelthrin/daphne?color=674FA3" alt="Latest Release" /></a>
    <a href="https://github.com/aelthrin/daphne/actions/workflows/license-check.yml"><img src="https://github.com/aelthrin/daphne/actions/workflows/license-check.yml/badge.svg" alt="License &amp; SPDX Check" /></a>
  </p>

  <p>
    <img src="docs/screenshots/daphne-dark-en.jpg" alt="Daphne Dark Theme (English)" width="46%" />
    &nbsp;&nbsp;
    <img src="docs/screenshots/daphne-light-tr.jpg" alt="Daphne Light Theme (Turkish)" width="46%" />
  </p>
</div>

---

Daphne captures playback from any Windows output device via **WASAPI Loopback** and routes it simultaneously to multiple headphones or speakers without requiring a virtual audio driver.

## Download

Prebuilt Windows (x64) binaries are available on the [Releases](https://github.com/aelthrin/daphne/releases/latest) page:

- **Windows Installer (`Daphne-Setup-0.4.1.exe`):** Recommended for most users. Includes Start Menu shortcut, optional Desktop shortcut, optional Windows startup entry, and a standard uninstaller.
- **Portable ZIP (`Daphne-Portable-0.4.1-x64.zip`):** Extract and run `daphne.exe` directly without installation.
- **Checksums (`SHA256SUMS.txt`):** SHA-256 hashes for verifying downloaded binaries.

### Install via WinGet

Once published to the Windows Package Manager repository, you can install or upgrade Daphne with a single command:

```powershell
winget install aelthrin.Daphne
```

> **Windows SmartScreen Notice:** Daphne is a free, open-source application distributed without a paid code-signing certificate. On new releases, Windows Defender SmartScreen may display an *"Unrecognized app"* prompt. You can verify the download against `SHA256SUMS.txt` on the Releases page (or inspect/build the source yourself), then click **More info → Run anyway** to proceed.

## Features

- **No virtual driver required:** Uses Windows Core Audio (WASAPI) shared loopback capture and event-driven render streams.
- **Automatic format conversion:** Handles mixed sample rates and channel layouts across output devices via `AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM`.
- **Per-output controls:** Independent enable/disable toggle, volume (`0%–200%` with soft clipping), mute, mute-all, smoothed VU meters, and `0–3000 ms` delay compensation for wired/wireless sync.
- **Built-in Volume Mixer:** Event-driven Windows Volume Mixer tab with master volume, default output/input device switching, per-app volume/mute, direct keyboard `%` volume entry (double-click any percentage badge), per-app output/input device routing, live active-audio indicators, priority sorting, favorites pinning, and app hiding/restoring.
- **Customizable global shortcut:** Toggle the Mixer tab from anywhere and minimize back to the tray with zero background polling (`Ctrl + Shift + D` default, presets, or custom shortcut recording).
- **Feedback loop protection:** Prevents routing a source device back into itself.
- **Low background footprint:** Minimizes to the system tray with `0 FPS` UI sleep and working-set memory trimming while keeping audio routing active.
- **Single instance & localization:** Enforces a single running instance via Windows Named Mutex/Event (focusing the existing window on relaunch) and includes English and Turkish UI translations with Light/Dark Material Design 3 themes.

## Usage

1. Install Daphne via the Windows Installer or extract the Portable ZIP and launch `daphne.exe`.
2. Select a **Source Device** (defaults to the current Windows default playback device).
3. Enable one or more **Output Devices** and adjust per-device volume or delay as needed.
4. Click **Start** to begin routing.
5. Closing the window minimizes Daphne to the system tray when **Minimize to tray on close** is enabled in **Settings**.

## Building from Source

### Requirements

- Windows 10 or Windows 11 (x64)
- Rust toolchain (`x86_64-pc-windows-gnu` recommended for embedding Windows resources via `windres`; `x86_64-pc-windows-msvc` also builds cleanly)
- Optional: [Inno Setup 6](https://jrsoftware.org/isinfo.php) to package the Windows installer

### Commands

```powershell
# Run unit tests
cargo test

# Build optimized release binary (target\release\daphne.exe)
cargo build --release

# Package the Windows installer (optional -> dist\Daphne-Setup-0.4.1.exe)
ISCC.exe installer\daphne.iss
```

## Architecture

- `src/audio/` — WASAPI device discovery (`devices.rs`), stereo downmix / soft-clip / tiered delay line (`dsp.rs`), lock-free ring-buffer fan-out engine (`engine.rs`), event-driven Volume Mixer (`mixer.rs`), and Windows COM device policy routing (`policy.rs`).
- `src/ui/` — Material Design 3 theme tokens (`theme.rs`), reusable controls (`components.rs`), and application UI (`mod.rs`).
- `src/tray.rs` — Event-driven system tray controller and Win32 window visibility management.
- `src/single_instance.rs` — Named Mutex + Named Event single-instance guard.
- `src/i18n.rs` & `src/config.rs` — Localization strings (`en`/`tr`) and JSON configuration persistence (`%APPDATA%\Daphne\config.json`).

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines and SPDX header requirements.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

### Roles
- **Authors:** [@aelthrin](https://github.com/aelthrin)
- **Reviewers:** [@aelthrin](https://github.com/aelthrin)
- **Approvers:** [@aelthrin](https://github.com/aelthrin)

### Privacy
This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

## License

Copyright 2026 aelthrin

Licensed under the **Apache License, Version 2.0**. See [LICENSE](LICENSE), [NOTICE](NOTICE), and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for details.
