#!/usr/bin/env bash
# Adds Mote to your app menu. Run from the unpacked Mote folder: ./install.sh
# Remove it again with: ./install.sh --uninstall
set -euo pipefail
DIR="$(cd "$(dirname "$0")" && pwd)"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONS="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/128x128/apps"
if [ "${1:-}" = "--uninstall" ]; then
  rm -f "$APPS/mote.desktop" "$ICONS/mote.png"
  echo "Removed Mote from the app menu. Delete $DIR to remove the app."
  exit 0
fi
mkdir -p "$APPS" "$ICONS"
cp "$DIR/mote.png" "$ICONS/mote.png"
cat > "$APPS/mote.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Mote
Comment=Private AI that runs on your computer
Exec="$DIR/mote"
Path=$DIR
Icon=mote
Terminal=false
Categories=Utility;Office;Education;
StartupWMClass=mote
EOF
chmod +x "$APPS/mote.desktop" "$DIR/mote"
command -v update-desktop-database >/dev/null && update-desktop-database "$APPS" >/dev/null 2>&1 || true
echo "Mote is in your app menu. You can also run $DIR/mote"
