#!/bin/sh
# Runs the tests under the standalone Luau CLI (https://github.com/luau-lang/luau).
#   LUAU=/path/to/luau tests/run.sh
#
# logic.luau tests the modules. Noctalia resolves "./file.luau" and the CLI wants "./file", so they
# run from a scratch copy. life.luau runs the whole plugin in a make-believe Noctalia, world.luau:
# every script goes inside a function of one long file, so that it can be given globals of its own.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
plugin="$here/../desk-buddy"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir "$work/lib"
for file in "$plugin"/lib/*.luau; do
  sed 's/require("\(\.[^"]*\)\.luau")/require("\1")/' "$file" > "$work/lib/$(basename "$file")"
done
cp "$here/logic.luau" "$work/"

{
  echo "local loaders = {}"
  for file in "$plugin"/lib/*.luau "$plugin"/*.luau; do
    echo "loaders[\"$(basename "$file" .luau)\"] = function()"
    cat "$file"
    echo "end"
  done
  cat "$here/world.luau" "$here/life.luau"
} > "$work/life.luau"

cd "$work"
"${LUAU:-luau}" logic.luau
"${LUAU:-luau}" --codegen life.luau
