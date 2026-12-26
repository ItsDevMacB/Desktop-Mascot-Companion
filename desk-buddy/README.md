# Desk Buddy

A pixel pet that lives loose on your screen. It takes out its laptop when you type, dances to your
music, puts on 3D glasses when you watch a video, cooks while Claude Code is cooking, and has plenty
of plans of its own. Pick it up and throw it: every edge of the screen brings it back in a different
way.

![Some of the things it does](screenshots/acts.webp)

## Plugin

| Field | Value |
| --- | --- |
| ID | `itsdevmacb/desk-buddy` |
| Entries | Bar widget: `face`; panel: `panel`; service: `senses`; layers: `pet`, `grip` |

## Requirements

- Noctalia 5.5.0 or newer.
- `python3`, 3.9 or newer, standard library only. Without it the pet still lives on your screen and
  answers to clicks, but it cannot be picked up or see you type.
- Only for typing along, which is on by default: permission to read your input devices. On most
  distributions that means `sudo usermod -aG input $USER` and logging in again. Members of that group
  can read every key you press with any program, so only do it if you are comfortable with that.

## Usage

Enable the plugin and it drops in. That is all it needs.

| Do this | And |
| --- | --- |
| Click it | It does a trick. Click it many times in a row and it gets dizzy. |
| Drag it | It dangles from your hand. Let go gently and it drops; swing it and it flies. |
| Draw circles with it | It gets very dizzy. |
| Throw it out through the top | It comes back by parachute, or by flying saucer if you threw it hard. |
| Throw it out through the bottom | A periscope checks that the coast is clear, then it comes back by jetpack. |
| Throw it out through a side | It peeks in from that side, or flies around the world on a paper plane. |
| Stroke it with the pointer | It likes that. |
| Right-click it | Opens the panel. |

Would you rather keep it in sight? With *Bounce off the edges* the screen has walls, and it bounces
off all four.

![Ways out, ways back and ways to get around](screenshots/trips.webp)

What it notices by itself:

- **Typing.** Shortcuts do not count. It types at your pace, and the laptop catches fire if you keep
  going for a minute without a break.
- **Music and videos**, from whatever media player is active. It can tell a song from a video by the
  player and the address.
- **You being away.** It sleeps until you are back.
- **The computer**: a processor working hard makes it sweat, a battery running out makes it faint, and
  plugging the charger in plugs it in too.
- **Claude Code**, or any other coding agent. See below.

### While Claude Code works

When a Claude Code session is busy, the pet gets to work as well, and takes the words next to the
spinner literally: it cooks, brews, forges, conjures, hatches an egg or jams on the guitar, with a tag
over its head that says so. If a session is waiting for you, it holds up a sign. When the work is
done it celebrates and tells you how long it took.

![At work](screenshots/jobs.webp)

There is nothing to set up. Claude Code keeps a small status file for every running session, and that
is what the pet looks at. The file does not say which word Claude Code is showing at the moment, so
the pet picks its own. For other agents, or any long job, see `agent` under IPC.

### The panel

Right-click the pet, or click its face in the bar:

- **Play**: all its tricks, jobs and trips, one click each.
- **Look**: size, coat, hats and glasses.
- **Habits**: how lively it is, from *Minimal* to *High*, and what it may and may not do.

![The panel](screenshots/panel.webp)

Everything you change shows on the pet at once, and is saved after the panel closes. The panel can be
opened from anywhere, which makes for a good keyboard shortcut:

```sh
noctalia msg panel-toggle itsdevmacb/desk-buddy:panel
```

Add the `face` bar widget to see its face in the bar, open the panel with a click and send it away
or call it back with a right click. It is also what lets the pet dance to the actual beat; without
the widget it keeps its own tempo.

## Settings

