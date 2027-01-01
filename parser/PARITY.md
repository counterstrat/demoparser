# Parser Parity Ledger

This is the record of intentional divergences between the Blood parser package (`parser/`) and the Rust parser, which serves as the differential oracle during the Phase 1 port. Any intentional behavior difference must be listed here with what Blood does, what Rust does, and its scope/impact.

**Lifecycle:** this ledger is migration scaffolding; it records divergences from the Rust oracle only while Rust remains the differential oracle. Remove this file at Phase 4 cutover once the Rust parser is deleted.

## Existing divergences (carried from the spike)

### 1. Corrupt-input strictness guards (corrupt inputs only; valid demos unaffected)

Blood rejects forged or corrupt inputs earlier than Rust does:

- **Stringtable `n_updates > bits_remaining` rejection** (`src/frame.blood`, `src/entities.blood`): before walking entries, the stringtable walkers fail cleanly when `n_updates > 0` and `n_updates.to_u64() > r.bits_remaining()`. Rust has no equivalent early guard, so a forged huge entry count on a tiny payload can drive ~2.1B zero-padded phantom iterations. Bounds CPU work on untrusted demos to payload-bit work.
- **`PATH_SLOTS = 16,384` path cap** (`src/entities.blood`): entity path parsing uses a fixed 16,384-slot cap and fails `MalformedMessage` beyond it. Rust starts its `paths` Vec at 8,192, grows, and errors above 100,000 with `VectorResizeFailure`. Blood's cap is lower and stricter.
- **`updated_entries > payload bytes` guard** (`src/entities.blood`): `parse_packet_ents` fails `MalformedMessage` when `updated_entries` exceeds the `entity_data` byte length (each entry consumes at least 8 entity-data bits). Rust has no such early guard.

All three trigger only on corrupt inputs; valid demos and golden fixtures are unchanged.

### 2. Non-numeric `instancebaseline` keys ignored

`src/baselines.blood`: Blood's `parse_ascii_u32` ignores non-numeric/empty `instancebaseline` entry keys, while Rust inserts them under `u32::MAX` (`key.parse::<u32>().unwrap_or(u32::MAX)`). Class lookups only use real class ids, so parity is unaffected; Blood ends `test_demo.dem` with 59 baselines vs Rust's 60 (the extra entry is the `u32::MAX` key).

### 3. `fp_pop` takes the full `u32` pop count

`src/entities.blood`: `fp_pop` takes the full `u32` pop count from `read_ubit_var_fp()` and fails `IllegalPathOp` when `n > fp.last`. Rust's `pop_special` decrements `usize` and generally fails on the following lookup. Blood never truncates a pop count.

### 4. Duplicate class ids first-match in `load_class_info_payload`

`src/entities.blood`: duplicate class ids in `CDemoClassInfo` keep the first match in Blood. Rust's loop overwrites, so the last valid match wins.

## Planned divergences (human-endorsed, landing in later Phase 1 tasks)

These divergences are planned and accepted; record their exact semantics and scope here when each lands:

- **Bot admission** (#58): admission rules for absent-steamid players/bots.
- **Dense retirement signal**: explicit retirement signaling in dense output.
- **Always-present columns**: columns emitted even when no row supplies them.
