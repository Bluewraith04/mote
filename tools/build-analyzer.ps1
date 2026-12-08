# Builds `mote-analyzer` into `tools\mote-lsp\lib\x86_64-windows\mote_analyzer.dll`.
$ErrorActionPreference = "Stop"
$root = (Resolve-Path "$PSScriptRoot\..").Path
$out = Join-Path $root "tools\mote-lsp\lib\x86_64-windows"
New-Item -ItemType Directory -Force -Path $out | Out-Null

& cargo build --release --manifest-path (Join-Path $root "Cargo.toml") -p mote-analyzer
if ($LASTEXITCODE -ne 0) { throw "cargo build failed for mote-analyzer" }

$dllSrc = Join-Path $root "target\release\mote_analyzer.dll"
if (-not (Test-Path $dllSrc)) {
    throw "mote_analyzer: build wrote no $dllSrc"
}

$tmpDll = Join-Path $out ".mote_analyzer.dll.$PID"
$destDll = Join-Path $out "mote_analyzer.dll"
Copy-Item -Force -Path $dllSrc -Destination $tmpDll
Move-Item -Force -Path $tmpDll -Destination $destDll
Write-Output "built $destDll"
