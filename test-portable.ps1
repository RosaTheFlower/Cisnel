# SPDX-License-Identifier: GPL-3.0-or-later
param([string]$Exe="$PSScriptRoot/target/RustCut.exe")
$ErrorActionPreference='Stop'
$folder=Join-Path $PSScriptRoot ("target/qa-portatil-"+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $folder | Out-Null
$info=[Diagnostics.ProcessStartInfo]::new((Get-Item -LiteralPath $Exe).FullName,'--verificar-portatil')
$info.WorkingDirectory=$folder
$info.UseShellExecute=$false
$info.CreateNoWindow=$true
$info.WindowStyle='Hidden'
$info.EnvironmentVariables['PATH']="$env:SystemRoot/System32;$env:SystemRoot"
foreach($key in 'LOCALAPPDATA','APPDATA','TEMP','TMP','USERPROFILE'){$info.EnvironmentVariables[$key]=$folder}
foreach($key in 'PYTHONHOME','PYTHONPATH'){$info.EnvironmentVariables[$key]="$folder/inexistente"}
$job=[Diagnostics.Process]::Start($info)
$job.WaitForExit()
$report=Get-Content -LiteralPath "$folder/RustCut-$($job.Id).log" -Raw
if($job.ExitCode -or $report -ne 'OK'){throw $report}
if(Get-ChildItem -LiteralPath $folder -Directory -Filter 'RustCut-*'){throw 'Pasta temporária não removida'}
Write-Output "Autoteste offline $report"
Get-FileHash -LiteralPath $Exe