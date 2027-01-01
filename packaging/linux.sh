#!/bin/sh
# Makes a .deb of a folder with the program: linux.sh <folder> <version> <amd64 or arm64> <file.deb>
set -eu
files=$1 version=$2 arch=$3 out=$4
here=$(dirname "$0")
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"

install -Dm755 "$files/labor-scope" "$root/usr/bin/labor-scope"
install -Dm644 "$here/labor-scope.desktop" "$root/usr/share/applications/labor-scope.desktop"
install -Dm644 "$here/icon.png" "$root/usr/share/icons/hicolor/512x512/apps/labor-scope.png"
install -Dm644 "$here/70-labor-scope.rules" "$root/usr/lib/udev/rules.d/70-labor-scope.rules"
install -Dm644 "$files/LICENSE" "$root/usr/share/doc/labor-scope/copyright"
install -Dm644 "$files/LICENSES-OF-LIBRARIES.txt" "$root/usr/share/doc/labor-scope/LICENSES-OF-LIBRARIES.txt"

mkdir "$root/DEBIAN"
# It is built on Ubuntu 22.04, which has this libc6.
cat > "$root/DEBIAN/control" <<END
Package: labor-scope
Version: $version
Architecture: $arch
Maintainer: Christian van den Berg <77295720+Chri5thian@users.noreply.github.com>
Homepage: https://github.com/Chri5thian/labor-scope-firmware
Section: electronics
Priority: optional
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= 2.35), libgcc-s1, libxcb1, libxkbcommon0, libxkbcommon-x11-0
Description: Shows, controls and records a Labor Scope
 A window, a terminal view, a command line and an MCP server for the Labor Scope,
 the oscilloscope of the EDU DIY Labor. Unofficial.
END
# So that a Scope that is already connected works without plugging it in again.
cat > "$root/DEBIAN/postinst" <<'END'
#!/bin/sh
set -e
if [ "$1" = configure ] && [ -d /run/udev ]; then
    udevadm control --reload || true
    udevadm trigger --subsystem-match=tty --action=change || true
fi
END
chmod 755 "$root/DEBIAN/postinst"
dpkg-deb --root-owner-group --build "$root" "$out"
