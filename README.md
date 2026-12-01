# fastflow

fastflow is a recorder that speeds up through idle periods. Perfect for making demo videos.

![fastflow speeding through an agent session](assets/clip.webp)

Precisely, it records your screen and renders a demo video you can watch without editing. It speeds through the stretches where nobody touched the keyboard or mouse, easing between speeds instead of jumping. A virtual camera frames the window you are working in and blurs the rest. It runs as a menu bar app with a `fastflow` CLI speaking the same socket.

## More information

See [ARCHITECTURE.md](ARCHITECTURE.md) for how it fits together, [docs/v0_design.md](docs/v0_design.md) for the design and [docs/shortcuts.md](docs/shortcuts.md) for every hotkey and command.

## Install

fastflow needs an Apple Silicon Mac with macOS 12.3 or later. Homebrew installs the app, the `fastflow` command and ffmpeg:

```sh
brew install --cask excsn/tap/fastflow
open /Applications/fastflow.app
```

On first launch a setup window asks for Screen Recording and Input Monitoring. Grant both and click **Restart fastflow**.

`brew uninstall --cask fastflow` removes the app and the command. Adding `--zap` also removes settings and logs. Recordings in `~/Movies/fastflow` are kept.

### From source

Building needs Rust with edition 2024 and ffmpeg.

```sh
brew install ffmpeg webp
git clone https://github.com/excsn/fastflow.git && cd fastflow
fastflow_ui_macos/bundle/bundle.sh --install      # builds, signs ad-hoc, installs /Applications/fastflow.app
cargo install --path fastflow_cli                 # the fastflow command
open /Applications/fastflow.app
```

An ad-hoc build needs the grants again after every rebuild; set `FASTFLOW_SIGN_IDENTITY` to a code-signing identity to keep them.

## What to reach for

| You want to | Use |
|---|---|
| Record | the menu bar item, ⌃⌥⌘R or `fastflow start` / `fastflow stop` |
| Get the finished video | Compose… opens when a recording stops. Press Render for `render.mp4`. Nothing renders by itself |
| Stop a render | Cancel on the render panel, the Render Queue menu or `fastflow cancel <id>` |
| Drive fastflow from an AI agent | `fastflow mcp`, an MCP server. See [docs/shortcuts.md](docs/shortcuts.md) |
| Show only some parts, in any order | add slices in Compose… and list them in an output. They live in the recording's `slices.toml` |
| Keep a slow stretch at full speed | ⌃⌥⌘K at its start and end while recording |
| Skip quickly past a detour | ⌃⌥⌘X at its start and end while recording |
| Change pacing, camera or blur | Settings… in the menu bar. Apply to Last Recording updates its preview |
| Change one older recording | `config.toml` in its folder, then `fastflow render <id>` |
| Try settings quickly | `fastflow preview <id>`, a half-size render from the proxy in seconds |
| See why the output looks the way it does | `fastflow diagram <id>` |
| Check what the camera saw | `fastflow render <dir> --boxes` |
| Share a clip as an animated GIF or WebP | a GIF or WebP output in Compose…. From a script, `fastflow render <id> --slice 42-58 --format gif` |
| Keep a recording's raw footage past 7 days | `fastflow pin <id>` |
| Take an App Store screenshot of a window | `fastflow shot --app <name> --size 2880x1800 -o 1.png`. macOS 14 or later |

Recordings live in `~/Movies/fastflow/<timestamp>/`. The app log is `~/Library/Logs/fastflow/fastflow.log`.

## Status

Working on macOS: ScreenCaptureKit capture, pacing with eased speed ramps, the window-following camera, focus blur, Mission Control handling, marker hotkeys, crash recovery, retention, proxies and previews. Following the cursor across several displays is built and awaits testing on real hardware.

Windows and Linux are not started. There is no audio.

## License

MPL 2.0