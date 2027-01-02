//! Dev-only golden fixtures and Rust reference counts for the Blood frame-level walker
//! (spike task #47). Walks demos under the same outer-frame and net-message rules the Blood
//! port follows, writes packet/stringtable golden pairs, and emits per-command counts JSON.

#![allow(dead_code, unused_variables)]

#[path = "../first_pass/read_bits.rs"]
mod read_bits;

use counterstrat_demoparser::first_pass::parser_settings::{FirstPassParser, ParserInputs};
use counterstrat_demoparser::second_pass::parser_settings::create_huffman_lookup_table;
use read_bits::{read_varint, Bitreader};
use snap::raw::{decompress_len, Decoder};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const HEADER_ENDS_AT_BYTE: usize = 16;
const PBDEMS2_MAGIC: &[u8] = b"PBDEMS2\0";

#[derive(Default, Clone)]
struct FrameCounts {
    dem_stop: u64,
    dem_file_header: u64,
    dem_file_info: u64,
    dem_sync_tick: u64,
    dem_send_tables: u64,
    dem_class_info: u64,
    dem_string_tables: u64,
    dem_packet: u64,
    dem_signon_packet: u64,
    dem_console_cmd: u64,
    dem_custom_data: u64,
    dem_custom_data_callbacks: u64,
    dem_user_cmd: u64,
    dem_full_packet: u64,
    dem_save_game: u64,
    dem_spawn_groups: u64,
    dem_animation_data: u64,
    dem_animation_header: u64,
    dem_recovery: u64,
}

impl FrameCounts {
    fn increment(&mut self, cmd: u32) {
        match cmd {
            0 => self.dem_stop += 1,
            1 => self.dem_file_header += 1,
            2 => self.dem_file_info += 1,
            3 => self.dem_sync_tick += 1,
            4 => self.dem_send_tables += 1,
            5 => self.dem_class_info += 1,
            6 => self.dem_string_tables += 1,
            7 => self.dem_packet += 1,
            8 => self.dem_signon_packet += 1,
            9 => self.dem_console_cmd += 1,
            10 => self.dem_custom_data += 1,
            11 => self.dem_custom_data_callbacks += 1,
            12 => self.dem_user_cmd += 1,
            13 => self.dem_full_packet += 1,
            14 => self.dem_save_game += 1,
            15 => self.dem_spawn_groups += 1,
            16 => self.dem_animation_data += 1,
            17 => self.dem_animation_header += 1,
            18 => self.dem_recovery += 1,
            _ => {}
        }
    }
}

#[derive(Default, Clone)]
struct HeaderFields {
    demo_file_stamp: String,
    patch_version: i64,
    server_name: String,
    client_name: String,
    map_name: String,
    game_directory: String,
    fullpackets_version: i64,
    addons: String,
    demo_version_name: String,
    demo_version_guid: String,
    build_num: i64,
    game: String,
    server_start_tick: i64,
}

#[derive(Default, Clone)]
struct FileInfoFields {
    playback_ticks: i64,
    playback_frames: i64,
}

#[derive(Default, Clone)]
struct NetMessageCounts {
    total: u64,
    total_bytes: u64,
    create_string_table: u64,
    update_string_table: u64,
    clear_all_string_tables: u64,
    packet_entities: u64,
    game_event_list: u64,
    other: u64,
}

#[derive(Default, Clone)]
struct StringTableCounts {
    create_tables: u64,
    update_tables: u64,
    create_entries: u64,
    update_entries: u64,
    create_key_bytes: u64,
    create_value_bytes: u64,
    update_key_bytes: u64,
    update_value_bytes: u64,
    compressed_values: u64,
    compressed_value_raw_bytes: u64,
    compressed_value_decompressed_bytes: u64,
    compressed_create_string_data: u64,
    compressed_create_string_data_raw_bytes: u64,
    compressed_create_string_data_decompressed_bytes: u64,
    updates_unknown_table: u64,
    clears: u64,
}

#[derive(Default, Clone)]
struct DemoStringTablesCounts {
    tables: u64,
    items: u64,
    clientside_items: u64,
    item_str_bytes: u64,
    item_data_bytes: u64,
    clientside_str_bytes: u64,
    clientside_data_bytes: u64,
}

#[derive(Default, Clone)]
struct WalkStats {
    file_len: u64,
    header_u32_at_8: u64,
    header_u32_at_12: u64,
    end_ptr: u64,
    total_frames: u64,
    stopped_by_dem_stop: bool,
    frames: FrameCounts,
    header: HeaderFields,
    file_info: FileInfoFields,
    sendtables_data_len: u64,
    class_count: u64,
    net: NetMessageCounts,
    stringtables: StringTableCounts,
    dem_string_tables: DemoStringTablesCounts,
    fullpacket_string_table: DemoStringTablesCounts,
    fullpacket_packet_data_bytes: u64,
}

#[derive(Clone)]
struct TableMeta {
    name: String,
    user_data_fixed: bool,
    user_data_size_bits: u32,
    flags: i32,
    var_bit_counts: bool,
}

#[derive(Clone)]
struct RegEntry {
    key: String,
    value: Vec<u8>,
}

#[derive(Clone, Default)]
struct RegTable {
    name: String,
    user_data_fixed: bool,
    user_data_size_bits: u32,
    flags: i32,
    var_bit_counts: bool,
    entries: Vec<RegEntry>,
    index: std::collections::HashMap<String, usize>,
}

impl RegTable {
    fn new(name: String) -> Self {
        RegTable {
            name,
            user_data_fixed: false,
            user_data_size_bits: 0,
            flags: 0,
            var_bit_counts: false,
            entries: Vec::new(),
            index: std::collections::HashMap::new(),
        }
    }
    fn set_meta(&mut self, meta: &TableMeta) {
        self.user_data_fixed = meta.user_data_fixed;
        self.user_data_size_bits = meta.user_data_size_bits;
        self.flags = meta.flags;
        self.var_bit_counts = meta.var_bit_counts;
    }
    fn upsert(&mut self, key: String, value: Vec<u8>) {
        if let Some(&pos) = self.index.get(&key) {
            self.entries[pos].value = value;
            return;
        }
        self.index.insert(key.clone(), self.entries.len());
        self.entries.push(RegEntry { key, value });
    }
}

#[derive(Default)]
struct Registry {
    tables: Vec<RegTable>,
    proto_names: Vec<String>,
    convars: BTreeMap<String, String>,
}

impl Registry {
    fn table_index(&self, name: &str) -> Option<usize> {
        self.tables.iter().position(|t| t.name == name)
    }
    fn ensure_table(&mut self, name: String) -> usize {
        if let Some(idx) = self.table_index(&name) {
            return idx;
        }
        let idx = self.tables.len();
        self.tables.push(RegTable::new(name));
        idx
    }
}

#[derive(Clone)]
struct FixturePair {
    name: String,
    kind: String,
    frame_index: u64,
    cmd: u64,
    tick: u64,
    table_name: String,
    compressed: Vec<u8>,
    decompressed: Vec<u8>,
}

#[derive(Default)]
struct Capture {
    current_frame: u64,
    current_cmd: u64,
    current_tick: u64,
    create_data: Option<FixturePair>,
    entry_value: Option<FixturePair>,
}

impl Capture {
    fn capture_create_data(&mut self, table_name: &str, compressed: &[u8], decompressed: &[u8]) {
        if self.create_data.is_none() {
            self.create_data = Some(FixturePair {
                name: format!("stringtable_create_data_{}", table_name),
                kind: "stringtable_data".to_string(),
                frame_index: self.current_frame,
                cmd: self.current_cmd,
                tick: self.current_tick,
                table_name: table_name.to_string(),
                compressed: compressed.to_vec(),
                decompressed: decompressed.to_vec(),
            });
        }
    }
    fn capture_entry_value(&mut self, table_name: &str, compressed: &[u8], decompressed: &[u8]) {
        if self.entry_value.is_none() {
            self.entry_value = Some(FixturePair {
                name: format!("stringtable_entry_value_{}", table_name),
                kind: "stringtable_value".to_string(),
                frame_index: self.current_frame,
                cmd: self.current_cmd,
                tick: self.current_tick,
                table_name: table_name.to_string(),
                compressed: compressed.to_vec(),
                decompressed: decompressed.to_vec(),
            });
        }
    }
}

