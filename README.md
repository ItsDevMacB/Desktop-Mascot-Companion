# Desktop Mascot Companion

Desk Buddy, a pixel pet that lives loose on your screen: it types along with you, dances to your
music, works while Claude Code works, and always finds a way back when you throw it out.

- [`desk-buddy/`](desk-buddy) is the plugin for Noctalia 5.5.0 or newer, on Linux.
- [`app/`](app) is the program for Windows 11 and for any Linux, in Rust. It runs the same animations.

## Install

- **Windows 11:** download `DeskBuddy-Setup.exe` from the
  [latest release](https://github.com/ItsDevMacB/Desktop-Mascot-Companion/releases/latest) and open it.
- **Linux, any distribution:**
  `curl -sSfL https://raw.githubusercontent.com/ItsDevMacB/Desktop-Mascot-Companion/main/install.sh | sh`
  The release also has `.deb`, `.rpm` and Arch packages.

It tells you when there is a newer version and updates if you say yes.
- [`tests/`](tests) has the tests of what they share and of the plugin: `LUAU=/path/to/luau tests/run.sh`
  and `python3 tests/test_senses.py`. Those of the program for Windows are with it.

This is a fan project, not for profit. It is not made, endorsed or sponsored by Anthropic, and the
MIT license covers the code, not the character or any trademark.
