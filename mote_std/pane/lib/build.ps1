# Builds pane.dll and the static pane.lib into $env:MOTE_LIB_OUT using MSVC cl.exe, link.exe, lib.exe, and CMake (SDL3 + SDL3_ttf with its vendored FreeType).
$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$outDir = $env:MOTE_LIB_OUT
if (-not $outDir) { throw "MOTE_LIB_OUT is not set" }
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$outDll = Join-Path $outDir "pane.dll"
$outLib = Join-Path $outDir "pane.lib"
$sourcesToCheck = @(
    "$here\pane_fonts.c", "$here\pane_fonts.h", "$here\pane_layout.c",
    "$here\pane_win32.c", "$here\pane_win32.h", "$here\pane_window.c", "$here\build.ps1"
)
if ((Test-Path $outDll) -and (Test-Path $outLib)) {
    $outTime = (Get-Item $outDll).LastWriteTimeUtc
    $newer = $sourcesToCheck | Where-Object { (Get-Item $_).LastWriteTimeUtc -gt $outTime }
    if (-not $newer) { exit 0 }
}

if (-not (Get-Command cl.exe -ErrorAction SilentlyContinue)) {
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (-not (Test-Path $vswhere)) { throw "cl.exe not in PATH and vswhere.exe not found" }
    $vsPath = (& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1).Trim()
    if (-not $vsPath) { throw "Visual Studio C++ Build Tools installation not found" }
    $vcvars = Join-Path $vsPath "VC\Auxiliary\Build\vcvars64.bat"
    if (-not (Test-Path $vcvars)) { throw "vcvars64.bat not found at $vcvars" }
    $envLines = cmd /c "`"$vcvars`" >nul 2>&1 && set"
    foreach ($line in $envLines) {
        if ($line -match '^([^=]+)=(.*)$') {
            [Environment]::SetEnvironmentVariable($matches[1], $matches[2], "Process")
        }
    }
}

if (-not (Get-Command cmake.exe -ErrorAction SilentlyContinue)) {
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $vsPath = (& $vswhere -latest -products * -property installationPath | Select-Object -First 1).Trim()
        if ($vsPath) {
            $vsCmake = Join-Path $vsPath "Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin"
            if (Test-Path (Join-Path $vsCmake "cmake.exe")) {
                $env:PATH = "$vsCmake;$env:PATH"
            }
        }
    }
}

$sdlBuild = Join-Path $outDir ".sdl3-build"
$sdl3Build = Join-Path $sdlBuild "sdl3"
$sdl3Lib = Join-Path $sdl3Build "Release\SDL3-static.lib"
$sdl3TtfBuild = Join-Path $sdlBuild "sdl3_ttf"
$sdl3TtfLib = Join-Path $sdl3TtfBuild "Release\SDL3_ttf-static.lib"
if ((-not (Test-Path $sdl3Lib) -or -not (Test-Path $sdl3TtfLib)) -and -not (Get-Command cmake.exe -ErrorAction SilentlyContinue)) {
    throw "cmake.exe is required in PATH to build SDL3 and SDL3_ttf"
}
if (-not (Test-Path $sdl3Lib)) {
    & cmake.exe -S "$here\vendor\sdl3" -B $sdl3Build `
        -DCMAKE_BUILD_TYPE=Release `
        -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreadedDLL `
        -DSDL_SHARED=OFF -DSDL_STATIC=ON `
        -DSDL_TEST_LIBRARY=OFF -DSDL_TESTS=OFF -DSDL_EXAMPLES=OFF `
        -DSDL_AUDIO=OFF -DSDL_JOYSTICK=OFF -DSDL_HAPTIC=OFF `
        -DSDL_HIDAPI=OFF -DSDL_POWER=OFF -DSDL_SENSOR=OFF `
        -DSDL_CAMERA=OFF -DSDL_TRAY=OFF
    if ($LASTEXITCODE -ne 0) { throw "cmake configure SDL3 failed" }
    & cmake.exe --build $sdl3Build --config Release --target SDL3-static
    if ($LASTEXITCODE -ne 0) { throw "cmake build SDL3-static failed" }
}

