[![livive.net](docs/assets/livive-banner.png)](https://www.livive.net/)

# cc-livive-net

A deterministic, `no_std` 3×3×3 **colour cube** environment for reinforcement learning and solver research: an 18-action state machine, cubie and facelet encodings, seeded uniform scrambles, canonical action masks, and two solvers (Thistlethwaite and Kociemba). The core is dependency-free and shared by the native library, the CLI, and the WASM browser demo.

[![cc.livive.net demo](docs/assets/demos/latest/demo.gif)](https://cc.livive.net/)

## Quick Start

```sh
./scripts/docker.sh build          # build the pinned dev image
./scripts/gen-tables.sh            # generate solver tables
./scripts/check.sh                 # fmt, clippy, no_std, tests, wasm, node smoke
```

Or run locally with Cargo:

```sh
cargo test
cargo run --release -p color-cube-cli -- solve --seed 42
```

## Documentation

- [Architecture & Usage](docs/ARCHITECTURE.md) — Workspace layout, Rust API, CLI, build/CI commands, and provenance
- [Solvers](docs/SOLVERS.md) — Thistlethwaite and Kociemba phases, table sizes, and benchmarks
- [Reinforcement Learning](docs/RL.md) — Action space, 324-float observation, masks, and reward contract
- [Provenance](docs/PROVENANCE.md) — Reproducible WASM build claims and pin-update checklist
- [Decisions](docs/DECISIONS.md) — Numbered architectural decisions and deviations from [concept.md](concept.md)

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.

-----

[![Mapped by AI-Atlas](https://getaiatlas.com/api/badge/jpeckenpaugh/cc-livive-net)](https://getaiatlas.com/projects/jpeckenpaugh/cc-livive-net)
