# GoldSrc.rs Empirical Benchmarks & Architectural Analysis

This document presents reproducible, empirical performance measurements for **GoldSrc.rs**, covering monomorphic Sewing Machine Architecture (SMA) frame dispatch, zero-allocation `pm_shared` physics, `AssetPipeline` BLAKE3 + `memmap2` caching, cache-aligned `GhostEdictTable` scans, and `silicon-kit` Castagnoli CRC32-C checksums.

All numbers below are directly observed from real benchmark runs on the testbed specified in Section 1.

---

## 1. Testbed Specification

| Parameter | Specification | Notes |
| :--- | :--- | :--- |
| **CPU** | 11th Gen Intel(R) Core(TM) i9-11900H @ 2.50GHz | 8 Cores / 16 Threads |
| **L1d Cache** | 32 KB per core | 64-byte cache lines |
| **L2 Cache** | 1,280 KB per core (10,240 KB total) | Private per-core cache |
| **L3 Cache** | 24,576 KB (24 MB) shared | Intel Smart Cache |
| **System Memory** | 16 GB (15.77 GB usable) | DDR4 Dual-Channel |
| **OS** | Windows 64-bit (`x86_64-pc-windows-msvc`) | 4 KB page size |
| **Rust Toolchain** | `rustc 1.99.1 (58cf8f9c3 2026-10-13)` | Workspace MSRV `1.88`, `opt-level = 3` |
| **Harnesses** | Criterion.rs `0.5.1`, custom scoreboard, `dhat` `0.3.3` | Baseline `x86_64` target features |

---

## 2. Monomorphization & Zero-Allocation Proof

### 2.1 LLVM IR Bloat Reduction (`cargo llvm-lines`)

Eliminating dynamic dispatch (`dyn WorldTrace`) in favor of monomorphic generics (`pm_player_move<W: WorldTrace>`) and SMA compile-time composition reduced generated LLVM IR in `goldsrc-engine-physics`:

| Metric | Before (`dyn WorldTrace`) | After (Monomorphic `BspWorldCollision`) | Delta |
| :--- | :---: | :---: | :---: |
| **Total LLVM IR Lines** | `6,363` | **`3,767`** | **-40.8%** |
| **Dynamic Trait Objects (`dyn WorldTrace`)** | Present | **`0`** | Eliminated |
| **Monomorphized Copies** | — | **`85`** | Compact hot-path footprint |

Top hot-path functions in `goldsrc-engine-physics` (`cargo llvm-lines -p goldsrc-engine-physics`):

- `BspWorldCollision::find_ladder`: 638 lines (16.9%)
- `BspWorldCollision::trace_player_hull`: 601 lines (16.0%)
- `BspWorldCollision::recursive_hull_check`: 362 lines (9.6%)
- `BspWorldCollision::test_player_position`: 255 lines (6.8%)

### 2.2 Heap Allocation Proof (`dhat`)

Verified via `cargo test -p goldsrc-engine --test zero_alloc_hotpath`:

- **Hot loop**: 100 consecutive iterations of `GoldSrcEngine::step_frame(0.01)` + `pm_player_move(..., &FlatGroundWorld)`.
- **Observed `dhat::HeapStats`**: `total_blocks = 0`, `total_bytes = 0`, `curr_blocks = 0`, `curr_bytes = 0`.

---

## 3. Empirical Engine Scoreboard & Criterion Microbenchmarks

### 3.1 Core Engine, Physics, FFI & Network Hot Paths

| Subsystem / Benchmark | Scoreboard Latency | Scoreboard Throughput | Criterion (`--quick`) | Notes |
| :--- | :---: | :---: | :---: | :--- |
| **SMA 5-Phase `GoldSrcEngine::step_frame()`** | **2.35 ns/op** | **426,057,688 ticks/sec** | **5.31 ns** `[5.27..5.32 ns]` | 0 heap allocs, zero vtables |
| **`pm_player_move::<BspWorldCollision>`** | **188.05 ns/op** | **5,317,735 ticks/sec** | **134.51 ns** `[134.43..134.83 ns]` | Synthetic BSP30 + floor `CollisionModel` |
| **`GhostEdictTable` 64/2048 Dirty Scan** | **648.83 ns/scan** | **1,541,226 scans/sec** | **677.86 ns** `[676.27..684.21 ns]` | `size = 128 B`, `align = 64 B`, `U6`/`U14`/`RelPtr` |
| **`hardware_crc32c` (1,400 B MTU Packet)** | **5,269.65 ns/op** | **253.36 MB/s** | **5.33 µs** (**250.53 MiB/s**) | Default `x86_64` baseline (no `+sse4.2`) |
| **`hardware_crc32c` (64 KB Chunk)** | **248.11 µs/op** | **251.91 MB/s** | **262.23 µs** (**238.34 MiB/s**) | Default `x86_64` baseline (no `+sse4.2`) |

