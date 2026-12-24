# SPDX-License-Identifier: GPL-3.0-or-later
# Create a Windows x64 release with application icon and version information.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$originalPath = $env:Path
$iconSetting = $env:RUSTCUT_WINDOWS_ICON
try {
    $env:Path = "$PSScriptRoot/target/binutils;$env:Path"
    $env:RUSTCUT_WINDOWS_ICON = '1'
    cargo test --locked --release windows_release_icon --quiet
    if ($LASTEXITCODE -or !(Test-Path -LiteralPath 'target/RustCut.ico')) {throw 'Falha ao gerar ícone'}
    $tools = Join-Path $PSScriptRoot 'target/w64devkit/bin'
    $env:Path = "$tools;$env:Path"
    & "$tools/windres.exe" -i src/windows.rc -O coff -o target/windows-resource.o
    if ($LASTEXITCODE) {throw 'Falha ao compilar recursos do Windows'}
    $env:Path = "$PSScriptRoot/target/binutils;$originalPath"
    $resource = Join-Path $PSScriptRoot 'target/windows-resource.o'
    cargo rustc --locked --release --bin rustcut -- -C "link-arg=$resource"
    if ($LASTEXITCODE) {throw 'Falha ao vincular recursos do Windows'}
    $exe = Get-Item -LiteralPath 'target/release/rustcut.exe'
    if ($exe.VersionInfo.ProductName -ne 'RustCut') {throw 'Recursos ausentes'}
    Get-FileHash -LiteralPath $exe.FullName
} finally {
    $env:Path = $originalPath
    $env:RUSTCUT_WINDOWS_ICON = $iconSetting
    Pop-Location
}