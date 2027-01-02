#!/bin/sh
# Makes a .dmg with the program and the plugin: macos.sh <folder> <version> <file.dmg>
set -eu
files=$1 version=$2 out=$3
here=$(dirname "$0")
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
app="$root/Labor Scope.app/Contents"

mkdir -p "$app/MacOS" "$app/Resources"
cp "$files/labor-scope" "$app/MacOS/"
cp "$files/LICENSE" "$files/LICENSES-OF-LIBRARIES.txt" "$app/Resources/"
sips -s format icns "$here/icon.png" --out "$app/Resources/icon.icns" > /dev/null
cat > "$app/Info.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Labor Scope</string>
    <key>CFBundleIdentifier</key><string>io.github.chri5thian.labor-scope</string>
    <key>CFBundleExecutable</key><string>labor-scope</string>
    <key>CFBundleIconFile</key><string>icon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
END
plutil -lint "$app/Info.plist"
# Not a signature that macOS trusts, but without any an Apple silicon Mac does not start it at all.
codesign --force --sign - "$root/Labor Scope.app"
ln -s /Applications "$root/Applications"
cp -R "$files/Labor Scope In.clap" "$root/"
hdiutil create -quiet -volname "Labor Scope" -srcfolder "$root" -format UDZO -ov "$out"
