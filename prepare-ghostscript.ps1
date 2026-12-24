# SPDX-License-Identifier: GPL-3.0-or-later
# Download into target and unpack without running installers.
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    function Get-VerifiedArchive([string]$Url,[string]$File,[string]$Hash){
        if(!(Test-Path -LiteralPath $File)){
            curl.exe -fsSL --retry 2 $Url -o $File
            if($LASTEXITCODE){throw "Falha ao baixar $File"}
        }
        if((Get-FileHash -LiteralPath $File).Hash -ne $Hash){throw "SHA-256 incorreto em $File"}
    }
    New-Item -Type Directory -Force target/7z-tools | Out-Null
    Get-VerifiedArchive 'https://github.com/ip7z/7zip/releases/download/26.06/7z2606-x64.exe' 'target/7z2606-x64.exe' '9b697f65ecc2d9b0152f5ee96d72dde522a7827690349d9307935dacf40f42ec'
    tar.exe -xf target/7z2606-x64.exe -C target/7z-tools
    if($LASTEXITCODE){throw 'Falha ao extrair 7-Zip'}
    Get-VerifiedArchive 'https://github.com/ArtifexSoftware/ghostpdl-downloads/releases/download/gs10081/gs10081w64.exe' 'target/gs10081w64.exe' 'e661bfbbbbbd3935a5b6f26dd5e5856e3b1434288178a1132be1cdd5fc28adb8'
    & target/7z-tools/7z.exe x -y target/gs10081w64.exe '-otarget/ghostscript' 'bin/gswin64c.exe' 'bin/gsdll64.dll' 'doc/COPYING' 'iccprofiles/*' 'lib/*' | Out-Null
    if($LASTEXITCODE){throw 'Falha ao extrair Ghostscript'}
} finally {Pop-Location}