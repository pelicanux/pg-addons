# AFMF add-on

This independent add-on provides per-game controls for [afmf-linux](https://github.com/serialexperimentslainnnn/afmf-linux).
Its Rust service is loaded from an installed package and describes its own screens;
the launcher does not link the AFMF core. The host draws the shared controls and
supplies game persistence and PeliRun facilities through the SDK.

## Use

Import the `.pg` package in the Add-on Hub, or use a published catalog package when
available, and enable it. Then open a game → Frame generation → AFMF.
The first time it opens in **Manage**: choose **Download** once for every game. The
page then changes to **In this game**, where one switch turns AFMF on. Open the game
through PeliGames as usual; there is no command or variable to copy.

- **In this game** shows whether AFMF is on and, when something prevents it, what to do.
- **Options** has the mode and the minimum FPS, with motion search, fast motion, HUD
  detection and frame pacing under **Advanced**. All of them are optional, are saved
  as they change and apply the next time the game opens.
- **How to use** also provides the PeliRun command for another launcher.
- **Manage** shows the installed and the newest version. It updates, checks, repairs and
  removes the component, opens its folder and keeps the other downloaded versions to go
  back to. It is also available in the Add-on Hub, without a game.

AFMF generates one intermediate frame per real frame (2×). It requires a 64-bit
Vulkan graphics process, directly or through DXVK/VKD3D. A 32-bit Windows game
needs a Proton supporting the new WoW64 mode. Flatpak launchers are currently
unsupported. Disable other frame generators, including the game's own generator.
Enabling AFMF releases the other configured frame-generation integration.

Runtime versions can be selected and removed individually. Settings and other
versions are preserved. Removing an active version selects another compatible
installed version when available. Loaded native libraries cannot be removed
until their games close. If no runtime is available, the native launch entrypoint
starts the game without AFMF. A cached PeliRun command bypasses a disabled or
removed add-on.

The component storage retains `components/FrameGeneration/afmf/versions`, the
current-version pointer and legacy `afmf-<version>` directories. Existing game
settings are read through the generic host migration port and saved under the
integration's identifier. The original runtime manifest remains unchanged;
launch preparation creates a private manifest with an absolute library path.

**Repair** downloads the version in use again, also when its files are incomplete, and
replaces them only after the new ones are verified. A download can be stopped until then.
The Hub asks for the newest version when the last answer is over six hours old; the page
of a game never asks by itself. The first download uses the newest compatible release, or 1.3.1 when
the catalog does not answer. An update downloads the version that the page offered and
never replaces the one in use with an older one.

Saved settings that this version cannot use become the defaults, on the screens and at
launch alike.

## Service contract

Each stdio request uses `protocol::ServiceCall<T>` with the managed component
directory assigned by the host.

| Method | Request | Result |
| --- | --- | --- |
| `config.defaults` | `null` | Default settings |
| `config.validate` | Settings | Validated settings |
| `game.support` | Executable bitness, Windows and Flatpak flags | Advisory availability and status code |
| `launch.prepare` | Settings, runtime version, Gamescope flag and presentation inputs | Environment changes |
| `runtime.inspect` | `null` | Installed and available runtime versions |
| `runtime.check` | `force` boolean | Catalog-check job ID |
| `runtime.download` | Optional `version` | Download job ID |
| `runtime.select` | `version` | Updated runtime state |
| `runtime.remove` | `version` | Updated runtime state |
| `job.inspect` | `id` | Progress, completion result or error |
| `native.view` | Context | Screens to draw (`native-ui` builds) |
| `native.action` | Context and the control used | Settings to save for the game, a job ID or null |

The screens keep no draft: the settings of a game come from the `launch` block of the
context and return in `launch.selection`, as described in the
[launch contract](https://github.com/pelicanux/PeliGames/blob/main/addons/_infra/README.md). The launch
entrypoint receives the same data.

Downloads verify SHA-256, enforce archive limits and publish validated runtime
files through a staging directory. Catalog entries require official release URLs
and checksums. Runtime operations use a shared directory lock. The service keeps
one bounded background job; poll until completion before starting another.

The `native-launch` capability declares the service's second entrypoint:
`--peligames-launch <LaunchContext JSON> -- <game command...>`. PeliRun verifies
the selected package and dispatches to it. The service composes the AFMF,
Steam/mod and MangoHUD presentation chain, then replaces itself with the original
game command. It preserves arguments, exit status and the game's environment;
it does not execute a shell or require the launcher's UI process.

## Develop and package

`core/` owns configuration, compatibility, version management and downloads.
`service/` owns stdio dispatch and native launch; `service/src/native/` describes the
screens, one module per page. `ui/` holds the interface descriptor and the
English/Portuguese catalogs, which contain every visible text. Dependencies shared
with other add-ons come from the PeliGames repository; no module source imports the launcher's
application code.
The archive dependency enables static XZ support without libarchive conversion.

```sh
CARGO_BUILD_JOBS=8 cargo test --manifest-path addons/afmf/core/Cargo.toml
CARGO_BUILD_JOBS=8 cargo test --manifest-path addons/afmf/service/Cargo.toml --features native-ui
```

Package the service built with the `native-ui` feature and `manifest.native.json`:

```sh
cargo build --release --locked --manifest-path addons/afmf/service/Cargo.toml --features native-ui
```

`peligames-afmf-service --package-info` prints the manifest that the binary was built
for. See the [repository guide](../../README.md) for packaging. Add the catalog entry
only with a published artifact and its verified size and SHA-256.

The afmf-linux runtime retains its own license and notices. The integration's
source uses the repository license.
