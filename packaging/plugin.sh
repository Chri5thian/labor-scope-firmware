#!/bin/sh
# Makes "Labor Scope In.clap" from the built library: plugin.sh <library> <version> <folder>
set -eu
library=$1 version=$2 to=$3
name="Labor Scope In"

if [ "$(uname -s)" != Darwin ]; then
    cp "$library" "$to/$name.clap"
    exit
fi

# On a Mac it is a folder.
plugin="$to/$name.clap/Contents"
mkdir -p "$plugin/MacOS"
cp "$library" "$plugin/MacOS/$name"
cat > "$plugin/Info.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$name</string>
    <key>CFBundleIdentifier</key><string>io.github.chri5thian.labor-scope-in</string>
    <key>CFBundleExecutable</key><string>$name</string>
    <key>CFBundlePackageType</key><string>BNDL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
</dict>
</plist>
END
plutil -lint "$plugin/Info.plist"
# Not a signature that macOS trusts, but without any an Apple silicon Mac does not load it at all.
codesign --force --sign - "$to/$name.clap"
