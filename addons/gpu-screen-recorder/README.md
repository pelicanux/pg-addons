# GPU Screen Recorder add-on

Adds gameplay recording, instant replay and a video library to PeliGames. Its
service owns recorder processes, portal selection, audio, presets, downloads and
per-game settings. The launcher provides game identity and the in-game overlay.

Import the `.pg` package in the Add-on Hub, or use a published catalog package
when available. Under **Manage**, download the portable recorder; no root
installation is required. A compatible recorder installed by the system also works.

## Recording

Open a game and go to **Captures**:

- **Record** saves everything until **Stop and save**. **Turn on replay** keeps only
  the last seconds, and **Save replay** writes them to a video. With the replay on,
  **Long recording** records without turning it off. The desktop asks which screen
  to capture. The tab offers a quality (Light, Balanced or High), the sound to
  record and the microphone. **More settings** has the replay length, size, frame
  rate, sound devices, file type, codec and bitrate.
- **Videos** lists what was recorded in this game, with rename and open. Thumbnails
  and duration need `ffmpeg` and `ffprobe` in the system.
- **Shortcuts and folder** applies to every game: where videos are saved and the
  keys used inside the game. The keys work with the PeliGames overlay turned on in
  that game. Reopen the game after changing them.

Settings are saved automatically, per game, and apply to the next capture. They are
locked while a capture runs. Closing a panel keeps recording; the capture ends when
the game closes. Disabling or removing the add-on stops its service and finalizes
the current recording. Removing the recorder preserves videos and preferences, and
existing component and profile paths are retained.

The recorder is downloaded separately and its archive is checked before
installation. Capture requires compatible graphics hardware and drivers, and a
working PipeWire/desktop portal session.

## Building

The launcher draws the interface that the service describes. Package the service
built with the `native-ui` feature and `manifest.native.json`:

```sh
cargo build --release --locked --manifest-path addons/gpu-screen-recorder/service/Cargo.toml --features native-ui
```

`peligames-capture-service --package-info` prints the manifest that the binary was
built for. See [the repository guide](../../README.md) for packaging.

Project: [GPU Screen Recorder](https://git.dec05eba.com/gpu-screen-recorder/).
Portable package: [pkgforge-dev](https://github.com/pkgforge-dev/gpu-screen-recorder-AppImage).
