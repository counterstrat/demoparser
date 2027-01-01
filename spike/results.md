# Blood Spike Results

## Task #54: final decision document (human decision recorded 2026-12-31)

Status: **DECISION RECORDED 2026-12-31 — GO: commit to the Blood rewrite.** The human-confirmed conditions are recorded below; detailed task evidence remains in the task sections below (tasks #45–#53, #57; no task #52 artifact is present on this branch). No Phase 1 work has started.

### Consolidated gate verdicts

| Gate | Verdict | Measured number / evidence | Conditions / caveats | Detail section |
|---|---|---|---|---|
| 1. Restricted-parse ST ≥85% of Rust; ≥parity after tuning | **PASS** | ST throughput: `test_demo` **302.04 vs 198.05 MB/s (1.525×)**; large mirage **429.77 vs 323.12 MB/s (1.330×)**. Combined Blood sparse+sink+dense: `test_demo` 216.759 ms vs 306 ms (**1.41×**); large 1,122.164 ms vs 1,405 ms (**1.25×**). MT context: 1,145.78 vs 680.92 MB/s (1.683×), 2,158.82 vs 1,286.05 MB/s (1.679×). | No Blood-specific tuning applied. Rust timed span emits dense columns; Blood emits sparse sink (no native dense collection path; dense is derived and measured in Gate 7). Counting allocator adds <1% and only to Rust. | Task #53, Gate 1 |
| 2. Peak heap not worse than Rust; decode loop `@budget(max_heap_allocs: 0)` | **PASS** | Peak live heap Blood vs Rust: `test_demo` ST **12.57 vs 64.49 MiB (0.195×)**, MT **41.19 vs 68.82 MiB (0.599×)**; large ST **44.12 vs 124.27 MiB (0.355×)**, MT **81.31 vs 203.84 MiB (0.399×)**. Decode loop **0 hot-loop allocations**, budget annotation holds with no trap under e2e and release suite. | Alloc calls / alloc bytes are directional only (counting `GlobalAlloc` vs `blood profile --json`); peak heap is the Gate 2 comparison. | Task #53, Gate 2 |
| 3. WASM builds and runs on the latest Blood toolchain; size reasonable/not egregious (**criterion revised by human**) | **OPEN — build now succeeds; run/size verdict pending #52 (not a go/no-go blocker)** | Rust wasm context: `src/node/wasm/demoparser_bg.wasm` **3,680,010 B raw / 940,654 B gzip**. On 0.0.29 the spike cdylib wasm build succeeds with the C-shim workaround for upstream anomalyco/blood#3023: `blood build --target wasm32-unknown-unknown --emit cdylib` -> `blood_parser.wasm` **469,753 B raw / 174,740 B gzip**, no host imports, expected `blood_alloc`/`blood_free`/`blood_ffi_*` exports present. Runtime smoke and Parquet round-trip remain #52. **Wasm32 Arrow C Data layout risk:** `SCHEMA_BYTES=72`, `ARRAY_BYTES=80`, `STREAM_BYTES=40`, and 8-byte pointer slots in `exports.blood` assume LP64 and only native layout assertions exist; #52 must verify wasm32 pointer width/ABI for `blood_ffi_parse_stream` before Gate 3 can claim "runs". History: 0.0.20 failed in LLVM lowering; 0.0.28 got past lowering and failed at `wasm-ld` with callback symbol type mismatch (`blood_ffi_array_release`, etc.). | Human-confirmed criterion: WASM must be made to work on the latest Blood toolchain before browser/WASM work proceeds; size is not a gate unless egregious. WASM is single-threaded, so perf expectations use the ST numbers (Gate 1 ST: 1.33–1.53×; combined dense 1.25–1.41×). C-shim workaround is removable once upstream PR #3476 lands. | New synthesis finding; original #52 absent; build retry in task #55 |
| 4. `proto.gen` regenerates spike protos with passing decode tests | **PASS via normalization pipeline** | Raw `bproto generate` on untouched Valve protos fails (proto3-only, `extend`, extension ranges, nonzero-first enums, `required`). With committed Blood normalizer + external `protoc` descriptor emitter: `bproto generate`/`check` exit 0, **61/61 differential fixtures** field-for-field vs prost, full `PROTO_NAMES` set generates **16 files / 38,989 lines** and passes `blood check`. | External `protoc` required for proto2; custom options/defaults/extension metadata dropped; `proto3_optional` without synthetic oneofs; `ZzDummyZero` enum variant/default for nonzero-first enums; only spike messages have differential fixtures. | Task #48, Gate 4 |
| 5. No show-stopper ownership-checker gaps; no raw-pointer escape hatches in hot paths | **PASS (spike scope)** | **0 show-stopper checker gaps observed**; **0 `std.Unsafe` references in parser/decode/sink hot paths**; all **11 `std.Unsafe` references** are confined to one C-ABI file (`exports.blood`: 8 `provide { std.Unsafe }` blocks + 3 pointer-helper signatures). Escape hatches: FFI pointer reads/writes; `SliceProbe.memset` slice-address hack; `huf_cache.c` atomic slot + `std.hot` for process-global huf cache/callbacks. | Pre-alpha checker caveat (verbatim from SECURITY.md): “the ownership checker is early pre-alpha and still accepts some unsafe programs.” `std.Map` has predictable hashing; production port should use `std.SecureMap` for demo-controlled string keys. Cross-thread `std.hot` release untested. | Tasks #49, #51, #53; qualitative below |
| 6. Python ctypes smoke returns identical frames vs Rust on all demos | **PASS on both available demos (accepted by human)** | **4 import paths × 2 demos** frame-equal to Rust sparse oracle: `test_demo` 249,023 rows; large mirage 822,320 rows. Dense export cell-for-cell vs Rust `BDEMPD01` oracle: 579,700 / 1,963,810 rows. Parse medians C Data native: 183.188 ms / 995.515 ms; import 0.524 ms / 1.543 ms; 5 runs. | Two-demo parity is accepted by the human; a third demo from `~/Downloads` can be added later if desired (not blocking). de_ancient and NaVi nuke were absent; the human-authorized mirage substitute was used (#47/#51). Cross-thread release of `std.hot` holds untested. | Task #51, Gate 6 |
| 7. Dense reconstruction from sparse within ~10–15% of native dense collection | **PASS** | Blood `DenseFrame.from_sparse`: `test_demo` **16.116 ms vs Rust ST 306 ms = 5.27%**; large **65.835 ms vs Rust ST 1,405 ms = 4.69%**. | Baseline is Rust ST dense collection (same baseline as #50). Against Rust MT native collection the ratios are 18.1% / 18.7%, because Blood's dense sink is single-threaded and there is no parallel dense sink. | Task #53, Gate 7 |

### Qualitative record

**Ownership checker gaps encountered.** No acceptance gap was encountered during the spike: every accepted spike program behaved, and there is no verbatim “accepted unsafe program” diagnostic to quote. The generic pre-alpha caveat is verbatim from `SECURITY.md`: *“the ownership checker is early pre-alpha and still accepts some unsafe programs. If safe code crashes or corrupts memory, please report it privately.”* The pinned v0.0.20 release notes say it “Fixes several memory-safety bugs in the ownership checker.” Representative diagnostics encountered while extending the spike (correct rejections, not gaps; verbatim):
- `[access] rejected moved_read_param: cannot move out of read parameter ... — write move on that parameter, or .clone() it`
- `[access] rejected view_escapes: borrowed view ... a local cannot escape`
- `[access] rejected linear_not_consumed: linear value ... must be consumed before scope exit`
- `[check] rejected service_wiring: std.sys.Host is the whole machine, and only a program root grants it`
- `[load] rejected old_syntax: let mut was removed; write let instead`

**Escape hatches required (all in FFI glue, none in hot paths).**

| Hatch | Where | Why | Hot path? |
|---|---|---|---|
| `std.Unsafe` / `std.ffi.Ptr` / `MutPtr.from_raw` (11 references, 8 `provide` blocks) | `src/exports.blood` only | Arrow C Data struct/pointer writes, C ABI out pointers, callback handles | No — parser/decode/sink paths use **0** raw-pointer APIs |
| `SliceProbe.memset` extern probe | `src/exports.blood`; `memset` in `package.blood` `ffi.symbols` | No public address-of/slice-to-pointer API in 0.0.20 (`rt_slice_ptr` private) | No — C buffer handoff only |
| `huf_cache.c` atomic slot + `std.hot` | `src/huf_cache.c`, `src/exports.blood` | No mutable globals; process-once huf cache and callback state must live outside safe Blood locals | No — first-call cache/callback state; thread-pinned hold caveat |
| `@c_fn` / `@c_symbol` / `@export` | `src/exports.blood`, `spike/blood_parser.h` | C ABI callbacks and exports | No |
| `ffi_cb_shim.c` callback-address helpers | `src/ffi_cb_shim.c`, `src/exports.blood` | Wasm workaround for upstream anomalyco/blood#3023 (returns callback addresses as `u64`); removable once PR #3476 lands | No |

**Incremental inner-loop times** (same host, warm caches; host load/background varies; `blood check` incremental is effectively instant; full test includes build/harness):

| Command | Wall time | Result |
|---|---:|---|
| `blood check` (warm, after touch) | **0.01 s** | `ok: check` |
| `blood test -k 'mt merge_bucket'` (after touch) | **0.48 s** | 3 picked / 3 passed |
| `blood test` (verdict cache partly warm) | **9.02 s** | 74 picked / 40 executed / 74 passed / 34 cached |
| `BLOOD_NO_VERDICT_CACHE=1 blood test` | **8.30 s** | 74 picked / 74 executed / 74 passed |
| `blood test --release` | **5.56 s** | **0.0.29:** 75 picked / 75 executed / 75 passed / 0 refused (the five `std.Tape` property tests now pass under `--release`; earlier 0.0.19–0.0.28 notes below that record 69 executed / 5 refused are historical) |

**Ergonomic observations on the two-pass dataflow.** The Rust `FirstPassParser` borrow web ported cleanly to Blood’s owned `SharedFirstPass`/`ParserState` snapshots and `view` borrows; no lifetime syntax was needed, and the checker caught moved read parameters and escaping views at compile time. Friction points: call-site `mut`/`move` annotations, explicit `.view_of()` at generic/slice boundaries, second-class closures, no mutable globals or compile-time file inclusion, no public slice-to-pointer API, and `std.hot` thread-pinned state for callbacks (worked around in `exports.blood`/`huf_cache.c`). Upsides used directly: `@budget(max_heap_allocs: 0)` enforced the zero-allocation decode loop, `std.tasks` (`scope` + `par_for_chunks_mut`) gave deterministic, testable MT segmentation, `blood profile --compare` and `blood bench --save` provide CI-able regression baselines, and `std.sys.Fs.mmap_ro_os` maps large demos without a copy. The restricted port (bitreader through sinks, MT, memory profile, Python C ABI) fits the 1–2 week time box; full-parser migration still needs the remaining query surface and `std.SecureMap` for demo-controlled string keys.

**Maturity/platform caveats (from Blood README, SECURITY.md, Windows guide).** Blood is early pre-alpha with no backward compatibility before 1.0; pin the toolchain. Platform support: Linux x86-64 (Haswell+/v3; `BLOOD_CPU=generic` drops ISA) and Linux arm64, macOS 15+ arm64; Windows x86-64 experimental (CI-built/tests new program on 2026-12-22; desktop/ABI suites not rerun since store rewrite), Windows arm64 cross-compiles only; Intel macOS cross-compile only. Native code is trusted (`allow_ffi` is not a sandbox); `std.Map` has predictable hashing (use `std.SecureMap` for untrusted keys); `@budget`/`requires`/`ensures` are runtime checks, not proofs; cryptography/TLS unaudited (not used by the parser spike). WASM support exists in the toolchain; on 0.0.29 the spike parser cdylib links with the `ffi_cb_shim.c` workaround for upstream anomalyco/blood#3023 (fix PR #3476 pending), and runtime smoke/Parquet round-trip remain #52 as shown in Gate 3.

**Human-confirmed platform strategy.** No long-term maintenance of Rust wheels. Windows native support is experimental; Windows users rely on the WASM build for Node/browser. There is no permanent Rust-wheel bridge. Older CPUs are not a concern; default targets are fine.

### Decision (recorded 2026-12-31)

**Decision: go — commit to the Blood rewrite.** The human accepted the spike evidence (Gates 1, 2, 4, 6, 7 PASS; Gate 5 clean in spike scope; Gate 3 criterion revised to “builds and runs on latest Blood toolchain; size not a gate unless egregious”) and chose full migration to Blood. The remaining conditions recorded with the decision are: make WASM work on the latest Blood toolchain before browser/WASM work (0.0.20 lowering failure and 0.0.28 `wasm-ld` mismatch above; on 0.0.29 task #55 links via the `ffi_cb_shim.c` workaround for anomalyco/blood#3023, pending #52 runtime smoke; WASM is single-threaded so ST numbers set expectations); evaluate/prototype `bloodpact` for Node N-API bindings before writing custom glue; keep `std.Unsafe`/raw-pointer code confined to the C ABI and add adversarial/fuzz coverage for the pre-alpha ownership checker; keep the `protoc`-based proto normalization pipeline in CI; and treat two-demo Gate 6 parity as sufficient, with a third `~/Downloads` demo optional later. Platform strategy: no long-term Rust wheels; Windows native is experimental and Windows relies on the WASM build for Node/browser; no permanent Rust-wheel bridge; older CPUs are not a concern (default targets fine). No Phase 1 work starts from this synthesis.

### Post-spike breakdown (matches the go decision)

Phase 1 work lives in `parser/`; intentional divergences are tracked in `parser/PARITY.md`.

1. **Phase 1 — full core port with Rust differential oracle.** Port the full parser query surface beyond the restricted `X/Y/Z/health` hot path (all wanted props/events/ticks/players, velocity/stateful props, `std.SecureMap` for demo-controlled string keys) while Rust remains the differential oracle and shipping fallback during the port. Use byte-comparable `arrow-ipc`/JSON golden fixtures per commit over the demo corpus; extend the sparse/dense sinks and C ABI exports. Preserve `@budget` on hot loops and adversarial corrupt-input tests for untrusted demos. Rust is a differential oracle/fallback during migration only — not a long-term wheel commitment.
2. **Phase 2 — bindings: Python C Data first, bloodpact Node prototype.** Python first via the proven C Data Interface stream (zero-copy in polars 2.2.0, pyarrow fallback; parse ~183 ms/`test_demo`, ~996 ms/large; import ~0.5–1.5 ms native, ~1–3.7 ms pyarrow), keeping the 11 `std.Unsafe` references isolated in `exports.blood`; the polars-pip-dependency posture is still a Phase 2 packaging decision (spike data supports either polars 2.2.0 or pyarrow 27 over the same C ABI stream). Node: evaluate/prototype `bloodpact` (Apache-2.0, MylesBorins/bloodpact, currently macOS arm64 + Linux x64/arm64, Node >=22, Blood >=0.0.26, copies byte buffers across) and compare parity with the current Rust napi-rs surface (`src/node/src/lib.rs`); write a thin custom N-API layer only if `bloodpact` blocks. WASM is the Windows path for Node/browser and must be made to work on the latest Blood toolchain before that work proceeds.
3. **Phase 3 — tuning, CI gates, toolchain/WASM, publication follow-up.** Bump the pinned Blood toolchain from 0.0.20 to the latest (0.0.28; also satisfies `bloodpact` >=0.0.26), make the WASM build work on the latest toolchain (revised Gate 3), and complete the #59 publication-grade memory/timing follow-up. Baseline tags are saved (`task53-mem-{st,mt}-{test-demo,large}`, `task53-kernels-final`, `task53-bitreader-recheck`); wire `blood profile --compare`, `@budget` and deterministic `std.tasks` MT parity tests into CI, add corrupt-input/fuzz coverage (including the MT corrupt-tail test), keep proto normalization in CI, and optionally add a third `~/Downloads` demo to Gate 6 parity. No Blood-specific performance tuning is required to clear Gates 1/2/7 today; WASM perf expectations use ST numbers because WASM is single-threaded.
4. **Phase 4 — cutover.** Switch shipping native builds to Blood on Linux x86-64-v3/aarch64 and macOS 15+ arm64; Windows native remains experimental, with Windows Node/browser users on the WASM build. No permanent Rust wheels/bridge are maintained; older CPUs are not a concern (default targets fine). Manage pre-alpha churn by pinning releases and migrating across versions deliberately; retain Rust as the differential oracle/fallback through cutover.

## Environment (task #45, updated for toolchain 0.0.20 in task #48, 0.0.28 and 0.0.29 in task #55)

- Date: 2026-12-22; toolchain updated 2026-12-23 in task #48 (0.0.19 -> 0.0.20) and 2026-12-31 in task #55 (0.0.20 -> 0.0.28 -> 0.0.29)
- Blood (current): `blood 0.0.29 (#60aab0c7, store vintage #0a10e4f8)`, installed in `~/.blood` via `blood toolchain install 0.0.29` and selected with `blood toolchain default 0.0.29` (`github.com/anomalyco/blood` release `v0.0.29`, tag commit `e81cbcb1b714fe58b5f7105029795fb684385674`, linux-x86_64 archive SHA-256 `9b79537d6096747979ea1d63d92a14aacd4a041ab8e1b4c6e8e74329ab421083`, matching `~/.blood/toolchains/v0.0.29/.archive-sha256`).
- Blood (previous): `blood 0.0.28 (#de7e0ab5, store vintage #b6a0044a)`, installed via `blood toolchain install 0.0.28` (release `v0.0.28`, tag commit `c3b7430d145ebedb7248e0b92a86780d14c8c211`, archive SHA-256 `6722f48ec0407017595c0539682077132385607710f1657e3766884a6483365b`). Earlier: `blood 0.0.20 (#46d1449e, store vintage #c0ae8ad1)` from `v0.0.20` tag commit `aca318dd3399d2e5fd63f1c4ac201eb34419c615`, archive SHA-256 `84c56ebaf9043debfb346ecb1e1463bfe58f95ad533884f2b26b890d7d7d91c7`; and `blood 0.0.19 (#5e13f0cd, store vintage #c0ae8ad1)`.
- `v0.0.21`–`v0.0.29` release-note review: `0.0.21`/`0.0.22` tighten ownership, `priv` fields, and `std.dbg_site`; `0.0.23` moves default stores to the user cache and raises `OLDEST_CHECKOUT_PIN` to 0.0.23; `0.0.24` requires `.clone()` for owning parts of borrowed values and has tighter `view` writes; `0.0.25` fixes loop-temporary `view_escapes` regressions; `0.0.26` collapses `arrow.*Builder` into `arrow.PrimitiveBuilder<T>` and drops `std.bytes.Writer`; `0.0.27` replaces OpenSSL packages with AWS-LC and changes lint defaults; `0.0.28` replaces `crypto.openssl`/`tls.openssl` with `crypto.awslc`/`tls.awslc` (the spike does not use TLS/crypto); `0.0.29` raises `OLDEST_CHECKOUT_PIN` to 0.0.29, adds `@sealed`/stricter `impl` visibility, scopes `CStr`, and collapses/renames `arrow` APIs (`StreamWriter.with_options` -> `StreamWriter.new`, `Field.new_dict` -> `Field.new(..., .Some(dict_id))`, `IpcWriteOptions.alignment` `u64` -> `IpcAlignment`, `NullBuffer.from_parts` `null_count` `u64` -> `Option<u64>`). Spike impact: `arrow` builder changes in `0.0.26` (`src/dense.blood`) and `arrow` constructor/alignment changes in `0.0.29` (`src/ipc_out.blood`, `src/arrow_out.blood`, `src/dense.blood`); no other source changes were needed.
- `v0.0.20` release-note review: targeted patch on 0.0.19. Fixes several ownership-checker memory-safety bugs; tightens method-call/`@derive` resolution across packages; `sql.sqlite.Memory` now needs `std.sys.Clock`; local store cache format updated and `OLDEST_CHECKOUT_PIN` raised to 0.0.20 (old `.blood` caches rebuild automatically); passing `view Vec<T>`/`view Bytes` directly to a generic expecting `[T]` now needs `.view_of()` (restored in 0.0.21); returning part of a `str` picked by `??`/`if`/`match` is refused. Existing spike code needed no 0.0.19→0.0.20 source changes.
- Clang: `Ubuntu clang version 18.1.3 (1ubuntu1)`
- Linker: Ubuntu LLD 18.1.3 (`ld.lld` / `ld.lld-18`; `lld` installed). GNU ld 2.42 (`ld.bfd`) is also installed.
- OS: Ubuntu 24.04, kernel 7.0.0-44-generic, x86_64, glibc 2.39
- CPU: AMD Ryzen 7 7735HS; `grep -m1 -o avx2 /proc/cpuinfo` matched `avx2`
- CPU baseline: **v3** (default). `BLOOD_CPU=generic` was not set, so perf numbers from this host carry no generic-baseline caveat.
- Package pin: `spike/blood-parser/package.blood` sets `toolchain: "0.0.29"`; `package.lock` locks `arrow`, `lz4`, `snappy`, and `proto` from `refs/tags/v0.0.29` at commit `e81cbcb1b714fe58b5f7105029795fb684385674` (`arrow` hash `blake3:7f677143f42af2ef9ea14768f74eb0280b7d572f531b8dc02578b2a27c64911d`, `lz4` hash `blake3:3406febd2e46c00e23262c0be085db9e1a48bc3a1a610015146f28533c96f380`, `proto` hash `blake3:67f43365fab57ade6b299b227febc6d7e7e2b46dcf515e442e8980c88d8162cd`, `snappy` hash `blake3:587f59e17484cd748e107c2ad23322edcd2ec1d87938c23134eda91148c05db9`). Previous 0.0.28 pins were `arrow` `blake3:7cde5729787e5d2393cf29027c6b9270bd39356be07ef1451133431db8899bee`, `lz4` `blake3:86c47c4816531f9432cbe6f105aa520f59c1a99865b19c42318f41d57abf9533`, `proto` `blake3:67f43365fab57ade6b299b227febc6d7e7e2b46dcf515e442e8980c88d8162cd`, `snappy` `blake3:3e6f7ed9d6b0bcd0eeff18764bfc64e1ea6d65cbe7a7b1d596b2774da7122275`. Previous 0.0.20 pins were `snappy` `blake3:e2a35f5b805b99fe47b04e3f7fe740db94077e5bb741f8d0e3f89d1d51e8d123`, `proto` `blake3:dfb959e8c8c49993b2bed696ea277723ee2680dcf99e37c8852206644191d219`, `arrow` `blake3:962575f70af69ce7758e2bca834bceb105ab2351bbe6a8a70d3758a7ec4a4ca1`, `lz4` `blake3:7f35dfd9f5627164f3e2f8a648c4beb70a30255fc5fb9c0569a1540de7edbd2f`.

## Install and onboarding notes

- Installed 0.0.29 on 2026-12-31 via `blood toolchain install 0.0.29` (v0.0.29 published 2026-12-31T20:45:43Z; archive SHA-256 verified against the release asset) and set it as default. Earlier the same day installed 0.0.28 the same way (v0.0.28 published 2026-12-30T09:29:24Z). `tools/install/install.sh` is not present on this branch, so the built-in toolchain installer was used.
- Installed the pinned 0.0.20 release explicitly on 2026-12-23 (latest release at that time; v0.0.20 published 2026-12-23T16:02:57Z). Earlier onboarding install was 0.0.19.
- Historical 0.0.19 bug on Linux x86-64 with GNU ld (#59, #82, fixed by #83 in 0.0.20): the default dev-mode native link failed against the bundled dev `libblood_std` archive because `__blood_heap_allocs` is defined as TLS but referenced as non-TLS in `fn_*.o`. **Retired as of 0.0.20.** The 0.0.19 workaround notes (`BLOOD_DEV_BACKEND=x64`, `blood test --release`, `BLOOD_CPU=generic`, installing `lld`) are historical only.
- Current linker setup (0.0.20; still no env vars needed on 0.0.29): `lld` is installed and Blood auto-selects `ld.lld-18`; no `-fuse-ld=lld`, `BLOOD_CC` wrapper, `BLOOD_LD`, or other env var is needed. Verified bare with `BLOOD_DEV_BACKEND` and `BLOOD_CPU` unset: `blood test`, `blood check`, `blood lint`, and `blood test --release` all run clean (on 0.0.20 the 5 `std.Tape` property tests were refused under `--release`; on 0.0.29 all five pass, so `--release` reports 75 passed / 0 refused).
- Onboarding pass read `skills/blood/SKILL.md` and the guide cards `language`, `ownership`, `effects`, `bytes`, `testing`, and `perf`. `onboarding_tests.blood` runs representative card examples (fixed clock, borrowed `str` slice, failure default, `Reader`, `MemFs`) as a smoke test. The `perf` card is oriented around `blood bench` (`bench_*` functions) and `blood profile` rather than unit tests, so it was read and documented rather than exercised in `onboarding_tests.blood`.
- Rough onboarding time: ~20 minutes including install, reading, card examples, and diagnosing the dev-link workaround (on 0.0.19).

## Inner-loop verification (in `spike/blood-parser/`)

- `rm -rf .blood && blood test` (bare, no env vars) -> 6 passed
- `blood check` (bare) -> `ok: check`
- `blood lint` (bare) -> `ok: 0 lint findings`
- `blood test --release` -> 6 passed

For later tasks: use bare `blood test`, `blood check`, and `blood lint` (no env vars needed), and `--release` / `blood build` for perf measurements on the v3 baseline.

Toolchain upgrade complete in task #48: pinned compiler moved to 0.0.20 (the 0.0.19-specific linker caveats above are retired).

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
- `blood test --release` -> 9 non-tape tests pass; the 5 `std.Tape` property tests are refused under `--release` because tape/search requires VM execution (bare `blood test` runs them on the VM). **0.0.29 behavior change:** all five `std.Tape` property tests now pass under `--release` (`blood test --release` -> 75 passed / 0 refused); the refusal above is historical 0.0.19–0.0.28 behavior.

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
  - `SPIKE_LARGE_DEMO=~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem blood test -k large` -> `ok listed=0 picked=1 executed=1 passed=1 failed=0 skipped=0 refused=0`; `/usr/bin/time`: elapsed 3.56 s, user 9.90 s, sys 1.49 s, maxrss 521,648 KiB (dev/default test invocation).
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
  ~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem \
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
SPIKE_LARGE_DEMO=~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem blood test -k large
```

## Task #48: `proto.gen` regeneration check and differential decode (gate 4)

Date: 2026-12-23. Blood is pre-alpha with no back-compat before 1.0 and no published native speed numbers vs Rust.

### Toolchain prerequisite (absorbing task #55)

- Reviewed GitHub release `v0.0.20` (published 2026-12-23T16:02:57Z; tag commit `aca318dd3399d2e5fd63f1c4ac201eb34419c615`); release notes summarized in the environment section above.
- Updated `spike/blood-parser/package.blood` to `toolchain: "0.0.20"`; `blood pkg update` refreshed `package.lock` (`snappy` moved `2d107f137191` -> `aca318dd3399` at `refs/tags/v0.0.20`).
- Installed `v0.0.20` into `~/.blood/toolchains/v0.0.20` via `tools/install/install.sh --version 0.0.20`.
- Pre-proto baseline on 0.0.20 (bare, no env vars): `blood test` 24 passed; `blood check` ok; `blood lint` ok; `blood test --release` 19 passed, 5 `std.Tape` property tests refused (as on 0.0.19). No existing spike source needed changes for 0.0.19 -> 0.0.20.

### Generator build and source

```sh
git clone --depth 1 --branch v0.0.20 https://github.com/anomalyco/blood.git /tmp/opencode/blood
cd /tmp/opencode/blood/apps/bproto
blood build bproto.main -o /tmp/opencode/bproto
# -> ok: built bproto.main -> /tmp/opencode/bproto (~14.7 s)
```

Generator source is Blood tag `v0.0.20` (`apps/bproto` + `pkg/proto/gen` at `aca318dd3399d2e5fd63f1c4ac201eb34419c615`); compiler used was `blood 0.0.20 (#46d1449e, store vintage #c0ae8ad1)`. Proto inputs are the local `src/csgoproto/GameTracking-CS2/Protobufs/` clone (commit `980913a`), which contains `netmessages.proto`, `networkbasetypes.proto`, and their imported `valveextensions.proto`, `network_connection.proto`, `source2_steam_stats.proto`, and `google/protobuf/descriptor.proto`.

### Generator runs against the two spike protos (verbatim failures)

Command (both requested protos; same output when run individually for either proto):

```sh
/tmp/opencode/bproto generate \
  --out /tmp/opencode/bproto-out \
  --proto-path src/csgoproto/GameTracking-CS2/Protobufs \
  networkbasetypes.proto netmessages.proto
# exit=2
```

Verbatim stderr:

```text
google/protobuf/descriptor.proto:57:13: proto[E00] syntax_error: expected field name
network_connection.proto:3:8: proto[E05] illegal_type_or_label: proto3 does not support extend
networkbasetypes.proto:8:8: proto[E05] illegal_type_or_label: proto3 does not support extend
valveextensions.proto:3:8: proto[E05] illegal_type_or_label: proto3 does not support extend
valveextensions.proto:7:8: proto[E05] illegal_type_or_label: proto3 does not support extend
valveextensions.proto:19:8: proto[E05] illegal_type_or_label: proto3 does not support extend
```

Running `bproto generate` over the full `PROTO_NAMES` list (`steammessages.proto gcsdk_gcmessages.proto demo.proto cstrike15_gcmessages.proto cstrike15_usermessages.proto usermessages.proto networkbasetypes.proto engine_gcmessages.proto netmessages.proto network_connection.proto cs_usercmd.proto usercmd.proto gameevents.proto cs_gameevents.proto`, same `--proto-path`) also exits 2 with the same descriptor/`extend` diagnostics plus:

```text
steammessages.proto:3:8: proto[E05] illegal_type_or_label: proto3 does not support extend
steammessages.proto:7:8: proto[E05] illegal_type_or_label: proto3 does not support extend
usermessages.proto:640:13: proto[E00] syntax_error: expected field name
```

Specific blockers observed in `pkg/proto/gen` v0.0.20 (`parse.blood`, `validate.blood`):

1. **Proto3 only.** Every Valve proto lacks a `syntax` declaration (proto2 default); once `extend`/import blockers are removed, bproto reports `only proto3 schemas are supported (expected syntax = "proto3";)` for each file.
2. **`extend` refused.** Top-level extensions (`extend .google.protobuf.MessageOptions/FieldOptions/EnumValueOptions`) are rejected with `proto3 does not support extend`; `networkbasetypes.proto`, `network_connection.proto`, `valveextensions.proto`, and `steammessages.proto` all contain them.
3. **`extensions` ranges not parsed.** `google/protobuf/descriptor.proto:57` (`extensions 1000 to max;`) and `usermessages.proto:640` (`extensions 100 to 200;`) fail as `syntax_error: expected field name`.
4. **Non-zero-first enums.** With imports/extensions stripped and `syntax = "proto3";` added, validation fails `proto[E02] invalid_enum: first proto3 enum value must be 0` for `CLC_Messages` (20), `SVC_Messages` (40), `SVC_Messages_LowFrequency` (600), `Bidirectional_Messages` (16), and `SpawnGroupFlags_t` (1) (and `netmessages.proto` error lines 7/24/95/99 plus `networkbasetypes.proto` line 36).
5. **`required` fields refused** (`validate.blood:365,405`: `proto3 does not support required fields`); `demo.proto` uses `required string demo_file_stamp = 1`, so the full `PROTO_NAMES` set needs proto2 `required` support or schema rewriting too.
6. **Custom option semantics dropped.** The parser skips unknown `option` statements and field options (`default`, `boxed_type`, `synthetic_default`, `codegen_delta_encoder`, `maximum_size_bytes`, etc.). Wire decoding is unaffected for the spike messages, but Rust parser codegen uses `boxed_type`/`synthetic_default` defaults (e.g. `CEntityMsg.target_entity` default 16777215, `CPlayerSlot` -1) and prost's generated defaults/attributes; Blood generated codecs would not reproduce those codegen-level conventions without a separate option-aware layer.

### Blood normalizer tool and one-command regeneration

The raw generator above still fails on untouched Valve protos; the committed pipeline therefore normalizes a `protoc` descriptor set in Blood before invoking `bproto`.

- Tool package: `spike/tools/proto-normalize/` (own `package.blood` pinned `toolchain: "0.0.20"`, `entry: "proto_normalize.main"`, `deps: [proto]`; `package.lock` pins `proto` at `refs/tags/v0.0.20` commit `aca318dd...`; `.blood/` is gitignored). It is a separate package so it does not affect `spike/blood-parser/` discovery.
- Core: `spike/tools/proto-normalize/src/normalize.blood` — pure wire-level transformer over `FileDescriptorSet` bytes using `pkg/proto` (`Reader`/`Writer`), with `NormalizeResult { bytes, stats }` and per-change stats (files, deps, extends, extension ranges, required fields, optional fields, packed=false additions, defaults, enum dummy zeros/moves).
- CLI: `spike/tools/proto-normalize/src/main.blood` — modes:
  - `proto-normalize normalize <input.pb> <output.pb>`: pure descriptor-set normalization.
  - `proto-normalize regen --bproto PATH --proto-path DIR --out DIR [--protoc PATH] <proto files...>`: runs `protoc --proto_path=DIR --descriptor_set_out=<tmp> --include_imports <files...>`, normalizes in Blood, writes temp files under `/tmp/opencode/proto-normalize-<pid>-{raw,normalized}.pb` (creating `/tmp/opencode` if needed, removing them on success/failure), runs `bproto generate --out DIR --descriptor-set <tmp>`, then runs `bproto check --out DIR --descriptor-set <tmp>`. This is the one-command regeneration entry point.
  - `proto-normalize check ...`: same but runs only `bproto check` (verifies committed generated files are byte-exact against the normalized schema).
- `protoc` is used only as the proto2 descriptor emitter (`libprotoc 3.21.12`, `/usr/bin/protoc`); all normalization/patching and pipeline orchestration code is Blood, no Python. `--proto-path=src/csgoproto/GameTracking-CS2/Protobufs` already contains `google/protobuf/descriptor.proto`, so `/usr/include` is not needed.

Transforms applied in `normalize.blood` (deterministic, idempotent; tested on synthetic descriptors with `required`, `extend`, `extensions`, nonzero-first enum, existing-zero enum, `ZzDummyZero` name collision, empty enum, oneof, map-entry, default value, packed true/false/absent, public/weak dependency remapping across a dropped import, and `descriptor.proto` import):

1. Drop `google/protobuf/descriptor.proto` file descriptor and remove imports of it (remapping `public_dependency`/`weak_dependency` indices to the kept dependency list).
2. Strip top-level `extension` fields (`FileDescriptorProto.extension`, tag 7) and message `extension` fields (tag 6) and `extension_range` fields (tag 5). This drops Valve's `extend` options and `extensions` ranges.
3. Set every file's `syntax` field (tag 12) to `"proto3"`.
4. Rewrite every singular non-oneof, non-map-entry field (including proto2 `required`) to label `LABEL_OPTIONAL` (`1`) and set `proto3_optional = true` (`17`), so `bproto` emits `std.Option<T> = .None` for every singular scalar/enum/message/bytes/string field, matching prost's `Option<T>` contract. Repeated fields stay `LABEL_REPEATED`; real oneof fields keep `oneof_index` and no `proto3_optional`; synthetic map-entry key/value fields stay plain optional labels. (We set `proto3_optional` without adding synthetic `oneof_decl` entries; `pkg/proto/gen/descriptor.blood` accepts this and maps it to `RawLabel.Optional`. Strict external descriptor validators may expect a synthetic oneof; this is a documented descriptor-shape caveat.)
5. Strip `FieldDescriptorProto.default_value` (tag 7); bproto ignores proto2 defaults/options, and our generated fields are `Option<T>` with `.None` default so presence matches prost.
6. For repeated packable scalar/enum fields with no explicit `packed = true` (packed option absent or false), add explicit `FieldOptions.packed = false` so generated Blood `encode` emits proto2/prost unpacked wire form (`w.int32`/`w.fixed32` loops instead of `w.packed_*`). `bproto` v0.0.20 honors `packed=false` (`pkg/proto/gen/generate/codec.blood:118`; covered by `proto_gen_tests.blood` `deltas [packed=false]`). Spike set: 6 fields (including `CCLCMsg_ListenEvents.event_mask` and `ProtoFlattenedSerializer_t.fields_index`); full `PROTO_NAMES`: 85 fields. Explicit `packed = true` options are preserved (e.g. `CSVCMsg_PacketEntities.cmd_recv_status`).
7. For enums whose first declared value is non-zero: if a zero value already exists later, move that value to the front (preserving names/numbers; e.g. `EDemoCommands`, `eRollType` in the full set); otherwise insert a dummy first value `ZzDummyZero = 0` (unique name check suffixes collisions as `ZzDummyZero_0`, ...) so bproto validation passes while real wire numbers stay unchanged. Open enums (`Unknown(i32)`) preserve unknown wire values. Dummy zero names do leak as an extra enum variant, and generated `std.Default` for those enums returns the first variant (`ZzDummyZero`); no generated field is a bare enum (all singular enum fields are `std.Option<Enum>`, repeated are `Vec<Enum>`), so field defaults remain `.None`, but direct `Default` on an enum value would be `ZzDummyZero`. Enums with zero declared values are left unchanged (no dummy inserted); bproto later rejects empty enums with `proto3 enum must declare at least one value`, and real `protoc` schemas always have at least one value.

Build normalizer and regenerate `spike/blood-parser/src/protos/` from repo root:

```sh
cd spike/tools/proto-normalize
blood build proto_normalize.main -o /tmp/opencode/proto-normalize
cd ~/Projects/demoparser

/tmp/opencode/proto-normalize regen \
  --bproto /tmp/opencode/bproto \
  --proto-path src/csgoproto/GameTracking-CS2/Protobufs \
  --out spike/blood-parser/src/protos \
  networkbasetypes.proto netmessages.proto
```

The `regen` run prints protoc warnings (missing `syntax`/unused import) and normalizer stats for the spike set:

```text
proto-normalize: files 6 -> 5 (dropped 1); syntax->proto3 5; dropped extends 17, extension ranges 0, descriptor deps 4; required->optional 0; fields optional 556; packed=false added 6; defaults dropped 21; enum dummy zeros 5, zeros moved first 0
proto-normalize: inserted ZzDummyZero in enum SpawnGroupFlags_t
proto-normalize: inserted ZzDummyZero in enum CLC_Messages
proto-normalize: inserted ZzDummyZero in enum SVC_Messages
proto-normalize: inserted ZzDummyZero in enum SVC_Messages_LowFrequency
proto-normalize: inserted ZzDummyZero in enum Bidirectional_Messages
```

`bproto generate` + `bproto check` both exit 0; output files in `spike/blood-parser/src/protos/` are:

- `netmessages.pb.blood` (4,859 lines)
- `networkbasetypes.pb.blood` (1,816 lines)
- `source2_steam_stats.pb.blood` (1,518 lines; imported by `netmessages.proto`)
- `network_connection.pb.blood` (385 lines)
- `valveextensions.pb.blood` (37 lines)
- `bproto.manifest` (tracks all five outputs + normalized descriptor source SHA-256)

Re-running `proto-normalize regen ...` produced byte-identical files (`sha256sum` before/after match). Hand-written codecs (`src/protos/netmessages.blood`, `networkbasetypes.blood`) were removed; the directory now contains only bproto-generated outputs + manifest. Generated codecs emit `encode`/`encoded_len`/`write`/`decode`/`merge_reader` and keep unknown fields in `proto.UnknownFields`.

### Differential tests against generated codecs

- `spike/golden/protos/protos.json` (36,551 bytes, 61 fixtures, version 1) — generated from Rust/prost by `src/parser/src/bin/spike_golden_dump.rs` (`protos` subcommand): full-field, edge (present default/zero/false/empty), and empty fixtures for every spike-relevant message, 3 real wire captures each for `CSVCMsg_PacketEntities`, `CSVCMsg_CreateStringTable`, `CSVCMsg_UpdateStringTable` from `src/parser/test_demo.dem` (`real_0`..`real_2`), and `listen_events` (`CCLCMsg_ListenEvents`, `event_mask` repeated fixed32, prost-encoded unpacked: `0d010000000d040302010defbeadde`) for packedness re-encode parity. Existing bitreader JSON mode is unchanged (default invocation writes identical bytes; verified by `cmp`). When a demo path is supplied but zero real captures are collected (missing/unreadable file or no matching messages), `spike_golden_dump` now prints a clear stderr warning and still writes the synthetic fixtures; valid regeneration with `test_demo.dem` is byte-identical to the committed JSON.
- `spike/blood-parser/src/protos_tests.blood` — updated for generated shapes: `decode(bytes, proto.Options.standard())`, `CNETMsg_SignonState.signon_state` compared via `SignonState_t.to_i32`, raw-keyword fields accessed as `r#type`; all 61 fixtures decode and are asserted field-for-field against prost's expected values (including packed `sint32` `cmd_recv_status`, `delta_data` tag 6, presence/edge cases), and `CCLCMsg_ListenEvents.encode(decoded)` is asserted byte-equal to prost's unpacked bytes. Added a generated-codec unknown-field preservation/re-encode test. Generated codecs did not lose any behavior the hand-written minimum ones had; they additionally expose the full message set and encode paths.
- Rust `spike_golden_dump` remains dev-only; `cargo check -q -p counterstrat-demoparser --bin spike_golden_dump --bin spike_frame_dump` is clean, and regenerating `protos.json` remains deterministic.

Regenerate golden fixtures (from repo root):

```sh
cargo run -p counterstrat-demoparser --release --bin spike_golden_dump -- \
  protos spike/golden/protos/protos.json src/parser/test_demo.dem
# existing bitreader golden mode is unchanged:
cargo run -p counterstrat-demoparser --release --bin spike_golden_dump -- spike/golden/read_bits.json
```

### Full `PROTO_NAMES` scale check

Ran the same pipeline in a temp directory (not committed) over `PROTO_NAMES` + transitive imports:

```sh
protoc --proto_path=src/csgoproto/GameTracking-CS2/Protobufs \
  --descriptor_set_out=/tmp/opencode/proto-desc/full-raw.pb --include_imports \
  steammessages.proto gcsdk_gcmessages.proto demo.proto cstrike15_gcmessages.proto \
  cstrike15_usermessages.proto usermessages.proto networkbasetypes.proto \
  engine_gcmessages.proto netmessages.proto network_connection.proto cs_usercmd.proto \
  usercmd.proto gameevents.proto cs_gameevents.proto
/tmp/opencode/proto-normalize normalize \
  /tmp/opencode/proto-desc/full-raw.pb /tmp/opencode/proto-desc/full-normalized.pb
/tmp/opencode/bproto generate --out /tmp/opencode/bproto-full-out \
  --descriptor-set /tmp/opencode/proto-desc/full-normalized.pb
/tmp/opencode/bproto check --out /tmp/opencode/bproto-full-out \
  --descriptor-set /tmp/opencode/proto-desc/full-normalized.pb
```

Results: `protoc` exit 0 (warnings only); normalizer exit 0 with stats `files 17 -> 16 (dropped 1); syntax->proto3 16; dropped extends 20, extension ranges 1, descriptor deps 10; required->optional 1; fields optional 2299; packed=false added 85; defaults dropped 94; enum dummy zeros 15, zeros moved first 2` (dummy zero in `ECsgoGCMsg`, `ECsgoSteamUserStat`, `QuestType`, `SpawnGroupFlags_t`, `ECstrike15UserMessages`, `ECommand`, `ECommandResult`, `EBaseUserMessages`, `EBaseEntityMessages`, `CLC_Messages`, `SVC_Messages`, `SVC_Messages_LowFrequency`, `Bidirectional_Messages`, `EBaseGameEvents`, `ECsgoGameEvents`; moved existing zero first in `EDemoCommands`, `eRollType`). `bproto generate` exit 0 and `bproto check` exit 0. Per-file success (all 16; line counts): `cs_gameevents.pb.blood` 457, `cstrike15_gcmessages.pb.blood` 11,065, `cstrike15_usermessages.pb.blood` 5,156, `cs_usercmd.pb.blood` 398, `demo.pb.blood` 1,530, `engine_gcmessages.pb.blood` 77, `gameevents.pb.blood` 1,085, `gcsdk_gcmessages.pb.blood` 2,700, `netmessages.pb.blood` 4,851, `networkbasetypes.pb.blood` 1,800, `network_connection.pb.blood` 385, `source2_steam_stats.pb.blood` 1,518, `steammessages.pb.blood` 205, `usercmd.pb.blood` 366, `usermessages.pb.blood` 7,359, `valveextensions.pb.blood` 37 — 38,989 lines total, zero failures. A scratch package containing those 16 generated files + `bproto.manifest` with `.blood` dep `proto` passed `blood check` (`ok: check`, ~2.4 s). Full-set generated codecs were compile-checked, not differential-tested (differential fixtures cover the spike messages only).

Residual limitations (honest):
- Proto2 parsing relies on external `protoc`; Blood normalizer operates on descriptor bytes (not a proto2 lexer). Blood's own `proto.gen` still cannot parse untouched Valve proto2 sources directly.
- Normalized descriptor sets mark explicit presence with `label=1` + `proto3_optional=true` but do not add synthetic oneofs; bproto accepts this, strict external descriptor tools may prefer synthetic oneofs.
- Extension declarations/ranges, custom option values, and proto2 `default_value` are dropped/ignored (bproto ignores options; prost's wire codecs also ignore custom options; generated Blood codecs expose `Option<T>` fields rather than prost's convenience accessor methods with proto2 default fallbacks). `ZzDummyZero` is an extra open-enum variant and the enum `Default` for those enums.
- Full `PROTO_NAMES` generation and `blood check` pass, but only the spike-relevant messages have golden differential tests.
- `service` and `edition` descriptor fields pass through untouched (untested; none of the 14 `PROTO_NAMES` or spike protos use them).

### `delta_patch.rs` applicability

- `src/csgoproto/build_support/delta_patch.rs` patches only `CMsgServerUserCmd` (`STRUCT_NAME`), field `delta_data` (`FIELD_NAME`), tag `6` (`FIELD_TAG`), after prost-build.
- `CMsgServerUserCmd` is defined in `netmessages.proto:667`; current upstream `netmessages.proto:673` already has `optional bytes delta_data = 6;`. Therefore on this checkout `patch()` finds the existing `delta_data` field with tag 6 and returns the generated text unchanged (idempotent no-op). No `networkbasetypes.proto` message is touched by the patch.
- The normalized generated `CMsgServerUserCmd` codec includes tag `6` as `delta_data`; fixtures `user_commands` (`full`/`edge`) and test `packet entities delta_data tag 6 decodes on CMsgServerUserCmd` cover presence and absence. If upstream ever omits the field again, an analogous post-generation patch would be needed; it is a tiny step, not a generator blocker.

### Verification (final state, blood 0.0.20, bare unless noted)

`spike/blood-parser/`:

- `BLOOD_NO_VERDICT_CACHE=1 blood test` -> `ok listed=0 picked=28 executed=28 passed=28 failed=0 skipped=0 refused=0`
- `blood check` -> `ok: check`
- `blood lint` -> exit 0; one advice finding in external `pkg/proto` (`proto.Reader` is 72 bytes with `@derive(Copy)`, `large_copy_struct`); no spike findings; no `blood-lint.json` suppression added.
- `blood test --release` -> `listed=0 picked=28 executed=23 passed=23 failed=0 skipped=0 refused=5` (5 `std.Tape` property tests refused under release; exit code 2 from refusal, baseline behavior)
- `blood test --release -k golden` -> `picked=7 passed=7 failed=0 skipped=0 refused=0`
- `blood test --release -k 'packet entities delta_data'` and `-k 'unknown fields'` -> 1 passed each, exit 0

`spike/tools/proto-normalize/`:

- `BLOOD_NO_VERDICT_CACHE=1 blood test` -> `ok listed=0 picked=5 executed=5 passed=5 failed=0 skipped=0 refused=0` (tests cover descriptor.proto drop/imports, public/weak dependency index remapping across dropped/kept deps, extend/extension_range stripping, required->optional, presence fields, default stripping, packed=false insertion vs preserved true/false/non-packable, dummy zero insertion, existing-zero reordering, `ZzDummyZero` collision suffixing, empty-enum no-op, and normalization idempotence)
- `blood check` -> `ok: check`
- `blood lint` -> exit 0; same external `pkg/proto` `proto.Reader` advice only
- `blood test --release` -> `ok listed=0 picked=5 executed=5 passed=5 failed=0 skipped=0 refused=0`

Other:

- `cargo check -q -p counterstrat-demoparser --bin spike_golden_dump --bin spike_frame_dump` -> clean
- `proto-normalize regen ...` for spike protos exits 0 (includes `bproto generate` + `bproto check`), and a second run leaves `src/protos/` byte-identical (`sha256sum` stable).
- Rust default bitreader golden mode still writes identical `read_bits.json`; `protos` golden regeneration with `test_demo.dem` is byte-identical to committed `protos.json`; missing-demo regeneration emits the stderr warning and omits real captures; two consecutive `proto-normalize regen` runs leave `spike/blood-parser/src/protos/` byte-identical and `/tmp/opencode/proto-normalize-*` temp files cleaned up.

### Gate 4 call

**Raw `proto.gen` on untouched Valve protos still fails** (verbatim failures above: proto3-only, `extend`, `extensions` ranges, nonzero-first enums, `required`), so raw generator replacement of prost is not possible without normalization. **With the committed Blood normalization pipeline**, `bproto` generates the spike's protos from the normalized descriptor set with `bproto check` clean, and all 61 differential fixtures (including real `test_demo.dem` captures, edge/presence cases, and the unpacked repeated-scalar re-encode fixture) pass field-for-field against prost using the generated codecs. The full `PROTO_NAMES` set + transitive imports also normalizes, generates 16 files, and passes `blood check` in a scratch package. Gate 4 is therefore **pass via normalization pipeline**, with the limitations above: external `protoc` is still needed to parse proto2, descriptor `proto3_optional` is emitted without synthetic oneofs, extension/custom-option/default metadata is dropped, `ZzDummyZero` is an extra enum variant / enum default for nonzero-first enums, `service`/`edition` descriptor fields pass through untested, and only spike messages have differential decode fixtures.

## Task #49: restricted entity delta decode (`sendtables`, `baselines`, `entities`, `arrow_out`)

Date: 2026-12-23 (initial pass + review follow-up revision). Blood is pre-alpha with no back-compat before 1.0 and no published native speed numbers vs Rust; timings below are one-session host measurements with the same caveat as earlier tasks.

### Files and layout

- `spike/blood-parser/src/sendtables.blood` — flattened sendtable model for the restricted path: `DecoderKind`, `QuantizedFloat` (exact `new`/flags/multipliers/`decode`/`skip` port), field type/category parsing, decoder selection/overrides (`fixed8`, `qangle_precise`, `m_Pred*`/`m_GameModeRules` overrides), serializer arena (`Serializers.from_flattened`), and needed-path metadata (`NeededClass`, `PathBound`, `NeededEntry` for `X/Y/Z/health` + player metadata). Only the four props and the metadata fields needed for player rows are marked needed; other classes have no needed paths and jump by the serialized offset.
- `spike/blood-parser/src/entities.blood` — second-pass `svc_PacketEntities` delta decode: entity create/delete/update commands, serialized-entity offsets, baseline application on create, bounded path parsing + Huffman path ops, per-field decode/skip styles (varint, bitfield, coord, quantized float, fixed8/fixed64, string), prior-value carry in entity slots, `gather_extra_info` player metadata (controller `teamnum`/`name`/`steamid`/`playerpawn`), frame walks for first-pass docs/stringtables and second-pass packets, and row collection into the sparse stream. Manual wire parsing for `svc_PacketEntities` avoids per-message proto-decode allocations and a reusable message buffer avoids per-message byte-vector allocations.
  - **DEM_FullPacket entities:** during the continuous second pass, `svc_PacketEntities` inside `DEM_FullPacket` is consumed but not decoded (`parse_packet_scratch(..., is_fullpacket=true)` skips entity decode, mirroring Rust `parse_all_packets=true` -> `parse_full_packet(&bytes, false, buf)`). Full-packet stringtable reset/registry and baseline handling remain intact. This drops `decode_calls` from 969,145 to 968,475 on `test_demo.dem`.
  - **Untrusted-input guards (intentional strictness vs Rust, corrupt inputs only):** `fp_pop` takes the full `u32` pop count from `read_ubit_var_fp()` and fails `IllegalPathOp` when `n > fp.last` (Rust's `pop_special` decrements `usize` and generally fails on the following lookup; no truncation). `parse_paths_bounded` fails `MalformedMessage` when `bits_remaining == 0` before a path symbol (prevents zero-padding infinite path scans) and when path count exceeds `PATH_SLOTS = 16,384` (Rust's `paths` Vec starts at 8,192, grows, and errors above 100,000 with `VectorResizeFailure`; our lower fixed cap is stricter). `parse_packet_ents` fails `MalformedMessage` when `updated_entries` exceeds `entity_data.len()` bytes (each entry consumes at least the 6-bit delta + 2-bit command = 8 entity-data bits; Rust has no such early guard). Delete of a never-created entity or an entity id past `entities.len()` is a no-op (matches Rust's `entities.get_mut` / set-to-`None` behavior). Path field-resolution errors (`negative`/out-of-range indices, `last > 5`) fail `IllegalPathOp`.
  - **Other latent divergences documented:** `Serializers.from_flattened` validates every `fields_index` eagerly and fails `MalformedMessage` on negative/out-of-range indices (Rust's `generate_serializer` skips missing/out-of-range entries); duplicate class ids use first-match in Blood `load_class_info_payload` (Rust's loop overwrites, last valid match wins); quantized-float indices are stored as `u32` in Blood (Rust uses `Decoder::QuantalizedFloat(u8)` with `idx as u8`, which would wrap past 255).
- `spike/blood-parser/src/baselines.blood` — `instancebaseline` / `userinfo` metadata handling, stringtable entry key-history/varint/compressed-value parsing into baselines, snappy value decompression, and `CDemoStringTables`/`CDemoFullPacket` stringtable extraction from the demo protobuf wire format. `BaselineStore` holds `u32 class_id -> bytes`.
  - Baseline count note: Blood ends `test_demo.dem` with 59 baselines; Rust's `parse_demo` has 60 because Rust full-packet baseline extraction uses `key.parse::<u32>().unwrap_or(u32::MAX)` and inserts a non-numeric/empty key under `u32::MAX`, while Blood's `parse_ascii_u32` ignores non-numeric baseline keys. Class lookups only use real class ids; the parity frame is identical.
- `spike/blood-parser/src/arrow_out.blood` — sparse output directly into `arrow` builders: `UInt32Builder` tick, `UInt64Builder` steamid, `UInt32Builder` dictionary keys + `Utf8` dictionary values for name, `Float32Builder` for X/Y/Z, `Int32Builder` for health. As landed in #49, `EntitySparseStream.emit_row` compared each player's `(name, X, Y, Z, health)` presence/bits against the last emitted state keyed by steamid and emitted a change record only on a real change; `into_batch` returned a typed `RecordBatch` with schema `tick:u32, steamid:u64, name:Dictionary(UInt32,Utf8), X:f32, Y:f32, Z:f32, health:i32` (later #57 added `entity_id:i32` immediately after `steamid`).
  - **Steamid-0 keying limitation (prominent; resolved in #57):** as originally landed in #49, dedupe/rehydration keyed on `steamid` only (existing #49 sparse schema), so concurrent players with `steamid == 0` (bots / missing `m_steamID`) shared one last-state slot and could merge/suppress change records, and the test-helper dense rehydrator had the same keying assumption. The #49 schema stayed unchanged at that point, with a recommendation to key by `(steamid, pawn entity id)` in the #50 sinks task and a comment at the dedupe site. **Resolved in #57:** keying is now composite `(steamid, entity_id)` (`entity_id` = controller entity index with pawn-id fallback), the sparse schema carries `entity_id:i32`, and dense/JSON sinks and tests use the composite key (see the #57 section below).
- `spike/blood-parser/src/entities_tests.blood` — smoke, full dense-frame parity, 100-cell random spot check, replay-context/sample replay test, `read_fixed64_le`/`read_n_bytes_into` tests live in `read_bits_tests.blood`, adversarial decoder tests (pop counts, OOB paths/path-count cap, forged `updated_entries`, delete of never-created/huge-id entities, full-packet skip), player-delete propagation tests, sample proto helper, budget/steady-state allocation test, and the `ent_rehydrate_dense` test helper.
- `spike/blood-parser/src/entities_bench_tests.blood` — env-gated (`SPIKE_ENTITIES_BENCH=1`) timing/allocation benchmark; returns immediately when unset so bare `blood test` stays fast. Measures parse sparse-only, Arrow `into_batch` finish, and `ent_rehydrate_dense` separately.
- `spike/blood-parser/src/read_bits.blood` — added `Bitreader.read_fixed64_le` (allocation-free fixed64 decode) and `Bitreader.read_n_bytes_into` (reusable message buffer); extended `DemoParserError` with the error variants needed by the entity port (`IllegalPathOp`, `FieldNoDecoder`, `EntityNotFound`, `ClassNotFound`, `UnknownPathOp`, `StringTableNotFound`) and updated the exhaustive match in `read_bits_tests.blood`.
- `src/parser/src/bin/spike_golden_dump.rs` — additive dev-only modes:
  - `entities <demo> <out_dir>`: runs the Rust restricted parse (`wanted_player_props = ["X","Y","Z","health"]`, `parse_ents = true`, no events, `ForceSingleThreaded` oracle) and writes dense frame, manifest, per-message `svc_PacketEntities` buffers, and replay context.
  - `entities_bench <demo>`: runs the exact restricted inputs (`X,Y,Z,health`, `wanted_events=[]`, `collect_ticks=true`, `parse_ents=true`, `ForceSingleThreaded`) on preloaded demo bytes with a fresh `Parser` per timed run (like `parse_bench.rs`), times only `parse_demo`, 1 warm-up + 5 timed runs, asserts row count `579700`, reports min/median/max. (Optional Rust `GlobalAlloc` counter was not added to keep timing overhead out.)
- `spike/blood-parser/package.blood` + `package.lock` — added `Dep { name: "arrow", source: .Blood }` pinned to `refs/tags/v0.0.20` / commit `aca318dd3399d2e5fd63f1c4ac201eb34419c615` (`arrow` hash `blake3:962575f70af69ce7758e2bca834bceb105ab2351bbe6a8a70d3758a7ec4a4ca1`, transitive `lz4` hash `blake3:7f35dfd9f5627164f3e2f8a648c4beb70a30255fc5fb9c0569a1540de7edbd2f`). Existing `snappy`/`proto` pins unchanged.

### Golden fixtures

`spike/golden/entities/`:

- `dense.bin.snappy` (5,734,889 B; raw 19,130,268 B; sha256 `ae217a0b5d976c86ff23adeb75208b45441b20b3c18a49cb3eaa0ca4ee3ec370`) — full restricted Rust dense frame: 579,700 rows (57,970 collection calls × 10 players), 10 distinct names, `health` is `i32`. Format: magic `BDEMPD01`, `row_count:u64 LE`, `name_count:u32 LE`, repeated `len:u32 LE + utf8` names, then each row `flags:u8` (bit0 name, bit1 X, bit2 Y, bit3 Z, bit4 health presence), `tick:i32 LE`, `steamid:u64 LE`, `name_code:u32 LE` (`0xffffffff` null), `X/Y/Z:f32 bits u32 LE`, `health:i32 LE` (33 B/row). The raw `dense.bin` is local and gitignored.
- `manifest.json` — counts, names, compression sizes, replay context metadata (sha256 `e8c407301ae528a0b0a71771fc858b1bfe51d03bf94a595f5ccfbd57034f5bc9`).
- `packet_entities_sample.bin` (155 KiB; sha256 `5849466e8b1f9ab8e1467e48a9c3f5e90f33f89b7843a8ac6926d563458d286a`) — first 32 per-message `svc_PacketEntities` buffers in demo order (ticks 1..31, including the duplicate tick-1 full-packet message); format magic `BPEV0001`, `count:u32 LE`, repeated `(tick:i32 LE, frame_cmd:u8, is_fullpacket:u8, message_index:u32 LE, len:u32 LE, bytes)`.
- `replay_context.bin` (124,029 B; sha256 `438418029a06e571b5f55e6878b66639bb4343b55c2053b6145de8496536ddbe`) — standalone prior context captured from Rust before the first `svc_PacketEntities` message: `BREP0001`, `sendtables_len:u32 + CDemoSendTables bytes`, `classinfo_len:u32 + CDemoClassInfo bytes`, `baseline_count:u32 + repeated (key:u32, len:u32, bytes)` (60 baselines incl. Rust's `u32::MAX` key). Generated by scanning frames from 16, processing `svc_CreateStringTable`/`UpdateStringTable`/clear through the Rust second pass up to frame 15's pre-PE stringtable update, and snapshotting `SecondPassParser.baselines`.
- The full 57,986-message `packet_entities.bin` (30,656,628 bytes of buffers) and raw `dense.bin` are written locally by the dumper and gitignored.

Regenerate from repo root:

```sh
cargo run -p counterstrat-demoparser --release --bin spike_golden_dump -- entities \
  src/parser/test_demo.dem spike/golden/entities
```

The port intentionally mirrors Rust's first/second-pass stringtable registry behavior (first-pass `instancebaseline`/`userinfo` push, second-pass create-registry accumulation, `DEM_FullPacket` registry clear, first-pass `StringTableNotFound` on missing update ids) because the golden oracle was captured from that real parser. Restricted classes without needed paths are skipped via the serialized-entity offsets; only `CCSPlayerPawn` / `CCSPlayerController` paths are decoded.

### Parity, replay, and delete-semantics tests

- Rust restricted oracle frame: 579,700 dense rows, 10 names, 57,970 ticks (1..57,985, not contiguous), 57,986 `svc_PacketEntities` messages, 218 classes, 59 baselines at Blood parse end (60 in Rust incl. `u32::MAX` key).
- Blood sparse stream: 249,023 emitted change records, 330,677 unchanged row candidates skipped, 10 name dictionary entries.
- Full cell parity (`entities parity: sparse rehydrates to Rust dense frame on test_demo`): rehydrates dict + per-steamid last state across the parser's collected tick list and compares every one of the 579,700 rows cell-for-cell against `dense.bin.snappy`: tick, steamid, name dictionary order/contents, X/Y/Z bit patterns (`f32.to_bits`), health `i32`, and all presence flags — 0 mismatches; all rows and bytes consumed. Re-run after the full-packet skip change: still passes.
- 100-cell random spot check (`entities parity: 100 random (tick, steamid) cells match Rust dense frame`): deterministic LCG seed `0x9e37_79b9_7f4a_7c15`, 100 random dense rows checked against sparse forward-filled state; 0 mismatches.
- Replay test (`entities replay: sample svc_PacketEntities buffers decode through entity delta path`): loads sendtables/classinfo/baselines from `replay_context.bin`, feeds the 32 sample buffers through Blood's `parse_packet_ents` + `collect_rows` (skipping the full-packet buffer, asserting 31 collected ticks 1..31), rehydrates with `ent_rehydrate_dense`, and asserts all 310 dense rows match the Rust golden rows bit-for-bit. This decodes the real sample payloads standalone with prior context, not just proto field asserts.
- Player-delete propagation (`entities player-delete propagation matches Rust restricted semantics`), pinned to Rust `entities.rs`/`collect_data.rs`: deleting a pawn only clears its entity slot (`players` map stays keyed by pawn entity id); the row still emits tick/steamid/name but X/Y/Z/health become null. Deleting a controller leaves `players` and the pawn's props intact; the row keeps emitting values and metadata. These match Rust's `collect_entities` reading from `self.players` and `get_prop_from_ent` returning None for a cleared slot.
- Full-packet skip test (`entities fullpacket: svc_PacketEntities skipped in continuous second pass`): feeds the tick-1 huge 278-entry sample buffer as a synthetic `svc_PacketEntities` inside a full packet — message is counted but `packet_entity_entries` stays 0/state untouched; the same stream with `is_fullpacket=false` decodes (`entries=1`).
- Adversarial tests: pop counts >255 and >depth fail cleanly; valid pop count == depth works; OOB/negative/`last>5` field paths and path-count overflow fail cleanly; forged `updated_entries=2,000,000,000` rejects cleanly; delete of never-created entity id 5 and id 5000 is a no-op; sample buffers decode from `packet_entities_sample.bin`.
- `read_bits_tests.blood` additions: `read_fixed64_le` mirrors Rust `decoder.rs:500-520` over all lengths `0..=12` and bit offsets `0..8` (value, remaining bits, next bit); `read_n_bytes_into` direct `FailedByteRead` preserves buffer/cursor and succeeds with capacity reuse.

### Decode-kernel budget and allocations

- `decode_fields_budgeted` (path parse + bounded per-field decode/skip loop, `entities.blood`) is annotated `@budget(max_heap_allocs: 0)`; the full test suite including release parity executes without triggering the budget.
- Steady-state test (`entities decode kernel: steady-state zero heap allocations and buffer copies`): warms a synthetic 1-path/1-varint decode, then runs 20,000 iterations reusing `FieldPath` storage and entity slots; `std.perf.heap_allocs()` and `std.perf.buffer_copies()` deltas are exactly 0.
- Full restricted parse allocation behavior (`test_demo.dem`, release, after full-packet skip): **6,684 heap allocations and 475 buffer copies per parse**, 968,475 `decode_fields_budgeted` calls, 249,023 sparse rows. These allocations are outside the decode kernel: per-player-create `st.baselines.get_cloned(cls_id)` copies (baseline Vec clone on each baseline-bearing create), Arrow builder growth during sparse emission, stringtable/sendtables/fullpacket setup, metadata name conversions, and frame/message handling. The decode loop itself is zero-allocation/zero-copy under the budget annotation and synthetic loop.

### Local Rust vs Blood benchmarks (same host/session, release)

Rust command (exact restricted inputs, preloaded bytes, fresh `Parser` per run, only `parse_demo` timed, asserts 579700 rows):

```sh
cargo build -p counterstrat-demoparser --release --bin spike_golden_dump
target/release/spike_golden_dump entities_bench src/parser/test_demo.dem
# warmup ns=351207885 rows=579700
# run=0..4 ns=298206217 287543737 296144680 296793934 287592835 rows=579700
# rust_entities_bench: min_ns=287543737 median_ns=296144680 max_ns=298206217 rows=579700
```

Blood command (`--release`, immediately after Rust in the same session):

```sh
cd spike/blood-parser
SPIKE_ENTITIES_BENCH=1 blood test --release -k 'entities benchmark' --show-output
# parse_ns runs: 182341770 186405056 182417898 183072181 183452263
# median_parse_ns=183072181 median_batch_ns=190810
# rehydrate_ns runs: 6884917 15291699 6143610 6298172 6290280
# median_rehydrate_ns=6298172 median_total_ns=189560673
# allocs ~6684/run copies=475/run decode_calls=968475 sparse_rows=249023 dense_rows=579700
# synthetic_decode iters=200000 total_ns=7552470 ns_per_call=37 allocs=0 copies=0
```

| Workload | median ms | min ms | max ms | Notes |
|---|---:|---:|---:|---|
| Rust restricted `parse_demo` (dense `df` output, `ForceSingleThreaded`) | 296.145 | 287.544 | 298.206 | fresh `Parser`/run; 6 samples incl. 1 warm-up; 579,700 rows asserted |
| Blood restricted parse, sparse stream only (`parse_restricted_demo`) | 183.072 | 182.342 | 186.405 | in-memory; sparse Arrow builders, 249,023 change records, 968,475 decode calls |
| Blood sparse + Arrow `into_batch` + test-helper dense rehydration (total) | 189.561 | 188.752 | 201.887 | total from parse start to rehydrated `Vec<DenseRow>`; 579,700 rows asserted |
| — Arrow builder finish (`EntitySparseStream.into_batch`) | 0.191 | 0.190 | 0.257 | included in total above; separate median |
| — test-helper dense rehydration (`ent_rehydrate_dense`) | 6.298 | 6.144 | 15.292 | one 15.3 ms outlier; unoptimized helper, not #50 vectorized forward-fill sink |
| Blood synthetic decode floor (`decode_fields_budgeted`, 1 path/1 varint) | 0.000037 (37 ns/call) | — | — | 200,000 iterations, 0 heap allocs, 0 buffer copies; 1-path/varint floor only |

Interpretation notes:
- **Synthetic floor vs full parse:** 37 ns/call is the 1-path/1-varint synthetic `decode_fields_budgeted` floor. The full parse runs 968,475 decode calls in ~183 ms, i.e. ~189 ns/call averaged over all work (frame walks, stringtables, path parsing/skipping, metadata, sparse Arrow emission), not a direct per-call kernel comparison.
- **Test-helper rehydration scope:** `ent_rehydrate_dense` reads Arrow columns, updates a small per-steamid state vector with linear lookup, and pushes every dense row into a `Vec<DenseRow>`; it is an unoptimized correctness/benchmark helper, not task #50's vectorized forward-fill sink. It also inherits the steamid-only keying limitation above.
- **Output/workload caveat:** Rust emits dense `AHashMap<u32, PropColumn>` columns for the restricted props; Blood emits a sparse change stream (and the test helper materializes dense rows). Different output shapes; the comparison measures this restricted spike path on this host/session only. Blood is pre-alpha with no back-compat before 1.0 and no published native speed numbers vs Rust; full throughput comparison remains task #53. Host variance and the Rust/Blood timing differences above are one-session directional numbers.

### Verification (final state, blood 0.0.20, bare unless noted)

In `spike/blood-parser/`:

- `blood test` -> `ok listed=0 picked=42 passed=42 failed=0 skipped=0 refused=0` (cached/executed split varies by cache state)
- `BLOOD_NO_VERDICT_CACHE=1 blood test` -> `ok listed=0 picked=42 executed=42 passed=42 failed=0 skipped=0 refused=0`
- `blood check` -> `ok: check`
- `blood lint` -> exit 0; only two advice findings in external packages (`proto.Reader` 72 B `@derive(Copy)` `large_copy_struct`; `arrow.SchemaBudget` `unmarked_copy`), no `blood_parser` findings.
- `blood test --release -k entities` -> `picked=13 passed=13 failed=0 skipped=0 refused=0`
- `blood test --release` -> `passed=37 failed=0 refused=5` (the five pre-existing `std.Tape` property tests are refused under release as before).
- `SPIKE_ENTITIES_BENCH=1 blood test --release -k 'entities benchmark' --show-output` -> pass with the timings above (when unset the benchmark test is a no-op).
- `cargo check -q -p counterstrat-demoparser --bin spike_golden_dump --bin spike_frame_dump` -> clean.
- `cargo build -q -p counterstrat-demoparser --release --bin spike_golden_dump && target/release/spike_golden_dump entities_bench src/parser/test_demo.dem` -> clean run, 579700 rows asserted.
- Golden regeneration (`spike_golden_dump entities`) writes the tracked fixtures deterministically (`dense.bin.snappy`/sample checksums unchanged; new `replay_context.bin` tracked; raw dense/full packet buffers gitignored).

Caveat: Blood remains pre-alpha with no back-compat before 1.0 and no published native speed comparison vs Rust; these numbers are one-session host measurements for this restricted path, not a shipping recommendation. Full throughput comparison remains task #53.

## Task #50: sink spike (`arrow-ipc`, dense forward-fill view, columnar JSON)

Date: 2026-12-23. Blood `0.0.20` (`#46d1449e`), same host as #49; Rust additions: none (reused #49's dev-only `spike_golden_dump.rs` fixtures).

**Bot keying limitation (resolved by #57 below):** #50 keeps #49's sparse schema and steamid-only keying unchanged. Concurrent players with `steamid == 0` (bots / missing `m_steamID`) share one last-state slot in `EntitySparseStream.emit_row`, so their change records can merge or be suppressed, and `DenseFrame.from_sparse` gives them one forward-filled player slot (also dropping a second distinct `steamid == 0` stream entry). Follow-up **#57** (below; blocks #51 and #52) resolves this with `(steamid, entity_id)` keying and an `entity_id` column. Dense player ordering is first-appearance order in the tick-sorted sparse stream; on `test_demo.dem` that equals Rust's ascending-entity-id `players` (`BTreeMap`) order row-for-row, and the sparse schema now carries `entity_id`.

### Files and layout

- `spike/blood-parser/src/ipc_out.blood` — `IpcSink` (`new`, `rows`, `write_batch`, `finish`) wrapping `pkg/arrow` `StreamWriter` plus `ipc_options(compression)` and `encode_sparse_ipc(batch, options)`. The writer emits the Arrow IPC stream (schema, dictionary batch from the `name` dictionary, record batch, EOS) for the unchanged sparse schema `tick:u32, steamid:u64, name:Dictionary(UInt32,Utf8), X:f32, Y:f32, Z:f32, health:i32`.
- `spike/blood-parser/src/dense.blood` — `DenseFrame` (`ticks`, `steamids`, `flags`, `name_codes`, `xs`, `ys`, `zs`, `healths`, `names`) and `DenseFrame.from_sparse(batch, ticks)`. Vectorized forward-fill over the sparse change list: one pass validates sparse ticks against the collected tick list, assigns first-appearance player slots, and records per-row `(slot, tick_index)`; per-tick active counts use the non-decreasing activation prefix; then one pass per prop column (name, X, Y, Z, health) merges the sparse change list with the tick list and writes every dense cell sequentially into preallocated column vectors. State lives in per-player arrays (`states[slot]`, `present[slot]`), not a per-cell hashmap.
  - **Flags and non-uniform per-prop rows:** each sparse row is a full state snapshot for one player: a valid prop sets its value and flag bit from that tick until the player's next change row; a null prop clears that flag bit and resets the stored dense value to 0 (numeric) or `0xffffffff` `NAME_NONE` (`name_code`, matching the Rust golden frame's null name code). Flags bits are the golden layout: bit0 name, bit1 X, bit2 Y, bit3 Z, bit4 health. A change row may update only some props while leaving others null or unchanged; every prop column applies the same rule independently, then writes its ranges in dense row order. Dense rows are tick-major; a player's rows start at its first-appearance tick (late activation is handled by active-prefix counts).
  - `from_sparse` fails `arrow.Error.InvalidBatch` on unsorted ticks or sparse row ticks not present in `ticks`, and `arrow.Error.TypeMismatch` on a non-primitive/non-dictionary column.
- `spike/blood-parser/src/json_out.blood` — columnar batch JSON writers using `std.bytes.Bytes` runs (`push_str` literals, `push_bytes` runs, `push_u64`/`push_i64`), with dictionary names pre-escaped once via `std.json.push_str`, a reusable stack `[u8; 32]` + `std.json.put_f32` for shortest round-trip f32 text (`NaN`/infinity write `null` per `std.json`), and a `rows * 128` initial capacity.
  - **JSON layout (both modes):** compact JSON array (`[` ... `]`), one object per row, no whitespace, keys in fixed order `tick`, `steamid`, `name`, `X`, `Y`, `Z`, `health`. `steamid` is always a JSON string holding the decimal u64 (matching `src/node/src/lib.rs:126`, including values above 2^53). `name` is a quoted JSON string or `null`; `X`/`Y`/`Z` are numbers or `null`; `health` is an integer or `null`. Exact one-row sample: `[{"tick":7,"steamid":"9007199254740993","name":"p","X":1.5,"Y":null,"Z":-0.25,"health":-3}]`.
  - **Sparse mode** (`json_write_sparse(batch)`) emits one object per sparse change record (249,023 rows on `test_demo.dem`), null wherever the Arrow value is null. **Dense mode** (`json_write_dense(frame)`) emits one object per filled dense row (579,700 rows), resolving `name_code` through `frame.names` and emitting `null` for every prop whose flag bit is clear.
- `spike/blood-parser/src/sinks_tests.blood` — 7 new tests plus public `bench_*` functions (`bench_ipc_encode`, `bench_ipc_encode_lz4`, `bench_ipc_encode_zstd`, `bench_dense_fill`, `bench_json_sparse`, `bench_json_dense`) and an env-gated canonical measurement test (`SPIKE_SINKS_BENCH=1`). Tests cover synthetic dense null/clear/late-activation/flags semantics; synthetic exact JSON layout/escaping/u64-string round trips; canonical IPC round-trips across `.None`/`.Lz4Frame`/`.Zstd` cell-for-cell against the sparse batch; canonical dense cell-for-cell parity against the Rust golden frame (579,700 rows, including `flags`, tick, steamid, name code, f32 bits, health); canonical JSON sparse decode round-trip against the sparse batch (249,023 rows) and dense decode parity against the Rust golden frame (579,700 rows, including steamid string spelling and nulls from flags).
- `spike/blood-parser/package.blood` / `package.lock` unchanged (`arrow`, `lz4`, `snappy`, `proto` remain pinned at `0.0.20` / `aca318dd...`).

### Verification (in `spike/blood-parser/`, blood 0.0.20)

- `blood test` -> `ok listed=0 picked=49 executed=26 passed=49 failed=0 skipped=0 refused=0 cached=23` (~6.1 s wall incl. build; all 7 new sink tests pass)
- `BLOOD_NO_VERDICT_CACHE=1 blood test` -> `ok listed=0 picked=49 executed=49 passed=49 failed=0 skipped=0 refused=0`
- `blood test --release` -> `listed=0 picked=49 executed=44 passed=44 failed=0 skipped=0 refused=5` (the same five pre-existing `std.Tape` property tests refused under release; new sink tests all pass)
- `blood check` -> `ok: check`
- `blood lint` -> exit 0; only the two pre-existing external advice findings (`proto.Reader` `large_copy_struct`, `arrow.SchemaBudget` `unmarked_copy`), no `blood_parser` findings
- `cargo check -q -p counterstrat-demoparser --bin spike_golden_dump --bin spike_frame_dump` (unchanged Rust dev binaries; run from repo root) -> clean

### `blood bench --save` results (synthetic canonical-shape fixture)

`blood bench` functions cannot hold host services (`service_wiring`: `std.sys.Host` is roots-only), so the public benches cannot read `src/parser/test_demo.dem`; they build an in-memory `EntitySparseStream` fixture in setup mirroring the canonical sparse shape: 57,970 ticks, 10 players (same 10 names/steamids as the golden frame), 249,023 sparse change rows, all 10 players active from tick 1, 579,700 dense rows, all props populated, canonical-change distribution (4 changes per tick plus 5 on 17,137 ticks). Timed iterations exclude fixture/setup work.

Commands (from `spike/blood-parser/`):

```sh
blood bench --save bench_ipc_encode -k bench_ipc
blood bench --save bench_dense_fill -k bench_dense_fill
blood bench --save bench_json_sparse -k bench_json_sparse
blood bench --save bench_json_dense -k bench_json_dense
```

Saved baseline files (gitignored): `.blood/bench/bench_ipc_encode.jsonl` (three IPC rows), `.blood/bench/bench_dense_fill.jsonl`, `.blood/bench/bench_json_sparse.jsonl`, `.blood/bench/bench_json_dense.jsonl`. `min`/`max` below are per-iteration sibling sample values (`batch_ns / ips`) across the 15 saved Bencher samples; p95 and median are the saved report fields.

| saved tag / benchmark | median ns/iter | p95 ns/iter | sample min ns | sample max ns | MB/s | allocs/iter |
|---|---:|---:|---:|---:|---:|---:|
| `bench_ipc_encode` (`bench_ipc_encode.jsonl`) — `.None` | 579,878.25 (0.580 ms) | 712,937.4 | 479,479.4 | 712,937.4 | 13,744.6 | 32 |
| `bench_ipc_encode_lz4` (`bench_ipc_encode.jsonl`) — `.Lz4Frame` | 6,515,073 (6.515 ms) | 6,646,796 | 6,337,114 | 6,646,796 | 294.3 | 46 |
| `bench_ipc_encode_zstd` (`bench_ipc_encode.jsonl`) — `.Zstd` | 12,345,127 (12.345 ms) | 20,266,484 | 12,021,896 | 20,266,484 | 59.33 | 70 |
| `bench_dense_fill` (`bench_dense_fill.jsonl`) | 10,267,305 (10.267 ms) | 10,442,890 | 10,115,117 | 10,442,890 | 1,863.2 | 42 |
| `bench_json_sparse` (`bench_json_sparse.jsonl`) | 24,219,093 (24.219 ms) | 24,356,195 | 24,032,543 | 24,356,195 | 1,194.0 | 23 |
| `bench_json_dense` (`bench_json_dense.jsonl`) | 82,558,392 (82.558 ms) | 83,613,368 | 81,332,513 | 83,613,368 | 816.6 | 12 |

- The synthetic dense-fill and both JSON fixture timings track the canonical measurements below closely (within ~2–9%). The synthetic fixture's smooth synthetic coordinates compress better than the real canonical values; its compressed IPC MB/s/encode times are therefore optimistic-pattern-dependent, and **the canonical IPC byte sizes and encode times below are authoritative**.

### Canonical measurements (real `test_demo.dem` restricted sparse batch)

Command:

```sh
cd spike/blood-parser
SPIKE_SINKS_BENCH=1 blood test --release -k 'sinks benchmark' --show-output
```

Batch: 249,023 sparse rows, 57,970 collected ticks, 10 players, 579,700 dense rows. Five runs per measurement after parsing/batch/frame warmup (ns samples in sorted order; median is sorted index 2).

| Sink / codec | canonical bytes | runs (ns) | median | min | max |
|---|---:|---|---:|---:|---:|
| IPC `.None` | 8,094,696 | 653,938 / 700,803 / 707,088 / 3,832,062 / 4,102,772 | 707,088 ns (0.707 ms) | 653,938 ns | 4,102,772 ns |
| IPC `.Lz4Frame` | 2,843,280 | 3,353,150 / 3,378,573 / 3,471,114 / 3,515,045 / 3,957,779 | 3,471,114 ns (3.471 ms) | 3,353,150 ns | 3,957,779 ns |
| IPC `.Zstd` | 2,512,320 | 6,736,332 / 6,767,273 / 6,856,462 / 6,992,446 / 7,047,342 | 6,856,462 ns (6.856 ms) | 6,736,332 ns | 7,047,342 ns |
| Dense forward-fill (`DenseFrame.from_sparse`) | 579,700 rows × 33 B equivalent | 10,994,086 / 11,172,604 / 11,254,739 / 13,593,144 / 18,575,027 | 11,254,739 ns (11.255 ms) | 10,994,086 ns | 18,575,027 ns |
| #49 helper rehydrate (`ent_rehydrate_dense`) | 579,700 rows | 6,099,437 / 6,312,807 / 6,349,963 / 8,484,637 / 16,181,726 | 6,349,963 ns (6.350 ms) | 6,099,437 ns | 16,181,726 ns |
| JSON sparse | 30,294,984 | median 26,417,600 ns; min 26,275,819; max 40,063,964 | 26,417,600 ns (26.418 ms), 1,146.8 MB/s | 26,275,819 ns | 40,063,964 ns |
| JSON dense | 69,605,984 | median 84,970,124 ns; min 80,630,445; max 86,109,608 | 84,970,124 ns (84.970 ms), 819.2 MB/s | 80,630,445 ns | 86,109,608 ns |

- The IPC `.None` five-run sample is bimodal on this host (first three ~0.65–0.71 ms, last two ~3.8–4.1 ms); the saved `bench_ipc_encode` median (0.580 ms) tracks the fast mode, so report both. LZ4/ZSTD canonical medians are stable (~3.5/6.9 ms) and are the authoritative encode times.
- JSON throughput uses decimal MB/s = bytes / median seconds; min/max sample throughputs: sparse 756.2–1,153.0 MB/s, dense 808.3–863.3 MB/s. JSON outputs are deterministic exact sizes above and fully round-trip-decoded in tests.
- Dense forward-fill canonical median is 1.77× the #49 `ent_rehydrate_dense` helper median (6.350 ms) — the helper materializes a single `Vec<DenseRow>` row struct, while `DenseFrame` materializes 8 separate columnar vectors (including `flags` and dense `ticks`/`steamids`, ~19 MB) via per-prop column passes; the outlier max 18.575 ms is host noise (same pattern as #49's helper outlier 16.182 ms).

### Gate 7 input (same-session Rust comparison)

Rust command (same host/session, immediately after Blood canonical run; existing dev-only binary):

```sh
target/release/spike_golden_dump entities_bench src/parser/test_demo.dem
```

Rust restricted dense collection (`ForceSingleThreaded`, 579,700 rows asserted): warmup 362,189,029 ns; runs 302,648,300 / 302,343,574 / 303,310,686 / 291,799,764 / 289,078,760 ns; **min 289,078,760 ns, median 302,343,574 ns (302.344 ms), max 303,310,686 ns**.

| Metric | ns | ms | Ratio to Rust median dense collection (302.344 ms) |
|---|---:|---:|---:|
| Rust restricted dense collection, median (same session) | 302,343,574 | 302.344 | 1.000 |
| Blood canonical dense forward-fill, median | 11,254,739 | 11.255 | **3.72%** |
| Blood canonical dense forward-fill, min | 10,994,086 | 10.994 | 3.64% |
| Blood canonical dense forward-fill, max (host outlier) | 18,575,027 | 18.575 | 6.14% |
| `blood bench --save bench_dense_fill`, median (fixture) | 10,267,305 | 10.267 | **3.40%** |
| `blood bench --save bench_dense_fill`, sample min/max | 10,115,117 / 10,442,890 | 10.115 / 10.443 | 3.35% / 3.45% |
| #49 helper `ent_rehydrate_dense`, median (same session) | 6,349,963 | 6.350 | 2.10% |

Gate 7 asks whether the dense derived view is cheap enough at ~10–15% of native dense collection (~30.2–45.4 ms on this Rust median): measured dense forward-fill is 11.25 ms canonical median (3.72%) and 10.27 ms `bench_dense_fill` median (3.40%), with max 18.58 ms (6.14%) — no gate verdict is made here; the benchmark task computes it from these numbers.

### Caveats / residual notes

- Blood remains pre-alpha with no back-compat before 1.0 and no published native speed comparison vs Rust; all numbers are one-session host measurements with ~5–7% run-to-run variance (and occasional scheduling outliers above).
- `blood bench` fixture caveat above: `bench_*` cannot access `Fs`; canonical numbers come from the env-gated test on real `test_demo.dem`, and the fixture's shape is chosen to mirror canonical row/tick/player/change counts.
- JSON non-finite f32 values serialize as `null` via `std.json.put_f32` (canonical restricted coordinates are finite); names are escaped once per dictionary entry using RFC 8259 escaping.
- The dense order caveat is documented at the top and in code; the sparse-schema `steamid == 0` bot keying limitation was resolved in task #57 below.

## Task #57: composite player identity keying in sparse, dense, and JSON sinks

Date: 2026-12-23. Blood `0.0.20` (`#46d1449e`), same host as #49/#50; Rust oracle code and golden fixtures untouched.

### Identity key and schema

- **Chosen key: `(steamid, entity_id)`.** `entity_id` is the controller entity index (`controller_entid`), which stays stable while a controller entity lives across pawn respawns and is set for every entry created by `gather_extra_info`; if it is ever absent, both `entities.blood` and the sparse/dense key logic fall back to `player_entity_id`, so the key is always present. `steamid` stays `0` when `m_steamID` is absent. An entity index can be recycled after disconnect/reconnect, so pairing it with `steamid` separates a reconnecting player or a new occupant of that slot from the old series, while concurrent bots sharing `steamid == 0` (or absent steamid) separate by controller entity id.
- **Sparse Arrow schema:** `tick:u32, steamid:u64, entity_id:i32, name:Dictionary(UInt32,Utf8), X:f32, Y:f32, Z:f32, health:i32` (`entity_id` immediately after `steamid`; later column indices shift by one). `EntitySparseStream.emit_row(tick, steamid, entity_id, name, x, y, z, health)` now dedupes last state on `(steamid, entity_id)`; `PlayerLastState` and the builder set carry `entity_id`.
- **Dense schema:** `DenseFrame.entity_ids: Vec<i32>` follows `steamids`; `DenseFrame.from_sparse` assigns forward-fill player slots with a composite `PlayerKey { steamid, entity_id }` map and writes the dense `entity_ids` column. Dense row order remains first-appearance order in the tick-sorted sparse stream and still matches `test_demo.dem`'s Rust golden frame row-for-row (10 human players).
- **JSON shape (both sparse and dense):** `"entity_id"` is a JSON number immediately after `"steamid"`; key order is now `tick`, `steamid`, `entity_id`, `name`, `X`, `Y`, `Z`, `health`. Exact one-row sample: `[{"tick":7,"steamid":"9007199254740993","entity_id":42,"name":"p","X":1.5,"Y":null,"Z":-0.25,"health":-3}]`. JSON output initial capacity was raised from 128 to 160 bytes/row so the added field no longer triggers buffer regrowth.
- **`entities.blood` player metadata (intentional divergence from Rust `should_remove` and lingering `players`):** Rust removes any existing player whose `steamid` equals the incoming controller's `steamid` (`None == None` for absent steamids, so concurrent bots evict each other), keys/merges `players` by pawn entity id, and leaves `players` entries lurking after controller/pawn deletes. Blood now removes/merges/inserts player metadata on the composite identity `(steamid, controller entity id with pawn-id fallback)`, still ordered by pawn entity id for `collect_rows`. Distinct absent-`m_steamID` bots coexist and both emit rows (with `steamid == 0`, distinct `entity_id`). On entity delete commands (cmd 1/3), Blood clears any stored pawn id referencing the deleted slot and prunes entries whose controller entity is no longer alive/controller-kind (and `collect_rows` defensively prunes again), so retired controllers stop emitting rows and cannot read props from a recycled pawn slot. A pawn respawn under the same controller identity clears the old pawn id to `-1` (emitting null props), then `gather_extra_info` removes/reinserts under the same composite identity with the new pawn id and restores pawn-id ordering. A replacement controller under a new entity id keeps the old series separate if the old controller is still alive; deleting the old controller retires it. The Rust oracle (`src/parser/src/...`) and `spike/golden/entities` fixtures were not modified.
- **Files:** `spike/blood-parser/src/arrow_out.blood`, `dense.blood`, `json_out.blood`, `entities.blood`, `sinks_tests.blood`, `entities_tests.blood`, `spike/results.md`.
- **New regression tests:** `sinks json: concurrent steamid-0 players keep independent sparse, dense, and json state` (two concurrent `steamid == 0` bots plus a human, exact sparse/dense/JSON values and skipped counts, no merged/suppressed rows); `sinks: repeated non-zero steamid separates concurrent players by entity_id`; `sinks dense: late-activating steamid-0 player uses composite activation prefix` (second bot first appears at tick 2, exercising `DenseFrame.from_sparse` activation-prefix slots under composite keying); `entities metadata: concurrent absent-steamid bots coexist and emit composite ids` (two absent-steamid controllers both reach `collect_rows`, rows carry `steamid == 0` with distinct `entity_id`s, no eviction/duplication on repeated `gather_extra_info`); `entities metadata: replacement controller identity prunes retired series on delete` (replacement same-steamid controller under a new entity id coexists while old lives, then old series retires on controller delete and recycled pawn slot is read only by the new entry); `entities metadata: pawn respawn under same controller clears old slot and updates pawn id` (pawn delete clears stored id to `-1`, recycled old slot reads null, respawn removes/reinserts with new pawn id in pawn-sorted order). The `test_demo.dem` parity test now also asserts 10 distinct non-negative `entity_id` values, one per distinct steamid. Existing dense/Rust parity, replay, delete-propagation, IPC, and JSON tests were updated to the shifted column layout, `entity_id` field, and controller-delete prune semantics and all still pass.

### Verification (in `spike/blood-parser/`, blood 0.0.20)

- `blood test` -> `ok listed=0 picked=58 executed=28 passed=58 failed=0 skipped=0 refused=0 cached=30`; `BLOOD_NO_VERDICT_CACHE=1 blood test` -> `ok listed=0 picked=58 executed=58 passed=58 failed=0 skipped=0 refused=0` (includes canonical `test_demo.dem` cell-for-cell dense parity and JSON/IPC sink tests)
- `blood check` -> `ok: check`
- `blood lint` -> exit 0; only the two pre-existing external advice findings (`proto.Reader` `large_copy_struct`, `arrow.SchemaBudget` `unmarked_copy`), no `blood_parser` findings
- Canonical `test_demo.dem` parity counts unchanged: 249,023 sparse rows, 330,677 skipped, 57,970 ticks, 579,700 dense rows, 10 players; replay 310 dense rows unchanged.

### Re-recorded benchmarks (schema/key width changed)

Saved `blood bench --save` baselines (synthetic canonical-shape fixture; gitignored `.blood/bench/*.jsonl`). `bench_dense_fill` bytes/iter updated from 33 to 37 B/row (added `entity_ids` column).

| saved tag / benchmark | median ns/iter | p95 ns/iter | sample min ns | sample max ns | MB/s | allocs/iter |
|---|---:|---:|---:|---:|---:|---:|
| `bench_ipc_encode` — `.None` | 571,931.1 | 683,836.3 | 529,702.8 | 683,836.3 | 15,677.4 | 31 |
| `bench_ipc_encode_lz4` — `.Lz4Frame` | 6,390,026 | 7,254,746 | 6,228,271 | 7,254,746 | 300.9 | 44 |
| `bench_ipc_encode_zstd` — `.Zstd` | 13,234,169 | 14,518,641 | 12,982,246 | 14,518,641 | 57.97 | 69 |
| `bench_dense_fill` | 10,738,139 (10.738 ms) | 10,821,950 | 10,581,132 | 10,821,950 | 1,997.5 | 45 |
| `bench_json_sparse` | 39,249,227 (39.249 ms) | 40,353,157 | 38,689,230 | 40,353,157 | 826.2 | 23 |
| `bench_json_dense` | 86,759,980 (86.760 ms) | 87,690,280 | 85,321,993 | 87,690,280 | 871.3 | 12 |

Canonical measurements (`SPIKE_SINKS_BENCH=1 blood test --release -k 'sinks benchmark' --show-output`, real `test_demo.dem`):

| Sink / codec | canonical bytes | runs (ns) | median | min | max |
|---|---:|---|---:|---:|---:|
| IPC `.None` | 9,090,912 | 718,190 / 782,306 / 786,146 / 4,295,172 / 4,444,495 | 786,146 ns (0.786 ms) | 718,190 ns | 4,444,495 ns |
| IPC `.Lz4Frame` | 2,868,728 | 3,588,156 / 3,642,493 / 3,716,946 / 3,721,765 / 3,734,058 | 3,716,946 ns (3.717 ms) | 3,588,156 ns | 3,734,058 ns |
| IPC `.Zstd` | 2,526,800 | 7,100,255 / 7,124,070 / 7,187,977 / 7,313,343 / 7,431,378 | 7,187,977 ns (7.188 ms) | 7,100,255 ns | 7,431,378 ns |
| Dense forward-fill (`DenseFrame.from_sparse`) | 579,700 rows × 37 B equivalent | 11,831,942 / 11,915,961 / 11,938,172 / 14,844,596 / 20,319,127 | 11,938,172 ns (11.938 ms) | 11,831,942 ns | 20,319,127 ns |
| #49 helper rehydrate (`ent_rehydrate_dense`) | 579,700 rows | 6,290,710 / 6,473,558 / 6,557,369 / 7,827,734 / 15,902,709 | 6,557,369 ns (6.557 ms) | 6,290,710 ns | 15,902,709 ns |
| JSON sparse | 33,806,165 | median 46,707,144 ns; min 44,808,268; max 47,125,851 | 46,707,144 ns (46.707 ms), 723.8 MB/s | 44,808,268 ns | 47,125,851 ns |
| JSON dense | 77,779,754 | median 91,597,827 ns; min 86,096,755; max 93,099,859 | 91,597,827 ns (91.598 ms), 849.1 MB/s | 86,096,755 ns | 93,099,859 ns |

- Schema growth accounts for the size changes: IPC `.None` +996,216 B (~4 B/row plus little schema framing), JSON sparse/dense +~14.1 B/row (`,"entity_id":N`). Dense forward-fill median is 11.938 ms (3.95% of the #50 Rust dense-collection median 302.344 ms; cross-session, directional only). JSON sparse median moved from 26.418 ms to 46.707 ms while bytes rose 11.6%, reflecting the extra per-row field and the output buffer crossing the ~32 MiB allocator threshold (capacity 39.8 MB); JSON dense moved 84.970 ms -> 91.598 ms (+7.8%, bytes +11.7%). Host variance/outliers remain as in #50 (IPC `.None` still bimodal; dense max 20.319 ms).
- `SPIKE_ENTITIES_BENCH=1 blood test --release -k 'entities benchmark' --show-output` re-measured with composite keying and retired-player pruning: median parse 188.733 ms (batch 0.193 ms, helper rehydrate 6.633 ms, total 195.744 ms), **6,699 heap allocations and 475 buffer copies per parse** (vs #49's 6,684 allocs / 475 copies — +15 allocs from the `entity_ids` builder growth), 968,475 decode calls, 249,023 sparse rows, 579,700 dense rows.

## Task #51: cdylib export and Python C Data Interface smoke test (gate 6)

Date: 2026-12-31 (dense export follow-up; review fixes included). Blood `0.0.20` (`#46d1449e`), same host as #49/#50/#57; Rust dev-only oracle additions only (no shipping parser changes).

### Files and layout

- `spike/blood-parser/src/exports.blood` — C ABI `@export` surface plus `@repr(C)` `ArrowSchema`, `ArrowArray`, and `ArrowArrayStream` structs. Exports:
  - `blood_ffi_parse_restricted(demo_ptr, demo_len, out_buf_ptr, out_buf_len, out_len_ptr) -> i32`: parses restricted entities with the embedded huffman table, encodes the sparse Arrow IPC stream, and writes it into the caller-allocated buffer. Returns `FFI_OK=0`, `FFI_ERR_BAD_ARG=1`, `FFI_ERR_PARSE=2`, `FFI_ERR_ENCODE=3`, `FFI_ERR_TOO_SMALL=4` (with the required byte count written to `*out_len`), `FFI_ERR_UNSUPPORTED=5`, `FFI_ERR_ALLOC=6`, `FFI_ERR_STREAM_END=7` (reserved, unused).
  - `blood_ffi_parse_dense_ipc(demo_ptr, demo_len, out_buf_ptr, out_buf_len, out_len_ptr) -> i32`: separate out-buffer export with the same grow-and-retry contract/error codes; runs the restricted parse, builds `DenseFrame.from_sparse(batch, ticks)`, converts it with `DenseFrame.to_batch()`, and encodes the dense Arrow IPC stream (`encode_batch_ipc`). The sparse export signature/protocol is unchanged.
  - `blood_ffi_parse_stream(demo_ptr, demo_len, ArrowArrayStream* out) -> i32`: fills an `ArrowArrayStream` with Blood `@c_fn` callbacks wired through `@c_symbol` and a thread-pinned `std.hot` state box. `get_schema` emits a `+s` struct schema with 8 fields (`name` as dictionary `I`/key + `u`/Utf8 value) and restores the `StreamHold` to the hot box before returning an error (so a later `get_next` still works); `get_next` emits one struct `ArrowArray` for the sparse batch with column buffers borrowed directly from Blood `arrow` buffers; `release` callbacks drop their `std.hot` holds (`ArrayHold`/`SchemaHold`/`StreamHold`).
  - All 64-bit C pointer fields use `std.ffi.Ptr` types or `std.ffi.CFn` function-pointer fields; `--emit-header` includes all three structs because the stream's callback field types reference `ArrowSchema`/`ArrowArray`.
- `spike/blood-parser/src/dense.blood` — added `DenseFrame.to_batch(f) -> arrow.RecordBatch`: builds the dense Arrow columns from the existing `DenseFrame` vectors. Dense schema: `tick: UInt32` non-null, `steamid: UInt64` non-null, `entity_id: Int32` non-null, `name: Dictionary(UInt32, Utf8)` nullable (dictionary values = `DenseFrame.names`, keys = `name_codes`, null iff dense flag bit0 is clear), `X/Y/Z: Float32` nullable (null iff flag bits 1/2/3 are clear), `health: Int32` nullable (null iff flag bit4 is clear). `DenseFrame.flags` bit layout is the golden layout: bit0 name, bit1 X, bit2 Y, bit3 Z, bit4 health.
- `spike/blood-parser/src/ipc_out.blood` — added generic `encode_batch_ipc(batch, options)` used directly by both sparse and dense IPC exports; the former `encode_sparse_ipc` alias was removed.
- `spike/blood-parser/src/huf_table.blood` — generated zlib level-9 compressed bytes of `src/parser/src/second_pass/huf.b` (1,585 B blob) with a generation note in the file naming the source file and how to regenerate. Blood has no `include_bytes!`; an uncompressed byte-array const hit `invalid_const_expression: const bake visit limit`, so the compressed const is inflated on first use. There is no runtime expected-length constant: zlib decompression (including Adler-32) rejects corrupt/truncated input, and `exports_tests.blood` does the authoritative byte-for-byte comparison against the real `src/parser/src/second_pass/huf.b` (which fails automatically if that file changes and the blob is not regenerated). `parse_restricted` therefore takes only the demo bytes, with no huf parameter.
- `spike/blood-parser/src/huf_cache.c` — tiny C slot helper (`blood_huf_cache_load`, `blood_huf_cache_store_if_empty`, using `__atomic` load/CAS) providing the process-wide once-state handle for the cached inflated table, because Blood has no mutable globals. `exports.blood` stores a `std.hot.box_new_shared(HufCache { bytes })` handle in that slot on first use; steady-state `embedded_huf()` clones the cached decompressed byte vector instead of re-inflating. Measured separately in a fresh native `blood test` (`inflate_huf()`): 702,828 ns cold, then 435,050 / 438,752 ns (≈0.44 ms one-time inflate cost; well inside parse noise).
- `spike/blood-parser/src/exports_tests.blood` — embedded huf equals `huf.b` byte-for-byte (and repeated calls agree via cache); IPC bytes equal the file-huf canonical `encode_batch_ipc` output on `test_demo`; synthetic sparse batch C Data schema/array hold layout checks; bad-magic / truncated / malformed frame error paths through `blood_ffi_parse_restricted`, `blood_ffi_parse_stream`, and `blood_ffi_parse_dense_ipc`; grow-retry edges (`cap == 0`, exact needed length, `needed - 1`, initial `out_len` untouched on parse error) for sparse and dense exports; dense frame batch flag-to-nullability mapping and IPC round-trip on a synthetic frame; dense export `test_demo` decode checks 579,700 rows / 10 names / 8 schema fields; stream callback lifecycle (schema → get_next → end-of-stream with release 0 → releases, plus double-release checks); failed `get_schema` restores stream state so `get_next` still succeeds.
- `spike/blood_parser.h` — generated header (`blood build blood_parser --emit cdylib --emit-header ../blood_parser.h -o ../libblood_parser.so`); C static asserts pin struct sizes `ArrowSchema=72`, `ArrowArray=80`, `ArrowArrayStream=40`; header passes `clang -fsyntax-only -x c`.
- `spike/python_ctypes.py` — ctypes `ArrowSchema`/`ArrowArray`/`ArrowArrayStream` declarations (`GetLastError` returns `c_void_p` matching the header's `const uint8_t *`) plus the dense export binding; `BloodStream.__arrow_c_stream__` capsule shim (`ctypes.pythonapi.PyCapsule_New` with `arrow_array_stream`), capsule destructor using `PyCapsule_GetPointer` and a Python owner registry so the capsule retains the `BloodStream`/ctypes stream until destruction and cleans up/releases an unconsumed stream on destruction; Rust sparse-oracle loader, direct dense-export decode (`pl.read_ipc_stream`) vs Rust dense `BDEMPD01` oracle cell-for-cell comparison, frame assertions, capsule keep-alive/cleanup self-checks, and timing harness. The previous Python forward-fill reimplementation (`compare_sparse_frame_to_dense_oracle`) was removed; dense verification now decodes the Blood dense export directly. Accepts `--lib` (default sibling `spike/libblood_parser.so`), `--demo NAME=DEMO=ORACLE=DENSE` (repeatable), `--runs N`.
- `src/parser/src/bin/spike_golden_dump.rs` — dev-only added mode `entities_sparse <demo> <out.bin>` (uncommitted; no shipping parser edits): runs the restricted parse through public `Parser::preparse` + `SecondPassParser`, verifies the per-tick ordering assumption and unique derived identity keys (including `steamid == 0` collisions, failing loudly with a clear error), derives the sparse change rows from Rust's restricted dense output with the `#57` composite identity `(steamid, controller entity_id)`, and writes `BSPR0001`. The existing `entities <demo> <out_dir>` mode writes the direct `BDEMPD01` dense oracle (`dense.bin`). The sparse oracle is a dev-only derivation, not a committed golden fixture.
- `spike/blood-parser/package.blood` — `ffi: Ffi { symbols: ["blood_ffi_*", "blood_huf_cache_*", "memset"], common: Link { c_sources: ["src/huf_cache.c"] } }` (`memset` is the slice-pointer probe described below).

### Python environment and commands

Venv outside the repo: `/tmp/opencode/venv` (Python 3.12.3).

```sh
python3 -m venv /tmp/opencode/venv
/tmp/opencode/venv/bin/pip install polars pyarrow
# polars 2.2.0, pyarrow 27.0.0
```

Build and oracle commands (from repo root):

```sh
cd spike/blood-parser
blood build blood_parser --emit cdylib --emit-header ../blood_parser.h -o ../libblood_parser.so
cd ../..
cargo build -q -p counterstrat-demoparser --release --bin spike_golden_dump
target/release/spike_golden_dump entities_sparse src/parser/test_demo.dem /tmp/opencode/sparse_test_demo.bin
target/release/spike_golden_dump entities_sparse \
  ~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem \
  /tmp/opencode/sparse_large.bin
target/release/spike_golden_dump entities src/parser/test_demo.dem /tmp/opencode/dense_test_demo
target/release/spike_golden_dump entities \
  ~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem \
  /tmp/opencode/dense_large
/tmp/opencode/venv/bin/python -u spike/python_ctypes.py --runs 5
```

### Demos and oracle comparison

Demo substitution recorded: `de_ancient` and the NaVi nuke demo are absent on this machine; per the task clarification the human-authorized `spirit-vs-falcons-m2-mirage.dem` (453,977,283 B, IEM Cologne Major 2026 Spirit vs Falcons map 2 mirage) is reused as the large real demo. The large demo bytes and `/tmp/opencode` oracles are not committed; the script exercised `test_demo.dem` and the large substitute (the only two available demos; the other two named demos could not be run).

All four import paths produced frames identical to the Rust restricted sparse oracle on both demos:

| Demo | Sparse oracle rows | Categories | Dtypes | Categorical category order | Frame equality |
|---|---:|---:|---|---|---|
| `test_demo.dem` | 249,023 | 10 | `tick: UInt32, steamid: UInt64, entity_id: Int32, name: Categorical, X/Y/Z: Float32, health: Int32` | identical (`name.dtype.categories.to_dict()`) | all 4 paths `.equals` oracle |
| `spirit-vs-falcons-m2-mirage.dem` | 822,320 | 10 | same | identical | all 4 paths `.equals` oracle |

Dense export verification (`blood_ffi_parse_dense_ipc` decoded with `pl.read_ipc_stream`, compared directly to the Rust `BDEMPD01` `dense.bin` oracle): the Python forward-fill reimplementation was removed. The dense export schema has the same eight columns as the sparse batch: `tick: UInt32` (non-null), `steamid: UInt64` (non-null), `entity_id: Int32` (non-null), `name: Dictionary(UInt32, Utf8)` (nullable; dictionary values are `DenseFrame.names`, keys are `name_codes`; null iff dense flag bit0 is clear, compared to `BDEMPD01` code `NAME_NONE=0xFFFFFFFF`), `X/Y/Z: Float32` (nullable; null iff flag bits 1/2/3 are clear), `health: Int32` (nullable; null iff flag bit4 is clear). `dense.bin` has no `entity_id` column, so the exported schema is compared for `entity_id` presence/type while each dense row's `entity_id` value is cross-checked in the harness against the sparse oracle's `(tick, steamid) -> entity_id` timeline (a mismatch reports row/key/expected/actual); the cell-for-cell oracle comparison checks row count, flags derived from nullability, tick, steamid, golden name code against the `dense.bin` names list (`NAME_NONE` for null), X/Y/Z f32 bits (NaN payloads on both sides count as equal; otherwise raw bits must match), and health:

| Demo | Dense rows | Names | Dense export vs `dense.bin` | Dense grow-retry needed |
|---|---:|---:|---|---:|
| `test_demo.dem` | 579,700 | 10 | cell-for-cell equal | 21,160,600 B |
| `spirit-vs-falcons-m2-mirage.dem` | 1,963,810 | 10 | cell-for-cell equal | 70,698,648 B |

Paths checked for each demo: C Data native capsule (`pl.DataFrame(BloodStream(stream))`), C Data pyarrow fallback (`pa.RecordBatchReader._import_from_c_capsule` -> `pl.from_arrow(reader)`), IPC bytes via polars (`pl.read_ipc_stream(bytes)`), and IPC bytes via pyarrow (`pa.ipc.open_stream(bytes).read_all()` -> `pl.from_arrow`). Values include null masks and exact dictionary codes; `entity_id`, names/categories, coordinates, and health match the Rust restricted oracles. The capsule keep-alive check drops the `BloodStream` local before consuming the capsule and still imports a valid frame; a second check deletes an unconsumed capsule and verifies its destructor drops the owner and releases the stream. Grow-and-retry was exercised with a 1 MiB initial buffer: sparse `test_demo` returned `FFI_ERR_TOO_SMALL` with required length 9,090,912 B; large demo returned it with required length 29,605,008 B; retry succeeded. Dense export also exercised grow-and-retry (1 MiB initial buffer -> required lengths above, retry succeeded).

### Import-path wall times

Same-session `--runs 5`, Python 3.12.3, polars 2.2.0, pyarrow 27.0.0; all times are ms, median (min–max). `parse` for `c_*` is `blood_ffi_parse_stream` (restricted parse + Arrow state setup); `parse` for `ipc_*` is `blood_ffi_parse_restricted` writing into a preallocated out buffer. `import` for `c_*` is capsule/fallback import into polars; `import` for `ipc_*` includes the ctypes out-buffer -> Python bytes copy plus IPC decode. Total = parse + import. The cached huf table removes the one-time-per-process ~0.44 ms inflate from every steady-state parse median; that effect is small relative to parse time and within session-to-session noise. The dense export is a separate export, so the sparse export signature/timing protocol is unchanged and these timings tables are unchanged from the prior #51 run (the final `--runs 5` rerun was used for correctness verification and produced comparable values). `test_demo.dem` (60,601,900 B):

| Path | parse median (min–max) | import median (min–max) | total median (min–max) |
|---|---:|---:|---:|
| C Data native capsule -> polars | 183.188 (182.244–190.372) | 0.524 (0.508–0.936) | 184.124 (182.770–190.885) |
| C Data pyarrow fallback -> polars | 189.917 (183.189–192.021) | 1.106 (0.811–1.928) | 190.857 (185.073–193.949) |
| IPC bytes -> polars `read_ipc_stream` | 191.929 (191.836–199.070) | 4.090 (3.235–7.795) | 195.925 (195.164–206.865) |
| IPC bytes -> pyarrow IPC reader | 191.828 (189.376–193.530) | 2.124 (2.016–2.425) | 193.952 (191.392–195.600) |

Large substitute `spirit-vs-falcons-m2-mirage.dem` (453,977,283 B):

| Path | parse median (min–max) | import median (min–max) | total median (min–max) |
|---|---:|---:|---:|
| C Data native capsule -> polars | 995.515 (992.686–1008.170) | 1.543 (1.388–2.782) | 997.644 (994.183–1010.951) |
| C Data pyarrow fallback -> polars | 997.536 (987.741–1016.198) | 3.655 (2.107–4.188) | 1001.251 (989.848–1020.385) |
| IPC bytes -> polars `read_ipc_stream` | 1051.677 (1032.469–1063.443) | 47.477 (36.260–47.830) | 1099.507 (1072.107–1106.403) |
| IPC bytes -> pyarrow IPC reader | 1039.938 (1021.683–1042.677) | 7.324 (5.390–18.146) | 1047.262 (1027.073–1060.823) |

The full 5-run both-demo script took 37.70 s wall and peaked at 972,992 KiB RSS (includes the 454 MB demo mmap, `mmap.ACCESS_COPY` without a Python bytes copy, the oracle frames, the dense-export decode/comparison, and decoded IPC/polars frames). The C Data path moves zero-copy buffer references into polars/pyarrow (import ~0.5–1.5 ms native, ~1–3.7 ms pyarrow fallback), while the IPC bytes path pays serialization + decode (~2–47 ms import depending on codec/demo/run). These are single-session host measurements, not a performance conclusion.

### Version constraints / findings

- polars 2.2.0 supports Arrow C stream natively: `pl.DataFrame(obj)` consumes `obj.__arrow_c_stream__()` with no pyarrow fallback needed. The fallback path was still measured explicitly via `pyarrow.RecordBatchReader._import_from_c_capsule(...)`, which works with pyarrow 27.0.0.
- Polars 2.x removed `Series.cat.get_categories()` (`AttributeRemovedError`); category inspection uses `df["name"].dtype.categories.to_dict()` / `.to_series()`. `pl.from_arrow` preserves dictionary value order, so the exact category mapping can be compared.
- `pl.read_ipc_stream(bytes)` accepts `bytes` directly in polars 2.2.0; pyarrow IPC reader is `pa.ipc.open_stream(...).read_all()`.

### Blood limitations encountered (all worked around in `exports.blood`)

- No compile-time file inclusion (`include_bytes!` equivalent); compressed const + cached runtime zlib inflate used as described above.
- No public address-of / slice-to-pointer API in Blood 0.0.20 (`rt_slice_ptr` is a std-private intrinsic). To point Arrow C Data buffers at Blood-owned `arrow` buffers without copying, `slice_addr` calls libc `memset(slice, len, 0)` (declared through an `extern service` with the slice as a parameter, so Blood passes `(data_ptr, len)` and `memset` receives `(data_ptr, len, 0)`) and takes the returned non-null pointer; zero length means no write. This is a spike workaround and should be replaced if/when a public slice-pointer API exists; `memset` is declared in the manifest `ffi.symbols`.
- No mutable globals: the process-wide once-state huf cache handle lives in the tiny `src/huf_cache.c` slot (`__atomic` load/CAS) and the cached bytes live in a `std.hot` shared box; the handle is intentionally process-lifetime (never dropped).
- `@export` functions cannot take/return non-flat records by value, so the C entry points take `std.ffi.Ptr<...>` out pointers; callbacks are defined with `@c_fn` and their addresses are taken with `@c_symbol`, avoiding a C shim for callbacks. Pointer fields in the emitted header are `uint8_t *`/pointer-to-pointer/`CFn` typedefs rather than `void *`/`char *` spellings; struct sizes and ABI match (`clang -fsyntax-only` and Python ctypes agree).
- Because `std.hot` holds are thread-pinned, a consumer that releases/finalizes the stream, schema, or array on a non-owning thread can have the release drop refused, leaking that stream's hot-box holds and batch buffers; the follow-up binding task should evaluate `blood_thread_enter`/`blood_thread_leave` around foreign-thread entry/exit. Cross-thread release is untested here.
- Header provider quirk: `@export` scalar out params (`mut out_len: u64`) correctly lower to `uint64_t *out_len`; passing `std.ffi.MutPtr<Record>` in an export signature generated an extra pointer level in the header, so the export takes `Ptr<...>` and writes via `std.ffi.MutPtr.from_raw` under `provide { std.Unsafe }`.
- `std.hot.box_new_shared` / C slot atomics make the huf cache safe for concurrent first-use setup, but the rest of the stream state remains thread-pinned; no cross-thread release tests were added.

### Verification

- In `spike/blood-parser/` (bare, no env vars): `blood test` -> `ok listed=0 picked=68 executed=67 passed=68 failed=0 skipped=0 refused=0 cached=1`; `blood check` -> `ok: check`; `blood lint` -> exit 0, only the two pre-existing external advice findings (`proto.Reader large_copy_struct`, `arrow.SchemaBudget unmarked_copy`); no `blood_parser` findings.
- `clang -fsyntax-only -x c spike/blood_parser.h` -> clean; `cargo build -q -p counterstrat-demoparser --release --bin spike_golden_dump` -> clean.
- Python script output: both demos passed sparse-oracle frame equality across all four paths, direct dense-export cell-for-cell comparison to `dense.bin` (`test_demo`: 579,700 rows / 10 names / grow-retry 21,160,600 B; large: 1,963,810 rows / 10 names / grow-retry 70,698,648 B), capsule keep-alive/cleanup checks, and sparse grow-retry; sparse timing tables above are unchanged.
- Caveat: Blood is pre-alpha with no back-compat before 1.0 and no published native speed numbers vs Rust; all timings are single-session local host measurements with run-to-run variance (see per-run min/max above), and this task does not make a performance or build-vs-Rust verdict.

## Task #53: benchmarks + memory vs Rust re-measured (gates 1, 2, 7)

Date: 2026-12-31. Blood `0.0.20` (`#46d1449e`), same host as #45–#51 (`nproc=16`, AMD Ryzen 7 7735HS, x86-64-v3 release builds). All numbers below are fresh single-session measurements on this machine; historical tables in `PARSE_SPEEDUP_BASELINE.md` are context only. Blood thread pool was fixed with `BLOOD_THREADS=16` to match Rust rayon's default 16-worker pool; Rust `parse_bench --restricted` used the release binary with rayon defaults.

### Files and methodology

- `src/parser/src/bin/parse_bench.rs` (dev-only, uncommitted): added `--restricted` (`wanted_player_props = ["X","Y","Z","health"]`, `wanted_events = []`, `collect_ticks = true`, `parse_ents = true`, unrestricted players — identical to #49's `restricted_inputs`). Also added env-gated `CS2_MEM=1` allocation instrumentation via a counting `GlobalAlloc` wrapper (`alloc_calls`, requested `alloc_bytes`, `peak_live_bytes`, `end_live_bytes`), used because neither DHat (valgrind) nor heaptrack is installed on this host; the wrapper counts alloc/realloc calls and live requested bytes on all threads for one restricted parse, includes `settings()`/`Parser::new` in the counted scope, and adds only the realloc growth delta to `alloc_bytes` (demo mmap and pre-existing huf table remain outside the counted parse).
- `spike/blood-parser/src/arrow_out.blood`: `EntitySparseStream` now accumulates raw per-prop column buckets (`SparseColumnSet`/`ColumnBucket`, little-endian value bytes plus one-byte validity and null count) and builds the Arrow batch via `from_parts`, enabling the parallel per-prop merge. Schema/values are unchanged (`tick:u32, steamid:u64, entity_id:i32, name:Dictionary(UInt32,Utf8), X/Y/Z:f32, health:i32`).
- `spike/blood-parser/src/entities.blood`: first-pass walker records `DemFullPacket` frame offsets; `parse_restricted_segment(shared, demo, start, end)` parses one segment from a shallow-cloned shared state (`ParserState.new_seeded`) with the segment-start full packet decoded as the seed snapshot (`seed_fullpacket_entities`), mirroring Rust's per-fullpacket MT segments. ST path is unchanged.
- `spike/blood-parser/src/mt.blood`: `parse_restricted_demo_mt` segments `[16..fp1)`, `[fp1..fp2)`, …, `[fpN..EOF)`, runs them with `scope` + `std.tasks.par_for_chunks_mut` over a mutable segment-slot array, then merges per-prop column buckets in a second `scope` + `par_for_chunks_mut` pass (8 independent buckets: tick, steamid, entity_id, name-coded/remapped, X, Y, Z, health; names dictionary union/remap is prepared from the segment dictionaries). Also adds the `bench_merge_columns` serial merge-kernel bench.
- `spike/blood-parser/src/bench.blood`: env-driven `main` entry for ST/MT/dense measurements (`SPIKE_MODE=st|mt|both|dense`, `SPIKE_DEMO`, `SPIKE_WARMUP`, `SPIKE_ITERS`, `SPIKE_HUF`); demo is mmapped via `std.sys.Fs.mmap_ro_os` before timing (matching Rust `MmapOptions`), huf file read once outside the timed loop. Timed span per iteration is `parse_restricted_demo[_mt]` (fps/read bytes → frames → decode → sparse stream) + `stream.into_batch()` (Arrow sparse sink); parse-only and batch times are printed separately.
- `spike/blood-parser/src/mt_tests.blood`: `mt: segmented restricted parse matches single-threaded dense frame` — on `test_demo.dem` checks MT ticks identical to ST, MT dense frame cell-equal to ST dense frame (`579,700` rows), and pins the MT sparse delta (`249,127 - 249,023 = +104`). Added env-gated `mt: segmented large demo matches single-threaded dense frame when SPIKE_LARGE_DEMO is set`: when `SPIKE_LARGE_DEMO` names the large demo, checks MT vs ST ticks identical, collected calls and candidate rows identical, asserts `mt_rows >= st_rows` with `delta <= players * segments` (segment-boundary dedupe bound; observed mirage delta documented as `822,638 - 822,320 = 318`), derives dense row count as `ticks × players` from ST, and asserts the MT dense frame is cell-equal to ST. Added three synthetic `merge_bucket`/`make_merge_bucket` tests (different dictionary orders; overlapping subsets with absent names and a zero-name row-bearing segment; empty segment, single segment, and plain non-remap columns) and `mt: corrupt tail segment fails cleanly` (corrupts one uncompressed packet in the tail segment; `parse_restricted_demo_mt` returns the stored actual error variant). The large path is overridable via `SPIKE_LARGE_DEMO`; when unset the test returns immediately so bare `blood test` stays fast. Passes in release; full `blood test` passes 74/74 (5 pre-existing VM-only property tests refused under `--release` as before).

Methodology (identical scope both sides, existing harness protocol): 1 warm-up + 5 timed iterations, median wall-clock; median/min/max. Rust side times `Parser::parse_demo` (first pass + second pass dense column collection) with fresh `Parser` per run. Blood side times restricted parse plus Arrow sparse batch sink; all timings are wall-clock on one host/session and carry run-to-run host variance noted in earlier tasks. Demos: `src/parser/test_demo.dem` (60,601,900 B) and the substituted large real demo `spirit-vs-falcons-m2-mirage.dem` (453,977,283 B; same #47/#51 substitution; de_ancient and NaVi nuke absent). Sparse row counts: ST 249,023 / 822,320; MT 249,127 / 822,638 (MT emits a fresh change row per player at each segment boundary because per-segment dedupe state starts empty; ticks match ST exactly: 57,970 / 196,381). MT dense-frame parity is tested cell-for-cell on both demos: `test_demo.dem` in the unconditional test, and the large mirage demo via the env-gated `SPIKE_LARGE_DEMO` test (ticks identical, player/collected/candidate counts identical, MT sparse delta bounded by `players × segments` with the observed mirage `+318` documented, and dense frame cell-equal at `ticks × players = 1,963,810` rows).

- Counting-allocator overhead: the `CS2_MEM` counting `GlobalAlloc` is compiled into the Rust timing binary and adds a relaxed atomic load + branch per alloc/dealloc even when disabled; estimated overhead is <1% (conservative against Blood, since it only slows Rust, and the Gate 1 advantage remains large).
- `ParseStats` note: MT reports `baselines_count` from the first-pass shared state (`shared.baselines.len()`) while ST reports the end-of-second-pass count; this is a stats-only field with no effect on decoded rows or columns.
- MT name-remap note: segments with zero names (rows all invalid, `valid=0`) copy their raw placeholder values bytes instead of indexing an empty name-remap map; merge tests cover this case. MT segment errors are stored per slot as the actual `DemoParserError` variant and re-raised after the parallel join (generic `MalformedMessage` is only the fallback if a segment error cannot be stored).

### Restricted-parse throughput: ST/MT × demo × language

Commands:

```sh
# Rust (from repo root)
./target/release/parse_bench src/parser/test_demo.dem 5 both --restricted
./target/release/parse_bench ~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem 5 both --restricted

# Blood (from spike/blood-parser; run twice, second time with SPIKE_DEMO=<large>)
BLOOD_THREADS=16 SPIKE_MODE=both SPIKE_WARMUP=1 SPIKE_ITERS=5 ~/.blood/bin/blood run --release blood_parser.main
```

| Demo | Mode | Rust median (min–max) | Rust MB/s | Blood parse median | Blood + Arrow sink median (min–max) | Blood MB/s | Blood/Rust throughput ratio | Blood speedup vs Rust |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| `test_demo.dem` (60.6 MB) | ST | 306 ms (294–307) | 198.05 | 197.289 ms | 200.643 ms (198.888–219.760) | 302.04 | **1.525×** | **1.525×** |
| `test_demo.dem` | MT | 89 ms (84–96) | 680.92 | 49.546 ms | 52.892 ms (50.796–56.066) | 1,145.78 | **1.683×** | **1.683×** |
| `spirit-vs-falcons-m2-mirage.dem` (454.0 MB) | ST | 1,405 ms (1,391–1,413) | 323.12 | 1,055.718 ms | 1,056.329 ms (1,045.076–1,187.881) | 429.77 | **1.330×** | **1.330×** |
| `spirit-vs-falcons-m2-mirage.dem` | MT | 353 ms (347–366) | 1,286.05 | 208.882 ms | 210.290 ms (205.702–229.381) | 2,158.82 | **1.679×** | **1.679×** |

- Rust MT/ST scaling: 3.44× (`test_demo`), 3.98× (large). Blood MT/ST scaling: 3.79× (`test_demo`), 5.02× (large). Blood MT per-prop parallel merge replaces the serial column concat that was the Amdahl ceiling in `PARSE_SPEEDUP_BASELINE.md` (`combine_dfs` fix mirrored); Blood's `bench_merge_columns` kernel (serial merge of one parse-equivalent 8-column/249,023-row fixture across 17 segments) is 737 µs median (see kernel table).
- Blood parse-only medians exclude the Arrow batch finish: 197.289 ms / 1,055.718 ms ST and 49.546 ms / 208.882 ms MT (`test_demo` / large).
- No Blood-specific tuning has been applied; both scripts measure the spike's existing restricted decode path plus the new segmented MT path.

### Memory profile (same restricted parse; `blood profile --heap-live --alloc`; Rust `CS2_MEM=1`)

Commands:

```sh
# Rust (from repo root)
CS2_MEM=1 ./target/release/parse_bench src/parser/test_demo.dem 1 both --restricted
CS2_MEM=1 ./target/release/parse_bench ~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem 1 both --restricted

# Blood (from spike/blood-parser; one parse per profile run, exact JSON values from --json)
SPIKE_MODE=st SPIKE_WARMUP=0 SPIKE_ITERS=1 ~/.blood/bin/blood --json profile blood_parser.main \
  --release --alloc --heap-live --no-checksum --runs 1 --warmup 0 --save task53-mem-st-test-demo
BLOOD_THREADS=16 SPIKE_MODE=mt SPIKE_WARMUP=0 SPIKE_ITERS=1 ~/.blood/bin/blood --json profile blood_parser.main \
  --release --alloc --heap-live --no-checksum --runs 1 --warmup 0 --save task53-mem-mt-test-demo
# same with SPIKE_DEMO=<large> and tags task53-mem-st-large / task53-mem-mt-large
```

| Demo | Mode | Rust peak live heap | Blood peak live heap | Blood/Rust peak | Rust alloc calls † | Blood heap allocs † | Rust alloc bytes † | Blood alloc bytes † | Blood buffer copies † |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `test_demo.dem` | ST | 64.49 MiB (67,623,483 B) | **12.57 MiB** (13,183,054 B) | **0.195×** | 481,075 | 6,794 | 134.6 MiB | 25.4 MiB | 475 |
| `test_demo.dem` | MT | 68.82 MiB (72,159,266 B) | **41.19 MiB** (43,191,019 B) | **0.599×** | 491,704 | 20,286 | 182.5 MiB | 76.5 MiB | 6,624 |
| `spirit-vs-falcons-m2-mirage.dem` | ST | 124.27 MiB (130,302,383 B) | **44.12 MiB** (46,267,487 B) | **0.355×** | 889,398 | 6,943 | 834.2 MiB | 89.0 MiB | 402 |
| `spirit-vs-falcons-m2-mirage.dem` | MT | 203.84 MiB (213,741,895 B) | **81.31 MiB** (85,261,579 B) | **0.399×** | 926,958 | 50,749 | 1,100.2 MiB | 231.0 MiB | 19,511 |

† Alloc calls / alloc bytes columns are directional context only: Rust uses the counting `GlobalAlloc` wrapper in `parse_bench` (`CS2_MEM=1`) while Blood uses `blood profile --json`, so the two allocator measurement systems are not identical. Peak live heap (and the Blood/Rust peak ratio) is the Gate 2 comparison.

- Rust `CS2_MEM=1` counts Rust global-allocator alloc/realloc calls and peak live requested bytes during one restricted parse; the counted scope starts after mmap and huf-table setup and includes `settings()` + `Parser::new` + `parse_demo`. Realloc adds only the growth delta (`new_size - old_size`, nothing on shrink) to `alloc_bytes`; alloc calls still count each realloc event. Blood profile counts the whole entry run (demo mmap is not heap; huf file read is ~0.26 MiB is included; numbers are exact values from `blood profile --json`). Peak heap is dominated by output/working columns in both cases.
- Decode-loop budget: `decode_fields_budgeted` at `spike/blood-parser/src/entities.blood:320` remains annotated `@budget(max_heap_allocs: 0)`; it executes inside every restricted ST and MT e2e parse and the full `blood test --release` suite (including the `test_demo` dense parity test) passes with no budget trap, and no runtime allocation site in the profile is inside `decode_fields_budgeted`/`parse_paths_bounded`. The existing synthetic steady-state test also shows 0 heap allocs/0 buffer copies over 20,000 decode iterations. Hot-loop allocation count is therefore 0 for the Blood decode kernel; Rust's `CS2_MEM` reports total parse allocation calls (the Rust allocator wrapper does not attribute calls to individual loop bodies without shipping-parser instrumentation).
- Blood peak heap is lower than Rust in every mode/demo; the largest relative gap is `test_demo` ST (12.6 vs 64.5 MiB), the smallest is `test_demo` MT (41.2 vs 68.8 MiB, from per-segment state clones and materialized segment buckets).

### Kernel timings (fresh `blood bench`, release -O3)

`blood bench --save task53-kernels-final` (`.blood/bench/task53-kernels-final.jsonl`):

| Benchmark | median ns/iter | p95 ns/iter | MB/s | notes |
|---|---:|---:|---:|---|
| `bench_bitreader` | 34,653 | 35,545 | 1,891.2 | all-bench run; solo re-check `blood bench -k bench_bitreader --save task53-bitreader-recheck` gave 13,558 ns / 4,833.8 MB/s (host load noise) |
| `bench_varint` | 258,317 | 260,345 | 507.4 | 64 KiB varint fixture |
| `bench_merge_columns` | 737,392 | 781,742 | 13,846.0 | new; 17 segments × 249,023 rows × 41 B/row, 8 per-prop buckets serial merge kernel |
| `bench_dense_fill` | 11,928,667 | 12,105,717 | 1,798.1 | synthetic canonical-shape dense forward-fill |
| `bench_ipc_encode` (`.None`) | 632,743 | 799,342 | 14,170.7 | synthetic canonical-shape batch |
| `bench_ipc_encode_lz4` | 6,553,835 | 6,657,550 | 293.4 | |
| `bench_ipc_encode_zstd` | 13,623,174 | 14,555,845 | 56.31 | |
| `bench_json_sparse` | 41,411,986 | 41,975,122 | 783.1 | |
| `bench_json_dense` | 88,133,851 | 89,361,813 | 857.7 | |

- Saved baseline tags: `.blood/profile/task53-mem-{st,mt}-{test-demo,large}.jsonl` (memory/e2e profile baselines for later `blood profile --compare`), `.blood/bench/task53-kernels-final.jsonl` (kernel baselines), `.blood/bench/task53-bitreader-recheck.jsonl`.

### Gate 1 — restricted-parse ST ≥ 85% of Rust re-measured; ≥ parity after tuning

| Evidence row | Rust | Blood | Blood/Rust | Threshold | Verdict |
|---|---:|---:|---:|---:|---|
| ST throughput, `test_demo` (parse+sink vs Rust parse) | 198.05 MB/s (306 ms) | 302.04 MB/s (200.643 ms) | **152.5%** | ≥85% pre-tuning; ≥100% parity | **PASS — parity exceeded (full go)** |
| ST throughput, large mirage | 323.12 MB/s (1,405 ms) | 429.77 MB/s (1,056.329 ms) | **133.0%** | ≥85% pre-tuning; ≥100% parity | **PASS — parity exceeded (full go)** |
| ST combined sparse+sink+dense vs Rust dense, `test_demo` | 198.05 MB/s (306 ms) | 279.58 MB/s (216.759 ms = 200.643 sparse+sink + 16.116 dense) | **141.2%** (1.41×) | ≥85% pre-tuning; ≥100% parity | **PASS — parity exceeded (full go)** |
| ST combined sparse+sink+dense vs Rust dense, large mirage | 323.12 MB/s (1,405 ms) | 404.56 MB/s (1,122.164 ms = 1,056.329 sparse+sink + 65.835 dense) | **125.2%** (1.25×) | ≥85% pre-tuning; ≥100% parity | **PASS — parity exceeded (full go)** |
| MT throughput, `test_demo` (context) | 680.92 MB/s (89 ms) | 1,145.78 MB/s (52.892 ms) | 168.3% | — | — |
| MT throughput, large mirage (context) | 1,286.05 MB/s (353 ms) | 2,158.82 MB/s (210.290 ms) | 167.9% | — | — |

- **Output-shape caveat:** Rust's timed span materializes dense `PropColumn` columns (579,700 rows on `test_demo`; 1,963,810 on the large demo), while Blood's timed span materializes the sparse Arrow sink (249,023 / 822,320 rows). Blood has no native dense-collection path; dense output is derived from sparse via `DenseFrame.from_sparse`, measured in Gate 7. The combined rows above add Blood's measured dense reconstruction time to its sparse+sink time for a dense-to-dense comparison; both demos still exceed parity (≈1.41× and ≈1.25×).

Gate 1 **PASS** on both demos, both before-tuning (≥85%) and parity (≥100%) criteria, with no Blood-specific tuning applied.

### Gate 2 — peak heap not worse than Rust; decode loop holds `@budget(max_heap_allocs: 0)`

| Evidence row | Rust peak heap | Blood peak heap | Blood/Rust | Verdict |
|---|---:|---:|---:|---|
| `test_demo` ST | 64.49 MiB | 12.57 MiB | 0.195× | **PASS** |
| `test_demo` MT | 68.82 MiB | 41.19 MiB | 0.599× | **PASS** |
| large mirage ST | 124.27 MiB | 44.12 MiB | 0.355× | **PASS** |
| large mirage MT | 203.84 MiB | 81.31 MiB | 0.399× | **PASS** |
| Decode loop `@budget(max_heap_allocs: 0)` under e2e (ST+MT, both demos + release suite) | — | 0 hot-loop allocs; no trap; profile alloc sites none in decode loop | — | **PASS** |

Gate 2 **PASS**: Blood peak live heap is lower than Rust in all four mode/demo rows, and the decode-loop zero heap-allocation budget holds on the e2e restricted path.

### Gate 7 — dense reconstruction from sparse within ~10–15% of native dense collection

Commands (from `spike/blood-parser`; `SPIKE_WARMUP=1 SPIKE_ITERS=5`):

```sh
SPIKE_MODE=dense SPIKE_WARMUP=1 SPIKE_ITERS=5 ~/.blood/bin/blood run --release blood_parser.main
SPIKE_MODE=dense SPIKE_WARMUP=1 SPIKE_ITERS=5 SPIKE_DEMO=<large> ~/.blood/bin/blood run --release blood_parser.main
```

| Evidence row | Blood dense reconstruction median (min–max) | Rust native dense collection median (same session) | Ratio | Threshold | Verdict |
|---|---:|---:|---:|---:|---|
| `test_demo` `DenseFrame.from_sparse` | 16.116 ms (16.041–29.114) | 306 ms (Rust ST dense parse) | **5.27%** | ≤~10–15% | **PASS** |
| large mirage `DenseFrame.from_sparse` | 65.835 ms (41.484–66.246) | 1,405 ms (Rust ST dense parse) | **4.69%** | ≤~10–15% | **PASS** |

Gate 7 **PASS** against the same Rust ST native dense-collection baseline used in #50's gate-7 input. Context: if compared against Rust's multi-threaded native collection (89 ms / 353 ms), the ratios would be 18.1% / 18.7%; the gate-7 baseline is the single-threaded dense collection as specified in #50, and Blood's dense reconstruction is single-threaded (spike has no parallel dense sink).

### Verification (final state, blood 0.0.20, bare unless noted)

- `blood check` -> `ok: check`
- `blood lint` -> exit 0; new findings caused by adding the `main` binary entry: `unwired_export` warnings for pre-existing public test-visible helpers reachable only from tests in a binary package, plus `silent_catch` warnings in the new benchmark entry and MT worker closure; no external package regressions.
- `blood test` -> `picked=74 executed=74 passed=74 failed=0 skipped=0 refused=0` (large env-gated test skipped fast when unset)
- `blood test --release` -> `picked=74 executed=69 passed=69 failed=0 skipped=0 refused=5` (the five pre-existing `std.Tape` property tests refuse release; on 0.0.29 these now pass under `--release`, see Task #55)
- `SPIKE_LARGE_DEMO=~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem blood test --release -k 'mt:'` -> `ok listed=0 picked=3 executed=3 passed=3 failed=0 skipped=0 refused=0`
- `cargo check -q -p counterstrat-demoparser --bin parse_bench --bin spike_golden_dump --bin spike_frame_dump` -> clean
- `blood profile --json` all four memory profiles `ok=True`; saved tags present under `.blood/profile/`; `blood bench --save task53-kernels-final` saved 9 kernel medians.

## Task #55: Blood toolchain bump to 0.0.29, lint cleanup, and wasm C-shim workaround

Date: 2026-12-31. Final pin is `0.0.29` (`#60aab0c7`, store vintage `#0a10e4f8`); `0.0.28` (`#de7e0ab5`, store vintage `#b6a0044a`) was an intermediate bump.

### Toolchain and lockfile

- Installed `0.0.28` then `0.0.29` with `blood toolchain install <ver>`, set `0.0.29` default (`v0.0.29`, tag commit `e81cbcb1b714fe58b5f7105029795fb684385674`, linux-x86_64 archive SHA-256 `9b79537d6096747979ea1d63d92a14aacd4a041ab8e1b4c6e8e74329ab421083`). `tools/install/install.sh` is not in this branch; the built-in installer was used.
- `spike/blood-parser/package.blood` now pins `toolchain: "0.0.29"`. `blood pkg update` refreshed `package.lock`: all four deps moved from `aca318dd3399` (`v0.0.20`) through `c3b7430d145e` (`v0.0.28`) to `e81cbcb1b714` (`refs/tags/v0.0.29`) with hashes recorded in the Environment section above.
- Release-note review covered `0.0.21`–`0.0.29`, including `blood rewrite --to 0.0.29 --from 0.0.28` preview/apply and `UPGRADE.md`. Relevant breaking changes: `arrow`'s monomorphic primitive builders were replaced by `arrow.PrimitiveBuilder<T>` in `0.0.26`; `0.0.27` raised the minimum checkout pin and changed lint defaults; `0.0.28` replaced OpenSSL with AWS-LC (unused by the spike); `0.0.29` collapsed/renamed `arrow` APIs (`StreamWriter.with_options` -> `StreamWriter.new`, `Field.new_dict` -> `Field.new(..., .Some(dict_id))`, `IpcWriteOptions.alignment` `u64` -> `IpcAlignment`, `NullBuffer.from_parts` `null_count` `u64` -> `Option<u64>`) and raised `OLDEST_CHECKOUT_PIN` to 0.0.29.

### Source fixes

- `src/dense.blood` — `DenseFrame.to_batch` uses `arrow.PrimitiveBuilder<u32|u64|i32|f32>` with `with_capacity<T>(rows)` (0.0.26) and `arrow.Field.new(..., .Some(1i64))` (0.0.29).
- `src/ipc_out.blood` — `StreamWriter.new` (rewritten by `blood rewrite`) and `IpcWriteOptions { alignment: arrow.IpcAlignment.Align8, compression }`.
- `src/arrow_out.blood` — `NullBuffer.from_parts(..., .Some(nulls))` and `Field.new(..., .Some(1i64))`.
- Lint cleanup: made test-only helpers non-public (`priv fn`), converted associated test-only `Bitreader.read_bits` and `IpcSink.rows` to package-private free helpers `read_bits` / `ipc_sink_rows`, and updated their test callers (`src/read_bits_tests.blood`, `src/sinks_tests.blood`). Making `walk_demo_bytes` and `json_write_*` private exposed the rest of the `frame.blood` / `json_out.blood` internal helper chain as test-only, so those helpers were also made `priv fn` (free `priv fn` stays package-visible to tests).
- `src/bench.blood` — replaced silent catch-all arms with named failure arms: `DemoParserError`/`arrow.Error` variants for the benchmark run and `std.os.Errno` for `ReadMap.close`.
- `src/exports_tests.blood` — added `exports: shim callback addresses are distinct and parse_stream drives them indirectly`: asserts all 8 `ExportedSymbols` shim addresses are non-zero and pairwise distinct; calls `blood_ffi_parse_stream` on `test_demo.dem` and drives the returned `ArrowArrayStream` through its `get_schema`/`get_next`/`release` function-pointer fields via `@indirect` (`ArrowStreamIndirect`) instead of the named `@c_fn` functions, checking schema (8 children), batch (249,023 rows), EOS, release field clearing, and stream state clearing. `@indirect` is listed in `package.blood` `ffi.symbols`.
- Added `spike/blood-parser/blood-lint.json` with `{"allow": ["unwired_export"]}` as a **temporary spike tradeoff**: the 28 `unwired_export` findings all come from generated `src/protos/*.pb.blood` files (byte-exact `bproto` output; no per-path suppression exists), while the handwritten spike warnings were fixed. The full rewrite is expected to move generated protos into their own library package, where `unwired_export` is skipped, so the package-global allow can be dropped. With own warnings fixed and this config, `blood lint` reports `ok: 0 lint findings` (exit 0).

### WASM C-shim workaround (upstream anomalyco/blood#3023; fix PR #3476)

- Root cause: `@c_symbol` on a `CFn` emits `external global i8` (a data symbol), while the matching `@c_fn` definition is a function symbol; `wasm-ld` rejects the mismatch. This is upstream Blood issue `#3023`, with fix PR `#3476` open and not in 0.0.28/0.0.29.
- Workaround: added `src/ffi_cb_shim.c` (listed in `package.blood` `ffi.common.c_sources`) defining `blood_ffi_cb_*` helpers that return the 8 Blood `@c_fn` callback addresses as `uint64_t` via `(uint64_t)(uintptr_t)&fn`. Replaced `ExportedSymbols`'s `@c_symbol` functions returning `CFn` with normal extern-service functions returning `u64` (`= "..."`), and `src/exports.blood` builds the `CFn` values with `std.ffi.CFn<...>.from_raw(addr)` inside `provide { std.Unsafe }` blocks. Behavior is identical. Remove the shim and restore the `@c_symbol` `CFn` extern service once upstream PR #3476 lands.
- Exact command (from `spike/blood-parser/`): `blood build --target wasm32-unknown-unknown --emit cdylib` -> `ok: built blood_parser -> blood_parser.wasm` (exit 0). Artifact: `spike/blood-parser/blood_parser.wasm` **469,753 B raw / 174,740 B gzip** (`gzip -9 -n`); no host imports; exports include `memory`, `__wasm_call_ctors`, `blood_alloc`, `blood_free`, `blood_ffi_parse_restricted`, `blood_ffi_parse_dense_ipc`, `blood_ffi_parse_stream`, and all 8 callback functions. Runtime smoke and Parquet round-trip remain #52.
- **Wasm32 Arrow C Data layout risk (for #52):** the layout constants in `src/exports.blood` (`SCHEMA_BYTES=72`, `ARRAY_BYTES=80`, `STREAM_BYTES=40`, 8-byte slots) assume LP64 pointers; only native layout assertions exist (`exports_tests.blood`). Before Gate 3 can claim "runs", #52 must verify wasm32 pointer width/ABI (including the `blood_ffi_parse_stream` `ArrowArrayStream` struct layout and 8-byte slot copies) on the wasm module. No code change was made for this note.
- History: 0.0.20 failed in LLVM lowering (`getelementptr nuw`); 0.0.28 resolved lowering but failed in `wasm-ld-18` with `symbol type mismatch` for `blood_ffi_array_release` and three siblings. The 0.0.29 link succeeds with the C shim.

### Verification (in `spike/blood-parser/`, blood 0.0.29, bare unless noted)

- `blood check` -> `ok: check` (exit 0)
- `blood test` -> `ok listed=0 picked=75 executed=75 passed=75 failed=0 skipped=0 refused=0` (exit 0)
- `blood test --release` -> `ok listed=0 picked=75 executed=75 passed=75 failed=0 skipped=0 refused=0` (exit 0; the five `std.Tape` property tests pass under `--release`)
- `blood lint` -> `ok: 0 lint findings` (exit 0); `blood-lint.json` temporarily allows the generated-proto `unwired_export` findings via a package-global allow (drop once generated protos move to their own library package, where the rule is skipped)
- `SPIKE_LARGE_DEMO=~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem blood test --release -k 'mt:'` -> `ok listed=0 picked=3 executed=3 passed=3 failed=0 skipped=0 refused=0`
- `SPIKE_LARGE_DEMO=~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/spirit-vs-falcons-m2-mirage.dem blood test --release -k 'large'` -> `ok listed=0 picked=2 executed=2 passed=2 failed=0 skipped=0 refused=0`
- Native cdylib rebuild + Python ctypes smoke on 0.0.29: `blood build blood_parser --emit cdylib -o /tmp/opencode/libblood_parser_029.so` -> `ok: built ...`; `/tmp/opencode/venv/bin/python -u spike/python_ctypes.py --runs 1 --lib /tmp/opencode/libblood_parser_029.so --demo "test_demo=$PWD/src/parser/test_demo.dem=/tmp/opencode/sparse_test_demo.bin=/tmp/opencode/dense_test_demo/dense.bin"` -> exit 0; `test_demo: 60601900 bytes demo, 249023 oracle rows, 10 categories, grow-retry needed 9090912 bytes`; sparse/dense export equality passed across all four import paths and dense cell-for-cell vs `dense.bin` (`579700 rows, 10 names`). Oracles generated with `target/release/spike_golden_dump`; venv `/tmp/opencode/venv` (polars 2.2.0, pyarrow 27.0.0).
- `blood build --target wasm32-unknown-unknown --emit cdylib` -> `ok: built blood_parser -> blood_parser.wasm` (exit 0; 469,753 B)
