#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_SRC="${SCRIPT_DIR}/Beacon.app"
DEST_APP="/Applications/Beacon.app"

if [[ ! -d "$APP_SRC" ]]; then
  echo "Error: Beacon.app not found next to install.sh" >&2
  exit 1
fi

echo "==> Installing Beacon to ${DEST_APP}..."
rm -rf "$DEST_APP"
cp -R "$APP_SRC" "$DEST_APP"
xattr -dr com.apple.quarantine "$DEST_APP" 2>/dev/null || true

if [[ -w "/usr/local/bin" ]]; then
  ln -sf "${DEST_APP}/Contents/MacOS/beacon" /usr/local/bin/beacon
  echo "    Linked CLI command: /usr/local/bin/beacon"
fi

echo "Installed Beacon successfully!"
echo "Launch from Applications or Spotlight, or run: open -a Beacon"
