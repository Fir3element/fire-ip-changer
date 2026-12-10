<#
.SYNOPSIS
    Configures, builds and tests Fire IP Changer with a CMake preset.

.DESCRIPTION
    Loads the VS environment if cl.exe is not on PATH. FIRE_QT_DIR must point at Qt for MSVC x64.

.EXAMPLE
    scripts/build.ps1 -Preset dev
#>
param(
    [ValidateSet('dev', 'release')]
    [string] $Preset = 'dev',

    [switch] $NoTest
)

$ErrorActionPreference = 'Stop'

if (-not $env:FIRE_QT_DIR) {
    throw 'Set FIRE_QT_DIR to your Qt installation, for example C:/Qt/6.12.1/msvc2022_64.'
}

if (-not (Get-Command cl.exe -ErrorAction SilentlyContinue)) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $vs) {
        throw 'Visual Studio with the C++ build tools was not found.'
    }
    & (Join-Path $vs 'Common7\Tools\Launch-VsDevShell.ps1') -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
}

function Invoke-Step([string] $Command, [string[]] $Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Command $($Arguments -join ' ') failed with exit code $LASTEXITCODE."
    }
}

Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    Invoke-Step cmake @('--preset', $Preset)
    Invoke-Step cmake @('--build', '--preset', $Preset)
    if (-not $NoTest) {
        Invoke-Step ctest @('--preset', $Preset)
    }
}
finally {
    Pop-Location
}
