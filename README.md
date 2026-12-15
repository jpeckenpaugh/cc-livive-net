<p align="center">
  <a href="https://www.livive.net/">
    <img src="docs/assets/livive-banner.png" alt="Livive — interactive portfolio of games, AI/ML, vision, language, and dev tools" width="100%">
  </a>
</p>

# cc-livive-net

A deterministic, `#![no_std]` 3×3×3 **colour-cube Reinforcement Learning
environment, pure-Rust policy-training suite, and group-theoretic solver
benchmark** — 18 face turns, 324-float one-hot observations, canonical action
masks, a zero-dependency MLP policy/value trainer with a committed checkpoint,
and replay-verified Thistlethwaite, Kociemba, and optimal solvers, all shared
with a Rust-to-WASM browser demo.

[![CI](https://github.com/jpeckenpaugh/cc-livive-net/actions/workflows/ci.yml/badge.svg)](https://github.com/jpeckenpaugh/cc-livive-net/actions/workflows/ci.yml)
[![Pages](https://github.com/jpeckenpaugh/cc-livive-net/actions/workflows/pages.yml/badge.svg)](https://cc.livive.net/)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

**▶ [Scramble, solve, and inspect in the browser](https://cc.livive.net/)** —
apply moves, run Thistlethwaite in WebAssembly, replay the solution, and read the
build-provenance panel.

## Architecture & Code Evidence Map

| Component | Source / Artifact | Role |
| --- | --- | --- |
| Core `#![no_std]` RL Environment | [crates/color-cube/src/lib.rs](crates/color-cube/src/lib.rs) | 3×3×3 cubie state machine, 324-float one-hot observation, 18-action canonical masks |
| Pure-Rust Policy/Value Trainer | [crates/color-cube-rl/src/lib.rs](crates/color-cube-rl/src/lib.rs) | 2-layer MLP (`PolicyValueNet`), masked softmax, backprop, Adam optimizer, curriculum training loop |
| RL Training CLI | [crates/color-cube-rl/src/bin/train.rs](crates/color-cube-rl/src/bin/train.rs) | Deterministic curriculum trainer & random-walk benchmark (`--smoke` for fast CI verification) |
| Committed Policy Checkpoint | [models/cube_policy.json](models/cube_policy.json) | Trained 48-hidden-unit policy/value weights with seed and loss provenance |
| Policy Rollout & Determinism Tests | [crates/color-cube-rl/tests/policy_rollout.rs](crates/color-cube-rl/tests/policy_rollout.rs) | Verifies checkpoint solve rates (100% d=1, 90% d=2, 76% d=3) and bit-exact training determinism |
| Group-Theoretic Solvers | [crates/color-cube-solver/src/lib.rs](crates/color-cube-solver/src/lib.rs) | Replay-verified Thistlethwaite, Kociemba two-phase, and optimal IDA* oracle |
| Canonical RL & Solver Config | [config/default.toml](config/default.toml) | Default solver limits, RL reward contract, and curriculum training hyperparameters |
| Automated CI & Reproducible Build | [.github/workflows/ci.yml](.github/workflows/ci.yml) · [docker/Dockerfile](docker/Dockerfile) | Runs `cargo test --workspace --all-features`, RL smoke test, WASM builds, and provenance checks |

<p align="center">
  <a href="https://cc.livive.net/">
    <img src="docs/assets/demos/latest/demo.gif" alt="Browser demo: scramble a colour cube, solve it with Thistlethwaite in WebAssembly, and inspect the replay and provenance panel" width="100%">
  </a>
</p>
<p align="center"><sub>Browser demo · <a href="https://cc.livive.net/">Play live</a> · <a href="https://www.livive.net/p/cc-livive-net/">Livive project page</a></sub></p>

## What it is

- **Deterministic engine.** Same `(seed, actions)` → same cube. Seeded uniform
  scrambles use a private SplitMix64 stream that is byte-identical on native and
  Wasm.
- **`no_std`, allocation-free core.** Zero dependencies, cubie and facelet
  encodings, and an 18-action face-major API (`U R F D L B`, quarter/half turns).
- **Agent-shaped RL surface.** A 324-float one-hot observation, unrestricted and
  canonical action masks, episode helpers, and a documented reward contract.
- **Two verified solvers.** Thistlethwaite always solves within 45 moves (worst
  measured 41); Kociemba two-phase typically returns 16–22. Every solution is
  replayed on a copy before it is returned.
- **One implementation, three front ends.** The native library, CLI, and browser
  demo share the same Rust core; the WASM build is reproducible and ships a
  provenance panel.

## Quick start

Docker is the supported build environment; no native Rust toolchain is needed.

```sh
./scripts/docker.sh build      # build the pinned Rust/Node/wasm-pack image
./scripts/gen-tables.sh        # generate solver tables into tables/ (gitignored)
./scripts/check.sh             # fmt, clippy, no_std, tests, both WASM builds, Node smoke
```

Run the CLI:

```sh
./scripts/docker.sh cargo run --release -p color-cube-cli -- solve --seed 42
./scripts/docker.sh cargo run --release -p color-cube-cli -- solve --seed 42 --solver kociemba
```

Preview the browser demo locally after `check.sh` has built `web/pkg`:

```sh
node scripts/serve.mjs web
```

## Documentation

| Doc | Contents |
| --- | --- |
| [Architecture & Usage](docs/ARCHITECTURE.md) | workspace layout, Rust API, CLI, build/CI commands |
| [Solvers](docs/SOLVERS.md) | Thistlethwaite and Kociemba phases, table sizes, benchmarks |
| [Reinforcement Learning](docs/RL.md) | action space, 324-float observation, masks, reward contract |
| [Provenance](docs/PROVENANCE.md) | reproducible WASM claim, pins, verification checklist |
| [Decisions](docs/DECISIONS.md) | numbered architectural decisions and concept deviations |
| [Status](docs/STATUS.md) | milestone ledger and verification gate log |

## Project layout

```
crates/     core (no_std), solver, CLI, and wasm-bindgen wrapper
web/        static browser demo (Rust/WASM, no second JS cube engine)
scripts/    Docker wrapper, gates, table generation, smoke, provenance
docs/       architecture, solver/RL notes, decisions, status
docker/     pinned dev image
tables/     generated solver tables (gitignored)
concept.md  authoritative technical brief
```

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your
option.

-----

[![Mapped by AI-Atlas](https://getaiatlas.com/api/badge/jpeckenpaugh/cc-livive-net)](https://getaiatlas.com/projects/jpeckenpaugh/cc-livive-net)
