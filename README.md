# Cosy Critters & Creepy Crawlies for Horizon

Client-side Rust/WebAssembly port of [PigCart's Cosy Critters v0.3.3](https://github.com/PigCart/cosy-critters/tree/v0.3.3). It uses the original 13 textures under the accompanying MIT license.

Target build: Horizon 26.3 Nightly `nightly-2026-11-22-2b77287`.

- In daylight, watch for flocks around the canopies of forests, taigas and jungles. Birds perch on leaves and scatter near players and other tracked entities.
- At night in the Overworld, look for moths around bright blocks exposed to the sky.
- Tiny spiders emerge from cobwebs and crawl across connected block faces.
- Hat Man is off by default. When enabled, it can appear while sleeping during a new moon.

The four effects have individual toggles in the mod's in-game configuration. `/cosycritters debug` reports their active counts locally. Behavior is adapted to Horizon's API and the original Java mod's advanced tuning screen is not carried over.

To install manually, copy the `.hmod` file into the instance's `horizon-mods` folder and set `mod.cosycritters:true` in `horizon-mods.txt` next to `options.txt`. Launch the target Nightly.

To rebuild from this source, use `cargo horizon-mod build --wasm` with `cargo-horizon-mod` from [the pinned Horizon commit](https://github.com/horizon-rust/horizon/tree/2b77287de099c9316278ba7ac4d83590fdb7ef30). The SDK pin is declared in `Cargo.toml`.
