# MangoHud add-on

Shows FPS, sensors and frame limits over the game, with [MangoHud](https://github.com/flightlessmango/MangoHud),
and compares benchmark records. The service describes the screens and PeliGames draws them.

`service/` uses the monitoring module of the launcher (`peligames-desktop`), from the PeliGames
repository, because the launcher applies the same settings when a game opens. `ui/locales/` has
the texts of the panel of the game.

```sh
cargo test --manifest-path addons/mangohud/service/Cargo.toml --features native-ui -- --test-threads=1
```

A release build needs the installer verifier of PeliGames: see the
[build guide](https://github.com/pelicanux/PeliGames/blob/main/docs/compilation.md).
