#!/usr/bin/env bash
set -euo pipefail

DEST_APP="/Applications/Beacon.app"
if [[ -d "$DEST_APP" ]]; then
  rm -rf "$DEST_APP"
  echo "Removed ${DEST_APP}"
fi

if [[ -L "/usr/local/bin/beacon" ]]; then
  rm -f /usr/local/bin/beacon
  echo "Removed /usr/local/bin/beacon"
fi

echo "Beacon uninstalled. Local data remains in ~/Library/Application Support/beacon (delete manually if desired)."
