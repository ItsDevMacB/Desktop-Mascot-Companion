# Desk Buddy for Windows 11 and Linux

The same pet as the Noctalia plugin, as a single native program written in Rust. On Windows 11 it comes with
an installer (`DeskBuddy-Setup.exe`); on Linux, `install.sh` or a package: see the [main page](../README.md).
What follows about Windows holds on Linux too, where the desktop has the same thing.

- Right click the pet, or click its icon by the clock, for the menu. At first Windows 11 keeps the icon
  behind the ^ arrow.
- `Ctrl + Alt + Shift + M` hides it and brings it back.
- Drag it, throw it, stroke it. Its trips and tricks are the ones in the [plugin](../desk-buddy). With
  several monitors, drop it on the one you want it on.
- It starts with Windows from the first time you run it. Turn that off in the menu, under *Habits*.
- It tells you when there is a newer version, and updates itself if you say yes.

The menu follows the theme, the accent colour and the language of Windows (English or Spanish), and
works with the keyboard as well.

The program is not signed. SmartScreen may warn you when you open it: *More info*, *Run anyway*. If you have
Smart App Control on, Windows does not open it at all, and it has no exceptions for a single program: it
would have to be off, which leaves the whole computer with one protection less.

## What it notices

| When you | It |
| --- | --- |
| write | takes out its laptop and types along. Shortcuts do not count |
| listen to music | puts its headphones on and dances to the beat |
| watch a video | puts its 3D glasses on and brings popcorn |
| work with Claude Code, in PowerShell, cmd or any other terminal | cooks, forges or does magic while it works, holds up a sign when it needs you and cheers when it is done |
| leave | falls asleep |

Music and videos come from any player that shows up in the media controls of Windows, such as Spotify,
and from Chrome, Edge, Firefox and other browsers. There it tells YouTube from YouTube Music by the title
of the window, and a music video from any other by its own. It also knows VLC, Winamp, MusicBee, AIMP,
MPC and a few more, which tell Windows nothing.

What it cannot notice:

- What you write in the window of a program that runs as administrator. Windows keeps it from the rest.
- Claude Code inside of WSL, which keeps its files in another system.
- The beat of a player that takes the sound card for itself. It dances at its own tempo then.

## What it looks at

- **Keyboard**, with *Type along with you* on and the pet awake and on the screen: Windows tells it each
  key, which it only uses to tell writing from shortcuts. It keeps a count, never which keys, and
  installs no hook.
- **Media**: the title, artist, album and app in the media controls of Windows, and the titles of your
  windows, every two seconds. It keeps none of it.
- **Sound**, only while there is music and the pet is awake and on the screen: what the computer plays, never
  the microphone. It works out how much louder it gets from one moment to the next, for a few seconds, and
  forgets the rest. Nothing is recorded.
- **Claude Code**: the status in `%USERPROFILE%\.claude\sessions\*.json`. Never your conversations.
- **Files**: it writes its settings and a short log of errors to `%APPDATA%\DeskBuddy`. To start with
  Windows, it copies itself to `%LOCALAPPDATA%\DeskBuddy` and adds a `DeskBuddy` value to your `Run`
  key. It does not use the network.

## Orders

```
desk-buddy.exe trick cook
desk-buddy.exe agent working     (or waiting, done, failed, idle)
desk-buddy.exe show | hide | toggle | quiet on | quiet off | menu | quit
```

## How it is made

How the pet thinks, moves and looks is in `../desk-buddy/lib` and `../desk-buddy/pet.luau`, which go
inside the program and run on an embedded [Luau](https://luau.org). Whatever is fixed there is fixed
in both. The rest is Rust over the Windows API: no browser and no toolkit.

| In `src/` | What it does |
| --- | --- |
| `main.rs`, `app.rs` | Start it, and the loop that gives each part its turn |
| `script.rs`, `prelude.luau` | Run the scripts of the plugin |
| `screen.rs`, `pet.rs` | Monitors, see-through windows and the pet on them |
| `senses.rs` | Typing, battery, processor and whether you are away |
| `media.rs`, `others.rs` | What is playing, and what the windows of other programs tell |
| `ears.rs`, `rhythm.rs` | Listen to the music and find its beat |
| `claude.rs` | What Claude Code is up to |
| `panel.rs`, `page.rs`, `paint.rs` | The menu, what is in it and what it is painted with |
| `shell.rs`, `startup.rs` | Messages, the icon by the clock and starting with Windows |
| `config.rs`, `text.rs`, `journal.rs` | Settings, translations and the log |
| `selftest.rs` | Everything it can do, from beginning to end, without showing it |

Build it on Windows with `cargo build --release`, and test it with `cargo test --release` and
`desk-buddy.exe selftest FOLDER`, which leaves pictures in that folder.

`tests/live.ps1` takes over a whole desktop to try it as a person would: the mouse, the keyboard, browsers,
players, resolutions and the real Claude Code. It is only for machines that are thrown away afterwards, so
it runs on GitHub: `gh workflow run release.yml`.

If something is wrong, look at `%APPDATA%\DeskBuddy\log.txt`. With `DESK_BUDDY_TRACE=1` in its environment
it also writes down there what it notices and does, the titles of what you play included.