struct Pb<'a> {
    data: &'a [u8],
    pos: usize,
}

enum PbVal<'a> {
    Varint(u64),
    Fixed64(u64),
    Bytes(&'a [u8]),
    Fixed32(u32),
}

impl<'a> Pb<'a> {
    fn new(data: &'a [u8]) -> Self {
        Pb { data, pos: 0 }
    }
    fn read_varint(&mut self) -> Result<u64, String> {
        let mut result: u64 = 0;
        for i in 0..10 {
            if self.pos >= self.data.len() {
                return Err("truncated protobuf varint".to_string());
            }
            let b = self.data[self.pos];
            self.pos += 1;
            result |= ((b & 0x7f) as u64) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(result);
            }
        }
        Err("protobuf varint too long".to_string())
    }
    fn next(&mut self) -> Result<Option<(u32, PbVal<'a>)>, String> {
        if self.pos >= self.data.len() {
            return Ok(None);
        }
        let tag = self.read_varint()?;
        let field = (tag >> 3) as u32;
        let wire = tag & 7;
        let value = match wire {
            0 => PbVal::Varint(self.read_varint()?),
            1 => {
                if self.pos + 8 > self.data.len() {
                    return Err("truncated protobuf fixed64".to_string());
                }
                let mut raw = [0u8; 8];
                raw.copy_from_slice(&self.data[self.pos..self.pos + 8]);
                self.pos += 8;
                PbVal::Fixed64(u64::from_le_bytes(raw))
            }
            2 => {
                let len = self.read_varint()? as usize;
                let end = self
                    .pos
                    .checked_add(len)
                    .ok_or_else(|| "protobuf length overflow".to_string())?;
                if end > self.data.len() {
                    return Err("truncated protobuf length-delimited field".to_string());
                }
                let bytes = &self.data[self.pos..end];
                self.pos = end;
                PbVal::Bytes(bytes)
            }
            5 => {
                if self.pos + 4 > self.data.len() {
                    return Err("truncated protobuf fixed32".to_string());
                }
                let mut raw = [0u8; 4];
                raw.copy_from_slice(&self.data[self.pos..self.pos + 4]);
                self.pos += 4;
                PbVal::Fixed32(u32::from_le_bytes(raw))
            }
            _ => return Err(format!("unsupported protobuf wire type {}", wire)),
        };
        Ok(Some((field, value)))
    }
}

fn expect_bytes<'a>(val: PbVal<'a>, what: &str) -> Result<&'a [u8], String> {
    match val {
        PbVal::Bytes(b) => Ok(b),
        _ => Err(format!("{}: expected length-delimited field", what)),
    }
}

fn expect_varint(val: PbVal<'_>, what: &str) -> Result<u64, String> {
    match val {
        PbVal::Varint(v) => Ok(v),
        _ => Err(format!("{}: expected varint field", what)),
    }
}

fn bytes_to_string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn parse_file_header(bytes: &[u8], out: &mut HeaderFields) -> Result<(), String> {
    let mut pb = Pb::new(bytes);
    while let Some((field, val)) = pb.next()? {
        match field {
            1 => out.demo_file_stamp = bytes_to_string(expect_bytes(val, "demo_file_stamp")?),
            2 => out.patch_version = expect_varint(val, "patch_version")? as u32 as i32 as i64,
            3 => out.server_name = bytes_to_string(expect_bytes(val, "server_name")?),
            4 => out.client_name = bytes_to_string(expect_bytes(val, "client_name")?),
            5 => out.map_name = bytes_to_string(expect_bytes(val, "map_name")?),
            6 => out.game_directory = bytes_to_string(expect_bytes(val, "game_directory")?),
            7 => out.fullpackets_version = expect_varint(val, "fullpackets_version")? as u32 as i32 as i64,
            8 | 9 => {
                let _ = expect_varint(val, "bool")?;
            }
            10 => out.addons = bytes_to_string(expect_bytes(val, "addons")?),
            11 => out.demo_version_name = bytes_to_string(expect_bytes(val, "demo_version_name")?),
            12 => out.demo_version_guid = bytes_to_string(expect_bytes(val, "demo_version_guid")?),
            13 => out.build_num = expect_varint(val, "build_num")? as u32 as i32 as i64,
            14 => out.game = bytes_to_string(expect_bytes(val, "game")?),
            15 => out.server_start_tick = expect_varint(val, "server_start_tick")? as u32 as i32 as i64,
            _ => {}
        }
    }
    Ok(())
}

fn parse_file_info(bytes: &[u8], out: &mut FileInfoFields) -> Result<(), String> {
    let mut pb = Pb::new(bytes);
    while let Some((field, val)) = pb.next()? {
        match field {
            1 => {
                let _ = match val {
                    PbVal::Fixed32(_) => (),
                    _ => return Err("playback_time: expected fixed32".to_string()),
                };
            }
            2 => out.playback_ticks = expect_varint(val, "playback_ticks")? as u32 as i32 as i64,
            3 => out.playback_frames = expect_varint(val, "playback_frames")? as u32 as i32 as i64,
            _ => {}
        }
    }
    Ok(())
}

fn parse_sendtables(bytes: &[u8]) -> Result<u64, String> {
    let mut pb = Pb::new(bytes);
    let mut len = 0u64;
    while let Some((field, val)) = pb.next()? {
        if field == 1 {
            len += expect_bytes(val, "sendtables data")?.len() as u64;
        }
    }
    Ok(len)
}

fn parse_class_info(bytes: &[u8]) -> Result<u64, String> {
    let mut pb = Pb::new(bytes);
    let mut count = 0u64;
    while let Some((field, val)) = pb.next()? {
        if field == 1 {
            let class_bytes = expect_bytes(val, "class_t")?;
            let mut inner = Pb::new(class_bytes);
            while let Some((inner_field, inner_val)) = inner.next()? {
                match inner_field {
                    1 => {
                        let _ = expect_varint(inner_val, "class_id")?;
                    }
                    2 => {
                        let _ = expect_bytes(inner_val, "network_name")?;
                    }
                    3 => {
                        let _ = expect_bytes(inner_val, "table_name")?;
                    }
                    _ => {}
                }
            }
            count += 1;
        }
    }
    Ok(count)
}

