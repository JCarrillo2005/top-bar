# Builds the release exe and wraps it in dist\TopBar-<version>-x64-setup.exe.
# Needs Rust (MSVC toolchain) and Inno Setup 6.
param(
    # Where cargo puts its output; override when CARGO_TARGET_DIR points elsewhere.
    [string]$TargetDir = $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot '..\target' })
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')

$iscc = @(
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 not found: winget install JRSoftware.InnoSetup' }

$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"(.+)"').Matches[0].Groups[1].Value

$env:CARGO_TARGET_DIR = $TargetDir
cargo build --release -p topbar --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

& $iscc /Q "/DAppVersion=$version" "/DBinDir=$(Join-Path $TargetDir 'release')" (Join-Path $PSScriptRoot 'topbar.iss')
if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }

Get-Item (Join-Path $root "dist\TopBar-$version-x64-setup.exe")
