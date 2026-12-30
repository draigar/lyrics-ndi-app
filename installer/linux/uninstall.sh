#!/usr/bin/env bash
set -euo pipefail

if [[ "${1:-}" == "--system" ]]; then
  BIN_PATH="/usr/local/bin/lyrics-ndi"
  ICON_PATH="/usr/local/share/icons/hicolor/512x512/apps/lyrics-ndi.png"
  DESKTOP_PATH="/usr/local/share/applications/lyrics-ndi.desktop"
  APP_DIR="/usr/local/share/applications"
else
  BIN_PATH="${HOME}/.local/bin/lyrics-ndi"
  ICON_PATH="${HOME}/.local/share/icons/hicolor/512x512/apps/lyrics-ndi.png"
  DESKTOP_PATH="${HOME}/.local/share/applications/lyrics-ndi.desktop"
  APP_DIR="${HOME}/.local/share/applications"
fi

rm -f "$BIN_PATH" "$ICON_PATH" "$DESKTOP_PATH"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

echo "Uninstalled Lyrics NDI."
