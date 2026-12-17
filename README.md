# Emberwake

An original real-time survival game for macOS, in Rust (macroquad). You are a lantern-keeper lost
in a night forest: your light is your life and your weapon. Shades burn in it; their embers feed
the lantern; stone braziers refill it. Survive ten minutes until dawn. The Hollow King rises at 8:00.

- `src/sim.rs`: the rules. Pure, seeded, tested (`cargo test --release`).
- `src/draw.rs`: the forest, the light map (multiplied over the scene) and the glow pass.
- `src/audio.rs`: every sound and the music, synthesized at start-up.
- `src/main.rs`: screens, HUD, menus, records (`~/Library/Application Support/Emberwake/`).

Controls: WASD/arrows move, Space (or right click) flare, Esc pause, F full screen, M mute.
Fonts: Alegreya Sans (SIL OFL, `assets/OFL.txt`). Icon art painted locally with mflux Z-Image-Turbo.

## Platform

macOS only. Records are saved to `~/Library/Application Support/Emberwake/records.txt`.

## Build, run and test

```
cargo run --release     # run from the source tree
cargo test --release    # tests for the rules in src/sim.rs
./build.sh              # release build, installs ~/Applications/Emberwake.app
```

`build.sh` signs the app ad hoc and uses `assets/Emberwake.icns` as the icon if that file exists; without it the app builds with no icon.

## License

The code is MIT; see `LICENSE`. The fonts in `assets/` are under the SIL Open Font License (`assets/OFL.txt`).
