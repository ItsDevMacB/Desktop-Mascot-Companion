#!/bin/sh
# Has the program out for a while on screens that nobody sees, Xvfb and a headless Sway, and fails if it
# goes away or says that something broke. Everything it uses is its own: it can run beside a real session.
#   scripts/try-screen.sh PROGRAM
set -eu
program=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
# Seconds on the screen.
STAY=${STAY:-15}

work=$(mktemp -d)
screen=
pet=
stop() {
  [ -z "$pet" ] || kill "$pet" 2>/dev/null || true
  [ -z "$screen" ] || kill "$screen" 2>/dev/null || true
  pet='' screen=''
}
trap 'stop; rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

fresh() {
  home=$work/$1
  mkdir -p "$home/run"
  chmod 700 "$home/run"
  export HOME="$home" XDG_RUNTIME_DIR="$home/run" XDG_CONFIG_HOME="$home/config"
  export XDG_STATE_HOME="$home/state" XDG_CACHE_HOME="$home/cache" XDG_DATA_HOME="$home/data"
  unset DISPLAY WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS PULSE_SERVER
}

wait_for() {
  for _ in $(seq 50); do
    "$@" && return 0
    sleep 0.2
  done
  echo "try-screen: the screen did not come up" >&2
  return 1
}

stays() {
  # A session bus of its own, which goes away with it.
  dbus-run-session -- "$program" start >"$home/out.txt" 2>&1 &
  pet=$!
  sleep "$STAY"
  if ! kill -0 "$pet" 2>/dev/null; then
    cat "$home/out.txt" "$XDG_STATE_HOME"/desk-buddy/*.txt 2>/dev/null || true
    echo "FAIL  it did not stay on $1" && exit 1
  fi
  if grep -rqE 'panicked|stopped:' "$home/out.txt" "$XDG_STATE_HOME" 2>/dev/null; then
    cat "$home/out.txt" "$XDG_STATE_HOME"/desk-buddy/*.txt 2>/dev/null || true
    echo "FAIL  something broke on $1" && exit 1
  fi
  "$program" quit
  wait "$pet" || true
  echo "ok    it stays on $1 and leaves when told"
}

fresh xvfb
Xvfb -displayfd 3 -screen 0 1280x720x24 -nolisten tcp 3>"$work/display" 2>"$work/xvfb.log" &
screen=$!
wait_for test -s "$work/display"
DISPLAY=:$(cat "$work/display")
export DISPLAY
stays Xvfb
stop

fresh sway
# Sway leaves its socket in the runtime folder, which is new and empty.
printf 'output * resolution 1280x720\n' >"$work/sway.conf"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
  sway -c "$work/sway.conf" >"$work/sway.log" 2>&1 &
screen=$!
has_socket() { [ -S "$XDG_RUNTIME_DIR/wayland-1" ]; }
wait_for has_socket || { cat "$work/sway.log" && exit 1; }
export WAYLAND_DISPLAY=wayland-1
stays Sway
