#!/bin/sh
# Installs Desk Buddy for you alone, on any Linux and without root, or brings the one you have up to date.
#   sh install.sh [--dir FOLDER] [--no-startup] [KEY=VALUE...]    size=large coat=#5b9bd5 pace=high ...
#   sh install.sh --uninstall [--dir FOLDER] [--purge]
# Everything is inside of functions and the last line runs them, so that half a download does nothing.
set -eu

NAME=io.github.itsdevmacb.DeskBuddy
RELEASES=https://github.com/ItsDevMacB/Desktop-Mascot-Companion/releases

say() { printf '%s\n' "$*"; }

fail() {
  printf 'desk-buddy: %s\n' "$*" >&2
  exit 1
}

usage() {
  say "usage: install.sh [--dir FOLDER] [--no-startup] [KEY=VALUE...]"
  say "       install.sh --uninstall [--dir FOLDER] [--purge]"
}

# The folders of the desktop standard, where a relative value counts for nothing.
folder() {
  case $1 in
    /*) printf '%s' "$1" ;;
    *) printf '%s' "$HOME/$2" ;;
  esac
}

places() {
  data=$(folder "${XDG_DATA_HOME:-}" .local/share)
  config=$(folder "${XDG_CONFIG_HOME:-}" .config)
  state=$(folder "${XDG_STATE_HOME:-}" .local/state)
  cache=$(folder "${XDG_CACHE_HOME:-}" .cache)
  entry=$data/applications/$NAME.desktop
  icon=$data/icons/hicolor/scalable/apps/$NAME.svg
}

# The folder of the program: the one given, else where the menu says it was put, else the usual one.
program_folder() {
  dir=$1
  if [ -z "$dir" ] && [ -f "$entry" ]; then
    dir=$(sed -n 's|^Exec="\(.*\)/desk-buddy"$|\1|p' "$entry")
  fi
  dir=${dir:-$HOME/.local/bin}
  case $dir in
    /*) ;;
    *) dir=$PWD/$dir ;;
  esac
  # These would need quoting that not every menu reads alike.
  case $dir in
    *[\"\`\$\\%]*) fail "choose a folder without quotes, \$, % or backslashes in its name: $dir" ;;
  esac
  program=${dir%/}/desk-buddy
}

architecture() {
  [ "$(uname -s)" = Linux ] || fail "this is for Linux. For Windows there is an installer: $RELEASES"
  case $(uname -m) in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) fail "there is no program for $(uname -m), only for x86_64 and aarch64" ;;
  esac
}

# Only the tests look somewhere else, and only in this same computer.
releases() {
  case ${DESK_BUDDY_RELEASES:-} in
    http://127.0.0.1:*) home=$DESK_BUDDY_RELEASES scheme='=http' ;;
    *) home=$RELEASES scheme='=https' ;;
  esac
}

# fetch ADDRESS FILE
fetch() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --proto "$scheme" --proto-redir "$scheme" --connect-timeout 20 \
      --speed-limit 100 --speed-time 60 -o "$2" "$1" || fail "could not bring $1"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -T 60 -O "$2" "$1" || fail "could not bring $1"
  else
    fail "curl or wget is needed"
  fi
}

# Reads latest.json into version, name and sum.
read_news() {
  news=$(tr -d '\n\r' <"$1")
  version=$(printf '%s' "$news" |
    sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([0-9]*\.[0-9]*\.[0-9]*\)".*/\1/p')
  parcel=$(printf '%s' "$news" |
    sed -n "s/.*\"linux-$arch\"[[:space:]]*:[[:space:]]*{\([^{}]*\)}.*/\1/p")
  name=$(printf '%s' "$parcel" |
    sed -n 's/.*"name"[[:space:]]*:[[:space:]]*"\([A-Za-z0-9][A-Za-z0-9._-]*\)".*/\1/p')
  sum=$(printf '%s' "$parcel" |
    sed -n 's/.*"sha256"[[:space:]]*:[[:space:]]*"\([0-9a-f]\{64\}\)".*/\1/p')
  [ -n "$version" ] && [ -n "$name" ] && [ -n "$sum" ] ||
    fail "the latest release says nothing of a program for linux-$arch"
}

# Brings the program beside where it goes, and puts it there only if it is whole and runs.
bring_program() {
  mkdir -p "$dir"
  work=$(mktemp -d "$dir/.desk-buddy.XXXXXX") || fail "cannot write in $dir"
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' HUP INT TERM
  fetch "$home/latest/download/latest.json" "$work/latest.json"
  read_news "$work/latest.json"
  say "Bringing Desk Buddy $version for $arch..."
  fetch "$home/download/v$version/$name" "$work/desk-buddy"
  got=$(sha256sum "$work/desk-buddy") || fail "sha256sum is needed"
  [ "${got%% *}" = "$sum" ] || fail "what arrived is not the file that was announced: nothing changed"
  chmod 755 "$work/desk-buddy"
  said=$("$work/desk-buddy" --version) || said=
  [ "$said" = "desk-buddy $version" ] || fail "the program does not run here: nothing changed"
  mv -f "$work/desk-buddy" "$program"
}

draw_icon() {
  cat <<'SVG'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" shape-rendering="crispEdges">
<rect x="8" y="22" width="3" height="9" fill="#d97757"/>
<rect x="14" y="22" width="3" height="9" fill="#d97757"/>
<rect x="23" y="22" width="3" height="9" fill="#d97757"/>
<rect x="29" y="22" width="3" height="9" fill="#d97757"/>
<rect x="2" y="14" width="7" height="6" fill="#d97757"/>
<rect x="31" y="14" width="7" height="6" fill="#d97757"/>
<rect x="8" y="8" width="24" height="18" fill="#d97757"/>
<rect x="11" y="11" width="3" height="3" fill="#20110a"/>
<rect x="26" y="11" width="3" height="3" fill="#20110a"/>
</svg>
SVG
}

