#!/bin/sh
# Publishes a release that has been built and tried: the commit of the bot with the new number, its tag and
# the release with all of its files. All of it, or nothing that anybody can see.
#   VERSION=1.2.3 BUILT=SHA scripts/publish.sh FOLDER     (FOLDER: what release.py pack left)
set -eu
: "${VERSION:?}" "${BUILT:?}"
folder=$(cd "$1" && pwd)
tag=v$VERSION
# What makes a release when it changes: the same paths as in the workflow.
PUBLISHED="app desk-buddy packaging install.sh .github/workflows/release.yml"

say() { printf 'publish: %s\n' "$*"; }
gave_up() {
  say "main has moved on since this was built: the run for what is there now will publish."
  exit 0
}

git fetch --quiet --tags origin main
# A run that got as far as the tag and no further only has the last step left.
if git ls-remote --exit-code origin "refs/tags/$tag" >/dev/null 2>&1; then
  if [ "$(gh release view "$tag" --json isDraft --jq .isDraft)" = true ]; then
    gh release edit "$tag" --draft=false --latest
  fi
  exit 0
fi

# A push of texts alone starts no run of its own, so it must not stop this one.
# shellcheck disable=SC2086
git diff --quiet "$BUILT" origin/main -- $PUBLISHED || gave_up
base=$(git rev-parse origin/main)
git checkout --quiet --force --detach "$base"
python3 scripts/version.py set "$VERSION"
python3 scripts/release.py file-notes "$VERSION" "$(date -u +%F)"
git config user.name 'github-actions[bot]'
git config user.email '41898282+github-actions[bot]@users.noreply.github.com'
git diff --quiet || git commit --quiet --all --message "chore: version $VERSION [skip ci]"
git tag --force "$tag"

# A draft that a run which was cut short may have left.
gh release delete "$tag" --yes >/dev/null 2>&1 || true
set --
for file in "$folder"/*; do
  [ "${file##*/}" = notes.md ] || set -- "$@" "$file"
done
gh release create "$tag" --draft --title "Desk Buddy $VERSION" --notes-file "$folder/notes.md" "$@"

# The commit and its tag together: if main has moved in the meantime, neither.
if ! git push --quiet --atomic origin HEAD:refs/heads/main "refs/tags/$tag"; then
  gh release delete "$tag" --yes
  git fetch --quiet origin main
  [ "$(git rev-parse origin/main)" != "$base" ] && gave_up
  say "the push was refused."
  exit 1
fi
gh release edit "$tag" --draft=false --latest
say "Desk Buddy $VERSION is out."
