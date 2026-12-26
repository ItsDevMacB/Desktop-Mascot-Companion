"""Tests for the companion process: python3 -B tests/test_senses.py"""

import importlib.util
import os
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

HELPER = Path(__file__).parent.parent / "desk-buddy" / "helper" / "senses.py"
SPEC = importlib.util.spec_from_file_location("senses", HELPER)
assert SPEC and SPEC.loader
senses = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(senses)

KEY_EVENT, SYNC_EVENT = 1, 0
# Sent along with every key; its value is the scan code, which also tells which key it was.
MISC_EVENT, SCAN_CODE = 4, 4


def event(kind: int, code: int, value: int) -> bytes:
    return struct.pack("llHHi", 0, 0, kind, code, value)


class CompanionTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = os.path.join(directory.name, "s.sock")

    def start(self, *extra: str) -> subprocess.Popen[str]:
        process = subprocess.Popen(
            [sys.executable, "-I", str(HELPER), "--socket", self.path, *extra],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )

        def stop() -> None:
            process.kill()
            process.wait()
            for stream in (process.stdout, process.stderr):
                if stream and not stream.closed:
                    stream.close()

        self.addCleanup(stop)
        assert process.stdout
        self.assertEqual(process.stdout.readline(), "ready\n")
        return process

    def connect(self) -> socket.socket:
        client = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        self.addCleanup(client.close)
        client.connect(self.path)
        client.settimeout(2)
        return client

    def test_serves_one_opaque_sealed_pixel(self) -> None:
        self.start()
        client = self.connect()
        client.send(struct.pack("<2I", 1, 1))
        message, fds, _flags, _address = socket.recv_fds(client, 64, 1)
        self.assertEqual(struct.unpack("<4I", message), (1, 0, 1, 1))
        self.assertEqual(os.pread(fds[0], 16, 0), bytes((0, 0, 0, 255)))
        with self.assertRaises(OSError):
            os.ftruncate(fds[0], 0)
        os.close(fds[0])
        client.send(struct.pack("<2I", 2, 0))
        self.assertEqual(struct.unpack("<2I", client.recv(64)), (2, 0))

    def test_socket_is_private_and_removed_on_exit(self) -> None:
        process = self.start()
        self.assertEqual(os.stat(self.path).st_mode & 0o777, 0o600)
        process.send_signal(signal.SIGTERM)
        self.assertEqual(process.wait(2), 0)
        self.assertFalse(os.path.exists(self.path))

    def test_survives_garbage_and_replaces_a_stale_socket(self) -> None:
        stale = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        stale.bind(self.path)
        stale.close()
        process = self.start()
        for junk in (b"x", b"\xff" * 8, struct.pack("<2I", 1, 99)):
            client = self.connect()
            client.send(junk)
            self.assertEqual(client.recv(64), b"")
        self.assertIsNone(process.poll())

    def test_told_to_leave_it_does_not_touch_the_path_of_the_next_one(self) -> None:
        process = self.start()
        self.connect().send(struct.pack("<2I", senses.LEAVE, 0))
        self.assertEqual(process.wait(2), 0)
        self.assertTrue(os.path.exists(self.path))

    def test_a_newer_companion_takes_over_from_the_one_before(self) -> None:
        first = self.start()
        self.start()
        self.assertEqual(first.wait(2), 0)
        client = self.connect()
        client.send(struct.pack("<2I", 1, 1))
        self.assertEqual(len(client.recv(64)), 16)

    def test_too_many_clients_do_not_bring_it_down(self) -> None:
        process = self.start()
        clients = [self.connect() for _ in range(senses.MAX_CLIENTS + 3)]
        self.assertEqual(clients[-1].recv(64), b"")
        clients[0].send(struct.pack("<2I", 1, 1))
        self.assertEqual(len(clients[0].recv(64)), 16)
        self.assertIsNone(process.poll())

    def test_ends_when_noctalia_stops_listening(self) -> None:
        process = self.start()
        assert process.stdout
        process.stdout.close()
        self.assertEqual(process.wait(2), 0)

    def test_sleeps_when_there_is_nothing_to_do(self) -> None:
        process = self.start()

        def switches() -> str:
            status = Path(f"/proc/{process.pid}/status").read_text(encoding="ascii")
            return next(line for line in status.splitlines() if line.startswith("voluntary_ctxt"))

        time.sleep(0.2)
        before = switches()
        time.sleep(1)
        self.assertEqual(before, switches())


class TypingTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.companion = senses.Companion(os.path.join(directory.name, "s.sock"), False)
        self.addCleanup(os.close, self.companion.frame)
        self.addCleanup(self.companion.server.close)
        self.reader, self.writer = os.pipe()
        self.addCleanup(os.close, self.writer)
        self.companion.keyboards[self.reader] = "test"
        self.companion.poller.register(self.reader)

    def test_counts_presses_and_nothing_else(self) -> None:
        held, released = 2, 0
        os.write(
            self.writer,
            event(KEY_EVENT, 30, 1)
            + event(SYNC_EVENT, 0, 0)
            + event(KEY_EVENT, 30, held)
            + event(KEY_EVENT, 30, released)
            + event(KEY_EVENT, 48, 1),
        )
        self.companion.count(self.reader, 1.0)
        self.assertEqual(self.companion.pressed, 2)

    def test_shortcuts_and_keys_that_write_nothing_do_not_count(self) -> None:
        ctrl, one, escape, altgr, q = 29, 2, 1, 100, 16

        def keys(*pairs: tuple[int, int]) -> bytes:
            return b"".join(event(KEY_EVENT, code, state) for code, state in pairs)

        count, held = senses.writing_presses(keys((ctrl, 1), (one, 1), (one, 0)), frozenset())
        self.assertEqual((count, held), (0, frozenset({ctrl})))
        self.assertEqual(senses.writing_presses(keys((one, 1)), held)[0], 0)
        count, held = senses.writing_presses(keys((ctrl, 0), (one, 1), (escape, 1)), held)
        self.assertEqual((count, held), (1, frozenset()))
        self.assertEqual(senses.writing_presses(keys((altgr, 1), (q, 1)), frozenset())[0], 1)

    def test_an_unplugged_keyboard_is_forgotten(self) -> None:
        with mock.patch.object(senses.os, "read", side_effect=OSError):
            self.companion.count(self.reader, 1.0)
        self.assertEqual(self.companion.keyboards, {})

    def test_a_report_does_not_tell_when_a_key_was_pressed(self) -> None:
        # Whenever that was, the report waits for a clock of its own to strike.
        strike = 20 * senses.BATCH_SECONDS
        for moment in (strike - 0.49, strike - 0.2, strike - 0.01):
            os.write(self.writer, event(KEY_EVENT, 30, 1))
            with mock.patch("builtins.print") as printed:
                self.companion.count(self.reader, moment)
                self.companion.flush(moment)
                self.companion.flush(strike - 0.001)
                printed.assert_not_called()
                self.assertLessEqual(self.companion.timeout(moment), (strike - moment) * 1000 + 2)
                self.companion.flush(strike)
                printed.assert_called_once_with("k 1", flush=True)

    def test_reports_in_batches(self) -> None:
        with mock.patch("builtins.print") as printed:
            for moment in (10.0, 10.1, 10.3, 10.6):
                self.companion.flush(moment)
                os.write(self.writer, event(KEY_EVENT, 30, 1))
                self.companion.count(self.reader, moment)
            self.companion.flush(11.0)
            self.companion.flush(11.5)
        self.assertEqual([call.args[0] for call in printed.call_args_list], ["k 3", "k 1"])


if __name__ == "__main__":
    unittest.main()
