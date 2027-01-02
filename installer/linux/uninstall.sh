#!/usr/bin/env bash
set -euo pipefail

if [[ "${1:-}" == "--system" ]]; then
  rm -f /usr/local/bin/beacon /usr/local/share/applications/beacon.desktop /usr/local/share/icons/hicolor/512x512/apps/beacon.png
else
  rm -f "${HOME}/.local/bin/beacon" "${HOME}/.local/share/applications/beacon.desktop" "${HOME}/.local/share/icons/hicolor/512x512/apps/beacon.png"
fi
echo "Beacon uninstalled."
