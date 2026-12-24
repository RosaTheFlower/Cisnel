# SPDX-License-Identifier: GPL-3.0-or-later
# Gera o RustCut.exe com os componentes dentro.
# -ReusePayload aproveita target/portable.zip. Se for de outra versão, os componentes dele são convertidos.
# -Publico deixa Inkscape e Ghostscript de fora e grava em target/publico.
param([switch]$ReusePayload,[switch]$Publico)
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
$oldPath=$env:Path
$oldIcon=$env:RUSTCUT_WINDOWS_ICON
try {
    $env:Path="$PSScriptRoot/target/binutils;$env:Path"
    $folder=if($Publico){'target/publico'}else{'target'}
    $zip="$folder/portable.zip"
    if($Publico -and !$env:RUSTCUT_FONTE){Write-Warning 'RUSTCUT_FONTE vazia. A janela Sobre vai pedir o código-fonte a quem passou a cópia.'}
    if(!$ReusePayload -and !$Publico){& ./prepare-ghostscript.ps1}
    $stage=@()
    if($Publico){$stage+='--publico'}
    if($ReusePayload){$stage+='--reaproveitar'}
    py -3.13 -B stage-portable.py @stage
    if($LASTEXITCODE){throw 'Falha ao preparar componentes'}
    $env:RUSTCUT_WINDOWS_ICON='1'
    cargo test --locked --release windows_release_icon --quiet
    if($LASTEXITCODE){throw 'Falha ao gerar ícone'}
    $compiler=Get-Item 'target/llvm-mingw-*/bin/x86_64-w64-mingw32-windres.exe','target/w64devkit/bin/windres.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if(!$compiler){throw 'Falta o windres. Rode ./build.ps1 uma vez.'}
    $hash=(Get-FileHash $zip).Hash.Substring(0,16)
    $resource=Join-Path $PSScriptRoot "$folder/portable-$hash.o"
    $define=if($Publico){'-DPUBLICO=1'}else{'-DPORTABLE=1'}
    $toolPath=$env:Path
    $env:Path="$($compiler.DirectoryName);$env:Path"
    & $compiler.FullName $define -i src/windows.rc -O coff -o $resource
    if($LASTEXITCODE){throw 'Falha ao incorporar o pacote'}
    $env:Path=$toolPath
    cargo rustc --locked --release --bin rustcut -- -C "link-arg=$resource"
    if($LASTEXITCODE){throw 'Falha ao vincular o pacote'}
    $exe=Get-Item target/release/rustcut.exe
    if($exe.VersionInfo.ProductName -ne 'RustCut' -or $exe.Length -lt (Get-Item $zip).Length){throw 'Recurso portátil ausente'}
    Copy-Item $exe.FullName "$folder/RustCut.exe"
    Get-FileHash "$folder/RustCut.exe"
} finally {
    $env:Path=$oldPath
    $env:RUSTCUT_WINDOWS_ICON=$oldIcon
    Pop-Location
}