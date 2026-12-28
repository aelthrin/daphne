# Daphne

[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://opensource.org/licenses/Apache-2.0)

A lightweight Windows multi-output audio router written in Rust. Daphne captures playback from any Windows output device via **WASAPI Loopback** and routes it simultaneously to multiple headphones or speakers without requiring a virtual audio driver.

## Features

- **No virtual driver required:** Uses Windows Core Audio (WASAPI) shared loopback capture and event-driven render streams.
- **Automatic format conversion:** Handles mixed sample rates and channel layouts across output devices via `AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM`.
- **Per-output controls:** Independent enable/disable toggle, volume (`0%–200%` with soft clipping), mute, mute-all, smoothed VU meters, and `0–3000 ms` delay compensation for wired/wireless sync.
- **Feedback loop protection:** Prevents routing a source device back into itself.
- **Low background footprint:** Minimizes to the system tray with `0 FPS` UI sleep and working-set memory trimming while keeping audio routing active.
- **Single instance & localization:** Enforces a single running instance via Windows Named Mutex/Event (focusing the existing window on relaunch) and includes English and Turkish UI translations with Light/Dark Material Design 3 themes.

## Requirements

- Windows 10 or Windows 11 (x64)
- Rust toolchain (`x86_64-pc-windows-gnu` recommended for embedding Windows resources via `windres`; `x86_64-pc-windows-msvc` also builds cleanly)
- Optional: [Inno Setup 6](https://jrsoftware.org/isinfo.php) to package the Windows installer

## Building from Source

```powershell
# Run unit tests
cargo test

# Build optimized release binary (target\release\daphne.exe)
cargo build --release
```

### Packaging the Windows Installer (Optional)

```powershell
ISCC.exe installer\daphne.iss
```

This produces `dist\Daphne-Setup-0.2.0.exe` (excluded from Git via `.gitignore`).

## Usage

1. Launch `daphne.exe`.
2. Select a **Source Device** (defaults to the current Windows default playback device).
3. Enable one or more **Output Devices** and adjust per-device volume or delay as needed.
4. Click **Start** to begin routing.
5. Closing the window minimizes Daphne to the system tray when **Minimize to tray on close** is enabled in **Settings**.

## Architecture

- `src/audio/` — WASAPI device discovery (`devices.rs`), stereo downmix / soft-clip / tiered delay line (`dsp.rs`), and lock-free ring-buffer fan-out engine (`engine.rs`).
- `src/ui/` — Material Design 3 theme tokens (`theme.rs`), reusable controls (`components.rs`), and application UI (`mod.rs`).
- `src/tray.rs` — Event-driven system tray controller and Win32 window visibility management.
- `src/single_instance.rs` — Named Mutex + Named Event single-instance guard.
- `src/i18n.rs` & `src/config.rs` — Localization strings (`en`/`tr`) and JSON configuration persistence (`%APPDATA%\Daphne\config.json`).

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines and SPDX header requirements.

## License

Copyright 2026 aelthrin

Licensed under the **Apache License, Version 2.0**. See [LICENSE](LICENSE), [NOTICE](NOTICE), and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for details.