menu_entry() {
  cat <<ENTRY
[Desktop Entry]
Type=Application
Name=Desk Buddy
GenericName=Desktop pet
GenericName[es]=Mascota de escritorio
Comment=A pixel pet loose on your screen (unofficial fan work)
Comment[es]=Una mascota de píxeles suelta por tu pantalla (obra de un fan, no oficial)
Exec="$program"
Icon=$NAME
Terminal=false
Categories=Game;Amusement;
Keywords=pet;mascot;mascota;
ENTRY
}

# Window managers that do not run autostart entries need a line of their own. Their files are yours: it
# only says which line. Nothing to say on desktops, or where systemd runs those entries for them.
tell_startup_line() {
  manager=$(printf '%s' "${XDG_CURRENT_DESKTOP:-}" | tr '[:upper:]' '[:lower:]')
  manager=${manager%%:*}
  run="\"$program\" start"
  # The ~ is for you to read.
  # shellcheck disable=SC2088
  case $manager in
    hyprland) file="~/.config/hypr/hyprland.conf" line="exec-once = $run" ;;
    sway) file="~/.config/sway/config" line="exec $run" ;;
    i3) file="~/.config/i3/config" line="exec --no-startup-id $run" ;;
    niri) file="~/.config/niri/config.kdl" line="spawn-at-startup \"$program\" \"start\"" ;;
    mango) file="~/.config/mango/config.conf" line="exec-once=$run" ;;
    river) file="~/.config/river/init" line="riverctl spawn '$run'" ;;
    labwc) file="~/.config/labwc/autostart" line="$run &" ;;
    wayfire) file="~/.config/wayfire.ini, under [autostart]" line="desk_buddy = $run" ;;
    *) return 0 ;;
  esac
  if systemctl --user --quiet is-active xdg-desktop-autostart.target 2>/dev/null; then
    return 0
  fi
  say "$manager does not start it by itself. For that, add to $file:"
  say "    $line"
}

# The settings given, plus starting with the session on the first time.
configure() {
  is_new=$1 is_starting=$2
  shift 2
  if [ "$is_starting" = no ]; then
    set -- startup=off "$@"
  elif [ "$is_new" = yes ]; then
    set -- startup=on "$@"
  fi
  [ $# -eq 0 ] || "$program" configure "$@" || say "Its settings could not be written."
}

install_it() {
  is_starting=$1
  shift
  architecture
  releases
  if [ -x "$program" ]; then is_new=no; else is_new=yes; fi
  bring_program
  mkdir -p "${entry%/*}" "${icon%/*}"
  menu_entry >"$entry"
  draw_icon >"$icon"
  configure "$is_new" "$is_starting" "$@"
  say "Desk Buddy $version is in $program"
  if [ -e /usr/share/desk-buddy/package ]; then
    say "There is also one installed as a package: you may want to keep only one of the two."
  fi
  case :$PATH: in
    *":$dir:"*) ;;
    *) say "$dir is not in your PATH: to call it by its name, add it there." ;;
  esac
  [ "$is_starting" = no ] || tell_startup_line
  if [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]; then
    # It takes the place of an older one that is running, by itself.
    nohup "$program" start </dev/null >/dev/null 2>&1 &
  else
    say "It comes out when you run desk-buddy in a graphical session."
  fi
}

uninstall_it() {
  if [ -x "$program" ] && "$program" quit >/dev/null 2>&1; then
    # Time to leave, so that it writes nothing after its folders are gone.
    sleep 1
  fi
  rm -f "$program" "${program%/*}/.desk-buddy.old" "$entry" "$icon" "$config/autostart/$NAME.desktop"
  rm -rf "$state/desk-buddy" "$cache/desk-buddy"
  if [ -n "${XDG_RUNTIME_DIR:-}" ]; then
    rm -f "$XDG_RUNTIME_DIR/desk-buddy.sock" "$XDG_RUNTIME_DIR/desk-buddy.lock"
  fi
  if [ "$1" = yes ]; then
    rm -rf "$config/desk-buddy"
    say "Desk Buddy is gone, and its settings with it."
  elif [ -d "$config/desk-buddy" ]; then
    say "Desk Buddy is gone. Your settings are still in $config/desk-buddy (--purge removes them)."
  else
    say "Desk Buddy is gone."
  fi
}

main() {
  given_dir='' is_removing=no is_purging=no is_starting=yes
  count=$#
  # Options are taken out, and the settings stay as the arguments, in their order.
  while [ "$count" -gt 0 ]; do
    word=$1
    shift
    count=$((count - 1))
    case $word in
      --dir)
        [ "$count" -gt 0 ] || fail "--dir needs a folder"
        given_dir=$1
        shift
        count=$((count - 1))
        ;;
      --dir=*) given_dir=${word#--dir=} ;;
      --no-startup) is_starting=no ;;
      --uninstall) is_removing=yes ;;
      --purge) is_purging=yes ;;
      -h | --help) usage && return 0 ;;
      -* | *[[:space:]]*) fail "what is '$word'? See --help" ;;
      ?*=*) set -- "$@" "$word" ;;
      *) fail "what is '$word'? See --help" ;;
    esac
  done
  [ -n "${HOME:-}" ] || fail "HOME is not set"
  [ "$is_purging" = no ] || [ "$is_removing" = yes ] || fail "--purge goes with --uninstall"
  places
  program_folder "$given_dir"
  if [ "$is_removing" = yes ]; then
    uninstall_it "$is_purging"
  else
    install_it "$is_starting" "$@"
  fi
}

{ main "$@"; }
