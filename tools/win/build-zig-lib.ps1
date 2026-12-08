# Builds a Zig library as <Name>.dll and the static archive <Name>.lib into $OutDir, with zig on PATH or zig in WSL.
param(
    [Parameter(Mandatory = $true)][string]$Name,
    [Parameter(Mandatory = $true)][string]$Source,
    [Parameter(Mandatory = $true)][string]$OutDir
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$outDll = Join-Path $OutDir "$Name.dll"
$outLib = Join-Path $OutDir "$Name.lib"
$sourceTime = (Get-Item $Source).LastWriteTimeUtc
if ((Test-Path $outDll) -and (Test-Path $outLib) -and ((Get-Item $outDll).LastWriteTimeUtc -ge $sourceTime) -and ((Get-Item $outLib).LastWriteTimeUtc -ge $sourceTime)) {
    exit 0
}

$common = @("-OReleaseSmall", "-fstrip", "-fno-stack-check", "-fno-emit-h")
$dllArgs = @("-target", "x86_64-windows-gnu", "-dynamic") + $common + @("-fno-emit-implib")
# The archive leaves out compiler-rt: the runtime it is linked with already has those symbols.
$libArgs = @("-target", "x86_64-windows-msvc", "-static", "-fno-compiler-rt") + $common

# Runs `zig build-lib $Source @$ZigArgs` and writes the result to $Dest.
function Invoke-Zig([string[]]$ZigArgs, [string]$Dest) {
    $tmp = Join-Path $OutDir ".$Name.$PID$([System.IO.Path]::GetExtension($Dest))"
    $zig = Get-Command zig -ErrorAction SilentlyContinue
    if ($zig) {
        & $zig.Source build-lib $Source @ZigArgs "-femit-bin=$tmp"
        if ($LASTEXITCODE -ne 0) { throw "zig build-lib failed for $Name" }
    } else {
        $wsl = Get-Command wsl.exe -ErrorAction SilentlyContinue
        if (-not $wsl) { throw "Neither zig nor wsl.exe found to build $Name.zig" }
        $srcAbs = ((Resolve-Path $Source).Path) -replace '\\', '/'
        $tmpAbs = ([System.IO.Path]::GetFullPath($tmp)) -replace '\\', '/'
        $srcWsl = [string]($null | & $wsl.Source --exec wslpath -a -u $srcAbs)
        if ($LASTEXITCODE -ne 0 -or -not $srcWsl) { throw "wslpath failed for $srcAbs" }
        $outWsl = [string]($null | & $wsl.Source --exec wslpath -a -u $tmpAbs)
        if ($LASTEXITCODE -ne 0 -or -not $outWsl) { throw "wslpath failed for $tmpAbs" }
        $srcWsl = $srcWsl.Trim()
        $outWsl = $outWsl.Trim()
        $flags = $ZigArgs -join " "
        $zigCmd = "set -e; export PATH=`$HOME/.zvm/bin:`$PATH; cd /tmp; out=/tmp/mote-$Name-`$`$.bin; zig build-lib '$srcWsl' $flags --cache-dir /tmp/mote-zig-cache --global-cache-dir /tmp/mote-zig-cache -femit-bin=`$out; cp -f `$out '$outWsl'; rm -f `$out"
        $null | & $wsl.Source --exec bash -lc $zigCmd
        if ($LASTEXITCODE -ne 0) { throw "wsl zig build-lib failed for $Name" }
    }
    Move-Item -Force -Path $tmp -Destination $Dest
}

Invoke-Zig $dllArgs $outDll
Invoke-Zig $libArgs $outLib
