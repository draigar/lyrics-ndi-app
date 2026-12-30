#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

APP_NAME="lyrics-ndi"
VERSION="$(grep -m1 '^version' Cargo.toml | sed -E 's/version *= *"([^"]+)"/\1/')"
DIST_DIR="$SCRIPT_DIR/dist"

if ! command -v cargo >/dev/null 2>&1; then
  echo "Error: 'cargo' not found in PATH. Please install Rust via rustup first." >&2
  exit 1
fi

OS="$(uname -s)"
ARCH="$(uname -m)"

echo "==> Building $APP_NAME v$VERSION on $OS ($ARCH)"

case "$OS" in
  MINGW*|MSYS*|CYGWIN*)
    TARGET_DIST="$DIST_DIR/windows"
    mkdir -p "$TARGET_DIST"

    echo "==> Building Windows release .exe..."
    cargo build --release

    EXE_SRC="target/release/${APP_NAME}.exe"
    if [[ ! -f "$EXE_SRC" ]]; then
      echo "Error: Expected binary not found at $EXE_SRC" >&2
      exit 1
    fi
    cp "$EXE_SRC" "$TARGET_DIST/${APP_NAME}.exe"
    echo "    Copied $TARGET_DIST/${APP_NAME}.exe"

    echo "==> Building Windows .msi installer..."
    if ! cargo wix --version >/dev/null 2>&1; then
      echo "Error: 'cargo-wix' is not installed. Run: cargo install cargo-wix" >&2
      echo "       Also ensure WiX Toolset (v3.14+) is installed and on PATH." >&2
      exit 1
    fi

    if [[ ! -f "wix/main.wxs" ]]; then
      echo "==> Initializing WiX configuration (wix/main.wxs)..."
      cargo wix init
    fi

    cargo wix --nocapture

    MSI_FILES=(target/wix/*.msi)
    if [[ ! -e "${MSI_FILES[0]}" ]]; then
      echo "Error: No .msi file produced in target/wix/" >&2
      exit 1
    fi
    cp target/wix/*.msi "$TARGET_DIST/"
    echo "    Copied MSI to $TARGET_DIST/"
    ;;

  Darwin)
    TARGET_DIST="$DIST_DIR/macos"
    mkdir -p "$TARGET_DIST"

    echo "==> Building macOS release binary..."
    cargo build --release

    BIN_SRC="target/release/${APP_NAME}"
    cp "$BIN_SRC" "$TARGET_DIST/${APP_NAME}"

    # Create a minimal .app bundle for Finder launch
    APP_BUNDLE="$TARGET_DIST/Lyrics NDI.app"
    rm -rf "$APP_BUNDLE"
    mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"
    cp "$BIN_SRC" "$APP_BUNDLE/Contents/MacOS/${APP_NAME}"
    cat > "$APP_BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Lyrics NDI</string>
  <key>CFBundleDisplayName</key>
  <string>Lyrics NDI</string>
  <key>CFBundleIdentifier</key>
  <string>com.lyrics-ndi.app</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleExecutable</key>
  <string>${APP_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

    TAR_PATH="$TARGET_DIST/${APP_NAME}-${VERSION}-macos-${ARCH}.tar.gz"
    tar -czf "$TAR_PATH" -C "$TARGET_DIST" "${APP_NAME}" "Lyrics NDI.app"
    echo "    Built $TARGET_DIST/${APP_NAME}, $APP_BUNDLE, and $TAR_PATH"
    ;;

  Linux)
    TARGET_DIST="$DIST_DIR/linux"
    mkdir -p "$TARGET_DIST"

    echo "==> Building Linux release binary..."
    cargo build --release

    BIN_SRC="target/release/${APP_NAME}"
    cp "$BIN_SRC" "$TARGET_DIST/${APP_NAME}"

    TAR_PATH="$TARGET_DIST/${APP_NAME}-${VERSION}-linux-${ARCH}.tar.gz"
    tar -czf "$TAR_PATH" -C "$TARGET_DIST" "${APP_NAME}"
    echo "    Built $TARGET_DIST/${APP_NAME} and $TAR_PATH"
    ;;

  *)
    echo "Error: Unsupported OS '$OS'. Run this script on Windows (Git Bash), macOS, or Linux." >&2
    exit 1
    ;;
esac

echo "==> Done! Artifacts are in: $TARGET_DIST"
