# Parser Parity Ledger

This is the record of intentional divergences between the Blood parser package (`parser/`) and the Rust parser, which serves as the differential oracle during the Phase 1 port. Any intentional behavior difference must be listed here with what Blood does, what Rust does, and its scope/impact.

**Lifecycle:** this ledger is migration scaffolding; it records divergences from the Rust oracle only while Rust remains the differential oracle. Remove this file at Phase 4 cutover once the Rust parser is deleted.

## Existing divergences (carried from the spike)

### 1. Corrupt-input strictness guards (corrupt inputs only; valid demos unaffected)

Blood rejects forged or corrupt inputs earlier than Rust does:

- **Stringtable `n_updates > bits_remaining` rejection** (`src/frame.blood`, `src/entities.blood`): before walking entries, the stringtable walkers fail cleanly when `n_updates > 0` and `n_updates.to_u64() > r.bits_remaining()`. Rust has no equivalent early guard, so a forged huge entry count on a tiny payload can drive ~2.1B zero-padded phantom iterations. Bounds CPU work on untrusted demos to payload-bit work.
- **`PATH_SLOTS = 16,384` path cap** (`src/entities.blood`): entity path parsing uses a fixed 16,384-slot cap and fails `MalformedMessage` beyond it. Rust starts its `paths` Vec at 8,192, grows, and errors above 100,000 with `VectorResizeFailure`. Blood's cap is lower and stricter.
- **`updated_entries > payload bytes` guard** (`src/entities.blood`): `parse_packet_ents` fails `MalformedMessage` when `updated_entries` exceeds the `entity_data` byte length (each entry consumes at least 8 entity-data bits). Rust has no such early guard.
- **`parse_paths_bounded` zero-bits guard** (`src/entities.blood`): path parsing fails `MalformedMessage` if `bits_remaining() == 0` before reading the next Huffman symbol, preventing a zero-bit path loop on truncated/corrupt entity data. Rust's path loop only refills/peeks zero-padded Huffman bits.
- **`decode_name_into` 256-byte name cap** (`src/entities.blood`): entity player names longer than `NAME_BUF_CAP = 256` bytes fail `MalformedMessage` instead of growing without bound as Rust's `read_string` does.
- **`ensure_entities` 100k entity cap** (`src/entities.blood`): entity ids above 100,000 fail `EntityNotFound` instead of resizing the entity table to a demo-controlled id. Rust has a similar cap in `create_new_entity`, but Blood applies it on every `ensure_entities` path.
- **Remapped and indexed element bounds** (`src/entities.blood`, `src/sendtables.blood`): Blood's zero-allocation steady-state decode kernel stores remapped per-element prop values keyed by `(effective prop_id, FieldInfo.vec_index)` in a lazy, growable per-entity table and a lazy string-byte buffer (first indexed/string use allocates; steady-state updates reuse existing slots and capacity without heap allocations or buffer copies). Corrupt-input guards cap remapped element indices at the justified per-base limits (`m_hMyWeapons` 64; weapon/glove item attributes 32; `m_iAmmo` 32; purchase-count and sellback vectors 32 each) and collected vector element indices at `MAX_COLLECTED_VEC_LEN` (65,536), failing `MalformedMessage` when exceeded. Rust caps only collected vector element indices (dropping out-of-range elements) and inserts flattened prop-id remaps into an unbounded entity hash map. Scope: corrupt/forged element indices; real demo entities stay within the limits.

All trigger only on corrupt inputs; valid demos and golden fixtures are unchanged.

### 2. Non-numeric `instancebaseline` keys ignored

`src/baselines.blood`: Blood's `parse_ascii_u32` ignores non-numeric/empty `instancebaseline` entry keys, while Rust inserts them under `u32::MAX` (`key.parse::<u32>().unwrap_or(u32::MAX)`). Class lookups only use real class ids, so parity is unaffected; Blood ends `test_demo.dem` with 59 baselines vs Rust's 60 (the extra entry is the `u32::MAX` key).

### 3. `fp_pop` takes the full `u32` pop count

`src/entities.blood`: `fp_pop` takes the full `u32` pop count from `read_ubit_var_fp()` and fails `IllegalPathOp` when `n > fp.last`. Rust's `pop_special` decrements `usize` and generally fails on the following lookup. Blood never truncates a pop count.

### 4. Duplicate class ids first-match in `load_class_info_payload`

`src/entities.blood`: duplicate class ids in `CDemoClassInfo` keep the first match in Blood. Rust's loop overwrites, so the last valid match wins.

### 5. Quantized-float index is `u32`, not truncated to `u8`

`src/sendtables.blood`: `DecoderKind.QuantalizedFloat` carries the quantized-float table index as a `u32` and looks it up in `Serializers.qf: Vec<QuantizedFloat>`. Rust's `Decoder::QuantalizedFloatDecoder(u8)` stores the index in a `u8`, truncating `qf_map.idx as u8`; a sendtable with more than 255 quantized floats would alias to an earlier map entry (indices 0..=255) in Rust, while Blood uses the full index. `test_demo.dem` has 40 quantized floats, so no current demo output differs; only sendtables exceeding 256 quantized floats can diverge.

