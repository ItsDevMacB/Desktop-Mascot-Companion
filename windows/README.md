# Desk Buddy for Windows 11

The same pet as the Noctalia plugin, as a single native program written in Rust. There is nothing to
install: run `desk-buddy.exe` and it drops in.

- Right click the pet, or click its icon by the clock, for the menu.
- `Ctrl + Alt + Shift + M` hides it and brings it back.
- It starts with Windows from the first time you run it. Turn that off in the menu, under *Habits*.
- Drag it, throw it, stroke it. Its trips and tricks are the ones in the [plugin](../desk-buddy).

The menu follows the theme, the accent colour and the language of Windows (English or Spanish), and
works with the keyboard as well.

## How it is made

How the pet thinks, moves and looks is in `../desk-buddy/lib` and `../desk-buddy/pet.luau`, which go
inside the program and run on an embedded [Luau](https://luau.org). Whatever is fixed there is fixed
in both. The rest is Rust over the Windows API: no browser and no toolkit.

| File | What it does |
| --- | --- |
| `src/app.rs` | The loop that gives each part its turn |
| `src/script.rs`, `src/prelude.luau` | Run the scripts of the plugin |
| `src/screen.rs` | Monitors and the see-through windows |
| `src/senses.rs` | Typing, media, battery, processor, idle time and Claude Code |
| `src/panel.rs` | The menu |
| `src/shell.rs` | Messages, the icon by the clock, starting up with Windows |

Build it on Windows with `cargo build --release`.

## Orders

```
desk-buddy.exe trick cook
desk-buddy.exe agent working     (or waiting, done, failed, idle)
desk-buddy.exe show | hide | toggle | quiet on | quiet off | menu | quit
```

## What it looks at

- **Keyboard**, with *Type along with you* on and the pet awake and on the screen: Windows tells it each
  key, which it only uses to tell writing from shortcuts. It keeps a count, never which keys, and
  installs no hook.
- **Claude Code**: the status in `%USERPROFILE%\.claude\sessions\*.json`. Never your conversations.
- **Media**: the title, artist, album and app that Windows shows in its own media controls.
- **Files**: it writes its settings and a short error log to `%APPDATA%\DeskBuddy`. To start with
  Windows, it copies itself to `%LOCALAPPDATA%\DeskBuddy` and adds a `DeskBuddy` value to your `Run`
  key. It does not use the network.

It keeps its own tempo when it dances: following the beat, as the plugin does, is not in this version.
