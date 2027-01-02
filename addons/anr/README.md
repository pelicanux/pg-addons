# Apex Neural Rendering (ANR) add-on

Adds [Apex Neural Rendering](https://github.com/apex-compute/ANR) frame generation to
Windows games opened through Proton. ANR takes the place of the DLSS frame generation of
the game; OptiScaler, which comes with it, makes the connection. The optional nr-record
recorder captures frames to compare later.

## Use

Import the `.pg` package in the Add-on Hub, or use a published catalog package when
available, and enable it.

1. Open a game → **Frame generation → Apex Neural Rendering**. The first time, select
   **Download**. One download serves every game.
2. Select **Install in this game**.
3. Open the game through PeliGames and turn on **DLSS Frame Generation** in its graphics
   options.

The game has to offer DLSS frame generation. Close it before changing anything here:
options are saved as they change and apply the next time the game opens.

- **This game** shows whether ANR is on, with a switch to turn it on or off without
  uninstalling. When something keeps it from working, one card says what it is and has
  the button that solves it. **Files in the game** updates or uninstalls.
- **Options** has the highest multiplier the game can choose (2× to 6×) and the
  protection of scene cuts. **Advanced** has the processing path, the HDR10 brightness
  and the generator used by OptiScaler. **OptiScaler** has the key and size of its menu,
  the FPS counter and the DirectX 12 upscaler, which can be ANR too.
- **Record and compare** installs nr-record in the game, sets its keys and opens the
  comparison program.
- **How to use** also provides the PeliRun command for another launcher.
- **Reset** restores the ANR options of the game and keeps the rest.
- **Manage** shows whether ANR and the recorder are downloaded, which version is stored and
  which one is the newest. It downloads, updates and removes them, opens their folders, and
  **Repair** downloads the stored version again. Point at a button that is downloading to cancel:
  the stored version stays as it was. It is also available in the Add-on Hub,
  without a game.

## What is installed

A game without OptiScaler receives the full package: OptiScaler and ANR. The original
files with the same names are kept and put back when ANR is uninstalled; the `OptiScaler`
folder is then deleted. A game that already has OptiScaler receives only ANR, and
uninstalling puts the options of that OptiScaler back.

**Installation options**, in **This game**, changes that choice and the DLL that loads
OptiScaler (`dxgi.dll`, `winmm.dll` or `version.dll`). Use `winmm.dll` in Vulkan games that
do not load `dxgi.dll`. Installing the full package over an existing OptiScaler asks for
confirmation, because uninstalling it later deletes the whole `OptiScaler` folder.

A game with the earlier ANR (`FG-V.B20` and before, which only generated frames) keeps working.
Its files are updated in **Files in the game**, and the settings stay.

Keep the menu of OptiScaler on: without it, OptiScaler turns frame generation off.

## Files

Downloads stay in the component directory assigned by the launcher, in `anr-fg` and
`nr-record`. `latest-versions.json` keeps the last answer about the newest versions: Manage asks
GitHub again when it opens in the Hub after six hours, or when you select **Check for updates**.

In the game folder, ANR uses `OptiScaler.ini`, the loader DLL and the
`OptiScaler` folder, or only the `custom` folder of the OptiScaler that was there.
nr-record keeps its recordings in `~/.local/share/nr-record`. Removing or
repairing a downloaded package does not change the games where it is installed.

## Building

The launcher draws the interface that the service describes. Package the service with
`manifest.native.json`:

```sh
cargo build --release --locked --manifest-path addons/anr/service/Cargo.toml --features native-ui
```

`anr-service --package-info` prints the manifest that the binary was built for. See
[the repository guide](../../README.md) for packaging.