fn parse_items_t(bytes: &[u8], out: &mut DemoStringTablesCounts, clientside: bool) -> Result<(), String> {
    let mut pb = Pb::new(bytes);
    while let Some((field, val)) = pb.next()? {
        match field {
            1 => {
                let len = expect_bytes(val, "item str")?.len() as u64;
                if clientside {
                    out.clientside_str_bytes += len;
                } else {
                    out.item_str_bytes += len;
                }
            }
            2 => {
                let len = expect_bytes(val, "item data")?.len() as u64;
                if clientside {
                    out.clientside_data_bytes += len;
                } else {
                    out.item_data_bytes += len;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn parse_table_item(bytes: &[u8]) -> Result<(String, Vec<u8>), String> {
    let mut key = String::new();
    let mut data: Vec<u8> = Vec::new();
    let mut pb = Pb::new(bytes);
    while let Some((field, val)) = pb.next()? {
        match field {
            1 => key = bytes_to_string(expect_bytes(val, "item.str")?),
            2 => data = expect_bytes(val, "item.data")?.to_vec(),
            _ => {}
        }
    }
    Ok((key, data))
}

fn parse_table_t(
    bytes: &[u8],
    out: &mut DemoStringTablesCounts,
    registry: &mut Registry,
) -> Result<(), String> {
    out.tables += 1;
    let mut name = String::new();
    let mut flags = 0i32;
    let mut items: Vec<&[u8]> = Vec::new();
    let mut pb = Pb::new(bytes);
    while let Some((field, val)) = pb.next()? {
        match field {
            1 => name = bytes_to_string(expect_bytes(val, "table_name")?),
            2 => {
                let item = expect_bytes(val, "items")?;
                parse_items_t(item, out, false)?;
                out.items += 1;
                items.push(item);
            }
            3 => {
                let item = expect_bytes(val, "items_clientside")?;
                parse_items_t(item, out, true)?;
                out.clientside_items += 1;
            }
            4 => flags = expect_varint(val, "table_flags")? as u32 as i32,
            _ => {}
        }
    }
    let existed = registry.table_index(&name).is_some();
    let tid = registry.ensure_table(name);
    if !existed {
        registry.tables[tid].flags = flags;
    }
    for item in items {
        let (key, data) = parse_table_item(item)?;
        registry.tables[tid].upsert(key, data);
    }
    Ok(())
}

fn parse_demo_string_tables(
    bytes: &[u8],
    out: &mut DemoStringTablesCounts,
    registry: &mut Registry,
) -> Result<(), String> {
    let mut pb = Pb::new(bytes);
    while let Some((field, val)) = pb.next()? {
        if field == 1 {
            parse_table_t(expect_bytes(val, "tables")?, out, registry)?;
        }
    }
    Ok(())
}

fn parse_packet_data<'a>(bytes: &'a [u8]) -> Result<&'a [u8], String> {
    let mut pb = Pb::new(bytes);
    let mut data: &'a [u8] = &[];
    while let Some((field, val)) = pb.next()? {
        if field == 3 {
            data = expect_bytes(val, "CDemoPacket.data")?;
        }
    }
    Ok(data)
}

fn parse_full_packet(
    bytes: &[u8],
    stats: &mut WalkStats,
    capture: &mut Capture,
    registry: &mut Registry,
) -> Result<(), String> {
    let mut pb = Pb::new(bytes);
    while let Some((field, val)) = pb.next()? {
        match field {
            1 => parse_demo_string_tables(
                expect_bytes(val, "CDemoFullPacket.string_table")?,
                &mut stats.fullpacket_string_table,
                registry,
            )?,
            2 => {
                let packet_bytes = expect_bytes(val, "CDemoFullPacket.packet")?;
                let data = parse_packet_data(packet_bytes)?;
                stats.fullpacket_packet_data_bytes += data.len() as u64;
            }
            _ => {}
        }
    }
    Ok(())
}

fn read_string_len(br: &mut Bitreader) -> Result<usize, String> {
    let mut len = 0usize;
    loop {
        let c = br.read_nbits(8).map_err(|e| format!("{:?}", e))?;
        if c == 0 {
            return Ok(len);
        }
        len += 1;
    }
}

fn read_string_lossy(br: &mut Bitreader) -> Result<String, String> {
    let mut out: Vec<u8> = Vec::new();
    loop {
        let c = br.read_nbits(8).map_err(|e| format!("{:?}", e))? as u8;
        if c == 0 {
            return Ok(String::from_utf8_lossy(&out).into_owned());
        }
        out.push(c);
    }
}

fn decompress_raw(src: &[u8]) -> Result<Vec<u8>, String> {
    let len = decompress_len(src).map_err(|e| format!("snappy length: {}", e))?;
    let mut out = vec![0u8; len];
    let written = Decoder::new()
        .decompress(src, &mut out)
        .map_err(|e| format!("snappy decompress: {}", e))?;
    out.truncate(written);
    Ok(out)
}

fn parse_stringtable_entries(
    data: &[u8],
    n_updates: i32,
    meta: &TableMeta,
    is_create: bool,
    stats: &mut StringTableCounts,
    capture: &mut Capture,
    table: Option<&mut RegTable>,
) -> Result<(), String> {
    let mut br = Bitreader::new(data);
    let mut keys: Vec<String> = Vec::new();
    if n_updates < 0 {
        return Ok(());
    }
    if n_updates > 0 && (n_updates as u64) > br.bits_remaining().unwrap_or(0) as u64 {
        return Err(format!(
            "stringtable n_updates {} exceeds payload bits {}",
            n_updates,
            br.bits_remaining().unwrap_or(0)
        ));
    }
    let mut table = table;
    for _ in 0..n_updates {
        let mut value_len: usize = 0;
        if !br.read_boolean().map_err(|e| format!("{:?}", e))? {
            let _ = br.read_varint().map_err(|e| format!("{:?}", e))?;
        }
        if br.read_boolean().map_err(|e| format!("{:?}", e))? {
            let mut key = String::new();
            let history = br.read_boolean().map_err(|e| format!("{:?}", e))?;
            if history {
                let position = br.read_nbits(5).map_err(|e| format!("{:?}", e))? as usize;
                let length = br.read_nbits(5).map_err(|e| format!("{:?}", e))? as usize;
                if position >= keys.len() {
                    key.push_str(&read_string_lossy(&mut br)?);
                } else {
                    let s = &keys[position];
                    if length > s.len() {
                        key.push_str(s);
                    } else {
                        key.push_str(s.get(0..length).unwrap_or(""));
                    }
                    key.push_str(&read_string_lossy(&mut br)?);
                }
            } else {
                key.push_str(&read_string_lossy(&mut br)?);
            }
            let key_len = key.len();
            if keys.len() >= 32 {
                keys.remove(0);
            }
            keys.push(key.clone());
            let mut stored_value: Vec<u8> = Vec::new();
            if br.read_boolean().map_err(|e| format!("{:?}", e))? {
                let bits: u32;
                let mut is_compressed = false;
                if meta.user_data_fixed {
                    bits = meta.user_data_size_bits;
                } else {
                    if (meta.flags & 0x1) != 0 {
                        is_compressed = br.read_boolean().map_err(|e| format!("{:?}", e))?;
                    }
                    if meta.var_bit_counts {
                        bits = br
                            .read_u_bit_var()
                            .map_err(|e| format!("{:?}", e))?
                            .wrapping_mul(8);
                    } else {
                        bits = br
                            .read_nbits(17)
                            .map_err(|e| format!("{:?}", e))?
                            .wrapping_mul(8);
                    }
                }
                let nbytes = (bits / 8) as usize;
                let value = br.read_n_bytes(nbytes).map_err(|e| format!("{:?}", e))?;
                if is_compressed {
                    let decompressed = decompress_raw(&value)?;
                    stats.compressed_values += 1;
                    stats.compressed_value_raw_bytes += value.len() as u64;
                    stats.compressed_value_decompressed_bytes += decompressed.len() as u64;
                    if capture.entry_value.is_none() {
                        capture.capture_entry_value(&meta.name, &value, &decompressed);
                    }
                    stored_value = decompressed;
                } else {
                    stored_value = value;
                }
                value_len = stored_value.len();
            }
            if let Some(t) = table.as_deref_mut() {
                t.upsert(key, stored_value);
            }
            if is_create {
                stats.create_key_bytes += key_len as u64;
                stats.create_value_bytes += value_len as u64;
            } else {
                stats.update_key_bytes += key_len as u64;
                stats.update_value_bytes += value_len as u64;
            }
        }
        if is_create {
            stats.create_entries += 1;
        } else {
            stats.update_entries += 1;
        }
    }
    Ok(())
}

struct CreateStringTable {
    name: String,
    num_entries: i32,
    user_data_fixed_size: bool,
    user_data_size: i32,
    flags: i32,
    string_data: Vec<u8>,
    data_compressed: bool,
    using_varint_bitcounts: bool,
}

fn parse_create_stringtable_msg(bytes: &[u8]) -> Result<CreateStringTable, String> {
    let mut out = CreateStringTable {
        name: String::new(),
        num_entries: 0,
        user_data_fixed_size: false,
        user_data_size: 0,
        flags: 0,
        string_data: Vec::new(),
        data_compressed: false,
        using_varint_bitcounts: false,
    };
    let mut pb = Pb::new(bytes);
    while let Some((field, val)) = pb.next()? {
        match field {
            1 => out.name = bytes_to_string(expect_bytes(val, "name")?),
            2 => out.num_entries = expect_varint(val, "num_entries")? as u32 as i32,
            3 => out.user_data_fixed_size = expect_varint(val, "user_data_fixed_size")? != 0,
            4 => out.user_data_size = expect_varint(val, "user_data_size")? as u32 as i32,
            5 => {
                let _ = expect_varint(val, "user_data_size_bits")?;
            }
            6 => out.flags = expect_varint(val, "flags")? as u32 as i32,
            7 => out.string_data = expect_bytes(val, "string_data")?.to_vec(),
            9 => out.data_compressed = expect_varint(val, "data_compressed")? != 0,
            10 => out.using_varint_bitcounts = expect_varint(val, "using_varint_bitcounts")? != 0,
            _ => {}
        }
    }
    Ok(out)
}

fn parse_create_stringtable(
    bytes: &[u8],
    stats: &mut StringTableCounts,
    tables: &mut Vec<TableMeta>,
    capture: &mut Capture,
    registry: &mut Registry,
) -> Result<(), String> {
    let msg = parse_create_stringtable_msg(bytes)?;
    stats.create_tables += 1;
    let meta = TableMeta {
        name: msg.name.clone(),
        user_data_fixed: msg.user_data_fixed_size,
        user_data_size_bits: msg.user_data_size as u32,
        flags: msg.flags,
        var_bit_counts: msg.using_varint_bitcounts,
    };
    let data: Vec<u8> = if msg.data_compressed {
        let decompressed = decompress_raw(&msg.string_data)?;
        stats.compressed_create_string_data += 1;
        stats.compressed_create_string_data_raw_bytes += msg.string_data.len() as u64;
        stats.compressed_create_string_data_decompressed_bytes += decompressed.len() as u64;
        if capture.create_data.is_none() {
            capture.capture_create_data(&msg.name, &msg.string_data, &decompressed);
        }
        decompressed
    } else {
        msg.string_data
    };
    registry.proto_names.push(msg.name.clone());
    let tid = registry.ensure_table(msg.name.clone());
    registry.tables[tid].set_meta(&meta);
    parse_stringtable_entries(
        &data,
        msg.num_entries,
        &meta,
        true,
        stats,
        capture,
        Some(&mut registry.tables[tid]),
    )?;
    tables.push(meta);
    Ok(())
}

struct UpdateStringTable {
    table_id: i32,
    num_changed_entries: i32,
    string_data: Vec<u8>,
}

fn parse_update_stringtable_msg(bytes: &[u8]) -> Result<UpdateStringTable, String> {
    let mut out = UpdateStringTable {
        table_id: 0,
        num_changed_entries: 0,
        string_data: Vec::new(),
    };
    let mut pb = Pb::new(bytes);
    while let Some((field, val)) = pb.next()? {
        match field {
            1 => out.table_id = expect_varint(val, "table_id")? as u32 as i32,
            2 => out.num_changed_entries = expect_varint(val, "num_changed_entries")? as u32 as i32,
            3 => out.string_data = expect_bytes(val, "string_data")?.to_vec(),
            _ => {}
        }
    }
    Ok(out)
}

fn parse_update_stringtable(
    bytes: &[u8],
    stats: &mut StringTableCounts,
    tables: &[TableMeta],
    capture: &mut Capture,
    registry: &mut Registry,
) -> Result<(), String> {
    let msg = parse_update_stringtable_msg(bytes)?;
    stats.update_tables += 1;
    if msg.table_id < 0 || msg.table_id as usize >= tables.len() {
        stats.updates_unknown_table += 1;
        return Ok(());
    }
    let meta = tables[msg.table_id as usize].clone();
    let name = registry
        .proto_names
        .get(msg.table_id as usize)
        .cloned()
        .unwrap_or_else(|| meta.name.clone());
    let tid = registry.ensure_table(name);
    parse_stringtable_entries(
        &msg.string_data,
        msg.num_changed_entries,
        &meta,
        false,
        stats,
        capture,
        Some(&mut registry.tables[tid]),
    )
}

fn skip_n_bytes(br: &mut Bitreader, n: usize) -> Result<(), String> {
    let remaining = br.bits_remaining().unwrap_or(0);
    let bits = n
        .checked_mul(8)
        .ok_or_else(|| "net message size overflow".to_string())?;
    if bits > remaining {
        return Err(format!(
            "net message skip past end: bytes left {}, requested {}",
            remaining / 8,
            n
        ));
    }
    if bits > u32::MAX as usize {
        return Err("net message too large for skip".to_string());
    }
    br.skip(bits as u32);
    Ok(())
}

fn parse_set_convar(bytes: &[u8], convars: &mut BTreeMap<String, String>) -> Result<(), String> {
    let mut pb = Pb::new(bytes);
    while let Some((field, val)) = pb.next()? {
        if field != 1 {
            continue;
        }
        let inner = expect_bytes(val, "setconvar.convars")?;
        let mut inner_pb = Pb::new(inner);
        while let Some((cvar_field, cvar_val)) = inner_pb.next()? {
            if cvar_field != 1 {
                continue;
            }
            let cvar_bytes = expect_bytes(cvar_val, "cvar")?;
            let mut cvar_pb = Pb::new(cvar_bytes);
            let mut name = String::new();
            let mut value = String::new();
            while let Some((kf, kv)) = cvar_pb.next()? {
                match kf {
                    1 => name = bytes_to_string(expect_bytes(kv, "cvar name")?),
                    2 => value = bytes_to_string(expect_bytes(kv, "cvar value")?),
                    _ => {}
                }
            }
            convars.insert(name, value);
        }
    }
    Ok(())
}

fn walk_packet(
    payload: &[u8],
    stats: &mut WalkStats,
    tables: &mut Vec<TableMeta>,
    capture: &mut Capture,
    registry: &mut Registry,
) -> Result<(), String> {
    let data = parse_packet_data(payload)?;
    let mut br = Bitreader::new(data);
    while br.bits_remaining().unwrap_or(0) > 8 {
        let msg_type = br.read_u_bit_var().map_err(|e| format!("{:?}", e))?;
        let size = br.read_varint().map_err(|e| format!("{:?}", e))?;
        stats.net.total += 1;
        stats.net.total_bytes += size as u64;
        if msg_type == 44 {
            let msg_bytes = br
                .read_n_bytes(size as usize)
                .map_err(|e| format!("{:?}", e))?;
            stats.net.create_string_table += 1;
            parse_create_stringtable(
                &msg_bytes,
                &mut stats.stringtables,
                tables,
                capture,
                registry,
            )?;
        } else if msg_type == 45 {
            let msg_bytes = br
                .read_n_bytes(size as usize)
                .map_err(|e| format!("{:?}", e))?;
            stats.net.update_string_table += 1;
            parse_update_stringtable(
                &msg_bytes,
                &mut stats.stringtables,
                tables,
                capture,
                registry,
            )?;
        } else if msg_type == 6 {
            let msg_bytes = br
                .read_n_bytes(size as usize)
                .map_err(|e| format!("{:?}", e))?;
            parse_set_convar(&msg_bytes, &mut registry.convars)?;
            stats.net.other += 1;
        } else {
            skip_n_bytes(&mut br, size as usize)?;
            if msg_type == 51 {
                stats.net.clear_all_string_tables += 1;
                stats.stringtables.clears += 1;
                tables.clear();
                registry.tables.clear();
                registry.proto_names.clear();
            } else if msg_type == 55 {
                stats.net.packet_entities += 1;
            } else if msg_type == 205 {
                stats.net.game_event_list += 1;
            } else {
                stats.net.other += 1;
            }
        }
    }
    Ok(())
}

fn decompress_outer(src: &[u8], buf: &mut Vec<u8>) -> Result<(), String> {
    let len = decompress_len(src).map_err(|e| format!("outer snappy length: {}", e))?;
    buf.resize(len, 0);
    let written = Decoder::new()
        .decompress(src, buf)
        .map_err(|e| format!("outer snappy decompress: {}", e))?;
    buf.truncate(written);
    Ok(())
}

fn walk_demo(
    bytes: &[u8],
    capture: Option<&mut Capture>,
    registry: &mut Registry,
) -> Result<WalkStats, String> {
    if bytes.len() < HEADER_ENDS_AT_BYTE {
        return Err("demo shorter than 16-byte outer header".to_string());
    }
    if &bytes[0..8] != PBDEMS2_MAGIC {
        return Err("not a PBDEMS2 demo".to_string());
    }
    let mut stats = WalkStats::default();
    stats.file_len = bytes.len() as u64;
    stats.header_u32_at_8 = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as u64;
    stats.header_u32_at_12 = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as u64;
    let mut ptr = HEADER_ENDS_AT_BYTE;
    let mut tables: Vec<TableMeta> = Vec::new();
    let mut decomp_buf: Vec<u8> = Vec::new();
    let mut frame_index: u64 = 0;
    let mut dummy_capture = Capture::default();
    let capture = match capture {
        Some(c) => c,
        None => &mut dummy_capture,
    };
    loop {
        if ptr + 3 > bytes.len() {
            break;
        }
        let cmd = match read_varint(bytes, &mut ptr) {
            Ok(v) => v,
            Err(read_bits::DemoParserError::OutOfBytesError) => break,
            Err(e) => return Err(format!("{:?}", e)),
        };
        let tick = match read_varint(bytes, &mut ptr) {
            Ok(v) => v,
            Err(read_bits::DemoParserError::OutOfBytesError) => break,
            Err(e) => return Err(format!("{:?}", e)),
        };
        let size = match read_varint(bytes, &mut ptr) {
            Ok(v) => v as usize,
            Err(read_bits::DemoParserError::OutOfBytesError) => break,
            Err(e) => return Err(format!("{:?}", e)),
        };
        let msg_type = cmd & !64;
        let is_compressed = (cmd & 64) == 64;
        if msg_type > 18 {
            return Err(format!("unknown demo cmd {}", msg_type));
        }
        stats.total_frames += 1;
        stats.frames.increment(msg_type);
        capture.current_frame = frame_index;
        capture.current_cmd = msg_type as u64;
        capture.current_tick = tick as u64;
        frame_index += 1;
        let payload_start = ptr;
        let payload_end = payload_start
            .checked_add(size)
            .ok_or_else(|| "frame size overflow".to_string())?;
        if payload_end > bytes.len() {
            return Err(format!(
                "frame payload past EOF at {}: size {}, file len {}",
                payload_start,
                size,
                bytes.len()
            ));
        }
        ptr = payload_end;
        if msg_type == 0 {
            stats.stopped_by_dem_stop = true;
            break;
        }
        if msg_type == 12 || msg_type == 16 {
            continue;
        }
        let raw = &bytes[payload_start..payload_end];
        let payload: &[u8] = if is_compressed {
            decompress_outer(raw, &mut decomp_buf)?;
            &decomp_buf
        } else {
            raw
        };
        match msg_type {
            1 => parse_file_header(payload, &mut stats.header)?,
            2 => parse_file_info(payload, &mut stats.file_info)?,
            4 => stats.sendtables_data_len += parse_sendtables(payload)?,
            5 => stats.class_count += parse_class_info(payload)?,
            6 => parse_demo_string_tables(payload, &mut stats.dem_string_tables, registry)?,
            7 | 8 => walk_packet(payload, &mut stats, &mut tables, capture, registry)?,
            13 => parse_full_packet(payload, &mut stats, capture, registry)?,
            _ => {}
        }
    }
    stats.end_ptr = ptr as u64;
    Ok(stats)
}

fn push_escaped(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
}

fn key(out: &mut String, name: &str) {
    out.push('"');
    push_escaped(out, name);
    out.push_str("\":");
}

fn write_str_field(out: &mut String, name: &str, value: &str, comma: bool) {
    key(out, name);
    out.push('"');
    push_escaped(out, value);
    out.push('"');
    if comma {
        out.push(',');
    }
}

fn write_u64_field(out: &mut String, name: &str, value: u64, comma: bool) {
    key(out, name);
    write!(out, "{}", value).unwrap();
    if comma {
        out.push(',');
    }
}

fn write_i64_field(out: &mut String, name: &str, value: i64, comma: bool) {
    key(out, name);
    write!(out, "{}", value).unwrap();
    if comma {
        out.push(',');
    }
}

fn write_bool_field(out: &mut String, name: &str, value: bool, comma: bool) {
    key(out, name);
    out.push_str(if value { "true" } else { "false" });
    if comma {
        out.push(',');
    }
}

fn write_frames(out: &mut String, f: &FrameCounts) {
    out.push('{');
    write_u64_field(out, "dem_stop", f.dem_stop, true);
    write_u64_field(out, "dem_file_header", f.dem_file_header, true);
    write_u64_field(out, "dem_file_info", f.dem_file_info, true);
    write_u64_field(out, "dem_sync_tick", f.dem_sync_tick, true);
    write_u64_field(out, "dem_send_tables", f.dem_send_tables, true);
    write_u64_field(out, "dem_class_info", f.dem_class_info, true);
    write_u64_field(out, "dem_string_tables", f.dem_string_tables, true);
    write_u64_field(out, "dem_packet", f.dem_packet, true);
    write_u64_field(out, "dem_signon_packet", f.dem_signon_packet, true);
    write_u64_field(out, "dem_console_cmd", f.dem_console_cmd, true);
    write_u64_field(out, "dem_custom_data", f.dem_custom_data, true);
    write_u64_field(out, "dem_custom_data_callbacks", f.dem_custom_data_callbacks, true);
    write_u64_field(out, "dem_user_cmd", f.dem_user_cmd, true);
    write_u64_field(out, "dem_full_packet", f.dem_full_packet, true);
    write_u64_field(out, "dem_save_game", f.dem_save_game, true);
    write_u64_field(out, "dem_spawn_groups", f.dem_spawn_groups, true);
    write_u64_field(out, "dem_animation_data", f.dem_animation_data, true);
    write_u64_field(out, "dem_animation_header", f.dem_animation_header, true);
    write_u64_field(out, "dem_recovery", f.dem_recovery, false);
    out.push('}');
}

fn write_header_fields(out: &mut String, h: &HeaderFields) {
    out.push('{');
    write_str_field(out, "demo_file_stamp", &h.demo_file_stamp, true);
    write_i64_field(out, "patch_version", h.patch_version, true);
    write_str_field(out, "server_name", &h.server_name, true);
    write_str_field(out, "client_name", &h.client_name, true);
    write_str_field(out, "map_name", &h.map_name, true);
    write_str_field(out, "game_directory", &h.game_directory, true);
    write_i64_field(out, "fullpackets_version", h.fullpackets_version, true);
    write_str_field(out, "addons", &h.addons, true);
    write_str_field(out, "demo_version_name", &h.demo_version_name, true);
    write_str_field(out, "demo_version_guid", &h.demo_version_guid, true);
    write_i64_field(out, "build_num", h.build_num, true);
    write_str_field(out, "game", &h.game, true);
    write_i64_field(out, "server_start_tick", h.server_start_tick, false);
    out.push('}');
}

fn write_file_info(out: &mut String, f: &FileInfoFields) {
    out.push('{');
    write_i64_field(out, "playback_ticks", f.playback_ticks, true);
    write_i64_field(out, "playback_frames", f.playback_frames, false);
    out.push('}');
}

fn write_net(out: &mut String, n: &NetMessageCounts) {
    out.push('{');
    write_u64_field(out, "total", n.total, true);
    write_u64_field(out, "total_bytes", n.total_bytes, true);
    write_u64_field(out, "create_string_table", n.create_string_table, true);
    write_u64_field(out, "update_string_table", n.update_string_table, true);
    write_u64_field(out, "clear_all_string_tables", n.clear_all_string_tables, true);
    write_u64_field(out, "packet_entities", n.packet_entities, true);
    write_u64_field(out, "game_event_list", n.game_event_list, true);
    write_u64_field(out, "other", n.other, false);
    out.push('}');
}

fn write_stringtables(out: &mut String, s: &StringTableCounts) {
    out.push('{');
    write_u64_field(out, "create_tables", s.create_tables, true);
    write_u64_field(out, "update_tables", s.update_tables, true);
    write_u64_field(out, "create_entries", s.create_entries, true);
    write_u64_field(out, "update_entries", s.update_entries, true);
    write_u64_field(out, "create_key_bytes", s.create_key_bytes, true);
    write_u64_field(out, "create_value_bytes", s.create_value_bytes, true);
    write_u64_field(out, "update_key_bytes", s.update_key_bytes, true);
    write_u64_field(out, "update_value_bytes", s.update_value_bytes, true);
    write_u64_field(out, "compressed_values", s.compressed_values, true);
    write_u64_field(out, "compressed_value_raw_bytes", s.compressed_value_raw_bytes, true);
    write_u64_field(out, "compressed_value_decompressed_bytes", s.compressed_value_decompressed_bytes, true);
    write_u64_field(out, "compressed_create_string_data", s.compressed_create_string_data, true);
    write_u64_field(out, "compressed_create_string_data_raw_bytes", s.compressed_create_string_data_raw_bytes, true);
    write_u64_field(out, "compressed_create_string_data_decompressed_bytes", s.compressed_create_string_data_decompressed_bytes, true);
    write_u64_field(out, "updates_unknown_table", s.updates_unknown_table, true);
    write_u64_field(out, "clears", s.clears, false);
    out.push('}');
}

fn write_demo_string_tables(out: &mut String, s: &DemoStringTablesCounts) {
    out.push('{');
    write_u64_field(out, "tables", s.tables, true);
    write_u64_field(out, "items", s.items, true);
    write_u64_field(out, "clientside_items", s.clientside_items, true);
    write_u64_field(out, "item_str_bytes", s.item_str_bytes, true);
    write_u64_field(out, "item_data_bytes", s.item_data_bytes, true);
    write_u64_field(out, "clientside_str_bytes", s.clientside_str_bytes, true);
    write_u64_field(out, "clientside_data_bytes", s.clientside_data_bytes, false);
    out.push('}');
}

fn write_stats(out: &mut String, s: &WalkStats) {
    out.push('{');
    write_u64_field(out, "file_len", s.file_len, true);
    write_u64_field(out, "header_u32_at_8", s.header_u32_at_8, true);
    write_u64_field(out, "header_u32_at_12", s.header_u32_at_12, true);
    write_u64_field(out, "end_ptr", s.end_ptr, true);
    write_u64_field(out, "total_frames", s.total_frames, true);
    write_bool_field(out, "stopped_by_dem_stop", s.stopped_by_dem_stop, true);
    key(out, "frames");
    write_frames(out, &s.frames);
    out.push(',');
    key(out, "header");
    write_header_fields(out, &s.header);
    out.push(',');
    key(out, "file_info");
    write_file_info(out, &s.file_info);
    out.push(',');
    write_u64_field(out, "sendtables_data_len", s.sendtables_data_len, true);
    write_u64_field(out, "class_count", s.class_count, true);
    key(out, "net");
    write_net(out, &s.net);
    out.push(',');
    key(out, "stringtables");
    write_stringtables(out, &s.stringtables);
    out.push(',');
    key(out, "dem_string_tables");
    write_demo_string_tables(out, &s.dem_string_tables);
    out.push(',');
    key(out, "fullpacket_string_table");
    write_demo_string_tables(out, &s.fullpacket_string_table);
    out.push(',');
    write_u64_field(out, "fullpacket_packet_data_bytes", s.fullpacket_packet_data_bytes, false);
    out.push('}');
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(s, "{:02x}", b).unwrap();
    }
    s
}

fn cmd_name(cmd: u32) -> &'static str {
    match cmd {
        0 => "stop",
        1 => "file_header",
        2 => "file_info",
        3 => "sync_tick",
        4 => "send_tables",
        5 => "class_info",
        6 => "string_tables",
        7 => "packet",
        8 => "signon_packet",
        9 => "console_cmd",
        10 => "custom_data",
        11 => "custom_data_callbacks",
        12 => "user_cmd",
        13 => "full_packet",
        14 => "save_game",
        15 => "spawn_groups",
        16 => "animation_data",
        17 => "animation_header",
        18 => "recovery",
        _ => "unknown",
    }
}

struct FrameMeta {
    index: u64,
    cmd: u32,
    tick: u64,
    offset: usize,
    size: usize,
    compressed: bool,
}

fn scan_frames(bytes: &[u8]) -> Result<Vec<FrameMeta>, String> {
    let mut out = Vec::new();
    let mut ptr = HEADER_ENDS_AT_BYTE;
    let mut index = 0u64;
    loop {
        if ptr + 3 > bytes.len() {
            break;
        }
        let offset = ptr;
        let cmd = match read_varint(bytes, &mut ptr) {
            Ok(v) => v,
            Err(read_bits::DemoParserError::OutOfBytesError) => break,
            Err(e) => return Err(format!("{:?}", e)),
        };
        let tick = match read_varint(bytes, &mut ptr) {
            Ok(v) => v,
            Err(read_bits::DemoParserError::OutOfBytesError) => break,
            Err(e) => return Err(format!("{:?}", e)),
        };
        let size = match read_varint(bytes, &mut ptr) {
            Ok(v) => v as usize,
            Err(read_bits::DemoParserError::OutOfBytesError) => break,
            Err(e) => return Err(format!("{:?}", e)),
        };
        let msg_type = cmd & !64;
        let compressed = (cmd & 64) == 64;
        let payload_start = ptr;
        let payload_end = payload_start
            .checked_add(size)
            .ok_or_else(|| "frame size overflow".to_string())?;
        if payload_end > bytes.len() {
            return Err("frame payload past EOF".to_string());
        }
        ptr = payload_end;
        out.push(FrameMeta {
            index,
            cmd: msg_type,
            tick: tick as u64,
            offset: payload_start,
            size,
            compressed,
        });
        index += 1;
        if msg_type == 0 {
            break;
        }
    }
    Ok(out)
}

fn select_fixtures(frames: &[FrameMeta], bytes: &[u8]) -> Vec<FixturePair> {
    let mut chosen: Vec<usize> = Vec::new();
    let mut push_unique = |idx: usize| {
        if !chosen.contains(&idx) {
            chosen.push(idx);
        }
    };
    for &cmd in &[4u32, 5, 6, 13, 16] {
        if let Some(f) = frames.iter().position(|f| f.compressed && f.cmd == cmd) {
            push_unique(f);
        }
    }
    for f in frames.iter().filter(|f| f.compressed && f.cmd == 8).take(2) {
        push_unique(f.index as usize);
    }
    let packet_indices: Vec<usize> = frames
        .iter()
        .filter(|f| f.compressed && f.cmd == 7)
        .map(|f| f.index as usize)
        .collect();
    if !packet_indices.is_empty() {
        let mut by_size = packet_indices.clone();
        by_size.sort_by_key(|&i| frames[i].size);
        let picks = [
            packet_indices[0],
            by_size[0],
            by_size[by_size.len() / 4],
            by_size[by_size.len() / 2],
            by_size[(by_size.len() * 3) / 4],
            by_size[by_size.len() - 1],
        ];
        for idx in picks {
            push_unique(idx);
        }
    }
    chosen.sort_unstable();
    let mut out = Vec::new();
    for idx in chosen {
        let f = &frames[idx];
        if !f.compressed {
            continue;
        }
        let raw = &bytes[f.offset..f.offset + f.size];
        let decompressed = match decompress_raw(raw) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("skipping fixture frame {}: {}", idx, e);
                continue;
            }
        };
        out.push(FixturePair {
            name: format!("f{:06}_dem_{}", f.index, cmd_name(f.cmd)),
            kind: "outer_packet".to_string(),
            frame_index: f.index,
            cmd: f.cmd as u64,
            tick: f.tick,
            table_name: String::new(),
            compressed: raw.to_vec(),
            decompressed,
        });
    }
    out
}

