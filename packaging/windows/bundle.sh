#!/bin/sh
# Builds a portable Windows folder dist/Graphit (program plus GTK runtime), zips it and,
# if Inno Setup is installed, builds the installer dist/Graphit-Setup-<version>.exe.
# Run inside an MSYS2 UCRT64 shell with these packages installed:
#   pacman -S mingw-w64-ucrt-x86_64-{gtk4,libadwaita,poppler,rust,pkgconf,gcc,adwaita-icon-theme,glib-networking} zip
# Inno Setup 6 (jrsoftware.org, or: winget install JRSoftware.InnoSetup) is found in its
# default folders or through the ISCC variable.
set -e
cd "$(dirname "$0")/../.."
PREFIX=/ucrt64
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# No local paths inside the program, like the .deb build. rustc sees Windows paths
# (C:\Users\<name>\.cargo\…), so remap those; the last matching prefix wins. The encoded
# form separates flags with \037 and keeps paths with spaces intact.
export CARGO_TARGET_DIR="$PWD/target/package"
PROFILE=$(cygpath -w "$(cygpath -F 40)")
CARGO_DIR=$(cygpath -w "${CARGO_HOME:-$(cygpath -F 40)/.cargo}")
SEP=$(printf '\037')
unset RUSTFLAGS
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$PROFILE=/build$SEP--remap-path-prefix=$CARGO_DIR\\registry\\src=/cargo$SEP--remap-path-prefix=$(cygpath -w "$PWD")=/graphit"
cargo build --release
OUT=dist/Graphit
rm -rf dist
mkdir -p "$OUT/bin" "$OUT/lib" "$OUT/share/glib-2.0/schemas" "$OUT/share/icons" "$OUT/share/graphit"
cp target/package/release/graphit.exe "$OUT/bin/"
strip "$OUT/bin/graphit.exe"
# Image loaders, then every DLL that the program and the loaders pull in from MSYS2
cp -r "$PREFIX/lib/gdk-pixbuf-2.0" "$OUT/lib/"
# TLS for the update check (GIO finds its modules in lib/gio/modules next to bin)
mkdir -p "$OUT/lib/gio/modules"
cp "$PREFIX/lib/gio/modules/libgiognutls.dll" "$OUT/lib/gio/modules/"
deps() {
    ldd "$@" | awk -v p="$PREFIX/" 'index($3, p) == 1 { print $3 }' | sort -u
}
for dll in $(deps "$OUT/bin/graphit.exe" "$OUT"/lib/gdk-pixbuf-2.0/2.10.0/loaders/*.dll "$OUT"/lib/gio/modules/*.dll); do
    cp -n "$dll" "$OUT/bin/"
done
# Settings schemas, icons, fonts configuration and GTK's own translations
cp "$PREFIX"/share/glib-2.0/schemas/*.xml "$OUT/share/glib-2.0/schemas/"
glib-compile-schemas "$OUT/share/glib-2.0/schemas"
cp -r "$PREFIX/share/icons/Adwaita" "$PREFIX/share/icons/hicolor" "$OUT/share/icons/"
mkdir -p "$OUT/share/icons/hicolor/scalable/apps"
cp data/io.github.graphit.svg "$OUT/share/icons/hicolor/scalable/apps/"
[ -d "$PREFIX/etc/fonts" ] && mkdir -p "$OUT/etc" && cp -r "$PREFIX/etc/fonts" "$OUT/etc/"
[ -d "$PREFIX/share/poppler" ] && cp -r "$PREFIX/share/poppler" "$OUT/share/"
for lang in de; do
    for domain in gtk40 libadwaita glib20; do
        mo="$PREFIX/share/locale/$lang/LC_MESSAGES/$domain.mo"
        [ -f "$mo" ] && install -D -m644 "$mo" "$OUT/share/locale/$lang/LC_MESSAGES/$domain.mo"
    done
done
cp tools/install-voice.ps1 "$OUT/share/graphit/"
cp LICENSE "$OUT/LICENSE.txt"
(cd dist && zip -qr "graphit-$VERSION-windows-x64.zip" Graphit)
echo "Done: dist/graphit-$VERSION-windows-x64.zip"
# Installer: per user, Start menu entry, .xopp association, uninstaller
for c in "${ISCC:-}" "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" "$(cygpath -F 28)/Programs/Inno Setup 6/ISCC.exe"; do
    if [ -n "$c" ] && [ -f "$c" ]; then
        "$c" //Q "//DAppVersion=$VERSION" packaging/windows/graphit.iss
        echo "Done: dist/Graphit-Setup-$VERSION.exe"
        exit 0
    fi
done
echo "Inno Setup not found, skipped the installer"
