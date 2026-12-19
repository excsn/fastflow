# Shortcuts

Every hotkey is ⌃⌥⌘ (Control, Option and Command) plus a letter. They work from any app and need no extra permission.

| keys | does |
|---|---|
| ⌃⌥⌘R | start or stop recording |
| ⌃⌥⌘K | Keep: toggle a range that plays at full speed however idle it looks |
| ⌃⌥⌘X | Cut: toggle a range that plays fast even while you type |
| ⌃⌥⌘M | Chapter: mark this moment as a chapter in the rendered mp4 |
| ⌃⌥⌘F | Frame: toggle pinning the camera to the window it is on |

The marker keys only work while recording. Keep, Cut and Frame start a range on the first press and end it on the second. A range left open runs to the end of the recording. A Cut still plays the range at idle speed rather than removing it.

Markers are stored in the recording's `input.jsonl`, so they apply again on every re-render. Editing or deleting those lines changes the next render.

## Menu bar

| item | does |
|---|---|
| Start Recording / Stop Recording | the same as ⌃⌥⌘R |
| Rendering… / Last render | the current render's progress. When idle, the last result |
| Show Last Render | reveals `render.mp4` in Finder |
| Compose… | picks slices of a recording and renders mp4, GIF and WebP outputs from them |
| Settings… | edits the defaults for new recordings. Apply to Last Recording also updates the newest one's preview |
| Screen Recording / Input Monitoring | shown while a grant is missing, opens the setup window |
| Quit | stops any recording cleanly first |

## Compose… slice track

A recording starts with `slice-1` covering the whole recording. `render` plays it. Drag its edges to change its range. The track always keeps an empty lane below the slices for adding `slice-2` and the rest.

| on the track | does |
|---|---|
| drag across empty track | make a new slice |
| click empty track | deselect and play the whole recording from there |
| click a slice | select it and loop it |
| drag a slice's edge | move its start or end |
| drag the middle of a slice | move it without changing its length |
| double-click a slice | add it to the end of the chosen output. If the output already plays it, take it out |
| Delete | remove the selected slice |

A number after a slice's name is its place in the chosen output. Slices that output does not play are dimmed.

The bar under the player shows how far playback is through the selected slice, the whole recording or the output being played. Drag it to move the player.

| in the lists | does |
|---|---|
| double-click a name in Slices | rename the slice |
| Delete in Slices | remove the slice from the recording and from every output |
| drag a row from Slices to the play list | put it in the chosen output at that place. A slice already there moves |
| drag a row within the play list | change the playing order |
| Delete in the play list | take the slice out of the chosen output |

An output whose play list is empty plays the whole recording. A file with no slices at all gets `slice-1` covering the whole recording when it is opened. Its empty outputs then play it.

## Command line

| command | does |
|---|---|
| `fastflow start`, `fastflow stop` | start or stop recording. Stop opens Compose… and prepares the preview |
| `fastflow status` | what is recording, rendering and queued |
| `fastflow cancel [<id> [--output <name>]]` | cancel queued and running jobs in the app: every job, one recording's or one output's render |
| `fastflow mcp` | run an MCP server over stdin and stdout, for AI agents. See below |
| `fastflow list [n]` | the newest recordings |
| `fastflow render <id> [--output <name>]` | queue a render in the app: every output or the one named |
| `fastflow render <dir> [--output <name>] [-o out] [--boxes]` | render locally without the app |
| `fastflow render <id> --slice <from>-<to> [--format gif] [--width px] [--dissolve ms]` | render a one-off output of these source seconds, in the order given |
| `fastflow scrub <id>` | rebuild the scrub preview Compose… plays |
| `fastflow preview <id>` | half-size render from the proxy, for tuning settings |
| `fastflow diagram <id> [cols]` | print what pacing and the camera decided |
| `fastflow proxy <id>` | rebuild the proxy |
| `fastflow gif <id> [--from s] [--to s] [--speed x] [--fps n] [--width px] [--webp]` | export an animated GIF or WebP. `--source raw` or `preview` cuts from those instead of the render |
| `fastflow shot --app <name> -o <file> [--size WxH] [--background #rrggbb]` | a PNG of the app's largest window, found by name or bundle id, with its shadow. `--size` places it on an opaque canvas of that many pixels, such as 2880x1800 for the Mac App Store. Needs macOS 14 |
| `fastflow pin <id>` | keep raw footage past the 7-day sweep |
| `fastflow unpin <id>` | let the sweep delete it again |
| `fastflow resegment` | force a new segment on the current display, for testing |

## Render queue

The app runs one job at a time. A job either prepares a recording's preview or renders its outputs. Preparing goes ahead of queued renders.

The menu bar's Render Queue submenu lists the running job and the queued ones. Choosing a row stops or removes that job and Cancel All clears the queue. The render panel's Cancel button stops the render it shows. A cancelled render leaves no output file behind.

## MCP server

`fastflow mcp` serves fastflow to an AI agent over the Model Context Protocol. Register the app's own binary with the agent's client, so the server always matches the installed app. For example in Claude Code, for every project:

```sh
claude mcp add -s user fastflow -- /Applications/fastflow.app/Contents/MacOS/fastflow mcp
```

A `fastflow` command on `PATH` from an older install or `cargo install` can lack `mcp`. The server then fails to start.

| tool | does |
|---|---|
| `start_recording`, `stop_recording` | start or stop recording |
| `status` | what is recording, the running job and its progress, the queue and the last finished job |
| `list_recordings` | the newest recordings |
| `render` | queue a render of every output or the one named |
| `cancel` | cancel every job, one recording's or one output's render |
| `diagram` | what pacing and the camera decided, on the source-seconds axis |
| `get_slices`, `set_slices` | read or replace a recording's slices and outputs as JSON. `set_slices` validates them first |
| `screenshot_window` | a PNG of an app's largest window, as `fastflow shot` |

Recording, rendering, cancelling and screenshots need the app running. Diagrams and slices work without it. Compose… keeps its own copy of the slices it shows, so close it on a recording before an agent changes that recording's slices.
