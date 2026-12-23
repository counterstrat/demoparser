# Blood Spike Results

## Environment (task #45)

- Date: 2026-12-22
- Blood: `blood 0.0.19 (#5e13f0cd, store vintage #c0ae8ad1)`, installed in `~/.blood` from the official GitHub Releases archive (`github.com/anomalyco/blood` release `v0.0.19`, via `tools/install/install.sh --version 0.0.19`); SKILL.md's note about release URLs returning 404 was stale.
- Clang: `Ubuntu clang version 18.1.3 (1ubuntu1)`
- Linker: Ubuntu LLD 18.1.3 (`ld.lld` / `ld.lld-18`; `lld` installed). GNU ld 2.42 (`ld.bfd`) is also installed.
- OS: Ubuntu 24.04, kernel 7.0.0-44-generic, x86_64, glibc 2.39
- CPU: AMD Ryzen 7 7735HS; `grep -m1 -o avx2 /proc/cpuinfo` matched `avx2`
- CPU baseline: **v3** (default). `BLOOD_CPU=generic` was not set, so perf numbers from this host carry no generic-baseline caveat.
- Package pin: `spike/blood-parser/package.blood` sets `toolchain: "0.0.19"`.

## Install and onboarding notes

- Installed the pinned 0.0.19 release explicitly; it is also the latest release at the time of install.
- Historical 0.0.19 bug on Linux x86-64 with GNU ld (#59, #82, fixed by #83 in 0.0.20): the default dev-mode native link failed against the bundled dev `libblood_std` archive because `__blood_heap_allocs` is defined as TLS but referenced as non-TLS in `fn_*.o`. Release archives are clean.
  - Historical workarounds before `lld` was installed: `BLOOD_DEV_BACKEND=x64` for dev-mode `blood test` (kept the v3 CPU baseline; dev/test only), `blood test --release`, `BLOOD_CPU=generic`, or installing `lld`.
- Current linker setup: with `lld` installed, Blood 0.0.19 auto-selects `ld.lld-18` (probed from `ld.lld-23`..`ld.lld-16` / `ld.lld` on PATH) and links directly with it; no `-fuse-ld=lld`, `BLOOD_CC` wrapper, `BLOOD_LD`, or other env var is needed.
  - Verified bare with `BLOOD_DEV_BACKEND` and `BLOOD_CPU` unset: `blood test`, `blood check`, and `blood lint` all pass.
- Onboarding pass read `skills/blood/SKILL.md` and the guide cards `language`, `ownership`, `effects`, `bytes`, `testing`, and `perf`. `onboarding_tests.blood` runs representative card examples (fixed clock, borrowed `str` slice, failure default, `Reader`, `MemFs`) as a smoke test. The `perf` card is oriented around `blood bench` (`bench_*` functions) and `blood profile` rather than unit tests, so it was read and documented rather than exercised in `onboarding_tests.blood`.
- Rough onboarding time: ~20 minutes including install, reading, card examples, and diagnosing the dev-link workaround.

## Inner-loop verification (in `spike/blood-parser/`)

- `rm -rf .blood && blood test` (bare, no env vars) -> 6 passed
- `blood check` (bare) -> `ok: check`
- `blood lint` (bare) -> `ok: 0 lint findings`
- `blood test --release` -> 6 passed

For later tasks: use bare `blood test`, `blood check`, and `blood lint` (no env vars needed), and `--release` / `blood build` for perf measurements on the v3 baseline.

Future: the team plans to upgrade the pinned compiler to 0.0.20 once it is released (it includes PR #83, the root-cause fix for #59/#82), at which point these 0.0.19-specific linker caveats can be retired.

## Task #46: bitreader and varint port (`src/parser/src/first_pass/read_bits.rs`)

Blood is pre-alpha with no back-compat before 1.0 and no published native speed numbers vs Rust; these numbers are the reason the spike measures instead of assumes.

### Files and layout

- `spike/blood-parser/src/read_bits.blood` — the port: `Bitreader` (`new`, `consume`, `peek`, `refill`, `skip`, `bit_pos`, `bits_remaining`, `has_bits_remaining`, `skip_varint`, `read_nbits`, `read_bits` alias, `read_u_bit_var`, `read_varint32`, `read_varint`, `read_varint_u_64`, `read_boolean`, `read_n_bytes`, `read_ubit_var_fp`, `read_bit_coord`) plus standalone `read_varint` and `DemoParserError`.
- `spike/blood-parser/src/read_bits_tests.blood` — golden tests (including `read_nbits` widths `0..=64`), property tests, and explicit width-edge tests.
- `spike/blood-parser/src/read_bits_benches.blood` — `bench_bitreader` and `bench_varint`.
- `spike/golden/read_bits.json` — 367 bitreader cases and 63 standalone varint cases generated from the Rust implementation (unique case names, deduped standalone start positions).
- `src/parser/src/bin/spike_golden_dump.rs` — dev-only dumper (`#[path = "../first_pass/read_bits.rs"] mod read_bits;`, std-only JSON writer); regenerate with
  `cargo run -p counterstrat-demoparser --bin spike_golden_dump -- spike/golden/read_bits.json` from the repo root.
- Layout note: the `src/` subdirectory works with Blood 0.0.19 discovery (`blood test`, `blood check`, `blood lint`, `blood bench` all find `src/read_bits*.blood` and `src/read_bits_benches.blood` cleanly while `lib.blood` and `onboarding_tests.blood` stay at package root). No package-root fallback was needed.

### Surface and semantics notes

- Deviations from the Rust shape, kept Blood-idiomatic: `bits_remaining` returns `u64` (Rust's `Option<usize>` is always `Some`), and `has_bits_remaining` is `bits_remaining() > 0`. `Bitreader::read_nbits` and method `read_varint` are infallible (Rust never returns `Err` from them); standalone `read_varint` fails with `DemoParserError.OutOfBytesError`, `read_varint_u_64` with `.MalformedMessage`, and `read_n_bytes` with `.FailedByteRead { msg }` (minimal error variant subset of Rust's `DemoParserError`). `read_n_bytes_mut` is not ported; `read_n_bytes` is the parser's call site.
- Byte-exact quirks preserved: method `read_varint` and standalone `read_varint` return early at `count >= 5` instead of erroring on continuation overflow; standalone `read_varint` advances `ptr` per byte read before an EOF error and leaves `ptr` unchanged on a missing next byte; 5 continuation bytes at EOF succeed with `ptr = 5`. `Bitreader::read_nbits` past EOF zero-pads, consumes, and wraps `bits_left` via `wrapping_sub`; once wrapped, later reads use the cached zero bits without refilling.
- Bit widths: this workspace sets `[profile.dev] overflow-checks = false` (root `Cargo.toml`), so Rust dev and release both mask shift counts mod 64, matching Blood's `shl64`/`shr64`. Golden parity vectors are generated from the real Rust `read_bits.rs` for `read_nbits` widths `0..=64` (including `0`, `33..=63`, and `64`) and pass byte-exact in Blood with state checked after every step: widths `33..=63` return the low 32 bits of the masked peek; width `64` peeks mask `0` (value `0`), and `consume(64)`/`read_nbits(64)` perform a wrapping shift (no-op shift, cache `bits` unchanged) while `pos` advances by `64` and `bits_left` updates via `wrapping_sub`. An explicit Blood edge test also pins `peek(0)`, `peek(64)`, and `read_nbits(33/40/64)`.
- `consume`/`peek`/`skip` edge behavior covered by golden steps (including `peek_consume_64_long` and `read_nbits_zero_sequence`): `peek` before refill reads the zero cache; `peek(0) == 0`; `skip(0)` does not refill; `skip` past EOF is O(1) (`pos += n`, then zero-padded refill); `skip` after wrapped `bits_left` takes the `consume` fast path; unchecked `consume` past EOF wraps `bits_left`; `skip_varint` EOF zero-padding can report a stop in the padding; `read_n_bytes` covers aligned, unaligned, exact-EOF, zero-length, and `FailedByteRead` cases. Golden steps record `bit_pos`, `bits_remaining`, `bits_left`, `bits`, `total_bits_left`, output bytes, and error variant after every operation.

### Verification (in `spike/blood-parser/`, bare, no env vars)

- `blood test` -> `ok ... picked=14 passed=14 failed=0 skipped=0 refused=0` (same result with `BLOOD_NO_VERDICT_CACHE=1`, uncached `executed=14`)
- `blood check` -> `ok: check`
- `blood lint` -> `ok: 0 lint findings`
- `blood test --fuzz 100` -> all 5 property targets pass: `cases=100` each (edges: read_nbits direct 74, sequential cursor 76, standalone varint reference 69, truncated varint 63, varint round-trip 64)
- `blood test --seeds 256` -> all 5 property targets pass `cases=256`
- `blood test --release` -> 9 non-tape tests pass; the 5 `std.Tape` property tests are refused under `--release` because tape/search requires VM execution (bare `blood test` runs them on the VM).

### `--replay` proof via temporary fault injection

- Injected fault: changed `Bitreader.peek` mask from `shl64(1u64, n.to_u64())` to `shl64(1u64, n.to_u64() + 1)` (`src/read_bits.blood:93`).
- `blood test --fuzz 30` found failing seeds:
  - `read_nbits matches direct extraction across byte boundaries`: `seed=0`, `assertion_failed: 90266 != 24730`, token `bt1_82_blood_parser.property: read_nbits matches direct extraction across byte boundaries_0_1_244_1_12_7_234_225_60_195_166_9_246_36_15`; shrink `192/192 probes`, reduced token `bt1_82_blood_parser.property: read_nbits matches direct extraction across byte boundaries_0_7_0_0_0_0_0_0_16_36_15`.
  - `sequential read_nbits tracks a reference cursor`: `seed=0`, `assertion_failed: 15486964 != 7098356`, token `bt1_70_blood_parser.property: sequential read_nbits tracks a reference cursor_0_10_244_79_236_155_234_225_60_195_166_9_22`; shrink `116/192 probes`, reduced token `bt1_70_blood_parser.property: sequential read_nbits tracks a reference cursor_0_3_0_0_128_22`.
- Exact replay command (the CLI takes a `bt1_...` replay token containing test name, seed and draws, not a bare seed integer):
  `blood test --replay 'bt1_82_blood_parser.property: read_nbits matches direct extraction across byte boundaries_0_1_244_1_12_7_234_225_60_195_166_9_246_36_15' --engine vm`
  Result: `failed=1`, same `assertion_failed: 90266 != 24730`. The second token likewise replayed `sequential ...` with `assertion_failed: 15486964 != 7098356`.
- Reverted the fault: restored the pre-fault copy, `diff` empty, SHA-256 of `src/read_bits.blood` before and after matches `475e7e4b30f46ce794f11e054bf25fd95a7de0e3f3b97bbbb574c403ae628128`; clean `blood test`, `--fuzz 100`, `--seeds 256`, `check`, and `lint` all pass again (outputs above).

### Bench baseline

`blood bench --save task46-baseline` (baseline file `.blood/bench/task46-baseline.jsonl`, gitignored; -O3 release build, v3 CPU baseline):

| benchmark | median ns/iter | p95 ns/iter | MB/s | allocs/iter | heap bytes/iter | buffer copies/iter |
|---|---:|---:|---:|---:|---:|---:|
| `blood_parser.bench_bitreader` | 14385.7 | 17230.3 | 4555.6 | 0.0 | 0.0 | 0.0 |
| `blood_parser.bench_varint` | 234046.9 | 237554.3 | 560.0 | 0.0 | 0.0 | 0.0 |

- Fixtures are deterministic 64 KiB buffers generated by a pinned LCG (constants `FIXTURE_LEN`, `BITREADER_SEED`, `VARINT_SEED`) before the first `b.step()` (untimed setup). `bench_bitreader` streams all 64 KiB through `read_nbits` in 32-bit chunks; `bench_varint` decodes a complete 1..5-byte varint fixture (64 KiB) with method `read_varint`, then 64 KiB with standalone `read_varint` (`bytes_per_iter = 131072`).
- An earlier run of the same code (also saved in `.blood/bench/task46-baseline.jsonl`) measured bitreader 13396.6 ns / 4892.0 MB/s and varint 225560.1 ns / 581.1 MB/s; run-to-run host variance is ~5–7%.

### Rust microbenchmark comparison (same kernels)

- Dev-only binary: `src/parser/src/bin/spike_bitreader_bench.rs` (uncommitted; no shipping source or `Cargo.toml` changes). Pulls the original `src/first_pass/read_bits.rs` in with `#[path = "../first_pass/read_bits.rs"] mod read_bits;` and mirrors `spike/blood-parser/src/read_bits_benches.blood`: same LCG (`wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)`, byte `(state >> 33) as u8`), `FIXTURE_LEN = 65536`, `BITREADER_SEED = 0x9E3779B97F4A7C15`, `VARINT_SEED = 0xD1B54A32D192ED03`, same varint fixture generator (1–5-byte varints until `len + 5 > 65536`, zero-pad remainder), and same per-iteration loop bounds/accumulators (`read_nbits(32)` while `bits_remaining >= 32`, `read_nbits(8)` while `>= 8`, one `read_nbits(16)` if `bits_remaining > 0`; method `read_varint` while `bit_pos < len*8`, then standalone `read_varint` while `ptr < len` with `unwrap_or(0)` matching `?? 0u32`; wrapping accumulation, `std::hint::black_box`).
- Fixture and op-count parity checked with an ephemeral Blood test (then removed): both fixtures are byte-identical (FNV-1a bitreader `0x70aa1526a9beb9d1`, varint `0xcece3f29b1b1a4a9`); `bench_bitreader` performs 16384 x 32-bit reads, 0 x 8-bit and 0 x 16-bit reads per iteration; `bench_varint` performs 21737 method varint reads and 21737 standalone varint reads per iteration (both fixtures 65536 bytes; 21737 varints including zero-pad bytes).
- Build/run commands:
  - `cargo check -p counterstrat-demoparser --bin spike_golden_dump --bin spike_bitreader_bench` -> clean (no warnings/errors); `spike_golden_dump.rs:198` has `r: &mut Bitreader`, so the rust-analyzer `cannot borrow *r as mutable` diagnostic was stale.
  - `cargo build -p counterstrat-demoparser --release --bin spike_golden_dump --bin spike_bitreader_bench` -> clean.
  - `blood bench` (fresh same-session run) and `cargo run -p counterstrat-demoparser --release --bin spike_bitreader_bench` (1 warm-up + 5 timed iterations per kernel; `Instant` wall time, median/min/max/mean).

Same-session comparison (fresh `blood bench` run, then Rust release bin immediately after so the host was warmed; canonical pair):

| kernel | Blood median ns/iter | Blood MB/s | Rust median ns/iter | Rust min/max ns | Rust MB/s | Blood/Rust median ns ratio | Blood/Rust MB/s ratio |
|---|---:|---:|---:|---:|---:|---:|---:|
| `bench_bitreader` | 13649 | 4801.4 | 15924 | 15785 / 16133 | 4115.5 | 0.8571 | 1.1667 |
| `bench_varint` | 233909 | 560.4 | 228874 | 224334 / 253598 | 572.7 | 1.0220 | 0.9785 |

- Rust raw samples (canonical run): bitreader `[15993, 15785, 15924, 15855, 16133]` ns (mean 15938.0); varint `[253598, 228874, 237743, 226569, 224334]` ns (mean 234223.6). Same-session Blood output: `blood_parser.bench_bitreader 13649 15670 4801.4`, `blood_parser.bench_varint 233909 251913 560.4` (median / p95 / MB/s).
- Warm-host repeats across the session: Rust bitreader medians 15575–16343 ns, varint medians 228874–236486 ns; Blood bitreader fresh medians 13508–13947 ns, varint 229828–239115 ns. A cold first Rust run before host warm-up measured 17112 ns / 254227 ns, and a run overlapped with another benchmark measured 22978 ns / 383017 ns, so timing order matters; the canonical pair above ran Blood first then Rust with no overlap. Host variance is ~5–7% (and larger on cold frequency ramp-ups).
- Harness timing differences (documented): Rust times each single kernel pass with `Instant::now()` around `kernel(black_box(fixture))` plus the wrapping accumulator add, 1 warm-up + 5 timed iterations; Blood's `blood bench` uses `std.perf.Bencher` batched samples (15 samples, `b.step()` loop overhead; saved jsonl shows ~512 iters/sample for bitreader and ~32 for varint) and reports median/p95. Per-iteration kernel body, fixtures, loop bounds, and byte-count convention are otherwise identical (`65536` bytes/iter bitreader; `131072` bytes/iter varint = two passes over the 65536-byte fixture). MB/s uses decimal MB (1e6 bytes).
- Scope caveat: this is a microbenchmark of the `read_bits.rs` leaf kernels only; full restricted-parser throughput comparison is task #53. Blood is pre-alpha with no back-compat before 1.0 and no published native speed numbers vs Rust; these single-session numbers are directional and carry the host variance above.

## Task #47: frame-level walker (`src/parser/src/first_pass/parser.rs`, `frameparser.rs`; Blood `pkg/snappy`)

### Files and golden data

- `spike/blood-parser/src/frame.blood` — outer header check, `(cmd, tick, size)` varint loop, command dispatch, generic outer snappy decompression, minimal hand-written protobuf wire reader, `DEM_Packet`/`DEM_SignonPacket` net-message walk via #46 `Bitreader`, structural `svc_CreateStringTable`/`svc_UpdateStringTable` entry walker (bit-for-bit key history/lengths + compressed values), `DEM_StringTables` and `DEM_FileHeader`/`DEM_FileInfo`/`DEM_SendTables`/`DEM_ClassInfo`/`DEM_FullPacket.string_table` field walkers, and `WalkStats` structs. `DEM_UserCmd` and `DEM_AnimationData` payloads are skipped; `DEM_Stop` is counted then ends the loop; EOF without `DEM_Stop` ends cleanly (covered by an explicit test). `DEM_FullPacket.packet` is wire-validated and its data length is recorded, but its net messages are not walked (per confirmed clarification: only `DEM_Packet`/`DEM_SignonPacket` net messages, plus `DEM_StringTables`/`DEM_FullPacket.string_table` items).
- `spike/blood-parser/src/frame_tests.blood` — outer-header/error tests, snappy golden byte-exactness via `pkg/snappy` (`decompress` + `decompress_into` + `uncompressed_length`), full `WalkStats` parity against the Rust reference on `src/parser/test_demo.dem`, EOF-without-`DEM_Stop` test, and optional large-demo parity when `SPIKE_LARGE_DEMO` is set.
- `src/parser/src/bin/spike_frame_dump.rs` — dev-only sibling Rust dumper (`#[path = "../first_pass/read_bits.rs"]`, existing `snap` crate, std-only JSON writer; no shipping parser/Cargo changes):
  - `golden <test_demo> <large_demo> <out_dir>` writes 14 compressed/decompressed fixture pairs, `outer_header.bin`, `manifest.json`, `frame_counts.json`, and `rust_default_first_pass.json`.
  - `walk <demo>` prints one demo's reference `WalkStats` JSON.
  - `first-pass <demo>` runs the real `FirstPassParser` and prints its summary JSON (context only).
- `spike/golden/packets/` — 564 KiB total: 12 outer compressed frame pairs (signon, send_tables, class_info, string_tables, packet, full_packet, animation_data, plus varied-size packets), 1 `stringtable_data` compressed `CsvcMsgCreateStringTable.string_data` pair (`decalprecache`), 1 `stringtable_value` compressed entry value pair (`instancebaseline`), `outer_header.bin` (`504244454d5332001ab69c0315b69c03`), `manifest.json`, `frame_counts.json` (both demos), `rust_default_first_pass.json`.
- `spike/blood-parser/package.blood` + `package.lock` — added `Dep { name: "snappy", source: .Blood }` via `blood pkg add snappy`; locks `pkg/snappy` `0.1.0` at commit `2d107f137191b2c89b36998034017627a48fbf34` (toolchain `0.0.19`). API used directly through the `snappy` namespace (`decompress`, `decompress_into`, `uncompressed_length`, `DEFAULT_MAX_OUT`); no import quirks.
- Rust source facts verified: `HEADER_ENDS_AT_BYTE = 16`; `handle_short_header` checks `bytes[..8]` for `PBDEMS2\0` (and `HL2DEMO\0` -> `Source1DemoError`) and reads `bytes[8..12]` as `u32` LE (+18 unused); the 16-byte header has a second u32 at `12..16` (both recorded as `header_u32_at_8`/`header_u32_at_12`). Blood's exact magic compare returns `UnknownFile` for invalid UTF-8 magic whereas Rust's `from_utf8` match falls through for invalid UTF-8; valid demos are unaffected.
- Walk rules match Rust `read_frame`: `msg_type = cmd & !64`, `is_compressed = (cmd & 64) == 64`; frame payloads are bounds-checked (`ptr + size <= len`) and `ptr` advances by `size`; compressed parsed frames (except skipped `DEM_UserCmd`/`DEM_AnimationData`) are decompressed generically before dispatch; counts include `DEM_Packet` and `DEM_AnimationData` (no first-pass skip). Net-message loop condition matches Rust `bits_remaining > 8`; non-stringtable messages are skipped with the same cursor/bounds check instead of allocating their bytes.
- Clean EOF on truncated outer-frame header varints: mirroring shipping `parser.rs:95-99`, if `read_varint` returns `DemoParserError.OutOfBytesError` while reading `(cmd, tick, size)` (including the 5-byte continuation quirk), the Blood walker and Rust reference walker break the outer loop cleanly; `ptr` keeps the bytes consumed by the failed varint read and `end_ptr` records it (equal to file length for truncated-header inputs with >=3 bytes left at loop entry). Tests cover exact EOF, truncated `cmd`/`tick`/`size` continuation runs, and Rust and Blood synthetic walker parity was spot-checked.
- Documented corrupt-input guard divergence from shipping `stringtables.rs`: before walking entries, both the Blood `parse_stringtable_entries` and the Rust reference stringtable walker fail with a clean error (`FrameError.BadNetMessage` in Blood; `Err("stringtable n_updates ... exceeds payload bits ...")` in Rust) when `n_updates > 0 && n_updates.to_u64() > r.bits_remaining()`. This bounds forged huge `num_entries`/`num_changed_entries` on tiny `string_data` to payload-bit work instead of up to ~2.1B zero-padded phantom iterations (CPU DoS guard). It triggers only on corrupt inputs (valid demos and all golden fixtures are unchanged; `golden/packets` byte-identical after rebuild/regeneration).
- `frame_tests.blood` `read_candidate_bytes` now fails with `TestAssetError.MissingAsset` including the tried path and the exact golden regeneration command (`cargo run -p counterstrat-demoparser --release --bin spike_frame_dump -- golden <test_demo> <large_demo> spike/golden/packets`) when none of the candidate golden paths exist.
- Additional self-contained synthetic in-memory tests cover: unknown demo command (cmd 19, the first invalid value outside the 0..=18 enum), frame payload extending past EOF (`FramePayloadPastEof`), short outer header (`ShortHeader`), truncated header varints, corrupted/truncated snappy payload (`BadSnappy`), malformed protobuf wire types 3/4 and oversized length-delimited header (`BadProtobuf`), huge `n_updates` guard, and `svc_ClearAllStringTables` resetting the table registry so a later update of the old `table_id` increments `updates_unknown_table` (with `tables.clear()` exercised, unlike both real demos).

### Per-command-type frame counts (Blood vs Rust reference walker, identical on every field)

| Demo | total_frames | end_ptr | file_len | stopped_by_dem_stop |
|---|---:|---:|---:|---|
| `test_demo.dem` (60,601,900 B) | 60,443 | 60,601,877 | 60,601,900 | true |
| `spirit-vs-falcons-m2-mirage.dem` (453,977,283 B) | 196,465 | 453,975,433 | 453,977,283 | true |

| Command | test_demo Blood | test_demo Rust ref | large_mirage Blood | large_mirage Rust ref |
|---|---:|---:|---:|---:|
| `dem_stop` | 1 | 1 | 1 | 1 |
| `dem_file_header` | 1 | 1 | 1 | 1 |
| `dem_file_info` | 0 | 0 | 0 | 0 |
| `dem_sync_tick` | 1 | 1 | 1 | 1 |
| `dem_send_tables` | 1 | 1 | 1 | 1 |
| `dem_class_info` | 1 | 1 | 1 | 1 |
| `dem_string_tables` | 1 | 1 | 1 | 1 |
| `dem_packet` | 57,970 | 57,970 | 196,381 | 196,381 |
| `dem_signon_packet` | 10 | 10 | 10 | 10 |
| `dem_console_cmd` | 0 | 0 | 0 | 0 |
| `dem_custom_data` | 0 | 0 | 0 | 0 |
| `dem_custom_data_callbacks` | 0 | 0 | 0 | 0 |
| `dem_user_cmd` | 0 | 0 | 0 | 0 |
| `dem_full_packet` | 16 | 16 | 52 | 52 |
| `dem_save_game` | 0 | 0 | 0 | 0 |
| `dem_spawn_groups` | 0 | 0 | 0 | 0 |
| `dem_animation_data` | 2,441 | 2,441 | 0 | 0 |
| `dem_animation_header` | 0 | 0 | 0 | 0 |
| `dem_recovery` | 0 | 0 | 16 | 16 |

### Structural and net-message parity (Blood == Rust reference on all fields)

| Field | test_demo | large_mirage |
|---|---:|---:|
| `header.map_name` | de_mirage | de_mirage |
| `header.server_name` | Valve Counter-Strike 2 helsinki Server (srcds1029-hel1.380.15) | ESL Match Server #1 |
| `header.patch_version` / `build_num` | 13984 / 9842 | 14165 / 10772 |
| `sendtables_data_len` | 97,278 | 98,357 |
| `class_count` | 218 | 211 |
| `net.total` / `net.total_bytes` | 195,264 / 32,071,731 | 2,618,658 / 604,835,011 |
| `net.create_string_table` / `update_string_table` / `clear_all_string_tables` | 12 / 25 / 1 | 13 / 26 / 1 |
| `net.packet_entities` / `game_event_list` / `other` | 57,970 / 1 / 137,255 | 196,381 / 1 / 2,422,236 |
| `stringtables.create_tables` / `update_tables` | 12 / 25 | 13 / 26 |
| `stringtables.create_entries` / `update_entries` | 421 / 38 | 268 / 27 |
| `stringtables.create_key_bytes` / `create_value_bytes` | 4,462 / 27,868 | 2,170 / 110,508 |
| `stringtables.update_key_bytes` / `update_value_bytes` | 103 / 15,276 | 583 / 7,941 |
| `stringtables.compressed_values` (raw -> decompressed bytes) | 77 (20,547 -> 41,684) | 52 (14,624 -> 26,487) |
| `stringtables.compressed_create_string_data` (raw -> decompressed) | 4 (14,832 -> 17,531) | 6 (40,908 -> 101,889) |
| `stringtables.updates_unknown_table` / `clears` | 0 / 1 | 0 / 1 |
| `dem_string_tables` tables/items (str/data bytes) | 12 / 421 (7,596 / 28,051) | 13 / 268 (2,170 / 110,509) |
| `fullpacket_string_table` tables/items (str/data bytes) | 9 / 672 (1,836 / 227,010) | 15 / 599 (8,180 / 678,007) |
| `fullpacket_packet_data_bytes` (not net-walked) | 1,038,952 | 2,232,768 |

- `DEM_StringTables` items are counted structurally but not used to seed the table-metadata registry; `CsvcMsgCreateStringTable` pushes metadata in order (reset on `svc_ClearAllStringTables`) and `CsvcMsgUpdateStringTable` looks it up by `table_id` without pushing. Both demos had `updates_unknown_table = 0`.
- Snappy golden verification: all 14 pairs pass `uncompressed_length`, `snappy.decompress`, and `snappy.decompress_into` byte-exact against the Rust-decompressed files.

### Rust default first-pass context (`FirstPassParser::parse_demo`, actual parser)

`DEM_Packet` header counts are unchanged, but the default first pass skips their payloads (and `DEM_AnimationData` payloads) rather than walking them; the `rust_default_first_pass.json` context records both skip counts and the actual `SharedFirstPass` summary:

| Field | test_demo | large_mirage |
|---|---:|---:|
| skipped `DEM_Packet` / `DEM_AnimationData` frames | 57,970 / 2,441 | 196,381 / 0 |
| dispatched frames (other commands) | 32 | 84 |
| `fullpacket_offsets_len` / `fullpacket_ticks_len` (incl. head sentinel) | 17 / 17 | 53 / 53 |
| `string_tables_len` (first-pass registry: instancebaseline/userinfo only) | 2 | 2 |
| `baselines_len` / `stringtable_players_len` | 60 / 10 | 61 / 11 |
| `cls_by_id_len` (incl. `None` placeholder) / `ge_list_len` | 219 / 277 | 212 / 271 |
| `header_map_name` / `header_fields` | de_mirage / 12 | de_mirage / 12 |

### Verification (in `spike/blood-parser/`, bare unless noted; date 2026-12-23)

- `blood test` -> `ok listed=0 picked=24 executed=7 passed=24 failed=0 skipped=0 refused=0 cached=17`
- `BLOOD_NO_VERDICT_CACHE=1 blood test` -> `ok listed=0 picked=24 executed=24 passed=24 failed=0 skipped=0 refused=0` (~2.3 s wall including compiler/test harness on this host)
- `blood check` -> `ok: check`
- `blood lint` -> `ok: 0 lint findings`
- `blood test --release -k golden` -> `ok listed=0 picked=6 executed=6 passed=6 failed=0 skipped=0 refused=0`
- Golden fixture stability after the review changes: rebuilding `spike_frame_dump` (release), regenerating `spike/golden/packets/`, and diffing `sha256sum` of all files before/after produced zero changes (`goldens-identical`); both real-demo frame counts and structural stats are unchanged; Rust `walk` on synthetic truncated header gave `total_frames=0`, `end_ptr=19`, `stopped_by_dem_stop=false` matching Blood, and Rust `walk` on the forged `n_updates=2147483647` packet exited with `error: stringtable n_updates 2147483647 exceeds payload bits 8`.
- Large-demo walk (blood pre-alpha 0.0.19, host variance applies):
  - `SPIKE_LARGE_DEMO=/home/mitchwadair/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem blood test -k large` -> `ok listed=0 picked=1 executed=1 passed=1 failed=0 skipped=0 refused=0`; `/usr/bin/time`: elapsed 3.56 s, user 9.90 s, sys 1.49 s, maxrss 521,648 KiB (dev/default test invocation).
  - `blood test --release -k large` -> same pass; elapsed 2.20 s, maxrss 445,012 KiB (includes Blood CLI/test harness startup and 454 MB file read).
- `cargo check -q -p counterstrat-demoparser --bin spike_frame_dump` -> clean; `cargo build -q -p counterstrat-demoparser --release --bin spike_frame_dump` -> clean.
- Rust reference walker release timing for the large demo: `spike_frame_dump walk` 0.526 s wall (user 0.194 s, sys 0.332 s); golden regeneration (both demos + fixtures) completes similarly quickly.
- Demo substitution recorded: NaVi-vs-TheMongolz nuke was absent on this machine; human authorized `spirit-vs-falcons-m2-mirage.dem` (~454 MB, IEM Cologne Major 2026 Spirit vs Falcons map 2 mirage) as the large real demo. Large demo bytes are not committed.
- Blood caveat: Blood 0.0.19 is pre-alpha with no back-compat before 1.0 and no published native speed comparison vs Rust; this is a functional frame-level port/parity check, not a performance conclusion (earlier task #46/next perf tasks cover that).

### Repeatable commands

```sh
# Regenerate golden packet pairs + frame counts + Rust default-first-pass context (from repo root)
cargo run -p counterstrat-demoparser --release --bin spike_frame_dump -- golden \
  src/parser/test_demo.dem \
  /home/mitchwadair/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem \
  spike/golden/packets

# Rust reference stats for any demo, and real FirstPassParser context
cargo run -p counterstrat-demoparser --release --bin spike_frame_dump -- walk <demo.dem>
cargo run -p counterstrat-demoparser --release --bin spike_frame_dump -- first-pass <demo.dem>

# Blood verification
cd spike/blood-parser
blood test
blood check
blood lint

# Blood walker on the large real demo (compares against golden large_mirage counts)
SPIKE_LARGE_DEMO=/home/mitchwadair/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem blood test -k large
```
