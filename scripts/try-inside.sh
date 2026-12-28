#!/bin/sh
# Runs inside of a throw-away container, for try-linux.sh: the package of this distribution goes in and out,
# and then install.sh installs, updates and removes.
#   try-inside.sh VERSION RELEASES
set -eu
version=$1
export DESK_BUDDY_RELEASES="$2"
[ -f /.dockerenv ] || [ -f /run/.containerenv ] || {
  echo "Not here: this installs and removes things, and is for a container." >&2
  exit 2
}

check() {
  what=$1
  shift
  if "$@"; then printf 'ok    %s\n' "$what"; else printf 'FAIL  %s\n' "$what" && exit 1; fi
}
is_gone() { [ ! -e "$1" ]; }
says_version() { [ "$("$1" --version)" = "desk-buddy $version" ]; }

arch=$(uname -m)
case $arch in
  x86_64) deb_arch=amd64 ;;
  *) deb_arch=arm64 ;;
esac

# shellcheck disable=SC1091
. /etc/os-release
package=
case " $ID ${ID_LIKE:-} " in
  *" debian "*)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq && apt-get install -qq -y curl ca-certificates >/dev/null
    package=/dist/desk-buddy_${version}-1_$deb_arch.deb kind=deb
    add() { apt-get install -qq -y "$package" >/dev/null; }
    remove() { apt-get remove -qq -y desk-buddy >/dev/null; }
    ;;
  *" fedora "*)
    package=/dist/desk-buddy-$version-1.$arch.rpm kind=rpm
    add() { dnf install -q -y "$package" >/dev/null; }
    remove() { dnf remove -q -y desk-buddy >/dev/null; }
    ;;
  *" suse "* | *" opensuse "*)
    package=/dist/desk-buddy-$version-1.$arch.rpm kind=rpm
    add() { zypper --non-interactive --quiet --no-gpg-checks install "$package" >/dev/null; }
    remove() { zypper --non-interactive --quiet remove desk-buddy >/dev/null; }
    ;;
  *" arch "*)
    package=/dist/desk-buddy-$version-1-$arch.pkg.tar.zst kind=archlinux
    add() { pacman -U --noconfirm "$package" >/dev/null; }
    remove() { pacman -R --noconfirm desk-buddy >/dev/null; }
    ;;
esac

if [ -n "$package" ]; then
  add
  check "the package installs a program that runs" says_version /usr/bin/desk-buddy
  check "it says that a package looks after it" grep -qx "$kind" /usr/share/desk-buddy/package
  check "it has its menu entry" test -f /usr/share/applications/io.github.itsdevmacb.DeskBuddy.desktop
  remove
  check "removing it leaves no program" is_gone /usr/bin/desk-buddy
  check "nor its folder" is_gone /usr/share/desk-buddy
fi

HOME=$(mktemp -d)
export HOME
unset XDG_DATA_HOME XDG_CONFIG_HOME XDG_STATE_HOME XDG_CACHE_HOME DISPLAY WAYLAND_DISPLAY
program=$HOME/.local/bin/desk-buddy
entry=$HOME/.local/share/applications/io.github.itsdevmacb.DeskBuddy.desktop

sh /repo/install.sh size=large
check "install.sh leaves a program that runs" says_version "$program"
check "with its menu entry" grep -qxF "Exec=\"$program\"" "$entry"
check "and its icon" test -s "$HOME/.local/share/icons/hicolor/scalable/apps/io.github.itsdevmacb.DeskBuddy.svg"
check "and the settings given" grep -q large "$HOME/.config/desk-buddy/settings.json"
sh /repo/install.sh
check "running it again updates, and leaves nothing behind" \
  test "$(ls -A "$HOME/.local/bin")" = desk-buddy
sh /repo/install.sh --uninstall
check "uninstalling removes the program" is_gone "$program"
check "and the menu entry" is_gone "$entry"
check "but not the settings" test -f "$HOME/.config/desk-buddy/settings.json"

sh /repo/install.sh --dir "$HOME/my programs" --no-startup
check "it goes where it is told, spaces and all" says_version "$HOME/my programs/desk-buddy"
sh /repo/install.sh --uninstall --purge
check "it is found again to remove it" is_gone "$HOME/my programs/desk-buddy"
check "and purging removes the settings" is_gone "$HOME/.config/desk-buddy"
