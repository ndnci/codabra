#!/usr/bin/env bash
# Builds the release archive of one target:
#
#   packaging/archive.sh <version> <target-triple>
#
# Produces target/dist/codabra-<version>-<target>.tar.gz (zip on Windows), laid out as a prefix
# (bin/, lib/codabra/, share/doc/codabra/) that scripts/install.sh installs. The binary comes
# from target/<target>/release unless BIN_DIR says otherwise.
set -euo pipefail

version=${1:?version}
target=${2:?target triple}
root=$(cd "$(dirname "$0")/.." && pwd)
bin_dir=${BIN_DIR:-$root/target/$target/release}
dist=$root/target/dist
name=codabra-$version-$target
stage=$root/target/archive/$name
exe=""
case $target in *windows*) exe=".exe" ;; esac

rm -rf "$stage"
mkdir -p "$stage/bin" "$stage/share/doc/codabra" "$dist"
install -m 0755 "$bin_dir/codabra$exe" "$stage/bin/codabra$exe"
# The uninstaller of scripts/install.sh, installed next to its manifest.
case $target in *windows*) ;; *) mkdir -p "$stage/lib/codabra" && install -m 0755 "$root/scripts/uninstall.sh" "$stage/lib/codabra/uninstall.sh" ;; esac
cp "$root/LICENSE" "$root/README.md" "$stage/share/doc/codabra/"

cd "$root/target/archive"
case $target in
    *windows*) rm -f "$dist/$name.zip" && 7z a -tzip -bso0 "$dist/$name.zip" "$name" ;;
    *) tar -czf "$dist/$name.tar.gz" "$name" ;;
esac
echo "$dist/$name$( [[ $target == *windows* ]] && echo .zip || echo .tar.gz )"
