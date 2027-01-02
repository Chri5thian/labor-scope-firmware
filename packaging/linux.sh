#!/bin/sh
# Makes the packages of a folder with the program, for the processor of this computer, in the current folder:
#   linux.sh <folder> <version> <file.deb>
# The .deb gets the name that is given. The one for Fedora (.rpm) and, on x86_64, the one for Arch Linux
# (.pkg.tar.zst) get the names that are usual there.
set -eu
umask 022
files=$1 version=$2 deb=$3
# A version to try out, such as 2.0.0-beta.1, comes before 2.0.0. Debian and Fedora write that with a ~, and Arch
# without anything.
tilde=$(echo "$version" | tr - '~') arch=$(echo "$version" | tr -d -)
here=$(dirname "$0")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/root

install -Dm755 "$files/labor-scope" "$root/usr/bin/labor-scope"
install -Dm644 "$files/Labor Scope In.clap" "$root/usr/lib/clap/Labor Scope In.clap"
install -Dm644 "$here/labor-scope.desktop" "$root/usr/share/applications/labor-scope.desktop"
install -Dm644 "$here/icon.png" "$root/usr/share/icons/hicolor/512x512/apps/labor-scope.png"
install -Dm644 "$here/70-labor-scope.rules" "$root/usr/lib/udev/rules.d/70-labor-scope.rules"
mkdir -p "$root/usr/share/man/man1"
"$files/labor-scope" man --roff > "$root/usr/share/man/man1/labor-scope.1"
gzip -9n "$root/usr/share/man/man1/labor-scope.1"
install -Dm644 "$files/LICENSE" "$root/usr/share/doc/labor-scope/copyright"
install -Dm644 "$files/LICENSES-OF-LIBRARIES.txt" "$root/usr/share/doc/labor-scope/LICENSES-OF-LIBRARIES.txt"

maintainer="Christian van den Berg <77295720+Chri5thian@users.noreply.github.com>"
homepage=https://github.com/Chri5thian/labor-scope-firmware
summary="Shows, controls and records a Labor Scope"
# So that a Scope that is already connected works without plugging it in again. Arch does this by itself.
reload='if [ -d /run/udev ]; then
    udevadm control --reload || true
    udevadm trigger --subsystem-match=tty --action=change || true
fi'

# In all three: it is built on Ubuntu 22.04, which has glibc 2.35. The window opens the libraries of Vulkan and
# Wayland while it runs, so the program also starts without them.
if [ "$(uname -m)" = x86_64 ]; then
    cat > "$root/.PKGINFO" <<END
pkgname = labor-scope
pkgbase = labor-scope
xdata = pkgtype=pkg
pkgver = $arch-1
pkgdesc = $summary
url = $homepage
builddate = $(date +%s)
packager = $maintainer
size = $(du -sb "$root/usr" | cut -f1)
arch = x86_64
license = MIT
depend = glibc>=2.35
depend = libgcc
depend = libxcb
depend = libxkbcommon
depend = libxkbcommon-x11
depend = vulkan-icd-loader
depend = wayland
END
    tar --zstd --owner=0 --group=0 -cf "labor-scope-$arch-1-x86_64.pkg.tar.zst" -C "$root" .PKGINFO usr
    rm "$root/.PKGINFO"
fi

cat > "$work/labor-scope.spec" <<END
# The program goes in as it is, and not stripped or split.
%global __os_install_post %{nil}
%global debug_package %{nil}
%global _build_id_links none
Name: labor-scope
Version: $tilde
Release: 1
Summary: $summary
License: MIT
URL: $homepage
Packager: $maintainer
AutoReqProv: no
Requires: glibc >= 2.35, libgcc, libxcb, libxkbcommon, libxkbcommon-x11
Recommends: libwayland-client, vulkan-loader
%description
A window, a terminal view, a command line and an MCP server for the Labor Scope,
the oscilloscope of the EDU DIY Labor. Unofficial.
%install
mkdir -p %{buildroot}
cp -R "$root/usr" %{buildroot}
%post
$reload
%files
%defattr(-,root,root)
/usr/bin/labor-scope
"/usr/lib/clap/Labor Scope In.clap"
/usr/lib/udev/rules.d/70-labor-scope.rules
/usr/share/applications/labor-scope.desktop
/usr/share/doc/labor-scope
/usr/share/icons/hicolor/512x512/apps/labor-scope.png
/usr/share/man/man1/labor-scope.1.gz
END
# GitHub changes a ~ in the name of a file.
rpmbuild -bb --define "_topdir $work/rpm" --define "_rpmdir $PWD" --define "_build_name_fmt %%{NAME}-$version-%%{RELEASE}.%%{ARCH}.rpm" \
    "$work/labor-scope.spec"

mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<END
Package: labor-scope
Version: $tilde
Architecture: $(dpkg --print-architecture)
Maintainer: $maintainer
Homepage: $homepage
Section: electronics
Priority: optional
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= 2.35), libgcc-s1, libxcb1, libxkbcommon0, libxkbcommon-x11-0
Recommends: libvulkan1, libwayland-client0
Description: $summary
 A window, a terminal view, a command line and an MCP server for the Labor Scope,
 the oscilloscope of the EDU DIY Labor. Unofficial.
END
cat > "$root/DEBIAN/postinst" <<END
#!/bin/sh
set -e
[ "\$1" = configure ] || exit 0
$reload
END
chmod 755 "$root/DEBIAN/postinst"
dpkg-deb --root-owner-group --build "$root" "$deb"
