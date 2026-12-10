#Requires -Version 7
<#
.SYNOPSIS
    Builds the release preset and packages a self-contained Windows zip.

.DESCRIPTION
    Zips the exe, the Qt DLLs and plugins, the VC++ runtime and the license files into
    dist/fire-ip-changer-<version>-win64.zip.

    Needs cargo-about: cargo install cargo-about --locked --features cli

.EXAMPLE
    scripts/package.ps1
    scripts/package.ps1 -NoBuild   # package an existing build/release
#>
param(
    [switch] $NoBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

if (-not $env:FIRE_QT_DIR) {
    throw 'Set FIRE_QT_DIR to the Qt installation the release build uses.'
}
if (-not (Get-Command cargo-about -ErrorAction SilentlyContinue)) {
    throw 'cargo-about is needed for the license notices: cargo install cargo-about --locked --features cli'
}
if (-not $NoBuild) {
    & (Join-Path $PSScriptRoot 'build.ps1') -Preset release
}
if (-not $env:VCToolsRedistDir) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $vs) {
        throw 'Visual Studio with the C++ build tools was not found.'
    }
    & (Join-Path $vs 'Common7\Tools\Launch-VsDevShell.ps1') -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
}

$cmake = Get-Content (Join-Path $root 'CMakeLists.txt') -Raw
if ($cmake -notmatch 'project\(\w+ VERSION (\d+\.\d+\.\d+)') {
    throw 'Could not read the version from CMakeLists.txt.'
}
$version = $Matches[1]
$name = "fire-ip-changer-$version"
$dist = Join-Path $root 'dist'
$stage = Join-Path $dist $name
$zip = Join-Path $dist "$name-win64.zip"

if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
if (Test-Path $zip) { Remove-Item -Force $zip }
New-Item -ItemType Directory -Force $stage | Out-Null

$exe = Join-Path $root 'build\release\fire-ip-changer.exe'
if (-not (Test-Path $exe)) {
    throw "No release build at $exe. Run without -NoBuild."
}
Copy-Item $exe $stage

# Plugins the app does not load (image formats other than SVG and ICO, network information, TLS) and the
# DirectX shader compiler are left out.
$windeployqt = Join-Path $env:FIRE_QT_DIR 'bin\windeployqt.exe'
$deployOutput = & $windeployqt --release --no-translations --no-compiler-runtime --no-system-d3d-compiler `
    --no-system-dxc-compiler --no-opengl-sw --skip-plugin-types generic,networkinformation,tls `
    --exclude-plugins qjpeg,qgif (Join-Path $stage 'fire-ip-changer.exe') 2>&1
if ($LASTEXITCODE -ne 0) {
    $deployOutput | Write-Host
    throw "windeployqt failed with exit code $LASTEXITCODE."
}

# Every DLL of the runtime: Qt itself imports msvcp140_1 and msvcp140_2, not only the app.
$crt = Get-ChildItem (Join-Path $env:VCToolsRedistDir 'x64') -Directory -Filter 'Microsoft.VC*.CRT' | Select-Object -First 1
if (-not $crt) {
    throw "No Microsoft.VC*.CRT folder under $env:VCToolsRedistDir\x64."
}
Copy-Item (Join-Path $crt.FullName '*.dll') $stage

foreach ($file in 'README.md', 'LICENSE', 'THIRD_PARTY_NOTICES.md') {
    Copy-Item (Join-Path $root $file) $stage
}
Copy-Item -Recurse (Join-Path $root 'LICENSES') $stage

cargo about generate --manifest-path (Join-Path $root 'Cargo.toml') (Join-Path $PSScriptRoot 'rust-notices.hbs') `
    -o (Join-Path $stage 'LICENSES\RUST-CRATES.txt')
if ($LASTEXITCODE -ne 0) {
    throw 'cargo about could not generate the Rust license notices.'
}

$qtVersion = (Get-Item (Join-Path $stage 'Qt6Core.dll')).VersionInfo.ProductVersion
$qtSeries = ($qtVersion -split '\.')[0..1] -join '.'
@"
This package includes the Qt $qtVersion libraries, used under the GNU Lesser General Public License version 3
(LGPL-3.0.txt and GPL-3.0.txt in this folder). They are separate DLLs and can be replaced with compatible
builds of the same version.

Qt $qtVersion source code:
  https://download.qt.io/archive/qt/$qtSeries/$qtVersion/submodules/qtbase-everywhere-src-$qtVersion.tar.xz
  https://download.qt.io/archive/qt/$qtSeries/$qtVersion/submodules/qtsvg-everywhere-src-$qtVersion.tar.xz

Third-party components inside Qt and their licenses:
  https://doc.qt.io/qt-$($qtSeries.Split('.')[0])/licenses-used-in-qt.html
"@ | Set-Content -Encoding utf8NoBOM (Join-Path $stage 'LICENSES\QT.txt')

foreach ($required in 'platforms\qwindows.dll', 'styles\qmodernwindowsstyle.dll', 'imageformats\qsvg.dll',
    'iconengines\qsvgicon.dll', 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll', 'msvcp140_1.dll',
    'msvcp140_2.dll', 'LICENSES\RUST-CRATES.txt', 'LICENSES\QT.txt') {
    if (-not (Test-Path (Join-Path $stage $required))) {
        throw "The package is missing $required."
    }
}
$reported = (& (Join-Path $stage 'fire-ip-changer.exe') --version | Out-String).Trim()
if ($reported -ne "Fire IP Changer $version") {
    throw "The packaged executable reports '$reported', expected version $version. Rebuild without -NoBuild."
}

Compress-Archive -Path $stage -DestinationPath $zip
Write-Host "Packaged $zip"
