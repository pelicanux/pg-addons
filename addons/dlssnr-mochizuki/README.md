# DLSSNR · Mochizuki add-on

Independent PeliGames integration for [DLSSNR-AMD](https://gitlab.com/mochizuki0323/DLSSNR-AMD).
Its UI, translations, component downloads, model preparation, installation and
configuration live in this directory. The launcher loads the packaged service
and interface through the add-on SDK; it does not link this crate.

Import the `.pg` package in the Add-on Hub, or use a published catalog package
when available. Open **Manage** to download
or import the Linux backend. The page shows the installed version and the newest
one, and offers **Check for updates**, **Repair** and **Remove**; a download can be
cancelled in its button. A package is refused when it does not match the SHA-256
that GitLab sends with it. **Extract DLL / ZIP** accepts your compatible
`nvngx_dlssnr.dll` (310.8.0 or 310.9.16); **Import BIN** accepts previously
extracted, verified models. NVIDIA DLLs and model weights are not included.
The upstream installer requires `bash` and `python3`.

In a Windows game's details, open **Mods → DLSSNR → Mochizuki**. Choose the
executable folder, installation route, architecture and starting network, then
install. The choices follow the downloaded backend: optimized-network quality
appears on versions that still have levels (0.0.8.3 to 0.1.1), and the
OptiScaler DLL name on 0.1.2 or later. Startup, RenoDX and that quality can be
edited without reinstalling; route, starting-network and DLL-name changes
require repair. Repair uses fresh upstream defaults plus the selected installation
options. Standalone OptiScaler ownership blocks conflicting installations.
Use **How to use** for the game's PeliRun link and launch instructions.

After installation, **Settings** also shows the NR Control options that the
installed version saves in `dlssnr-amd.ini`: Anti-Latency, frame reuse, HUD
preservation, the on-screen network name and video-memory behaviour. Close the
game before changing them. With several layers in NR Control, frame reuse is
changed there. Repair resets these options too.

**How to use → Pack logs** runs the backend's own log collection and saves the
archive in `components/Mods/DLSSNR/backend-files/logs/`. It contains the logs,
INI and crash files of the game folder, the game's Proton log of the last two
days, folder paths, the computer name, GPU details and kernel GPU messages.
Nothing is sent; review the archive before sharing it.

The component keeps the existing managed
`components/Mods/DLSSNR/backend-files/rdna4/` location. Downloaded components are
shared between games. Removing the downloaded backend leaves installed game
copies untouched; download it again before repairing or uninstalling those
copies. Disabling/removing the integration package also preserves game files.
Updating or importing a backend removes the files of the previous one and keeps
extracted models, NVIDIA DLLs and files that no package brought. The backend in
use is replaced only after the new one is complete. The LumeniteFX archive that
the installer downloads is kept in `backend-files/lumenite/` and reused while the
backend asks for that version; delete it in **Manage** at any time. Installed
games do not depend on it.
Older user configuration files remain readable by the launcher; the add-on
reads model caches and installed INIs directly instead of requiring the former
setup wizard.

Build the service from `service/Cargo.toml` with `--features native-ui`.
Package it as `bin/dlssnr-service` together with `ui/index.native.json`, using
`manifest.native.json`. See the
[package instructions](../../README.md).
Include required notices for any additional materials you choose to distribute.
The upstream backend is downloaded separately. Increment the recipe version
when changing an experimental package.

Tests use synthetic backends and temporary games, without the user's library:

```sh
CARGO_BUILD_JOBS=8 CARGO_TARGET_DIR=/tmp/peligames-mochi-tests cargo test --manifest-path addons/dlssnr-mochizuki/core/Cargo.toml -- --test-threads=1
CARGO_BUILD_JOBS=8 CARGO_TARGET_DIR=/tmp/peligames-mochi-tests cargo test --manifest-path addons/dlssnr-mochizuki/service/Cargo.toml -- --test-threads=1
bun test tests/dlssnr
```
