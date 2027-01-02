# SPDX-FileCopyrightText: 2026 aelthrin
# SPDX-License-Identifier: Apache-2.0
# Generates or updates WinGet v1.6.0 manifest files under packaging/winget/aelthrin.Daphne/
# using the current Cargo.toml version and the SHA-256 hash of dist/Daphne-Setup-<ver>.exe.

$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $repoRoot

$version = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
if (-not $version) {
    throw "Could not read version from Cargo.toml"
}

$setupExe = Join-Path $repoRoot "dist\Daphne-Setup-$version.exe"
if (-not (Test-Path $setupExe)) {
    throw "Installer not found at $setupExe. Run scripts/build-release.ps1 first."
}

$sha256 = (Get-FileHash -Path $setupExe -Algorithm SHA256).Hash.ToUpperInvariant()
$releaseUrl = "https://github.com/aelthrin/daphne/releases/tag/v$version"
$installerUrl = "https://github.com/aelthrin/daphne/releases/download/v$version/Daphne-Setup-$version.exe"

$manifestDir = Join-Path $repoRoot "packaging\winget\aelthrin.Daphne"
New-Item -ItemType Directory -Force -Path $manifestDir | Out-Null

$utf8NoBom = [System.Text.UTF8Encoding]::new($false)

$versionYaml = @"
# Created using scripts/update-winget-manifest.ps1
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.version.1.6.0.schema.json

PackageIdentifier: aelthrin.Daphne
PackageVersion: $version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.6.0
"@

$installerYaml = @"
# Created using scripts/update-winget-manifest.ps1
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.installer.1.6.0.schema.json

PackageIdentifier: aelthrin.Daphne
PackageVersion: $version
InstallerLocale: en-US
InstallerType: inno
Scope: user
InstallModes:
- interactive
- silent
- silentWithProgress
InstallerSwitches:
  Silent: /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
  SilentWithProgress: /SILENT /SUPPRESSMSGBOXES /NORESTART
UpgradeBehavior: install
AppsAndFeaturesEntries:
- DisplayName: Daphne $version
  Publisher: aelthrin
  DisplayVersion: $version
  ProductCode: '{7F4B1E2A-9D8C-4B21-A53E-D49A218F0C72}_is1'
  InstallerType: inno
Installers:
- Architecture: x64
  InstallerUrl: $installerUrl
  InstallerSha256: $sha256
ManifestType: installer
ManifestVersion: 1.6.0
"@

$localeEnYaml = @"
# Created using scripts/update-winget-manifest.ps1
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.defaultLocale.1.6.0.schema.json

PackageIdentifier: aelthrin.Daphne
PackageVersion: $version
PackageLocale: en-US
Publisher: aelthrin
PublisherUrl: https://github.com/aelthrin
PublisherSupportUrl: https://github.com/aelthrin/daphne/issues
PackageName: Daphne
PackageUrl: https://github.com/aelthrin/daphne
License: Apache-2.0
LicenseUrl: https://github.com/aelthrin/daphne/blob/main/LICENSE
Copyright: Copyright 2026 aelthrin
ShortDescription: Lightweight Windows multi-output audio router (WASAPI Loopback) and Volume Mixer.
Description: >-
  Daphne captures playback from any Windows output device via WASAPI Loopback
  and routes it simultaneously to multiple headphones or speakers without a virtual
  audio driver. Includes an event-driven Volume Mixer, per-app device routing,
  favorites/hiding, delay compensation, and a customizable global shortcut.
Moniker: daphne
Tags:
- audio
- audio-router
- mixer
- multi-output
- rust
- volume-mixer
- wasapi
- windows
ReleaseNotesUrl: $releaseUrl
ManifestType: defaultLocale
ManifestVersion: 1.6.0
"@

$localeTrYaml = @"
# Created using scripts/update-winget-manifest.ps1
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.locale.1.6.0.schema.json

PackageIdentifier: aelthrin.Daphne
PackageVersion: $version
PackageLocale: tr-TR
Publisher: aelthrin
PublisherUrl: https://github.com/aelthrin
PublisherSupportUrl: https://github.com/aelthrin/daphne/issues
PackageName: Daphne
PackageUrl: https://github.com/aelthrin/daphne
License: Apache-2.0
LicenseUrl: https://github.com/aelthrin/daphne/blob/main/LICENSE
Copyright: Copyright 2026 aelthrin
ShortDescription: Windows için hafif çoklu çıkış ses yönlendirici (WASAPI Loopback) ve Ses Düzeyi Karıştırıcısı.
Description: >-
  Daphne, sanal ses sürücüsü gerektirmeden WASAPI Loopback ile herhangi bir
  Windows çıkış cihazından sesi yakalayıp aynı anda birden fazla kulaklık veya
  hoparlöre yönlendirir. Event-driven Ses Düzeyi Karıştırıcısı, uygulama bazlı
  cihaz yönlendirme, favorileme/gizleme, gecikme telafisi ve özelleştirilebilir
  global kısayol içerir.
ReleaseNotesUrl: $releaseUrl
ManifestType: locale
ManifestVersion: 1.6.0
"@

[System.IO.File]::WriteAllText((Join-Path $manifestDir "aelthrin.Daphne.yaml"), $versionYaml, $utf8NoBom)
[System.IO.File]::WriteAllText((Join-Path $manifestDir "aelthrin.Daphne.installer.yaml"), $installerYaml, $utf8NoBom)
[System.IO.File]::WriteAllText((Join-Path $manifestDir "aelthrin.Daphne.locale.en-US.yaml"), $localeEnYaml, $utf8NoBom)
[System.IO.File]::WriteAllText((Join-Path $manifestDir "aelthrin.Daphne.locale.tr-TR.yaml"), $localeTrYaml, $utf8NoBom)

Write-Host "WinGet manifests updated in packaging\winget\aelthrin.Daphne\ (v$version, SHA256: $sha256)"