fn write_fixture_files(
    out_dir: &Path,
    header: &[u8],
    fixtures: &[FixturePair],
) -> Result<(), String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("create dir {}: {}", out_dir.display(), e))?;
    fs::write(out_dir.join("outer_header.bin"), header).map_err(|e| format!("write header: {}", e))?;

    let mut manifest = String::new();
    manifest.push_str("{\"version\":1,");
    key(&mut manifest, "outer_header_file");
    manifest.push_str("\"outer_header.bin\",");
    key(&mut manifest, "outer_header_hex");
    manifest.push('"');
    manifest.push_str(&hex(header));
    manifest.push_str("\",");
    key(&mut manifest, "fixtures");
    manifest.push('[');
    for (i, fx) in fixtures.iter().enumerate() {
        if i > 0 {
            manifest.push(',');
        }
        let comp_name = format!("{}.snappy", fx.name);
        let decomp_name = format!("{}.raw", fx.name);
        fs::write(out_dir.join(&comp_name), &fx.compressed)
            .map_err(|e| format!("write {}: {}", comp_name, e))?;
        fs::write(out_dir.join(&decomp_name), &fx.decompressed)
            .map_err(|e| format!("write {}: {}", decomp_name, e))?;
        manifest.push('{');
        write_str_field(&mut manifest, "name", &fx.name, true);
        write_str_field(&mut manifest, "kind", &fx.kind, true);
        write_u64_field(&mut manifest, "frame_index", fx.frame_index, true);
        write_u64_field(&mut manifest, "cmd", fx.cmd, true);
        write_u64_field(&mut manifest, "tick", fx.tick, true);
        write_str_field(&mut manifest, "table_name", &fx.table_name, true);
        write_str_field(&mut manifest, "compressed_file", &comp_name, true);
        write_str_field(&mut manifest, "decompressed_file", &decomp_name, true);
        write_u64_field(&mut manifest, "compressed_len", fx.compressed.len() as u64, true);
        write_u64_field(&mut manifest, "decompressed_len", fx.decompressed.len() as u64, false);
        manifest.push('}');
    }
    manifest.push_str("]}\n");
    fs::write(out_dir.join("manifest.json"), manifest)
        .map_err(|e| format!("write manifest: {}", e))?;
    Ok(())
}