> [!NOTE]
> Under default `x86_64-pc-windows-msvc` compilation without `-C target-cpu=native` or `-C target-feature=+sse4.2`, `hardware_crc32c` executes at ~252 MB/s (~10 cycles/byte). Enabling target-specific SSE4.2 instructions unlocks hardware `crc32q` throughput.

### 3.2 Cold Legacy Parse vs Warm `AssetPipeline` BLAKE3 `Mmap` Cache Hit

Measured on synthetic valid payloads (set `GOLDS_GAME_DIR` to evaluate against real `de_dust2.bsp`):

| Asset Pipeline Operation | Payload Size | Cold Parse + Commit | Warm `Mmap` Cache Hit | Criterion Warm Hit | Speedup (`Cold / Warm`) |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **`load_bsp_level_full_with_search_dirs`** | 124 B (synthetic BSP30) | **1,197.60 µs** | **91.00 µs** | **78.99 µs** | **13.16x** |
| **`load_mdl_cached`** | 244 B (synthetic IDST v10) | **487.00 µs** | **40.81 µs** | **42.47 µs** | **11.93x** |
| **`load_wav_cached`** | 8,236 B (22.05 kHz PCM16) | **448.10 µs** | **45.00 µs** | **45.35 µs** | **9.96x** |

---

## 4. Theoretical Roofline, L1d & DRAM Ceiling Analysis

1. **L1d-Resident Engine Tick (`GoldSrcEngine::step_frame`)**:
   - The 5-phase SMA pipeline compiles to a single monomorphic state machine operating over stack-resident `FrameIntent` / `EngineFrameContext`.
   - At **2.35–5.31 ns/op** (~6–13 CPU cycles at 2.5 GHz base / ~4.6 GHz boost), execution is strictly **core-execution / register-bound** with zero DRAM stalls and zero heap pressure.
2. **Cache-Line-Aligned `GhostEdictTable` (`128 B` stride, `64 B` alignment)**:
   - Each `GhostEdict` occupies exactly **2 cache lines (128 B)**, packing `KinematicsIr`, `BoundsIr`, `U6`, `U14`, and `RelPtr<u8, i16>` without padding waste.
   - The 2048-bit dirty bitmask (`[u64; 32]`) is **256 bytes (4 cache lines)** and resides permanently in **32 KB L1d**.
   - Scanning 64 dirty edicts out of 2,048 touches 4 bitmask cache lines + 128 edict cache lines = **8,448 bytes** (~25.8% of L1d), completing in **648.83 ns** (~10.1 ns per dirty edict including `write_kinematics` + `drain_dirty`).
3. **`AssetPipeline` `Mmap` Warm Path**:
   - Warm hits bypass legacy BSP/MDL/WAV parsing, triangulation, and lightmap packing, paying only BLAKE3 key hashing + OS virtual memory mapping (`memmap2`). On synthetic headers, OS file-open/mmap syscall latency (~40–91 µs) dominates; on multi-megabyte production `.bsp` levels, cold parse takes tens of milliseconds while warm `Mmap` remains O(1) syscall-bound.

---

## 5. Reproducible Commands

```powershell
# 1. Zero-allocation proof (dhat)
cargo test -p goldsrc-engine --test zero_alloc_hotpath

# 2. Monomorphization / LLVM IR line count check
cargo llvm-lines -p goldsrc-engine-physics | Select-Object -First 25

# 3. Empirical scoreboard harness (optionally set $env:GOLDS_GAME_DIR for real de_dust2.bsp)
cargo bench -p goldsrc-engine --bench engine_scoreboard

# 4. Criterion microbenchmarks
cargo bench -p goldsrc-engine --bench criterion_hotpath -- --quick
```
