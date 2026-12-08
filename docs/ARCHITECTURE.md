# Architecture & Usage

## Workspace Layout

```text
crates/color-cube/          no_std core: state, moves, notation, scrambles, RL surface
crates/color-cube-solver/   std: coordinates, tables, Thistlethwaite, Kociemba
crates/color-cube-cli/      solve / scramble / check / bench
crates/color-cube-wasm/     wasm-bindgen wrapper over the same core
web/                        static demo (HTML + JS, no cube logic)
```

The core has zero dependencies, including dev-dependencies (`D008`). `Cube` is pure state; counters and episodes live in callers (`D007`). Tables are generated from the conventions, never transcribed, and carry a magic number, version, parameter hash, and checksum.

## Core API

The crates are not published to crates.io. Inside this workspace, examples and crates use path dependencies:

```toml
[dependencies]
color-cube = { path = "crates/color-cube" }
color-cube-solver = { path = "crates/color-cube-solver" }
```

An external crate can depend on the repository directly instead:

```toml
[dependencies]
color-cube = { git = "https://github.com/jpeckenpaugh/cc-livive-net" }
color-cube-solver = { git = "https://github.com/jpeckenpaugh/cc-livive-net" }
```

```rust
use color_cube::{Cube, Move, N_MOVES, N_OBSERVATIONS};

let mut cube = Cube::from_seed(42);          // deterministic uniform state
cube.apply(Move::from_index(0).unwrap());    // U
let facelets = cube.facelets();              // [Color; 54], U R F D L B
let mut observation = [0.0f32; N_OBSERVATIONS];
cube.write_observation(&mut observation);    // 324-float one-hot
let mut mask = [0.0f32; N_MOVES];
cube.write_action_mask(&mut mask);           // 18 ones
```

Run the compiled quickstart example:

```sh
./scripts/docker.sh cargo run --release -p color-cube-cli --example quickstart
```

## Solvers & CLI

Tables are generated before the first solve (they are gitignored):

```sh
./scripts/gen-tables.sh
./scripts/docker.sh cargo run --release -p color-cube-cli --example solve
```

CLI commands:

```sh
./scripts/docker.sh cargo run --release -p color-cube-cli -- scramble --seed 42
./scripts/docker.sh cargo run --release -p color-cube-cli -- solve --seed 42
./scripts/docker.sh cargo run --release -p color-cube-cli -- solve --seed 42 --solver kociemba
./scripts/docker.sh cargo run --release -p color-cube-cli -- check --seed 42
./scripts/docker.sh cargo run --release -p color-cube-cli -- bench --n 100
```

## Build, Test, CI

| Command | What it does |
|---|---|
| `./scripts/docker.sh build` | Build the pinned Rust/Node/wasm-pack image |
| `./scripts/gen-tables.sh` | Generate the three table bundles into `tables/` |
| `./scripts/check.sh` | fmt, tables, clippy, `no_std`, tests, both wasm builds, Node smoke, provenance |
| `./scripts/browser-smoke.sh` | Playwright browser test |
| `./scripts/repro-check.sh` | Build twice at different paths and fail on a wasm/table hash mismatch |
| `./scripts/repro-check.sh --platform linux/amd64` | Cross-arch check (best effort; prints `SKIP` without emulation) |
| `./scripts/docker.sh cargo doc --no-deps` | Rust API docs |
| `./scripts/docker.sh cargo run --release -p color-cube-cli -- bench` | Benchmarks |

GitHub Actions runs the same Docker gates in `.github/workflows/ci.yml`; Pages deploys `web/` via `.github/workflows/pages.yml`.

## Provenance

The pinned image and flags make the **wasm artifact** reproducible; the container image itself is not claimed reproducible. `scripts/check.sh` writes `web/provenance.json`, and `scripts/repro-check.sh` proves two clean builds at `/work` and `/alt` match. See [PROVENANCE.md](PROVENANCE.md) for details.
