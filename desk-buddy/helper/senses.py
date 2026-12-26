#!/usr/bin/env python3
"""Companion of the Desk Buddy plugin. Standard library only; no network, and no files but a socket.

It does two small jobs Noctalia's plugin API leaves to a companion process:

1. Serves one blank frame over the `ui.pixelStream` socket protocol. That is the only control that
   reports presses, drags and releases, which is what lets you pick the pet up and throw it.

2. With --typing, counts the keys that write. To tell them from shortcuts and from the rest it has
   to look at each key code for as long as it takes to sort it. Of the codes it keeps none, except
   which of Ctrl, Alt and Super are being held down. Only a count comes out, when a clock of its
   own strikes, so it does not tell when each key was pressed. Nothing leaves the machine.

There is one per session: a new one asks the one before it to leave.

Lines on stdout:  "ready"  the socket is listening
                  "denied" --typing was asked for, but no keyboard can be read
                  "k N"    N writing keys were pressed since the last line
"""

from __future__ import annotations

import argparse
import fcntl
import glob
import os
import select
import signal
import socket
import struct
import sys
import time

# Pixel stream protocol: little-endian u32 fields.
HELLO, REQUEST = 1, 2
BUFFER, FRAME = 1, 2
VERSION = 1
# Not part of it. This is what a new companion says to the one it takes over from.
LEAVE = 0xDE5CB0DD

# Noctalia opens one connection per monitor the pet is on, which is one.
MAX_CLIENTS = 8

# struct input_event: two longs of time, a 16-bit type, a 16-bit code and a 32-bit value. The type
# is read by itself; code and value only for key events.
TIME_SIZE = 2 * struct.calcsize("l")
EVENT_TYPE = struct.Struct(f"{TIME_SIZE}xH6x")
KEY = struct.Struct("=Hi")
KEY_AT = TIME_SIZE + 2
EV_KEY = 1
RELEASE, PRESS = 0, 1

# Held down, these make the next key a shortcut: both Ctrl, left Alt and both Super. Right Alt is
# left out on purpose, many layouts write with it (AltGr).
SHORTCUT_KEYS = frozenset({29, 97, 56, 125, 126})
# The keys that write or erase: digits, letters, punctuation, space, Enter and Backspace.
WRITING_KEYS = frozenset({*range(2, 15), *range(16, 29), *range(30, 42), *range(43, 54), 57, 86})
READ_EVENTS = 64

# A keyboard is whatever has the letter A, the space bar and Enter.
KEYBOARD_KEYS = (30, 57, 28)

# The presses are reported when a clock strikes, every this many seconds, and never on their own:
# enough to type along, too coarse to tell the rhythm of what is being typed.
BATCH_SECONDS = 0.5
RESCAN_SECONDS = 15


def blank_frame() -> int:
    """A sealed memfd holding a single opaque pixel. The plugin draws it fully transparent."""
    fd = os.memfd_create("desk-buddy", os.MFD_CLOEXEC | os.MFD_ALLOW_SEALING)
    os.write(fd, bytes((0, 0, 0, 255)))
    fcntl.fcntl(fd, fcntl.F_ADD_SEALS, fcntl.F_SEAL_SHRINK)
    return fd


def is_keyboard(event_name: str) -> bool:
    try:
        with open(f"/sys/class/input/{event_name}/device/capabilities/key", encoding="ascii") as file:
            words = [int(word, 16) for word in file.read().split()]
    except (OSError, ValueError):
        return False
    # The kernel prints one hexadecimal word per long, the most significant first.
    bits_per_word = struct.calcsize("l") * 8
    words.reverse()
    return all(
        key // bits_per_word < len(words) and words[key // bits_per_word] >> key % bits_per_word & 1
        for key in KEYBOARD_KEYS
    )


def writing_presses(data: bytes, held: frozenset[int]) -> tuple[int, frozenset[int]]:
    """How many keys wrote something, and which shortcut keys are still down afterwards."""
    count = 0
    for index, (kind,) in enumerate(EVENT_TYPE.iter_unpack(data)):
        if kind != EV_KEY:
            continue
        code, state = KEY.unpack_from(data, index * EVENT_TYPE.size + KEY_AT)
        if code in SHORTCUT_KEYS:
            held = held - {code} if state == RELEASE else held | {code}
        elif state == PRESS and not held and code in WRITING_KEYS:
            count += 1
    return count, held


