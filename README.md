# GoldSrc.rs — Engine

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE)
[![Rust Edition](https://img.shields.io/badge/Rust-2024-orange.svg)](Cargo.toml)

> **Clean-Room, Zero-Bevy, Deterministic GoldSrc Engine in Rust 2024**

`GoldSrc.rs — Engine` is the core engine workspace of the 3-pillar **GoldSrc.rs** ecosystem (`goldsrc-rs`):
- **`GoldSrc.rs — Engine`** (`goldsrc-rs/goldsrc-engine`) — Headless engine, ReGameDLL-accurate `pm_shared` physics, BSP30/MDL/SPR/WAD/WAV codecs, sandboxed VFS, GoldSrc Protocol 48 + nextgen netcode, and `abi-barrier` C-ABI FFI.
- **`GoldSrc.rs — Modding`** (`goldsrc-rs/goldsrc`, `goldsrc-runtime`, `goldsrc-sdk`, `goldsrc-cli`, `goldsrc-plugins-standard`) — Modding SDK, WASM/Metamod runtime, `grs` CLI, and standard plugins.
- **`GoldSrc.rs — Hub`** (`goldsrc-rs/goldsrc-hub`) — Desktop client hub, VGUI2/HUD frontend, manifests, and game implementations (e.g., `cstrike`).

For deep technical specifications, memory layouts, and SMA pipeline invariants, see [ARCHITECTURE.md](ARCHITECTURE.md).

---

## Workspace Crates

| Crate | Layer | Responsibility |
| --- | --- | --- |
| [`goldsrc-formats-ir`](crates/goldsrc-formats-ir) | IR | `#![no_std]` canonical zero-copy IR (`Vertex`, `CollisionModel`, `KinematicsIr`, `PlayerState`, `odd-int`, `narrow-ptr`) |
| [`goldsrc-formats`](crates/goldsrc-formats) | Codecs | BSP30, WAD3, SPR, MDL, TGA parsers and FlatFormats transpilers |
| [`goldsrc-vfs`](crates/goldsrc-vfs) | Storage | Sandboxed multi-layer VFS (`_downloads`, `_addon`, `_hd`, `<mod>`, `valve`) + BLAKE3 CAS pool |
| [`goldsrc-engine-api`](crates/goldsrc-engine-api) | SPI | `#![no_std]` pure traits (`WorldTrace`, `MovementKernel`, `AudioSink`, `AssetSource`, `ServerTransport`, `NetworkThreatFilter`, `Clock`, `GameRules`, `UiBackend`) |
| [`goldsrc-engine-core`](crates/goldsrc-engine-core) | Runtime | 5-phase monomorphic SMA pipeline (`stitch-core`), dual-layer `CvarRegistry` (`statefs-core`), `CommandRouter` (`modtree-core`), lock-free `wire-ring` queues, `proc-safety` |
| [`goldsrc-engine-physics`](crates/goldsrc-engine-physics) | Physics | ReGameDLL `pm_shared` player movement, `edgefriction`, water/noclip/ladder, `machine-core` FSM, BSP hull tracing |
| [`goldsrc-engine-audio`](crates/goldsrc-engine-audio) | Audio | Spatial sound mixer, 29 room reverb presets, underwater 6-tap FIR filter, 60-channel priority stealing |
| [`goldsrc-engine-net`](crates/goldsrc-engine-net) | Network | Protocol 48 OOB + netchan reliable fragments/CRC32-C (`stitch-wire-core`), prediction/rollback over `pm_player_move`, lag-comp |
| [`goldsrc-engine-ffi`](crates/goldsrc-engine-ffi) | FFI | `abi-barrier` panic-safe C-ABI boundary, `EdictHandle`, `[GhostEdict; 2048]` dirty-bitmask table |
| [`goldsrc-engine`](crates/goldsrc-engine) | Facade | Unified headless `GoldSrcEngine` runtime facade |

---

## Quick Start

### Prerequisites

- Rust **1.88+** (Edition 2024)
- Sibling ecosystem repositories cloned alongside `GoldSrc.rs` (configured via relative `[patch]` entries in [Cargo.toml](Cargo.toml))

### Build & Verify

```bash
# Run tests across the workspace
cargo test --workspace

# Run ReGameDLL physics golden vector tests
cargo test -p goldsrc-engine-physics --test pm_shared_golden

# Verify strict lint cleanliness
cargo clippy --workspace --all-targets -- -D warnings
```

---

## License

Dual-licensed under [MIT](LICENSE) or Apache-2.0.
