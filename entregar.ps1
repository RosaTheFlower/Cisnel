# SPDX-License-Identifier: GPL-3.0-or-later
# Gera o Cisnel.exe completo, copia para uma pasta de versão e abre.
# Para no primeiro erro, sem copiar um executável antigo.
# Exemplo: ./entregar.ps1 7
param([Parameter(Mandatory)][int]$Versao,[string]$Destino='C:\Shared',[switch]$NaoAbrir)
$ErrorActionPreference='Stop'
$began=Get-Date
& "$PSScriptRoot/package-portable.ps1" -ReusePayload
$exe=Get-Item -LiteralPath "$PSScriptRoot/target/Cisnel.exe"
$want=[regex]::Match((Get-Content -LiteralPath "$PSScriptRoot/Cargo.toml" -Raw),'(?m)^version = "([^"]+)"').Groups[1].Value
if("$($exe.VersionInfo.ProductVersion)".Trim([char]0,' ') -ne $want){throw "O executável é da versão $($exe.VersionInfo.ProductVersion), e o código é da $want."}
$made=Get-Item -LiteralPath "$PSScriptRoot/target/release/cisnel.exe"
if((Get-FileHash -LiteralPath $exe.FullName).Hash -ne (Get-FileHash -LiteralPath $made.FullName).Hash){throw 'O executável em target não é o que acabou de ser compilado.'}
$folder=Join-Path $Destino "v$Versao"
New-Item -ItemType Directory -Force $folder | Out-Null
$copy=Join-Path $folder 'Cisnel.exe'
Copy-Item -LiteralPath $exe.FullName -Destination $copy -Force
if((Get-FileHash -LiteralPath $copy).Hash -ne (Get-FileHash -LiteralPath $exe.FullName).Hash){throw "A cópia em $copy ficou diferente."}
Write-Output ("Cisnel $want pronto em $copy, em {0:N0} min." -f ((Get-Date)-$began).TotalMinutes)
if(!$NaoAbrir){Start-Process $copy}
