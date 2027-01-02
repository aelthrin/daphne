# SPDX-FileCopyrightText: 2026 aelthrin
# SPDX-License-Identifier: Apache-2.0
# Builds a clean release binary, installer, and portable ZIP with zero local path leaks.

$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $repoRoot

$version = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
if (-not $version) {
    throw "Could not read version from Cargo.toml"
}

# Remap local user profile and workspace paths so zero host filesystem paths are embedded in the binary.
# Uses CARGO_ENCODED_RUSTFLAGS (0x1F separator) so paths containing spaces work cleanly.
$sep = [char]0x1F
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=/u${sep}--remap-path-prefix=$repoRoot=/src"

Write-Host "Building Daphne v$version (clean path-remapped release)..."
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$exePath = Join-Path $repoRoot "target\release\daphne.exe"
$exeText = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($exePath))
$leaks = [regex]::Matches($exeText, '(?i)Users[\\/][A-Za-z0-9_.-]+')
if ($leaks.Count -gt 0) {
    throw "PRIVACY CHECK FAILED: Found $($leaks.Count) local user-path string(s) inside daphne.exe!"
}
Write-Host "Privacy check passed: 0 local user-path strings in daphne.exe."

# Build Inno Setup installer if ISCC.exe is installed.
$iscc = Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"
$setupExe = Join-Path $repoRoot "dist\Daphne-Setup-$version.exe"
if (Test-Path $iscc) {
    & $iscc "installer\daphne.iss" | Select-Object -Last 6
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} else {
    Write-Warning "Inno Setup 6 not found at $iscc; skipping installer packaging."
}

# Build portable ZIP.
New-Item -ItemType Directory -Force -Path (Join-Path $repoRoot "dist") | Out-Null
$portableZip = Join-Path $repoRoot "dist\Daphne-Portable-$version-x64.zip"
Remove-Item $portableZip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path @($exePath, "LICENSE", "NOTICE", "README.md") -DestinationPath $portableZip -Force

# Generate SHA256SUMS.txt.
$hashes = @()
if (Test-Path $setupExe) {
    $h = (Get-FileHash $setupExe -Algorithm SHA256).Hash.ToLower()
    $hashes += "$h  Daphne-Setup-$version.exe"
}
$hZip = (Get-FileHash $portableZip -Algorithm SHA256).Hash.ToLower()
$hashes += "$hZip  Daphne-Portable-$version-x64.zip"
$hashes | Set-Content -Path (Join-Path $repoRoot "dist\SHA256SUMS.txt") -Encoding ascii

Write-Host "Release artifacts ready in dist\:"
Get-Content (Join-Path $repoRoot "dist\SHA256SUMS.txt")

# Update WinGet manifests with the new version and installer SHA-256.
$wingetScript = Join-Path $PSScriptRoot "update-winget-manifest.ps1"
if ((Test-Path $setupExe) -and (Test-Path $wingetScript)) {
    & $wingetScript
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
