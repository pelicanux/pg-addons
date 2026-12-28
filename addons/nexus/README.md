# Nexus Mods add-on

Installs and organizes mods from [Nexus Mods](https://www.nexusmods.com) in the games of the
library: catalog, collections, download queue, FOMOD and BAIN installers, load order and
recovery copies. Independent integration, not affiliated with Nexus Mods.

- [Supported games](../../docs/supported-games.md) and the state of each one.
- [Bethesda games](../../docs/nexus-bethesda.md).

`service/` has the commands and describes the screens. `resources/nexus-games/` has the rules
of each game; [`tools/vortex-import`](../../tools/vortex-import/README.md) checks and generates
part of them. After changing them, run the tests:

```sh
cargo test --manifest-path addons/nexus/service/Cargo.toml --features native-ui -- --test-threads=1
```