### 6. Eager `fields_index` validation

`src/sendtables.blood`: `Serializers.from_flattened` rejects a negative or out-of-range `serializer.fields_index` entry with `MalformedMessage` while constructing the serializer tables. Rust's `generate_serializer` skips invalid indices (`field_data.get_mut(fi)` returns `None`) and leaves a `Field::None` in the serializer, which only fails later with `IllegalPathOp`/`FieldNoDecoder` if a path reaches it. Scope: corrupt sendtables only; valid demos are unaffected.

### 7. Composite player identity for roster deduplication

`src/entities.blood`: `gather_extra_info` deduplicates/merges players by the composite identity `(steamid, identity entity)` where the identity entity is the controller entity when present, otherwise the pawn entity (`player_identity_entity`). Distinct absent-steamid bots with different controller/pawn entities therefore coexist as separate players. Rust's `should_remove` matches only on `steamid` (and skips/replaces rows by steamid alone), so bots that share steamid `0` collapse into one roster entry. Overlaps with the planned Bot admission divergence (#58); this entry records the current spike behavior.

### 8. Superset first-pass stringtable registry

`src/entities.blood`, `src/first_pass.blood`: the first-pass snapshot tracks **every** stringtable, not just `instancebaseline`/`userinfo`, with entries retained (`key` + decompressed `value`, keyed by name and updated in place by table id) across signon `DemSignonPacket`, in-match `DemPacket`, `DemStringTables` frames, and the fullpacket `string_table` field; `svc_ClearAllStringTables` clears the registry and protocol table-id list. Entry values compressed at the wire level are decompressed at parse time. Rust's first pass keeps only `instancebaseline`/`userinfo` table metadata and prunes all entries in `SharedFirstPass::into_shared` (`StringTable::without_data`), leaving update dispatch and snapshot reads to the second pass. Blood's `svc_UpdateStringTable` updates the addressed table in place; Rust pushes a new registry-shaped copy on every update. Second-pass walks decode stringtable entries for side effects only (`instancebaseline`/`userinfo`) and do not upsert or retain entries; `ParserState.new_seeded` clones seeded table metadata (names/meta, empty entries/index) instead of entries as an accepted clone-cost tradeoff, while the shared first-pass snapshot retains entries. Scope: superset snapshot data; existing queries/rows are unchanged and `test_demo.dem` parity is checked against the extended dev oracle (`rust_default_first_pass.json`), whose registry is collected by walking the same frames in `spike_frame_dump.rs`.

### 9. First-pass convar capture

`src/entities.blood`, `src/first_pass.blood`: the first pass captures `net_SetConVar` into a `name -> value` map exposed in the snapshot. Rust parses `net_SetConVar` only in the second pass (turning each entry into a `server_cvar` game event when requested); its `DemoOutput.convars` map is never populated, so the extended dev oracle derives the convar map from the same `net_SetConVar` messages during its walk. Scope: adds convar data to Blood's snapshot without changing entity/event outputs.

### 10. First-pass game-event-list breadth and fallback

`src/entities.blood`, `src/first_pass.blood`: Blood decodes `CSVCMsg_GameEventList` (event id -> descriptor plus a `SecretMap` name index) from every first-pass packet (signon and in-match) and replaces the descriptor set on each message, and applies `GAME_EVENT_LIST_FALLBACK_BYTES` when the walk yields no descriptors. Rust's first pass only reads the list from `DemSignonPacket` frames (it skips `DemPacket` on the first pass) and likewise falls back when its list is empty. On `test_demo.dem` the only list is in a signon packet, so both produce the same 277 descriptors; a demo with a later in-match list can differ. The fallback bytes are embedded zlib-compressed in `src/first_pass.blood` (same bytes, `fallbackbytes.rs` is the source); Blood always uses those embedded bytes, while Rust has a dev-only `ParserInputs.fallback_bytes` override.

### 11. Typed 15-field header with three Blood-only extras

`src/first_pass.blood`: `DemoHeader` parses and types all 15 `CDemoFileHeader` fields (including `allow_clientside_entities` and `allow_clientside_particles` as bools) and exposes `build_num`, `game`, and `server_start_tick` as Blood extras. Rust's first pass records only a 12-key string map (`demo_file_stamp`, `demo_version_guid`, `patch_version`, `server_name`, `client_name`, `map_name`, `game_directory`, `fullpackets_version`, `allow_clientside_entities`, `allow_clientside_particles`, `addons`, `demo_version_name`); those 12 string values are parity-checked against the oracle, while the three extras have no Rust first-pass oracle. Invalid UTF-8 in a header string fails `MalformedMessage` (matching prost's strict string decode).

## Planned divergences (human-endorsed, landing in later Phase 1 tasks)

These divergences are planned and accepted; record their exact semantics and scope here when each lands:

- **Bot admission** (#58): admission rules for absent-steamid players/bots.
- **Dense retirement signal**: explicit retirement signaling in dense output.
- **Always-present columns**: columns emitted even when no row supplies them.