class Companion:
    def __init__(self, path: str, counts_keys: bool) -> None:
        self.path = path
        self.counts_keys = counts_keys
        self.poller = select.poll()
        self.frame = blank_frame()
        self.clients: dict[int, socket.socket] = {}
        # Clients that already have the picture.
        self.served: set[int] = set()
        self.keyboards: dict[int, str] = {}
        # Shortcut keys being held, per keyboard.
        self.held: dict[int, frozenset[int]] = {}
        self.relieve()
        self.server = self.listen()
        self.inode = os.stat(path).st_ino
        self.is_relieved = False
        self.pressed = 0
        self.due = 0.0
        self.scanned_at = 0.0
        self.poller.register(self.server.fileno(), select.POLLIN)
        # No events asked for: this only wakes up when Noctalia closes the other end.
        self.poller.register(sys.stdout.fileno(), 0)

    def relieve(self) -> None:
        """Tells the companion that is already there, if there is one, that it can go."""
        with socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET | socket.SOCK_CLOEXEC) as client:
            client.setblocking(False)
            try:
                client.connect(self.path)
                client.send(struct.pack("<2I", LEAVE, 0))
            except OSError:
                pass

    def listen(self) -> socket.socket:
        try:
            os.unlink(self.path)
        except FileNotFoundError:
            pass
        server = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET | socket.SOCK_CLOEXEC)
        previous_mask = os.umask(0o177)
        try:
            server.bind(self.path)
        finally:
            os.umask(previous_mask)
        server.listen(4)
        return server

    def close(self) -> None:
        # The path belongs to whoever sent it away, or to a newer companion that is already there.
        if self.is_relieved:
            return
        try:
            if os.stat(self.path).st_ino == self.inode:
                os.unlink(self.path)
        except OSError:
            pass

    # ── Pixel stream ─────────────────────────────────────────────────────────

    def accept(self) -> None:
        client, _ = self.server.accept()
        credentials = client.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("3i"))
        _pid, uid, _gid = struct.unpack("3i", credentials)
        if uid != os.getuid() or len(self.clients) >= MAX_CLIENTS:
            client.close()
            return
        client.setblocking(False)
        self.clients[client.fileno()] = client
        self.poller.register(client.fileno(), select.POLLIN)

    def drop(self, fd: int) -> None:
        self.poller.unregister(fd)
        self.served.discard(fd)
        self.clients.pop(fd).close()

    def answer(self, fd: int) -> None:
        client = self.clients[fd]
        try:
            message = client.recv(64)
            kind, value = struct.unpack("<2I", message)
        except (OSError, struct.error):
            self.drop(fd)
            return
        try:
            if kind == HELLO and value == VERSION:
                socket.send_fds(client, [struct.pack("<4I", BUFFER, 0, 1, 1)], [self.frame])
            elif kind == REQUEST:
                # The picture never changes, so only the first request of a connection is answered.
                if fd not in self.served:
                    self.served.add(fd)
                    client.send(struct.pack("<2I", FRAME, 0))
            elif kind == LEAVE:
                self.is_relieved = True
            else:
                self.drop(fd)
        except OSError:
            self.drop(fd)

    # ── Keyboards ────────────────────────────────────────────────────────────

    def scan(self, now: float) -> None:
        self.scanned_at = now
        known = set(self.keyboards.values())
        for path in glob.glob("/dev/input/event*"):
            if path in known or not is_keyboard(os.path.basename(path)):
                continue
            try:
                fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_CLOEXEC)
            except OSError:
                continue
            self.keyboards[fd] = path
            self.poller.register(fd, select.POLLIN)

    def unplug(self, fd: int) -> None:
        self.poller.unregister(fd)
        os.close(fd)
        del self.keyboards[fd]
        self.held.pop(fd, None)

    def count(self, fd: int, now: float) -> None:
        try:
            data = os.read(fd, EVENT_TYPE.size * READ_EVENTS)
        except BlockingIOError:
            return
        except OSError:
            self.unplug(fd)
            return
        count, self.held[fd] = writing_presses(data, self.held.get(fd, frozenset()))
        if self.pressed == 0:
            self.due = (now // BATCH_SECONDS + 1) * BATCH_SECONDS
        self.pressed += count

    def flush(self, now: float) -> None:
        if self.pressed > 0 and now >= self.due:
            print(f"k {self.pressed}", flush=True)
            self.pressed = 0

    # ── Loop ─────────────────────────────────────────────────────────────────

    def timeout(self, now: float) -> int | None:
        """Milliseconds until there is something to do, or None to sleep until something happens."""
        if self.pressed > 0:
            return max(1, int((self.due - now) * 1000) + 1)
        if self.counts_keys:
            return RESCAN_SECONDS * 1000
        return None

    def run(self) -> None:
        print("ready", flush=True)
        if self.counts_keys:
            self.scan(time.monotonic())
            if not self.keyboards:
                print("denied", flush=True)
        while not self.is_relieved:
            for fd, events in self.poller.poll(self.timeout(time.monotonic())):
                if fd == sys.stdout.fileno():
                    return
                if fd == self.server.fileno():
                    self.accept()
                elif fd in self.clients:
                    self.answer(fd)
                elif fd in self.keyboards:
                    if events & select.POLLIN:
                        self.count(fd, time.monotonic())
                    else:
                        self.unplug(fd)
            now = time.monotonic()
            self.flush(now)
            if self.counts_keys and now - self.scanned_at >= RESCAN_SECONDS:
                self.scan(now)


def main() -> None:
    parser = argparse.ArgumentParser(description="Companion of the Desk Buddy plugin")
    parser.add_argument("--socket", required=True, help="path of the pixel stream socket")
    parser.add_argument("--typing", action="store_true", help="count key presses")
    options = parser.parse_args()

    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    signal.signal(signal.SIGINT, lambda *_: sys.exit(0))
    companion = Companion(options.socket, options.typing)
    try:
        companion.run()
    except BrokenPipeError:
        pass
    finally:
        companion.close()


if __name__ == "__main__":
    main()