fn write_counts(out_dir: &Path, test_stats: &WalkStats, large_stats: &WalkStats) -> Result<(), String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("create dir {}: {}", out_dir.display(), e))?;
    let mut out = String::new();
    out.push_str("{\"version\":1,");
    key(&mut out, "test_demo");
    write_stats(&mut out, test_stats);
    out.push(',');
    key(&mut out, "large_mirage");
    write_stats(&mut out, large_stats);
    out.push_str("}\n");
    fs::write(out_dir.join("frame_counts.json"), out)
        .map_err(|e| format!("write frame counts: {}", e))?;
    Ok(())
}

fn fnv64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn write_registry_tables(out: &mut String, registry: &Registry) {
    out.push('[');
    for (ti, table) in registry.tables.iter().enumerate() {
        if ti > 0 {
            out.push(',');
        }
        out.push('{');
        write_str_field(out, "name", &table.name, true);
        write_bool_field(out, "user_data_fixed", table.user_data_fixed, true);
        write_u64_field(out, "user_data_size_bits", table.user_data_size_bits as u64, true);
        write_i64_field(out, "flags", table.flags as i64, true);
        write_bool_field(out, "var_bit_counts", table.var_bit_counts, true);
        write_u64_field(out, "entry_count", table.entries.len() as u64, true);
        key(out, "entries");
        out.push('[');
        for (ei, entry) in table.entries.iter().enumerate() {
            if ei > 0 {
                out.push(',');
            }
            out.push('{');
            write_str_field(out, "key", &entry.key, true);
            write_u64_field(out, "len", entry.value.len() as u64, true);
            write_str_field(out, "fnv64", &format!("{:016x}", fnv64(&entry.value)), false);
            out.push('}');
        }
        out.push_str("]}");
    }
    out.push(']');
}

