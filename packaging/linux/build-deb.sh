#!/usr/bin/env bash
# Builds the Debian package of Kybos from a release build.
#
# Usage: build-deb.sh <executable> <version> <icons dir> <output .deb> [notices file]
#
# The icons dir is the output of `cargo run -p kybos-pack -- icons <dir>`.
# Run it on the system the executable was built on, with dpkg-dev installed: dpkg-shlibdeps turns the shared libraries the executable links against into the Depends field, so the package asks for the library versions of that system or newer.
set -euo pipefail

if [ $# -lt 4 ] || [ $# -gt 5 ]; then
  echo "usage: $0 <executable> <version> <icons dir> <output .deb> [notices file]" >&2
  exit 2
fi
exe=$1
version=$2
icons=$3
out=$4
notices=${5:-}
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)

# dpkg-shlibdeps expects a source package: debian/control in the working folder and the files of the package under debian/<package>.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/debian/kybos"

install -Dm755 "$exe" "$root/usr/bin/kybos"
install -Dm644 "$here/kybos.desktop" "$root/usr/share/applications/kybos.desktop"
mkdir -p "$root/usr/share/icons"
cp -R "$icons/hicolor" "$root/usr/share/icons/"
install -Dm644 "$repo/LICENSE" "$root/usr/share/doc/kybos/copyright"
if [ -n "$notices" ]; then
  install -Dm644 "$notices" "$root/usr/share/doc/kybos/THIRD-PARTY-NOTICES.md"
fi
find "$root" -type d -exec chmod 755 {} +
find "$root/usr/share" -type f -exec chmod 644 {} +

printf 'Source: kybos\n\nPackage: kybos\nArchitecture: any\n' > "$work/debian/control"
# dpkg-shlibdeps finds the root of the package by its DEBIAN folder.
mkdir -p "$root/DEBIAN"
shlibs=$(cd "$work" && dpkg-shlibdeps -O debian/kybos/usr/bin/kybos | sed -n 's/^shlibs:Depends=//p')
if [ -z "$shlibs" ]; then
  echo "dpkg-shlibdeps found no shared libraries" >&2
  exit 1
fi
# winit loads the X11 and keyboard libraries and glutin loads EGL at run time, so dpkg-shlibdeps cannot see them; GTK 3 brings the other windowing libraries.
depends="$shlibs, libegl1, libx11-xcb1, libxkbcommon-x11-0"
size=$(du -sk "$root/usr" | cut -f1)

cat > "$root/DEBIAN/control" <<EOF
Package: kybos
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: Ars-Mond <39434601+Ars-Mond@users.noreply.github.com>
Installed-Size: $size
Depends: $depends
Recommends: libayatana-appindicator3-1 | libappindicator3-1, xdg-desktop-portal | zenity
Section: graphics
Priority: optional
Homepage: https://github.com/Ars-Mond/Kybos
Description: launcher and version manager for Blender
 Kybos lives in the system tray. It installs official Blender releases,
 keeps any number of builds side by side, starts each of them with its own
 launch options and keeps the series you use up to date with patch releases.
EOF

mkdir -p "$(dirname "$out")"
# xz is the compression every dpkg reads.
dpkg-deb -Zxz --root-owner-group --build "$root" "$out"
dpkg-deb --info "$out"
dpkg-deb --contents "$out"
