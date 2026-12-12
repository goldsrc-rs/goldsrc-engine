# GoldSrc.rs Architecture Reference

This document specifies the internal architecture, memory layouts, execution invariants, and security boundaries of `GoldSrc.rs`.

---

## 1. Dependency Inversion & Crate Graph

`GoldSrc.rs` enforces strict dependency inversion: gameplay modules and frontends depend solely on [`goldsrc-engine-api`](crates/goldsrc-engine-api) and [`goldsrc-formats-ir`](crates/goldsrc-formats-ir), never on concrete engine subsystems or rendering frameworks (zero `bevy` dependencies).

```text
goldsrc-formats-ir      (#![no_std] + alloc, zero-copy IR, odd-int, narrow-ptr)
        ▲
        ├── goldsrc-engine-api   (#![no_std] SPI traits + 3-Tier builder feature)
        │        ▲
        │        ├── goldsrc-engine-core     (stitch-core SMA, statefs-core, modtree-core, wire-ring, proc-safety)
        │        ├── goldsrc-engine-physics  (ReGameDLL pm_shared, machine-core FSM, BSP hull traces)
        │        ├── goldsrc-engine-ffi      (abi-barrier, EdictHandle, 2048-slot GhostEdictTable)
        │        ├── goldsrc-vfs             (sandboxed VFS + BLAKE3 CAS)
        │        ├── goldsrc-engine-audio    (mixer, reverb, FIR filter)
        │        └── goldsrc-engine-net      (Protocol 48 + nextgen netchan, rollback, lag-comp)
        │
        └── goldsrc-formats      (BSP30, WAD3, SPR, MDL, TGA, FlatFormats)
                 ▲
                 └── goldsrc-engine          (headless GoldSrcEngine facade)
```

---

## 2. 5-Phase Monomorphic SMA Frame Pipeline

Frame execution in `goldsrc-engine-core` uses `stitch-core` (`Pipeline::on_terminal(...).wrap(...)`) for compile-time monomorphic U-cycle dispatch over a 64-byte aligned `EngineFrameContext`:

1. **`IngestionLayer` (`EnginePhase::Ingestion`)** — Validates `dt` (`is_finite() && dt > 0.0`), ingests network packets, captures `PlayerCmd`, and syncs inbound FFI state.
2. **`PhysicsLayer` (`EnginePhase::Physics`)** — Advances deterministic `pm_player_move` kinematics and collects `ContactImpact` events without mutating entity graphs.
3. **`LogicLayer` (`EnginePhase::Logic`)** — Dispatches `GameRules`, triggers, ballistics, and `HookVerdict<T>` evaluations.
4. **`MutationLayer` (`EnginePhase::Mutation`)** — Applies structural entity spawns/despawns and commits `SnapshotBuffer<T, N>` tick states.
5. **`PresentationTerminal` (`EnginePhase::Presentation`)** — Emits interpolation snapshots, audio DSP commands, and HUD/Radar markers (`UiBackend`).

---

## 3. Memory Layouts & Mechanical Sympathy

- **`Vertex`** (`goldsrc-formats-ir/src/mesh.rs`): `#[repr(C)]`, compile-time asserted `size_of::<Vertex>() == 64` bytes (1 L1 cache line).
- **`KinematicsIr`** (`goldsrc-formats-ir/src/physics.rs`): `#[repr(C, align(64))]`, compile-time asserted `size_of::<KinematicsIr>() == 64` bytes.
- **`EngineFrameContext`** (`goldsrc-engine-core/src/pipeline.rs`): `#[repr(C, align(64))]`, satisfies `stitch_core::Blackboard::ASSERT_CACHE_ALIGNED`.
- **`GhostEdictTable`** (`goldsrc-engine-ffi/src/lib.rs`): Heap-allocated `[GhostEdict; 2048]` paired with a `[u64; 32]` 2048-bit dirty bitmask for `O(popcount)` iteration via hardware `trailing_zeros()`.
- **Compact Indices**: `odd-int` (`u6` / `u14`) for bounded lightstyle/entity indices; `narrow-ptr::RelPtr` for position-independent relative offsets.

---

## 4. Security & Sandboxing Boundaries

- **Slowhack Protection (`CvarRegistry` & `CommandRouter`)**:
  - `CvarRegistry` maintains dual `statefs_core::MemStore` layers (`local_store` and `server_override_store`).
  - `CommandOrigin::ServerStuffText` is rejected for all `protected_user` or non-replicated cvars, and `CommandRouter` blocks dangerous commands (`bind`, `unbind`, `alias`, `exec`, `motd_write`, `writecfg`, `connect`, `retry`, `quit`, `exit`).
  - Disconnecting clears `server_override_store` without touching user defaults.
- **Threat Filtering SPI**: `goldsrc-engine-api::net::NetworkThreatFilter` decouples DDoS/rate-limit inspection from `ipatlas-core` (no `ipatlas-core` in default engine builds).
- **C-ABI Barrier (`goldsrc-engine-ffi`)**: All `extern "C"` entrypoints wrap execution in `abi_barrier::catch_panic_barrier` and `ensure_non_null!`, preventing Rust panics from unwinding across FFI boundaries.
- **Process Self-Defense (`proc-safety`)**: `init_process_safety` applies OS-level strict handle checks (Windows) and core-dump disabling (Unix).