fn write_descriptors(
    out: &mut String,
    ge_list: &ahash::AHashMap<i32, csgoproto::csvc_msg_game_event_list::DescriptorT>,
) {
    let mut ids: Vec<i32> = ge_list.keys().cloned().collect();
    ids.sort();
    out.push('[');
    for (i, id) in ids.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let d = &ge_list[id];
        out.push('{');
        write_i64_field(out, "event_id", d.eventid() as i64, true);
        write_str_field(out, "name", d.name(), true);
        key(out, "keys");
        out.push('[');
        for (ki, k) in d.keys.iter().enumerate() {
            if ki > 0 {
                out.push(',');
            }
            out.push('{');
            write_i64_field(out, "kind", k.r#type() as i64, true);
            write_str_field(out, "name", k.name(), false);
            out.push('}');
        }
        out.push_str("]}");
    }
    out.push(']');
}

fn write_classes(out: &mut String, cls_by_id: &[counterstrat_demoparser::second_pass::other_netmessages::Class]) {
    out.push('[');
    for (i, c) in cls_by_id.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('{');
        write_u64_field(out, "id", i as u64, true);
        write_str_field(out, "name", &c.name, false);
        out.push('}');
    }
    out.push(']');
}

fn write_string_map_sorted(out: &mut String, map: &ahash::AHashMap<String, String>) {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    out.push('{');
    for (i, k) in keys.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_str_field(out, k, map.get(*k).map(|s| s.as_str()).unwrap_or(""), false);
    }
    out.push('}');
}

