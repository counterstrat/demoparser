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
