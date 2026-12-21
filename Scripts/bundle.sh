#!/bin/zsh
# Build WinterIsComing.app (menu bar app, no Dock icon) from the Rust workspace.
# As an app it has its own identity, so the Accessibility permission for Dock snow attaches to it
# instead of to your terminal. Run Scripts/signing-cert.sh once and the app gets one fixed
# signature, so the permission stays across rebuilds; without it the signature is ad hoc and macOS
# asks for the permission again after each rebuild.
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
# The animated Claude pet (a community Clawd in the Codex pet format). Not in the repo: fetched once
# into the git-ignored assets/pets/clawd.
PET=assets/pets/clawd
PET_ID=clawd-svg
# Nothing here may stop the build: when the site is down or answers oddly, the app just has no pet.
# Redirects are not followed, so nothing is fetched from outside https://codex-pets.net/.
mkdir -p "$PET" || true
if [[ ! -s "$PET/spritesheet.webp" ]]; then
    SHEET_URL=$(curl -fsS --connect-timeout 10 --max-time 60 --proto =https -A "Mozilla/5.0" "https://codex-pets.net/api/pets/$PET_ID/share-data" 2>/dev/null \
        | plutil -extract pet.spritesheetUrl raw - 2>/dev/null) || SHEET_URL=""
    if [[ "$SHEET_URL" == https://codex-pets.net/* ]]; then
        curl -fsS --connect-timeout 10 --max-time 60 --proto =https -A "Mozilla/5.0" "$SHEET_URL" -o "$PET/spritesheet.webp" 2>/dev/null || rm -f "$PET/spritesheet.webp"
    fi
    # Keep only a picture of the expected size (1536 px wide); a bad download is not kept
    SHEET_W=$(sips -g pixelWidth "$PET/spritesheet.webp" 2>/dev/null | awk '/pixelWidth/ {print $2}') || SHEET_W=""
    if [[ "$SHEET_W" != 1536 ]]; then
        rm -f "$PET/spritesheet.webp"
        echo "Could not fetch the pet art"
    fi
fi
if [[ -s "$PET/spritesheet.webp" ]]; then
    printf '{"id":"clawd","displayName":"Clawd","spritesheetPath":"spritesheet.webp"}\n' > "$PET/pet.json" || true
fi
if [[ -s "$PET/spritesheet.webp" && -s "$PET/pet.json" ]] && mkdir -p "$APP/Contents/Resources/pets/clawd" \
    && cp "$PET"/pet.json "$PET"/spritesheet.webp "$APP/Contents/Resources/pets/clawd/" 2>/dev/null; then
    :
else
    echo "No pet art: the Claude pet stays hidden"
fi
# One fixed signature when Scripts/signing-cert.sh has made its certificate: macOS then sees every
# rebuild as the same app and keeps the Accessibility permission. Otherwise ad hoc.
SIGN_ID="WinterIsComing Local Signing"
if security find-identity -p codesigning 2>/dev/null | grep -q "\"$SIGN_ID\"" \
    && codesign --force --sign "$SIGN_ID" "$APP"; then
    :
else
    codesign --force --sign - "$APP"
    echo "Signed ad hoc: macOS will ask for Accessibility again after each rebuild (see Scripts/signing-cert.sh)"
fi
if [[ "$1" == "--install" ]]; then
    # A real copy, not a symlink: Launch at login and Finder treat a linked app as the folder it points to
    pkill -x WinterIsComing 2>/dev/null || true
    rm -rf "/Applications/$APP"
    ditto "$APP" "/Applications/$APP"
    echo "Installed /Applications/$APP ❄︎  Open it with: open /Applications/$APP"
else
    echo "Built $APP ❄︎  Open it with: open $APP  (or run with --install to put it in /Applications)"
fi
