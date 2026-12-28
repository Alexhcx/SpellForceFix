# SpellForceFix  Copyright (C) 2026  Alexhcx
# This program comes with ABSOLUTELY NO WARRANTY; for details type `show w'.
# This is free software, and you are welcome to redistribute it
# under certain conditions.

param(
    [string]$GameDir = "D:\SteamLibrary\steamapps\common\SpellForceThree",
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"
$DllDst = Join-Path $GameDir "version.dll"
$IniDst = Join-Path $GameDir "SpellForceFix.ini"
$LogDst = Join-Path $GameDir "SpellForceFix.log"

if ($Uninstall) {
    foreach ($f in @($DllDst, $IniDst, $LogDst)) {
        if (Test-Path $f) {
            Remove-Item $f -Force
            Write-Host "Removido: $f"
        }
    }
    Write-Host "SpellForceFix desinstalado. SF3ClientFinal.exe nunca foi modificado."
    exit 0
}

Write-Host "Compilando version.dll (release)..."
Push-Location $PSScriptRoot
try {
    $Sysroot = (rustc --print sysroot).Trim()
    $RustLld = Join-Path $Sysroot "lib\rustlib\x86_64-pc-windows-msvc\bin\rust-lld.exe"
    if (Test-Path $RustLld) {
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = $RustLld
    }
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "Falha ao compilar version.dll" }
} finally {
    Pop-Location
}

$DllSrc = Join-Path $PSScriptRoot "target\release\version.dll"
$IniSrc = Join-Path $PSScriptRoot "SpellForceFix.ini"

Copy-Item $DllSrc $DllDst -Force
if (-not (Test-Path $IniDst)) {
    Copy-Item $IniSrc $IniDst -Force
    Write-Host "Instalado: $IniDst"
} else {
    Write-Host "Mantido INI existente: $IniDst"
}
Write-Host "Instalado: $DllDst"
Write-Host "Pronto! Inicie SpellForce 3 normalmente pela Steam e confira SpellForceFix.log."
