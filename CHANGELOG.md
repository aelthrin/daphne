# Changelog

All notable changes to **Daphne** are documented in this file.

## [0.4.1]

### Fixed
- **Startup Auto-Route Sync:** When **Launch with Windows** is selected during installation, **Auto-start routing on launch** now activates automatically on first launch while still respecting manual opt-out afterwards.

### Added
- **WinGet Packaging (`packaging/winget/aelthrin.Daphne/`):** Validated WinGet v1.6.0 manifests (`en-US` and `tr-TR`) and automated SHA-256 updater integrated into `scripts/build-release.ps1`.
- **CI & Code Signing Preparation:** Added GitHub Actions Windows release build workflow (`.github/workflows/build.yml`), SmartScreen guidance, and Code Signing Policy in `README.md`.

## [0.4.0]

### Added
- **Volume Mixer — Favorites & Hiding:** Pin favorite applications below System Sounds across all sort modes, hide unwanted apps from the Mixer list, and restore them individually from the collapsible Hidden Apps section or from Settings (including **Show All**).
- **Volume Mixer — Direct Keyboard Volume Entry:** Double-click any percentage badge (Master or per-app, including System Sounds) to type an exact `0–100` volume value with `Enter` to apply or `Esc` to cancel.
- **Customizable Global Mixer Shortcut:** Toggle the Daphne Mixer window from anywhere and minimize it back to the system tray with zero background polling (`Ctrl + Shift + D` recommended default, presets `Ctrl + Alt + V` / `Ctrl + Alt + X`, and custom shortcut recording with 2-second hold `Esc` cancel).

### Improved
- **Smoother VU Meter:** Tuned frame-rate independent exponential smoothing for calmer, easier-to-read audio level movement in the Routing tab.
- **Settings & Startup UX:** Fixed fullscreen vertical spacing in the System & Startup card, added a tooltip for **Free Memory**, reordered **Launch with Windows** above **Auto-start routing on launch**, and linked first-time startup activation to auto-start routing without overriding manual opt-out.
- **Release Privacy Enforcement:** Stripped local host paths from release binaries via `CARGO_ENCODED_RUSTFLAGS` with automated zero-leak verification in `scripts/build-release.ps1`.

## [0.3.0]

### Added
- Event-driven Windows Volume Mixer with bi-directional WASAPI sync, active audio detection, high-DPI app icons, per-app output/input device routing, and smart default sorting.
- Material Design 3 Light/Dark themes and Turkish/English localization.
- Multi-output WASAPI Loopback audio routing with per-target volume (0–200%), mute, and 0–3000 ms delay compensation.
- System tray integration (`--minimized` silent startup, single-instance guard, ~0 ms idle CPU, ~2.5 MB RAM).