fn write_registry_convars(out: &mut String, convars: &BTreeMap<String, String>) {
    out.push('[');
    for (i, (k, v)) in convars.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('{');
        write_str_field(out, "name", k, true);
        write_str_field(out, "value", v, false);
        out.push('}');
    }
    out.push(']');
}

fn first_pass_json(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("read demo {}: {}", path.display(), e))?;
    let huf = create_huffman_lookup_table();
    let inputs = ParserInputs {
        real_name_to_og_name: ahash::AHashMap::default(),
        wanted_players: vec![],
        wanted_player_props: vec![],
        wanted_other_props: vec![],
        wanted_prop_states: ahash::AHashMap::default(),
        wanted_ticks: vec![],
        wanted_events: vec![],
        collect_ticks: false,
        parse_voice: false,
        parse_ents: false,
        parse_projectiles: false,
        parse_grenades: false,
        parse_weapons: false,
        vector_props_as_lists: false,
        grenade_classes: None,
        only_convars: false,
        huffman_lookup_table: &huf,
        order_by_steamid: false,
        list_props: false,
        fallback_bytes: None,
    };
    let shared = FirstPassParser::new(&inputs)
        .parse_demo(&bytes, false)
        .map_err(|e| format!("first pass failed: {:?}", e))?;
    let mut registry = Registry::default();
    let _ = walk_demo(&bytes, None, &mut registry)?;

    let mut out = String::new();
    out.push('{');
    write_u64_field(&mut out, "file_len", bytes.len() as u64, true);
    write_u64_field(&mut out, "fullpacket_offsets_len", shared.fullpacket_offsets.len() as u64, true);
    write_u64_field(&mut out, "fullpacket_ticks_len", shared.fullpacket_ticks.len() as u64, true);
    key(&mut out, "fullpacket_ticks");
    out.push('[');
    for (i, tick) in shared.fullpacket_ticks.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write!(out, "{}", tick).unwrap();
    }
    out.push(']');
    out.push(',');
    write_u64_field(&mut out, "string_tables_len", shared.string_tables.len() as u64, true);
    write_u64_field(&mut out, "baselines_len", shared.baselines.len() as u64, true);
    write_u64_field(&mut out, "stringtable_players_len", shared.stringtable_players.len() as u64, true);
    write_u64_field(&mut out, "cls_by_id_len", shared.cls_by_id.len() as u64, true);
    write_u64_field(&mut out, "ge_list_len", shared.ge_list.len() as u64, true);
    write_str_field(&mut out, "header_map_name", shared.header.get("map_name").map(|s| s.as_str()).unwrap_or(""), true);
    write_str_field(&mut out, "header_server_name", shared.header.get("server_name").map(|s| s.as_str()).unwrap_or(""), true);
    write_u64_field(&mut out, "header_fields", shared.header.len() as u64, true);
    write_u64_field(&mut out, "added_temp_props_len", shared.added_temp_props.len() as u64, true);
    write_u64_field(&mut out, "registry_tables_len", registry.tables.len() as u64, true);
    key(&mut out, "header");
    write_string_map_sorted(&mut out, &shared.header);
    out.push(',');
    key(&mut out, "descriptors");
    write_descriptors(&mut out, &shared.ge_list);
    out.push(',');
    key(&mut out, "classes");
    write_classes(&mut out, &shared.cls_by_id[..]);
    out.push(',');
    key(&mut out, "string_tables");
    write_registry_tables(&mut out, &registry);
    out.push(',');
    key(&mut out, "convars");
    write_registry_convars(&mut out, &registry.convars);
    out.push(',');
    key(&mut out, "baselines");
    let mut base_keys: Vec<u32> = shared.baselines.keys().cloned().collect();
    base_keys.sort();
    out.push('[');
    for (i, k) in base_keys.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let value = &shared.baselines[k];
        out.push('{');
        write_u64_field(&mut out, "class_id", *k as u64, true);
        write_u64_field(&mut out, "len", value.len() as u64, true);
        write_str_field(&mut out, "fnv64", &format!("{:016x}", fnv64(value)), false);
        out.push('}');
    }
    out.push(']');
    out.push(',');
    key(&mut out, "stringtable_players");
    let mut player_ids: Vec<i32> = shared.stringtable_players.keys().cloned().collect();
    player_ids.sort();
    out.push('[');
    for (i, uid) in player_ids.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let p = &shared.stringtable_players[uid];
        out.push('{');
        write_i64_field(&mut out, "userid", p.userid as i64, true);
        write_u64_field(&mut out, "steamid", p.steamid, true);
        write_str_field(&mut out, "name", &p.name, true);
        write_bool_field(&mut out, "is_hltv", p.is_hltv, false);
        out.push('}');
    }
    out.push(']');
    out.push('}');
    Ok(out)
}

