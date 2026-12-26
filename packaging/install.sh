#!/bin/sh
# Puts Headwater into the application menu of this user. Run it again to update.
set -e
cd "$(dirname "$0")"
# On a system that is too old this tells why and ends here, not later without a word.
./headwater --help > /dev/null
install -D headwater "$HOME/.local/bin/headwater"
install -Dm644 icon.svg "$HOME/.local/share/icons/hicolor/scalable/apps/headwater.svg"
mkdir -p "$HOME/.local/share/applications"
sed "s#^Exec=.*#Exec=$HOME/.local/bin/headwater#" headwater.desktop > "$HOME/.local/share/applications/headwater.desktop"
echo "Headwater $(cat version.txt) is installed. It is in the application menu, among the games."
