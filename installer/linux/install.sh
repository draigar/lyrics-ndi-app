#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [[ "${1:-}" == "--system" ]]; then
  BIN_DIR="/usr/local/bin"
  ICON_DIR="/usr/local/share/icons/hicolor/512x512/apps"
  APP_DIR="/usr/local/share/applications"
else
  BIN_DIR="${HOME}/.local/bin"
  ICON_DIR="${HOME}/.local/share/icons/hicolor/512x512/apps"
  APP_DIR="${HOME}/.local/share/applications"
fi

if [[ ! -f "${SCRIPT_DIR}/lyrics-ndi" ]]; then
  echo "Error: lyrics-ndi binary not found next to install.sh" >&2
  exit 1
fi

mkdir -p "$BIN_DIR" "$ICON_DIR" "$APP_DIR"
install -m 755 "${SCRIPT_DIR}/lyrics-ndi" "${BIN_DIR}/lyrics-ndi"

if [[ -f "${SCRIPT_DIR}/icon.png" ]]; then
  install -m 644 "${SCRIPT_DIR}/icon.png" "${ICON_DIR}/lyrics-ndi.png"
fi

sed "s|^Exec=.*|Exec=${BIN_DIR}/lyrics-ndi|" "${SCRIPT_DIR}/lyrics-ndi.desktop" > "${APP_DIR}/lyrics-ndi.desktop"
chmod 644 "${APP_DIR}/lyrics-ndi.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$(dirname "$(dirname "$(dirname "$ICON_DIR")")")" >/dev/null 2>&1 || true
fi

echo "Installed Lyrics NDI:"
echo "  Binary:  ${BIN_DIR}/lyrics-ndi"
echo "  Desktop: ${APP_DIR}/lyrics-ndi.desktop"
echo "  Icon:    ${ICON_DIR}/lyrics-ndi.png"
