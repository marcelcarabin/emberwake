#!/bin/sh
# Builds Emberwake and installs it as ~/Applications/Emberwake.app
set -e
cd "$(dirname "$0")"
cargo build --release
APP="$HOME/Applications/Emberwake.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/emberwake "$APP/Contents/MacOS/Emberwake"
cp assets/OFL.txt "$APP/Contents/Resources/Fonts-OFL.txt"
ICON_KEY=""
if [ -f assets/Emberwake.icns ]; then
  # Hash in the name: macOS caches icons by file name.
  ICON="Emberwake-$(shasum assets/Emberwake.icns | cut -c1-8)"
  cp assets/Emberwake.icns "$APP/Contents/Resources/$ICON.icns"
  ICON_KEY="<key>CFBundleIconFile</key><string>$ICON</string>"
else
  echo "Notice: assets/Emberwake.icns not found; building without an app icon."
fi
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Emberwake</string>
    <key>CFBundleDisplayName</key><string>Emberwake</string>
    <key>CFBundleIdentifier</key><string>com.marcel.emberwake</string>
    <key>CFBundleExecutable</key><string>Emberwake</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    $ICON_KEY
    <key>CFBundleShortVersionString</key><string>0.1.0</string>
    <key>CFBundleVersion</key><string>1</string>
    <key>LSMinimumSystemVersion</key><string>13.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.action-games</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$APP"
echo "Installed $APP"
