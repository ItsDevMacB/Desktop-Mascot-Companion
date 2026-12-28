#!/bin/sh
# Tries the packages and install.sh on distributions, in containers. The releases they see are served from
# this computer, and nobody else can reach them.
#   scripts/try-linux.sh FOLDER VERSION IMAGE...     (FOLDER: programs, packages and latest.json)
set -eu
folder=$(cd "$1" && pwd)
version=$2
shift 2
repository=$(cd "$(dirname "$0")/.." && pwd)
port=${PORT:-8731}

site=$(mktemp -d)
server=
trap '[ -z "$server" ] || kill "$server"; rm -rf "$site"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -p "$site/latest/download" "$site/download/v$version"
cp "$folder/latest.json" "$site/latest/download/"
cp "$folder"/desk-buddy-linux-* "$site/download/v$version/"
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$site" >"$site/server.log" 2>&1 &
server=$!
sleep 1
kill -0 "$server"

for image; do
  printf '== %s\n' "$image"
  # DOCKER_FLAGS is for whoever has to hold it back, say to a few processors.
  # shellcheck disable=SC2086
  docker run --rm --network host --label desk-buddy ${DOCKER_FLAGS:-} \
    -v "$repository:/repo:ro" -v "$folder:/dist:ro" \
    "$image" sh /repo/scripts/try-inside.sh "$version" "http://127.0.0.1:$port"
done