fn decorate_first_pass(json: &str, stats: &WalkStats) -> String {
    let body = json.strip_suffix('}').unwrap_or(json);
    let skipped = stats.frames.dem_packet + stats.frames.dem_animation_data;
    format!(
        "{},\"skipped_dem_packet_frames\":{},\"skipped_dem_animation_data_frames\":{},\"dispatched_frames\":{}}}",
        body,
        stats.frames.dem_packet,
        stats.frames.dem_animation_data,
        stats.total_frames - skipped
    )
}

fn write_first_pass_context(
    out_dir: &Path,
    test_path: &Path,
    large_path: &Path,
    test_stats: &WalkStats,
    large_stats: &WalkStats,
) -> Result<(), String> {
    let test_json = first_pass_json(test_path)?;
    let large_json = first_pass_json(large_path)?;
    let mut out = String::new();
    out.push_str("{\"version\":1,");
    key(&mut out, "test_demo");
    out.push_str(&decorate_first_pass(&test_json, test_stats));
    out.push(',');
    key(&mut out, "large_mirage");
    out.push_str(&decorate_first_pass(&large_json, large_stats));
    out.push_str("}\n");
    fs::write(out_dir.join("rust_default_first_pass.json"), out)
        .map_err(|e| format!("write first pass context: {}", e))?;
    Ok(())
}

fn usage() -> String {
    "usage:\n  spike_frame_dump golden <test_demo> <large_demo> <out_dir>\n  spike_frame_dump walk <demo_path>\n  spike_frame_dump first-pass <demo_path>\n".to_string()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("{}", usage());
        std::process::exit(2);
    }
    let result: Result<(), String> = match args[0].as_str() {
        "golden" => {
            if args.len() != 4 {
                Err(usage())
            } else {
                (|| -> Result<(), String> {
                    let test_path = PathBuf::from(&args[1]);
                    let large_path = PathBuf::from(&args[2]);
                    let out_dir = PathBuf::from(&args[3]);
                    let test_bytes = fs::read(&test_path).map_err(|e| format!("read test demo: {}", e))?;
                    let large_bytes = fs::read(&large_path).map_err(|e| format!("read large demo: {}", e))?;
                    let mut capture = Capture::default();
                    let mut test_registry = Registry::default();
                    let mut large_registry = Registry::default();
                    let test_stats = walk_demo(&test_bytes, Some(&mut capture), &mut test_registry)?;
                    let large_stats = walk_demo(&large_bytes, None, &mut large_registry)?;
                    let frames = scan_frames(&test_bytes)?;
                    let mut fixtures = select_fixtures(&frames, &test_bytes);
                    if let Some(fx) = capture.create_data {
                        fixtures.push(fx);
                    }
                    if let Some(fx) = capture.entry_value {
                        fixtures.push(fx);
                    }
                    write_fixture_files(&out_dir, &test_bytes[..HEADER_ENDS_AT_BYTE], &fixtures)?;
                    write_counts(&out_dir, &test_stats, &large_stats)?;
                    write_first_pass_context(&out_dir, &test_path, &large_path, &test_stats, &large_stats)?;
                    eprintln!(
                        "wrote {} fixtures and frame_counts.json to {}",
                        fixtures.len(),
                        out_dir.display()
                    );
                    eprintln!("test_demo: {} frames, end_ptr {}", test_stats.total_frames, test_stats.end_ptr);
                    eprintln!("large_mirage: {} frames, end_ptr {}", large_stats.total_frames, large_stats.end_ptr);
                    Ok(())
                })()
            }
        }
        "walk" => {
            if args.len() != 2 {
                Err(usage())
            } else {
                (|| -> Result<(), String> {
                    let bytes = fs::read(&args[1]).map_err(|e| format!("read demo: {}", e))?;
                    let mut registry = Registry::default();
                    let stats = walk_demo(&bytes, None, &mut registry)?;
                    let mut out = String::new();
                    write_stats(&mut out, &stats);
                    println!("{}", out);
                    Ok(())
                })()
            }
        }
        "first-pass" => {
            if args.len() != 2 {
                Err(usage())
            } else {
                first_pass_json(Path::new(&args[1])).map(|json| println!("{}", json))
            }
        }
        _ => Err(usage()),
    };
    if let Err(e) = result {
        eprintln!("error: {}", e);
        std::process::exit(1);
    }
}
