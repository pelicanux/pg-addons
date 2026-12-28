# MAKO add-on

Adds MAKO runtime management and per-game frame generation to PeliGames. The
integration runs in its own service and contributes translated settings, game
controls and an overview summary. PeliGames keeps the launch contract and its
own overlay; this package owns MAKO configuration, version discovery, downloads,
profile generation, live adjustments and the MangoHUD layer adapter.

## Use

1. Open a game's details → **Frame generation → MAKO**. The first time, **Manage**
   opens: select **Download**. One download serves every game.
2. In **This game**, turn on **Use MAKO in this game** and open the game.

**This game** keeps the two choices most people need: the multiplier (2× to 5×) and
the quality of MAKO FG. When something prevents MAKO from working, one card says what
it is and what to do. **Advanced** holds the fine tuning: adaptive output, limits,
performance, image scaling, the model and the version used by the game. **How to use**
has the PeliRun command for other launchers, and **Reset** restores the defaults of
the game.

**Manage** shows the installed and the newest version, and updates, checks, repairs or
removes MAKO. A repair downloads the version in use again and replaces its files only after
the new ones are verified; a download can be stopped until then. The Hub asks for the newest
version when the last answer is over six hours old; the page of a game never asks by itself.

MAKO FG and MAKO Scaler work without Lossless Scaling. The optional Lossless Scaling
and LS1 models require your `Lossless.dll` from the public Steam release; this DLL is
not included. It is found in your Steam libraries or chosen in **Advanced**, and the
choice is saved only when the file is valid. Only one frame generator can be on per
game: turning another one on turns MAKO off and keeps its settings. HDR, low-latency and
OBS capture launch options must be off.

The component and existing managed profiles retain their established paths.
Legacy PeliRun profiles route through the selected add-on. Removing or disabling
the add-on bypasses its launch integration. Runtime removal preserves game files,
profiles and the DLL; referenced or mapped runtimes cannot be deleted.

Reloadable settings can change while a game is running. Startup settings require
the game to close. Requires Vulkan and compatible graphics hardware. Launchers
installed as Flatpak open their games without add-ons, so MAKO is refused there; use
a launcher installed outside Flatpak.

Turning MAKO off for a game releases the runtime versions its earlier profiles
used, so they can be removed in **Manage**.

## Development

`core/` has the MAKO rules: settings, profiles, versions and downloads. Its known
failures are the codes in `core/src/failure.rs`. `service/` has the native interface,
one module per tab in `service/src/native/`, and the launch entrypoint. Every visible
text, including one per failure code, is in `ui/locales/`.

Build the service from `service/Cargo.toml` with `--features native-ui` and package it
as `bin/mako-service` together with `ui/index.native.json`, using
`manifest.native.json`. See the
[package instructions](../../README.md). The runtime download
is separate from the add-on package.

Tests use synthetic runtimes in temporary folders:

```sh
cargo test --manifest-path addons/mako/core/Cargo.toml
cargo test --manifest-path addons/mako/service/Cargo.toml --features native-ui
```

Project: [MAKO](https://github.com/eugeniosegala/MAKO).
