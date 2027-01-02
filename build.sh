#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

APP_NAME="beacon"
DISPLAY_NAME="Beacon"
VERSION="$(grep -m1 '^version' Cargo.toml | sed -E 's/version *= *"([^"]+)"/\1/')"
DIST_DIR="$SCRIPT_DIR/dist"

if ! command -v cargo >/dev/null 2>&1; then
  echo "Error: 'cargo' not found in PATH. Please install Rust via rustup first." >&2
  exit 1
fi

OS="$(uname -s)"
ARCH="$(uname -m)"

echo "==> Building $DISPLAY_NAME ($APP_NAME) v$VERSION on $OS ($ARCH)"

case "$OS" in
  MINGW*|MSYS*|CYGWIN*)
    TARGET_DIST="$DIST_DIR/windows"
    INSTALLER_STAGE="$TARGET_DIST/Beacon-Installer"
    rm -rf "$INSTALLER_STAGE"
    mkdir -p "$TARGET_DIST" "$INSTALLER_STAGE"

    echo "==> Building Windows release .exe (GUI subsystem + embedded icon)..."
    cargo build --release

    EXE_SRC="target/release/${APP_NAME}.exe"
    if [[ ! -f "$EXE_SRC" ]]; then
      echo "Error: Expected binary not found at $EXE_SRC" >&2
      exit 1
    fi
    cp "$EXE_SRC" "$TARGET_DIST/${APP_NAME}.exe"
    cp "$EXE_SRC" "$INSTALLER_STAGE/${APP_NAME}.exe"
    cp "assets/icon.ico" "$INSTALLER_STAGE/icon.ico"
    cp "installer/windows/install.ps1" "$INSTALLER_STAGE/install.ps1"
    cp "installer/windows/uninstall.ps1" "$INSTALLER_STAGE/uninstall.ps1"
    cp "installer/windows/Install Beacon.bat" "$INSTALLER_STAGE/Install Beacon.bat"
    cp "installer/windows/Uninstall Beacon.bat" "$INSTALLER_STAGE/Uninstall Beacon.bat"
    if [[ -f "assets/ndi/Processing.NDI.Lib.x64.dll" ]]; then
      cp "assets/ndi/Processing.NDI.Lib.x64.dll" "$INSTALLER_STAGE/Processing.NDI.Lib.x64.dll"
      cp "assets/ndi/Processing.NDI.Lib.x64.dll" "$TARGET_DIST/Processing.NDI.Lib.x64.dll"
    fi

    ZIP_PATH="$TARGET_DIST/${DISPLAY_NAME}-${VERSION}-windows-installer.zip"
    rm -f "$ZIP_PATH"
    if command -v powershell.exe >/dev/null 2>&1; then
      WIN_STAGE="$(cygpath -w "$INSTALLER_STAGE" 2>/dev/null || echo "$INSTALLER_STAGE")"
      WIN_ZIP="$(cygpath -w "$ZIP_PATH" 2>/dev/null || echo "$ZIP_PATH")"
      powershell.exe -NoProfile -Command "Compress-Archive -Path '$WIN_STAGE\\*' -DestinationPath '$WIN_ZIP' -Force"
      echo "    Created $ZIP_PATH"
    fi

    ISCC_BIN=""
    if command -v iscc >/dev/null 2>&1; then
      ISCC_BIN="iscc"
    elif [[ -x "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" ]]; then
      ISCC_BIN="/c/Program Files (x86)/Inno Setup 6/ISCC.exe"
    fi
    if [[ -n "$ISCC_BIN" ]]; then
      echo "==> Building Inno Setup .exe installer..."
      "$ISCC_BIN" "/DAppVersion=${VERSION}" "installer/windows/beacon.iss"
    fi

    if cargo wix --version >/dev/null 2>&1; then
      echo "==> Building Windows .msi installer via cargo-wix..."
      if cargo wix --nocapture; then
        MSI_FILES=(target/wix/*.msi)
        if [[ -e "${MSI_FILES[0]}" ]]; then
          cp target/wix/*.msi "$TARGET_DIST/"
        fi
      else
        echo "Warning: cargo wix failed; standalone installer was still created." >&2
      fi
    fi
    ;;

  Darwin)
    TARGET_DIST="$DIST_DIR/macos"
    mkdir -p "$TARGET_DIST"

    echo "==> Building macOS release binary..."
    cargo build --release

    BIN_SRC="target/release/${APP_NAME}"
    cp "$BIN_SRC" "$TARGET_DIST/${APP_NAME}"

    APP_BUNDLE="$TARGET_DIST/${DISPLAY_NAME}.app"
    rm -rf "$APP_BUNDLE"
    mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources" "$APP_BUNDLE/Contents/Frameworks"
    cp "$BIN_SRC" "$APP_BUNDLE/Contents/MacOS/${APP_NAME}"
    if [[ -f "assets/icon.icns" ]]; then
      cp "assets/icon.icns" "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
    fi
    if [[ -f "assets/ndi/libndi.dylib" ]]; then
      cp "assets/ndi/libndi.dylib" "$APP_BUNDLE/Contents/Frameworks/libndi.dylib"
    fi
    cat > "$APP_BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>${DISPLAY_NAME}</string>
  <key>CFBundleDisplayName</key>
  <string>${DISPLAY_NAME}</string>
  <key>CFBundleIdentifier</key>
  <string>com.beacon.ndi.app</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleExecutable</key>
  <string>${APP_NAME}</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>Beacon uses your microphone or audio interface input to recognize spoken Bible citations, quoted verses, and worship lyrics completely offline.</string>
  <key>NSLocalNetworkUsageDescription</key>
  <string>Beacon uses the local network to advertise and stream 1080p video over NDI.</string>
  <key>NSBonjourServices</key>
  <array>
    <string>_ndi._tcp</string>
  </array>
</dict>
</plist>
EOF

    if command -v codesign >/dev/null 2>&1; then
      echo "==> Ad-hoc signing $APP_BUNDLE..."
      codesign --force --deep --sign - "$APP_BUNDLE"
    fi

    # Stage drag-and-drop DMG + CLI helper installer
    DMG_STAGE="$TARGET_DIST/dmg-stage"
    rm -rf "$DMG_STAGE"
    mkdir -p "$DMG_STAGE"
    cp -R "$APP_BUNDLE" "$DMG_STAGE/${DISPLAY_NAME}.app"
    ln -s /Applications "$DMG_STAGE/Applications"
    cat > "$DMG_STAGE/README.txt" <<README
Beacon v${VERSION} — Live Worship Lyrics & Scripture Projection over NDI

1. Drag "Beacon.app" into the "Applications" folder.
2. Open Beacon from Applications.
3. On first launch, follow the Welcome Setup Wizard to choose your theme,
   audio input, offline Whisper model, NDI output name, and Bible translations.

NDI is a registered trademark of Vizrt NDI AB (https://ndi.video).
README

    DMG_PATH="$TARGET_DIST/${DISPLAY_NAME}-${VERSION}-macos-${ARCH}.dmg"
    rm -f "$DMG_PATH"
    if command -v hdiutil >/dev/null 2>&1; then
      echo "==> Creating macOS disk image ($DMG_PATH)..."
      if ! hdiutil create -volname "${DISPLAY_NAME}" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_PATH"; then
        echo "Warning: hdiutil DMG creation failed; tar.gz and .app are still ready." >&2
      fi
    fi
    rm -rf "$DMG_STAGE"

    chmod +x installer/macos/install.sh installer/macos/uninstall.sh
    cp installer/macos/install.sh "$TARGET_DIST/install.sh"
    cp installer/macos/uninstall.sh "$TARGET_DIST/uninstall.sh"

    TAR_PATH="$TARGET_DIST/${DISPLAY_NAME}-${VERSION}-macos-${ARCH}.tar.gz"
    tar -czf "$TAR_PATH" -C "$TARGET_DIST" "${APP_NAME}" "${DISPLAY_NAME}.app" "install.sh" "uninstall.sh"
    echo "    Built $APP_BUNDLE, $TAR_PATH${DMG_PATH:+, and $DMG_PATH}"
    ;;

  Linux)
    TARGET_DIST="$DIST_DIR/linux"
    PKG_DIR="$TARGET_DIST/${APP_NAME}-${VERSION}-linux-${ARCH}"
    rm -rf "$PKG_DIR"
    mkdir -p "$TARGET_DIST" "$PKG_DIR"

    echo "==> Building Linux release binary..."
    cargo build --release

    BIN_SRC="target/release/${APP_NAME}"
    cp "$BIN_SRC" "$TARGET_DIST/${APP_NAME}"
    cp "$BIN_SRC" "$PKG_DIR/${APP_NAME}"
    cp "assets/icon.png" "$PKG_DIR/icon.png"
    cp "installer/linux/beacon.desktop" "$PKG_DIR/beacon.desktop"
    cp "installer/linux/install.sh" "$PKG_DIR/install.sh"
    cp "installer/linux/uninstall.sh" "$PKG_DIR/uninstall.sh"
    chmod +x "$PKG_DIR/${APP_NAME}" "$PKG_DIR/install.sh" "$PKG_DIR/uninstall.sh"

    TAR_PATH="$TARGET_DIST/${APP_NAME}-${VERSION}-linux-${ARCH}.tar.gz"
    tar -czf "$TAR_PATH" -C "$TARGET_DIST" "${APP_NAME}-${VERSION}-linux-${ARCH}"
    echo "    Built $TARGET_DIST/${APP_NAME}, $PKG_DIR, and $TAR_PATH"
    ;;

  *)
    echo "Error: Unsupported OS '$OS'." >&2
    exit 1
    ;;
esac

echo "==> Done! Artifacts are in: $TARGET_DIST"
