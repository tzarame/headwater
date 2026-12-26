#!/bin/bash
# Builds the packages for Linux and Windows from the committed state. Usage: packaging/build.sh FOLDER
# Tools it needs: docs/build.md. The .deb wants the glibc of this machine or a newer one.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -z "$(git status --short)" ] || { echo "there are changes that are not committed" >&2; exit 1; }
mkdir -p "$1"
out=$(realpath "$1")
number=$(cargo pkgid -p headwater | sed 's/.*[#@]//')
version=$number~git$(git log -1 --format=%cd --date=format:%Y%m%d.%H%M).$(git log -1 --format=%h)
export HEADWATER_VERSION=$version # for the log
linux=x86_64-unknown-linux-gnu
windows=x86_64-pc-windows-gnu
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT

cargo build --locked --release -p headwater
# cargo-zigbuild has to find this before it starts: then it leaves the settings of SDL alone.
export CMAKE_TOOLCHAIN_FILE_x86_64_pc_windows_gnu=$PWD/crates/platform/sdl-windows.cmake
cargo zigbuild --locked --release -p headwater --target $windows

common() { # FOLDER TARGET
    mkdir -p "$1"
    install -m644 LICENSE-MIT LICENSE-APACHE packaging/README.txt "$1"
    packaging/licences.py "$2" > "$1/THIRD-PARTY.txt"
    install -m644 "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$1/RUST-LIBRARY.html"
    echo "$version" > "$1/version.txt"
}

common "$work/linux/headwater" $linux
install target/release/headwater packaging/install.sh "$work/linux/headwater"
install -m644 assets/icon.svg assets/headwater.desktop "$work/linux/headwater"
tar -C "$work/linux" --owner=0 --group=0 -czf "$out/headwater-linux.tar.gz" headwater

common "$work/windows/Headwater" $windows
install target/$windows/release/headwater.exe "$work/windows/Headwater"
# Notepad of older Windows shows a text without these line ends as one line.
sed -i 's/$/\r/' "$work"/windows/Headwater/{README,THIRD-PARTY,version}.txt
rm -f "$out/headwater-windows.zip"
(cd "$work/windows" && python3 -m zipfile -c "$out/headwater-windows.zip" Headwater)

deb=$work/deb
common "$deb/usr/share/doc/headwater" $linux
install -D target/release/headwater "$deb/usr/bin/headwater"
install -Dm644 assets/icon.svg "$deb/usr/share/icons/hicolor/scalable/apps/headwater.svg"
install -Dm644 assets/headwater.desktop "$deb/usr/share/applications/headwater.desktop"
mkdir "$deb/DEBIAN"
glibc=$(objdump -T target/release/headwater | grep -oP 'GLIBC_\K[0-9.]+' | sort -Vu | tail -1)
cat > "$deb/DEBIAN/control" <<C
Package: headwater
Version: $version
Architecture: amd64
Maintainer: Headwater
Section: games
Priority: optional
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= $glibc), libgcc-s1, libvulkan1
Recommends: mesa-vulkan-drivers | vulkan-icd, zenity | kdialog, libpulse0, libx11-6, libx11-xcb1, libxcursor1, libxext6, libxfixes3, libxi6, libxrandr2, libwayland-client0, libwayland-cursor0, libwayland-egl1, libxkbcommon0, libdecor-0-0, libudev1, libasound2t64 | libasound2
Description: open engine that plays Half-Life 2 from your own copy
 The files of the game are not included: install Half-Life 2 through Steam.
C
rm -f "$out"/headwater_*_amd64.deb
dpkg-deb --root-owner-group -Zxz --build "$deb" "$out/headwater_${version}_amd64.deb"

echo "$version"
