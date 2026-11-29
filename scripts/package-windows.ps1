# Builds a portable Windows ZIP from this checkout.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$dist = Join-Path (Get-Location) 'dist'
$stage = Join-Path $dist 'stage-windows'
New-Item -ItemType Directory -Force -Path $dist | Out-Null
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Write-Host 'Building Carbon for Windows...'
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Copy-Item (Join-Path (Get-Location) 'target\release\carbon.exe') $stage
Copy-Item (Join-Path (Get-Location) 'README.md') $stage

$zip = Join-Path $dist 'carbon-windows-x86_64.zip'
Remove-Item -Force $zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -Force
Remove-Item -Recurse -Force $stage

Write-Host "Windows download is in $dist"
Get-Item $zip | Select-Object FullName, Length
