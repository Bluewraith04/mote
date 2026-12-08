#!/usr/bin/env bash
# Builds libpane.so and libpane.a into $MOTE_LIB_OUT from the C sources here, vendored clay, SDL3, SDL3_ttf, and FreeType; the archive needs no system font library.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
exec 9>"$MOTE_LIB_OUT/.build.lock"
flock 9
if [ -f "$MOTE_LIB_OUT/libpane.so" ] && [ -f "$MOTE_LIB_OUT/libpane.a" ] && [ -z "$(find "$here" -path "$MOTE_LIB_OUT" -prune -o -type f -newer "$MOTE_LIB_OUT/libpane.a" -print -quit)" ]; then exit 0; fi

sdl_build="$MOTE_LIB_OUT/.sdl3-build"
if [ ! -f "$sdl_build/sdl3/libSDL3.a" ]; then
    cmake -S "$here/vendor/sdl3" -B "$sdl_build/sdl3" -GNinja \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
        -DSDL_SHARED=OFF -DSDL_STATIC=ON \
        -DSDL_TEST_LIBRARY=OFF -DSDL_TESTS=OFF -DSDL_EXAMPLES=OFF \
        -DSDL_AUDIO=OFF -DSDL_JOYSTICK=OFF -DSDL_HAPTIC=OFF \
        -DSDL_HIDAPI=OFF -DSDL_POWER=OFF -DSDL_SENSOR=OFF \
        -DSDL_CAMERA=OFF -DSDL_TRAY=OFF -DSDL_X11_XSCRNSAVER=OFF >/dev/null
    cmake --build "$sdl_build/sdl3" --target SDL3-static >/dev/null
fi
# A vendored SDL3_ttf archive holds FreeType's objects itself.
if [ ! -f "$sdl_build/sdl3_ttf/libSDL3_ttf.a" ] || ! grep -qx 'SDLTTF_VENDORED:BOOL=ON' "$sdl_build/sdl3_ttf/CMakeCache.txt"; then
    rm -rf "$sdl_build/sdl3_ttf"
    cmake -S "$here/vendor/sdl3_ttf" -B "$sdl_build/sdl3_ttf" -GNinja \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
        -DBUILD_SHARED_LIBS=OFF \
        -DSDLTTF_SAMPLES=OFF -DSDLTTF_INSTALL=OFF -DSDLTTF_VENDORED=ON \
        -DSDLTTF_HARFBUZZ=OFF -DSDLTTF_PLUTOSVG=OFF \
        -DSDL3_DIR="$sdl_build/sdl3" >/dev/null
    cmake --build "$sdl_build/sdl3_ttf" --target SDL3_ttf-static >/dev/null
fi

cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT

cflags=(-std=gnu11 -O2 -fPIC -fvisibility=hidden -I "$here" -I "$here/vendor/sdl3/include" -I "$here/vendor/sdl3_ttf/include")
font_defs=(
    "-DPANE_FONT_SANS_PATH=\"$here/vendor/font/DejaVuSans.ttf\""
    "-DPANE_FONT_BOLD_PATH=\"$here/vendor/font/DejaVuSans-Bold.ttf\""
    "-DPANE_FONT_SERIF_PATH=\"$here/vendor/font/DejaVuSerif.ttf\""
    "-DPANE_FONT_MONO_PATH=\"$here/vendor/font/DejaVuSansMono.ttf\""
)

cc "${cflags[@]}" "${font_defs[@]}" -c "$here/pane_fonts.c" -o "$cache/pane_fonts.o"
cc "${cflags[@]}" -c "$here/pane_layout.c" -o "$cache/pane_layout.o"
cc "${cflags[@]}" -c "$here/pane_window.c" -o "$cache/pane_window.o"

objs=("$cache/pane_fonts.o" "$cache/pane_layout.o" "$cache/pane_window.o")
vendored=("$sdl_build/sdl3_ttf/libSDL3_ttf.a" "$sdl_build/sdl3/libSDL3.a")

cc -shared "${objs[@]}" "${vendored[@]}" -lm -ldl -lpthread -o "$cache/libpane.so"

# Localize non-pane symbols in the static archive so SDL3, FreeType and Clay cannot clash with the host program.
ld -r --whole-archive "${objs[@]}" "${vendored[@]}" -o "$cache/pane.o"
objcopy -w --keep-global-symbol='pane_*' --keep-global-symbol='mote_init_pane' --localize-symbol=mote_init "$cache/pane.o"
ar rcs "$cache/archive.a" "$cache/pane.o"

cp "$cache/libpane.so" "$MOTE_LIB_OUT/.libpane.so.$$"
mv -f "$MOTE_LIB_OUT/.libpane.so.$$" "$MOTE_LIB_OUT/libpane.so"
cp "$cache/archive.a" "$MOTE_LIB_OUT/.libpane.a.$$"
mv -f "$MOTE_LIB_OUT/.libpane.a.$$" "$MOTE_LIB_OUT/libpane.a"
