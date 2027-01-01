#!/bin/sh
# Makes the folder from which apt, dnf and pacman install and update labor-scope:
#   store.sh <folder with the packages> <web address of the new folder> <new folder>
# It signs with the secret key in PACKAGES_KEY, as "gpg --armor --export-secret-keys" gives it. That key has no
# password, and the name below, by which docs/install.md refers to it.
#
# The folder has only the packages that are given, so only the newest version. Whoever has an older one goes to
# the new one with the next update.
set -eu
umask 022
packages=$1 url=$2 store=$3
name="Labor Scope packages"

fail() {
    echo "store.sh: $*" >&2
    exit 1
}

[ -n "${PACKAGES_KEY:-}" ] ||
    fail "there is no key to sign with. Put it in PACKAGES_KEY, on GitHub as a secret of the repository."
GNUPGHOME=$(mktemp -d)
export GNUPGHOME
trap 'gpgconf --kill gpg-agent; rm -rf "$GNUPGHOME"' EXIT
printf '%s\n' "$PACKAGES_KEY" | gpg --batch --quiet --import || fail "PACKAGES_KEY is not a secret key."
key=$(gpg --batch --with-colons --list-secret-keys "=$name" | sed -n 's/^fpr:*\([0-9A-F]*\):$/\1/p' | head -n 1)
[ -n "$key" ] || fail "the key in PACKAGES_KEY does not have the name \"$name\"."

mkdir -p "$(dirname "$store")"
mkdir "$store" "$store/apt" "$store/rpm" "$store/arch"
cp "$packages"/*.deb "$store/apt"
cp "$packages"/*.rpm "$store/rpm"
cp "$packages"/*.pkg.tar.zst "$store/arch"
cd "$store"
gpg --batch --armor --export "$key" > labor-scope.asc

cat > labor-scope.sources <<END
Types: deb
URIs: $url/apt
Suites: /
Signed-By: /etc/apt/keyrings/labor-scope.asc
END
(
    cd apt
    # The name in the release is always the same. With the version in it, no cache gives the old file for the new.
    dpkg-name ./*.deb
    # multiversion: otherwise it takes one of the two processors.
    dpkg-scanpackages --multiversion . > Packages
    gpg --batch --local-user "$key" --clearsign --output InRelease <<END
Origin: Labor Scope
Label: Labor Scope
Date: $(date -Ru)
SHA256:
 $(sha256sum Packages | cut -d ' ' -f 1) $(wc -c < Packages) Packages
END
)

# dnf keeps what it read for two days, but each new website signs the packages again.
cat > labor-scope.repo <<END
[labor-scope]
name=Labor Scope
baseurl=$url/rpm
gpgkey=$url/labor-scope.asc
gpgcheck=1
repo_gpgcheck=1
enabled=1
metadata_expire=0
END
rpmsign --define "_gpg_name $key" --addsign rpm/*.rpm
createrepo_c rpm
gpg --batch --local-user "$key" --armor --detach-sign rpm/repodata/repomd.xml

cat > labor-scope.conf <<END

[labor-scope]
SigLevel = Required
Server = $url/arch
END
for package in arch/*.pkg.tar.zst; do
    gpg --batch --local-user "$key" --detach-sign "$package"
done
repo-add --sign --key "$key" arch/labor-scope.db.tar.gz arch/*.pkg.tar.zst
