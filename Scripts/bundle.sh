#!/bin/zsh
# Build WinterIsComing.app (menu bar app, no Dock icon) from the Rust workspace.
# As an app it has its own identity, so the Accessibility permission for Dock snow attaches to it
# instead of to your terminal. The signature is ad hoc: macOS may ask for the permission again
# after a rebuild.
# zsh Scripts/bundle.sh --install also copies it to /Applications, replacing an older copy.
set -e
cd "$(dirname "$0")/.."
cargo build --release -p winter-app
BIN=target/release/winter-is-coming
APP=WinterIsComing.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/WinterIsComing"
# The icon is drawn by the app itself
ICONSET=target/AppIcon.iconset
rm -rf "$ICONSET"
"$BIN" --make-icon "$ICONSET"
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"
cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>WinterIsComing</string>
    <key>CFBundleIdentifier</key><string>local.winteriscoming</string>
    <key>CFBundleName</key><string>WinterIsComing</string>
    <key>CFBundleDisplayName</key><string>WinterIsComing</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>3.0</string>
    <key>CFBundleVersion</key><string>3</string>
    <key>LSMinimumSystemVersion</key><string>14.0</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSAppleEventsUsageDescription</key><string>WinterIsComing brings forward the Ghostty terminal of a Claude Code session that needs you.</string>
    <key>NSHumanReadableCopyright</key><string>MIT License. Based on WINTER_IS_COMING by Shi Yike.</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$APP"
if [[ "$1" == "--install" ]]; then
    # A real copy, not a symlink: Launch at login and Finder treat a linked app as the folder it points to
    pkill -x WinterIsComing 2>/dev/null || true
    rm -rf "/Applications/$APP"
    ditto "$APP" "/Applications/$APP"
    echo "Installed /Applications/$APP ❄︎  Open it with: open /Applications/$APP"
else
    echo "Built $APP ❄︎  Open it with: open $APP  (or run with --install to put it in /Applications)"
fi