if (-not (Test-Path $sdl3TtfLib)) {
    $freetypeCmake = Join-Path $here "vendor\sdl3_ttf\external\freetype\CMakeLists.txt"
    if (-not (Test-Path $freetypeCmake)) { throw "the vendored FreeType is missing: $freetypeCmake" }
    & cmake.exe -S "$here\vendor\sdl3_ttf" -B $sdl3TtfBuild `
        -DCMAKE_BUILD_TYPE=Release `
        -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreadedDLL `
        -DBUILD_SHARED_LIBS=OFF `
        -DSDLTTF_SAMPLES=OFF -DSDLTTF_INSTALL=OFF `
        -DSDLTTF_VENDORED=ON -DSDLTTF_HARFBUZZ=OFF -DSDLTTF_PLUTOSVG=OFF `
        -DSDL3_DIR="$sdl3Build"
    if ($LASTEXITCODE -ne 0) { throw "cmake configure SDL3_ttf failed" }
    & cmake.exe --build $sdl3TtfBuild --config Release --target SDL3_ttf-static
    if ($LASTEXITCODE -ne 0) { throw "cmake build SDL3_ttf-static failed" }
}

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("mote-pane-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $work | Out-Null

try {
    # Generate C byte arrays for the 4 embedded TTF fonts (MSVC lacks GNU .incbin).
    $fontMap = @(
        @{ Symbol = "font_sans"; File = "$here\vendor\font\DejaVuSans.ttf" },
        @{ Symbol = "font_bold"; File = "$here\vendor\font\DejaVuSans-Bold.ttf" },
        @{ Symbol = "font_serif"; File = "$here\vendor\font\DejaVuSerif.ttf" },
        @{ Symbol = "font_mono"; File = "$here\vendor\font\DejaVuSansMono.ttf" }
    )
    $fontC = Join-Path $work "pane_fonts_win.c"
    $sw = [System.IO.StreamWriter]::new($fontC, $false, [System.Text.Encoding]::ASCII)
    try {
        foreach ($entry in $fontMap) {
            $bytes = [System.IO.File]::ReadAllBytes($entry.File)
            $sw.WriteLine("const unsigned int $($entry.Symbol)_size = $($bytes.Length);")
            $sw.WriteLine("const unsigned char $($entry.Symbol)_data[] = {")
            $sb = [System.Text.StringBuilder]::new(8192)
            for ($i = 0; $i -lt $bytes.Length; $i++) {
                $null = $sb.Append($bytes[$i].ToString())
                if ($i + 1 -lt $bytes.Length) { $null = $sb.Append(",") }
                if (($i % 24) -eq 23) {
                    $sw.WriteLine($sb.ToString())
                    $null = $sb.Clear()
                }
            }
            if ($sb.Length -gt 0) { $sw.WriteLine($sb.ToString()) }
            $sw.WriteLine("};")
        }
    } finally {
        $sw.Dispose()
    }

    $objs = [System.Collections.Generic.List[string]]::new()
    $incSdl = Join-Path $here "vendor\sdl3\include"
    $incTtf = Join-Path $here "vendor\sdl3_ttf\include"

    function Compile-Obj([string]$src, [string[]]$extraFlags) {
        $obj = Join-Path $work ([System.IO.Path]::GetFileNameWithoutExtension($src) + ".obj")
        $args = @("/nologo", "/c", "/O2", "/MD", "/TC", "/std:c11", "/I$here", "/I$incSdl", "/I$incTtf", "/Fo$obj") + $extraFlags + @($src)
        & cl.exe @args
        if ($LASTEXITCODE -ne 0) { throw "cl.exe failed compiling $src" }
        $objs.Add($obj)
    }

    Compile-Obj $fontC @("/W0")
    foreach ($f in @("pane_fonts.c", "pane_layout.c", "pane_win32.c", "pane_window.c")) {
        Compile-Obj (Join-Path $here $f) @("/W2", "/D_CRT_SECURE_NO_WARNINGS")
    }

    # The vendored SDL3_ttf archive already holds FreeType.
    $extraLibs = @($sdl3TtfLib, $sdl3Lib)

    $tmpDll = Join-Path $outDir ".pane.dll.$PID"
    $tmpLib = Join-Path $work "pane.lib"
    $linkArgs = @("/NOLOGO", "/DLL", "/OUT:$tmpDll", "/IMPLIB:$tmpLib") + $objs.ToArray() + $extraLibs + @(
        "user32.lib", "gdi32.lib", "winmm.lib", "imm32.lib", "ole32.lib", "oleaut32.lib",
        "version.lib", "uuid.lib", "advapi32.lib", "setupapi.lib", "shell32.lib", "comdlg32.lib"
    )
    & link.exe @linkArgs
    if ($LASTEXITCODE -ne 0) { throw "link.exe failed linking pane.dll" }
    Move-Item -Force -Path $tmpDll -Destination $outDll

    # One archive with pane, SDL3, SDL3_ttf and FreeType, which `mote build` links in place of the DLL.
    $tmpStatic = Join-Path $outDir ".pane.lib.$PID"
    & lib.exe /NOLOGO "/OUT:$tmpStatic" @($objs.ToArray() + $extraLibs)
    if ($LASTEXITCODE -ne 0) { throw "lib.exe failed archiving pane.lib" }
    Move-Item -Force -Path $tmpStatic -Destination $outLib
} finally {
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $work
}
