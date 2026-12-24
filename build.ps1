# SPDX-License-Identifier: GPL-3.0-or-later
param(
    [switch]$Test,
    [switch]$WithDriver,
    [switch]$WithVision,
    [switch]$WithEmbroidery,
    [switch]$WithConverter
)
$ErrorActionPreference = 'Stop'
$originalPath = $env:Path
Push-Location $PSScriptRoot
try {
    New-Item -ItemType Directory -Force target | Out-Null
    function Expand-VerifiedPackage([string]$Url, [string]$Path, [string]$Digest) {
        if (!(Test-Path -LiteralPath $Path)) {
            curl.exe -fsSL --retry 2 $Url -o $Path
            if ($LASTEXITCODE -ne 0) { throw "Falha no download de $Url" }
        }
        if ((Get-FileHash -LiteralPath $Path).Hash -ne $Digest) {
            throw "SHA-256 incorreto em $Path"
        }
        tar.exe -xf $Path -C target
        if ($LASTEXITCODE -ne 0) { throw "Falha ao extrair $Path" }
    }
    if ((rustc -vV) -match 'host: x86_64-pc-windows-gnu') {
        if (!(Test-Path target/binutils/dlltool.exe)) {
            Expand-VerifiedPackage 'https://github.com/skeeto/w64devkit/releases/download/v2.12.1/w64devkit-x64-2.12.1.7z.exe' 'target/w64.7z.exe' '4b83a2d99084cd47a63d7845cfcf6cb21423a2b941ef59f7b17d152d82e3333a'
            New-Item -ItemType Directory -Force target/binutils | Out-Null
            Copy-Item target/w64devkit/bin/as.exe,target/w64devkit/bin/dlltool.exe,target/w64devkit/bin/ar.exe,target/w64devkit/bin/ranlib.exe -Destination target/binutils
        }
        $env:Path = "$PSScriptRoot\target\binutils;$env:Path"
    }
    if ($WithConverter -and !(Test-Path target/inkscape/bin/inkscape.com)) {
        Expand-VerifiedPackage 'https://media.inkscape.org/dl/resources/file/inkscape-1.4.4_2026-05-05_dcaf3e7-x64_mHK170m.7z' 'target/inkscape.7z' 'c4dbd64a92628abe7d7316c43f9325396e4d48417866027ee3d993d4f5b54c6a'
    }
    if ($WithVision -and !(Test-Path 'target/vision-libs/cv2')) {
        py -3.13 -m pip install --only-binary=:all: --target target/vision-libs opencv-python-headless==4.12.0.88 numpy==2.2.6
        if ($LASTEXITCODE -ne 0) { throw 'Falha ao preparar calibração de câmera' }
    }
    if ($WithEmbroidery -and !(Test-Path 'target/embroidery-libs/pyembroidery')) {
        py -3.13 -m pip install --only-binary=:all: --no-deps --target target/embroidery-libs pyembroidery==1.5.1
        if ($LASTEXITCODE -ne 0) { throw 'Falha ao preparar importador de bordados' }
    }
    if ($WithDriver) {
        if (!(Test-Path 'target/inkscape-silhouette-308df83e4e2fb90bfd009b256c8d450971620552/silhouette/Graphtec.py')) {
            Expand-VerifiedPackage 'https://codeload.github.com/fablabnbg/inkscape-silhouette/zip/308df83e4e2fb90bfd009b256c8d450971620552' 'target/transport.zip' '7D72DD43835CE27D72C7613F37041DB08AFE88ADEE96A31D8762D4CA3453B4B7'
        }
        if (!(Test-Path 'target/plotter-libs/bleak')) {
            py -3.13 -m pip install --target target/plotter-libs --only-binary=:all: pyusb==1.3.1 libusb-package==1.0.30.1 bleak==3.1.0
            if ($LASTEXITCODE -ne 0) { throw 'Falha ao preparar o transporte da plotter' }
        }
        # Do libusb_package fica só a DLL da libusb, que é LGPL e pode ser trocada.
        if (Test-Path 'target/plotter-libs/libusb_package/libusb-1.0.dll') {
            Copy-Item 'target/plotter-libs/libusb_package/libusb-1.0.dll' 'target/plotter-libs/libusb-1.0.dll' -Force
        }
        if (!(Test-Path 'target/plotter-libs/libusb-1.0.dll')) { throw 'Falta target/plotter-libs/libusb-1.0.dll. Apague target/plotter-libs e rode de novo.' }
        Get-Item 'target/plotter-libs/libusb_package*', 'target/plotter-libs/importlib_resources*' | Remove-Item -Recurse -Force
    }
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Falha ao compilar' }
    if ($Test) {
        cargo test --locked --release
        if ($LASTEXITCODE -ne 0) { throw 'Falha nos testes' }
    }
} finally {
    $env:Path = $originalPath
    Pop-Location
}