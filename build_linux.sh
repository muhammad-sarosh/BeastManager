#!/usr/bin/env bash
# Run in the workspace root with the Qt 6 Widgets and SVG development packages.
set -euo pipefail
version=$(sed -n "s/^APP_VERSION = '\(.*\)'/\1/p" version.py)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
echo "$(cat loader.sha256)  loader.zip" | sha256sum -c
cargo build --locked --release
work="$PWD/.build/linux"
mkdir -p "$work" dist
app=$(mktemp -d "$work/BeastManager.XXXXXX")
out="$PWD/dist/BeastManager-$version-Linux-x86_64.AppImage"
if ! test -f "$work/runtime"; then
    curl -fLsS https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64 -o "$work/runtime"
fi
echo "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46  $work/runtime" | sha256sum -c
cp "${CARGO_TARGET_DIR:-target}/release/BeastManager" loader.zip loader.sha256 README.md MODDING.md "$app/"
mkdir -p "$app/assets" "$app/lib" "$app/plugins"
cp assets/beastmanager.ico "$app/assets/"
cp assets/beastmanager.png "$app/beastmanager.png"
cp assets/beastmanager.png "$app/.DirIcon"
lib="${QT_LIB_DIR:-$(pkg-config --variable=libdir Qt6Core)}"
plugins="${QT_PLUGIN_DIR:-$(qtpaths6 --plugin-dir)}"
for module in Core Gui Widgets Svg DBus XcbQpa WaylandClient Network OpenGL; do
    if test -f "$lib/libQt6$module.so.6"; then cp -L "$lib/libQt6$module.so.6" "$app/lib/"; fi
done
for file in "$lib"/libicu{uc,i18n,data}.so.??; do
    if test -f "$file"; then cp -L "$file" "$app/lib/"; fi
done
for group in platforms imageformats iconengines platforminputcontexts xcbglintegrations wayland-*-client wayland-shell-integration; do
    for dir in "$plugins"/$group; do
        if test -d "$dir"; then cp -r "$dir" "$app/plugins/"; fi
    done
done
printf '[Paths]\nPlugins = plugins\nLibraries = lib\n' > "$app/qt.conf"
cat > "$app/AppRun" <<'RUN'
#!/bin/sh
export LD_LIBRARY_PATH="$APPDIR/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$APPDIR/BeastManager" "$@"
RUN
chmod +x "$app/AppRun"
cat > "$app/beastmanager.desktop" <<'DESKTOP'
[Desktop Entry]
Name=BeastManager
Exec=BeastManager
Type=Application
Icon=beastmanager
Categories=Game;Utility;
DESKTOP
LD_LIBRARY_PATH="$app/lib" ldd "$app/plugins/platforms/libqxcb.so" > "$work/deps.txt"
if grep 'not found' "$work/deps.txt"; then echo 'Install missing XCB dependencies' >&2; exit 1; fi
mksquashfs "$app" "$app.image" -noappend -all-root -no-progress -comp zstd
cat "$work/runtime" "$app.image" > "$out.tmp"
chmod +x "$out.tmp"
mv "$out.tmp" "$out"
(cd dist && sha256sum "$(basename "$out")" > "$(basename "$out").sha256")
