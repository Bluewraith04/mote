# Installs `mote` with `cargo install`, builds the std natives, and copies `mote_std\`, the docs site and `mote-lsp` into $env:MOTE_HOME (default ~\.mote).
# Usage: .\install.ps1 [-SkipNatives] [-SkipDocs] [-SkipLsp]
# Set CARGO_NET_OFFLINE=true to build without the network.
param(
    [switch]$SkipNatives,
    [switch]$SkipDocs,
    [switch]$SkipLsp,
    [switch]$CompileStd # The natives are built by default.
)
$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$moteHome = if ($env:MOTE_HOME) { $env:MOTE_HOME } else { Join-Path $env:USERPROFILE ".mote" }

# Copies directory $From to $To with robocopy, leaving out the named directories.
function Copy-Tree($From, $To, [string[]]$Skip = @()) {
    $exclude = if ($Skip.Count -gt 0) { @("/XD") + $Skip } else { @() }
    & robocopy $From $To /E /XJ /R:2 /W:1 /MT:8 @exclude /NFL /NDL /NJH /NJS /NC /NS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy failed with exit code $LASTEXITCODE" }
    $global:LASTEXITCODE = 0
}

# Replaces directory $To with directory $From.
function Swap-In($From, $To) {
    if (Test-Path $To) { Remove-Item -Recurse -Force $To }
    Move-Item -Force $From $To
}

if (-not $SkipNatives) {
    & "$root\tools\build-std-libs.ps1" --core (Join-Path $root "mote_std")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

& cargo install --path (Join-Path $root "mote") --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$cargoRoot = if ($env:CARGO_INSTALL_ROOT) { $env:CARGO_INSTALL_ROOT } elseif ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$cargoBin = Join-Path $cargoRoot "bin\mote.exe"
$moteCmd = Get-Command mote -ErrorAction SilentlyContinue
$moteExe = if (Test-Path $cargoBin) { $cargoBin } elseif ($moteCmd) { $moteCmd.Source } else { throw "mote.exe not found after cargo install" }

New-Item -ItemType Directory -Force -Path $moteHome | Out-Null
$dest = Join-Path $moteHome "mote_std"
$stage = Join-Path $moteHome ".mote_std.$PID"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
Copy-Tree (Join-Path $root "mote_std") $stage @("target", "vendor", ".sdl3-build")
Swap-In $stage $dest
Write-Output "installed mote_std -> $dest"

if (-not $SkipDocs) {
    $docsDest = Join-Path $moteHome "docs"
    $docsStage = Join-Path $moteHome ".docs.$PID"
    if (Test-Path $docsStage) { Remove-Item -Recurse -Force $docsStage }
    $prebuilt = Join-Path $root "target\docs-site"
    $built = $false
    if (Get-Command mdbook -ErrorAction SilentlyContinue) {
        & mdbook build (Join-Path $root "docs") --dest-dir $docsStage 2>&1 | Out-Null
        $built = ($LASTEXITCODE -eq 0)
        $global:LASTEXITCODE = 0
    }
    if (-not $built -and (Test-Path (Join-Path $prebuilt "index.html"))) {
        if (Test-Path $docsStage) { Remove-Item -Recurse -Force $docsStage }
        Copy-Tree $prebuilt $docsStage
        $built = $true
    }
    if ($built) {
        $strayBook = Join-Path $docsStage "book.toml"
        if (Test-Path $strayBook) { Remove-Item -Force $strayBook }
        Swap-In $docsStage $docsDest
        Write-Output "installed docs -> $docsDest"
    } else {
        if (Test-Path $docsStage) { Remove-Item -Recurse -Force $docsStage }
        Write-Warning "skipped docs: install mdbook (cargo install mdbook) and run again"
    }
}

# Copies the built language server (and any DLLs beside it) into $BinDir.
function Install-Lsp($BinDir, $Exe, $LibDir) {
    New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
    $tmp = Join-Path $BinDir ".mote-lsp.$PID.exe"
    Copy-Item -Force -Path $Exe -Destination $tmp
    Move-Item -Force -Path $tmp -Destination (Join-Path $BinDir "mote-lsp.exe")
    if (Test-Path (Join-Path $LibDir "*.dll")) {
        $binLib = Join-Path $BinDir "lib"
        New-Item -ItemType Directory -Force -Path $binLib | Out-Null
        Copy-Item -Force -Path (Join-Path $LibDir "*.dll") -Destination $binLib
    }
    Write-Output "installed mote-lsp -> $(Join-Path $BinDir 'mote-lsp.exe')"
}

$lspDir = Join-Path $root "tools\mote-lsp"
if (-not $SkipLsp -and (Test-Path (Join-Path $lspDir "mote.toml"))) {
    $ok = $true
    & (Join-Path $root "tools\build-analyzer.ps1")
    if ($LASTEXITCODE -ne 0) { $ok = $false }
    if ($ok) {
        Push-Location $lspDir
        try {
            & $moteExe build --core $dest
            if ($LASTEXITCODE -ne 0) { $ok = $false }
        } finally {
            Pop-Location
        }
    }
    $global:LASTEXITCODE = 0
    $lspExe = Join-Path $lspDir "target\mote_lsp.exe"
    $lspLibDir = Join-Path $lspDir "target\lib"
    if ($ok -and (Test-Path $lspExe)) {
        $binDir = Join-Path $moteHome "bin"
        Install-Lsp $binDir $lspExe $lspLibDir
        $cargoBinDir = Split-Path $cargoBin -Parent
        if ((Test-Path $cargoBinDir) -and ($cargoBinDir -ne $binDir)) {
            Install-Lsp $cargoBinDir $lspExe $lspLibDir
        }
    } else {
        Write-Warning "skipped mote-lsp: its build failed"
    }
}