| Setting | Type | Default | Description |
| --- | --- | --- | --- |
| `size` | `select` | `medium` | How big it is: `small`, `medium`, `large` or `huge`. |
| `coat` | `color` | `#d97757` | Color of its coat. The shadows follow. |
| `hat` | `select` | `none` | `cap`, `beanie`, `tophat`, `crown`, `sombrero`, `party` or `santa`. |
| `glasses` | `select` | `none` | `round`, `square`, `shades`, `hearts` or `monocle`. |
| `pace` | `select` | `medium` | How often it does things on its own: `minimal`, `low`, `medium` or `high`. |
| `walls` | `bool` | `false` | Keeps it on the screen: it bounces off the edges instead of leaving. |
| `follow_claude` | `bool` | `true` | Works along with your Claude Code sessions. |
| `captions` | `bool` | `true` | Shows the tag over its head. |
| `watch_typing` | `bool` | `true` | Types along with you. Counts the keys that write; shortcuts are ignored. |
| `roams` | `bool` | `true` | Goes for walks, flights and other trips on its own. |
| `falls` | `bool` | `true` | Falls to the floor when you let go. Off, it stays wherever you leave it. |
| `sleep_after` | `int` | `5` | Minutes without you before it falls asleep. |
| `above_fullscreen` | `bool` | `false` | Shows it above fullscreen windows too. |
| `monitor` | `string` | empty | Connector it lives on, such as `DP-1`. Empty picks the one you are using when it first comes out. |
| `floor_offset` | `int` | `0` | Raises the floor by this many pixels. A bar along the bottom counts already. |

The `face` widget has one more:

| Setting | Type | Default | Description |
| --- | --- | --- | --- |
| `audio_spectrum` | `bool` | `true` | Finds the beat of the music. |

## IPC

```sh
noctalia msg plugin itsdevmacb/desk-buddy:senses all <event> [payload]
```

| Event | Payload | Effect |
| --- | --- | --- |
| `show`, `hide`, `toggle` | | Calls it back or sends it away. |
| `quiet` | `on`, `off` or nothing to toggle | Lets it sleep. |
| `trick` | `wave`, `love`, `leap`, `stretch`, `code`, `paint`, `coffee`, `fish`, `butterfly`, `sun`, `stars`, `cheer`, `gloom`, `startle`, `dizzy`, `charge` | Does it once. |
| `trick` | `cook`, `brew`, `jam`, `forge`, `conjure`, `sprout`, `hatch`, `levitate` | Does that job for a while. |
| `trick` | `stroll`, `run`, `flip`, `skate`, `balloon`, `umbrella`, `cape`, `climb`, `chase`, `bounce`, `peek`, `parachute`, `saucer`, `meteor`, `jetpack`, `plane` | Goes on that trip. |
| `agent` | `working`, `waiting`, `done`, `failed`, `idle` | Follows a coding agent or any long job. |
| `settings` | | Opens its settings. |

`agent` is meant for hooks and scripts. While something is `working` the pet works too, when it is
`waiting` for you it holds up a sign, and it celebrates or mopes when the job is `done` or `failed`:

```sh
make && s=done || s=failed; noctalia msg plugin itsdevmacb/desk-buddy:senses all agent $s
```

After 15 minutes without news it takes the job for dead, so say `working` again now and then if yours
takes longer.

## Notes

- **Network:** none.
- **Processes:** `helper/senses.py`, for as long as the plugin is enabled. It serves a blank pixel over
  a private socket in `$XDG_RUNTIME_DIR`, which is how Noctalia plugins get to report drags. After the
  panel closes, `noctalia msg config-set` runs to save what you changed.
- **Keyboard:** with `watch_typing` on, that helper also reads your keyboards from `/dev/input`, also
  while the screen is locked. It stops as soon as you turn the setting off, hide the pet or let it
  sleep. It looks at each key code only to tell the keys that write from shortcuts and all the rest,
  and passes on nothing but how many there were, every half a second, which is too coarse to tell the
  rhythm of your typing. It keeps no codes, except which of Ctrl, Alt and Super are being held down,
  and stores nothing.
- **Files read:** with `follow_claude` on, the session files in `~/.claude/sessions` (or in
  `$CLAUDE_CONFIG_DIR`), of which only the status and the start time of the process are used, and
  `/proc/<pid>/stat` to tell a session that is running from one that crashed. Never your
  conversations. Also `/sys/class/power_supply`, for the battery.
- **Files written:** in the plugin's data directory, `place.json`, where you left it, and
  `wishes.json`, whether it is hidden or sleeping.
- **From Noctalia:** what the media player says it is playing, how busy the processor is, whether you
  are away, and the loudness of the bass. Nothing is recorded.
- **Clicks** go through everywhere but on its body, and it never takes the keyboard focus.

Desk Buddy is an unofficial, non-commercial fan tribute to the little creature of Claude Code. It is
not made, endorsed or supported by Anthropic. Claude is a trademark of Anthropic. The MIT license
covers the code of this plugin, not the character.
