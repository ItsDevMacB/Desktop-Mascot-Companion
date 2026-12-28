#!/bin/sh
# Makes the .deb, the .rpm and the package of Arch of both architectures, with nfpm.
#   VERSION=1.2.3 [NFPM=/path/to/nfpm] scripts/package.sh FOLDER_WITH_THE_PROGRAMS OUT
set -eu
programs=$(cd "$1" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
cd "$(dirname "$0")/.."
: "${VERSION:?}"
for arch in x86_64 aarch64; do
  # nfpm has one name for each architecture and gives each kind of package its own.
  case $arch in
    x86_64) NFPM_ARCH=amd64 ;;
    *) NFPM_ARCH=arm64 ;;
  esac
  BINARY=$programs/desk-buddy-linux-$arch
  export VERSION NFPM_ARCH BINARY
  for kind in deb rpm archlinux; do
    "${NFPM:-nfpm}" package --config packaging/nfpm.yaml --packager "$kind" --target "$out/"
  done
done
