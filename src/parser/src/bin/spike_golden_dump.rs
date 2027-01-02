//! Dev-only golden-vector dumper for the Blood bitreader port (spike task #46).
//!
//! Runs the real `first_pass/read_bits.rs` implementation through a spread of bitreader and
//! varint inputs and writes the input -> expected-output pairs to `spike/golden/read_bits.json`.

#![allow(dead_code, unused_imports, unused_variables)]

#[path = "../first_pass/read_bits.rs"]
mod read_bits;

use counterstrat_demoparser::first_pass::parser_settings::{rm_user_friendly_names, ParserInputs};
use counterstrat_demoparser::first_pass::prop_controller::{
    NAME_ID, PLAYER_X_ID, PLAYER_Y_ID, PLAYER_Z_ID, STEAMID_ID, TICK_ID, PropInfo,
};
use counterstrat_demoparser::parse_demo::{DemoOutput, Parser, ParsingMode};
use counterstrat_demoparser::second_pass::parser_settings::{create_huffman_lookup_table, SecondPassParser};
use counterstrat_demoparser::second_pass::variants::{PropColumn, VarVec};
use read_bits::{Bitreader, DemoParserError};
use counterstrat_demoparser::first_pass::read_bits::{Bitreader as DecBitreader, DemoParserError as DecError};
use counterstrat_demoparser::second_pass::decoder::{Decoder, QfMapper, QuantalizedFloat};
use counterstrat_demoparser::second_pass::variants::Variant as DecVariant;
use ahash::AHashMap as AhashMap;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;

const EMPTY: &[u8] = &[];
const ONE_01: &[u8] = &[0x01];
const ONE_FF: &[u8] = &[0xff];
const ONE_80: &[u8] = &[0x80];
const TWO: &[u8] = &[0x5a, 0xa5];
const THREE: &[u8] = &[0x12, 0x34, 0x56];
const EIGHT: &[u8] = &[0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];
const FIFTEEN: &[u8] = &[
    0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe, 0xef, 0xcd, 0xab, 0x89, 0x67, 0x45, 0x23,
];
const LONG: &[u8] = &[
    0x00, 0xff, 0x55, 0xaa, 0x01, 0x80, 0x7f, 0xfe, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde,
    0xf0, 0x0f, 0xf0, 0x33, 0xcc, 0x96, 0x69, 0xa5, 0x5a,
];

struct BitWriter {
    bytes: Vec<u8>,
    bit_len: u32,
}

impl BitWriter {
    fn new() -> Self {
        BitWriter {
            bytes: Vec::new(),
            bit_len: 0,
        }
    }

    fn write(&mut self, value: u64, nbits: u32) {
        for i in 0..nbits {
            let bit = ((value >> i) & 1) as u8;
            let pos = self.bit_len as usize;
            let byte = pos / 8;
            if byte >= self.bytes.len() {
                self.bytes.push(0);
            }
            if bit != 0 {
                self.bytes[byte] |= 1 << (pos % 8);
            }
            self.bit_len += 1;
        }
    }

    fn write_bool(&mut self, value: bool) {
        self.write(value as u64, 1);
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write(b as u64, 8);
        }
    }

    fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

struct Step {
    op: String,
    arg: u64,
    value: u64,
    ok: bool,
    error: String,
    bytes_hex: String,
    bit_pos: u64,
    bits_remaining: u64,
    bits_left: u64,
    bits: u64,
    total_bits_left: u64,
}

struct Case {
    name: String,
    data_hex: String,
    steps: Vec<Step>,
}

struct VCall {
    value: u64,
    ok: bool,
    error: String,
    ptr: u64,
}

struct VCase {
    name: String,
    data_hex: String,
    start_ptr: u64,
    calls: Vec<VCall>,
}

struct StepOut {
    value: u64,
    ok: bool,
    error: String,
    bytes: Vec<u8>,
}

impl StepOut {
    fn ok() -> Self {
        StepOut {
            value: 0,
            ok: true,
            error: String::new(),
            bytes: Vec::new(),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(s, "{:02x}", b).unwrap();
    }
    s
}

fn err_name(e: &DemoParserError) -> String {
    match e {
        DemoParserError::OutOfBytesError => "OutOfBytesError".to_string(),
        DemoParserError::MalformedMessage => "MalformedMessage".to_string(),
        DemoParserError::FailedByteRead(_) => "FailedByteRead".to_string(),
        other => format!("{:?}", other),
    }
}

fn apply(r: &mut Bitreader, op: &str, arg: u64) -> StepOut {
    let mut out = StepOut::ok();
    match op {
        "read_nbits" => {
            out.value = r.read_nbits(arg as u32).expect("read_nbits is infallible") as u64;
        }
        "read_u_bit_var" => {
            out.value = r.read_u_bit_var().expect("read_u_bit_var is infallible") as u64;
        }
        "method_varint" => {
            out.value = r.read_varint().expect("read_varint is infallible") as u64;
        }
        "skip" => r.skip(arg as u32),
        "skip_varint" => r.skip_varint(),
        "peek" => out.value = r.peek(arg as u32),
        "consume" => r.consume(arg as u32),
        "refill" => r.refill(),
        "read_boolean" => {
            out.value = r.read_boolean().expect("read_boolean is infallible") as u64;
        }
        "read_varint32" => {
            let v = r.read_varint32().expect("read_varint32 is infallible");
            out.value = (v as u32) as u64;
        }
        "read_varint_u_64" => match r.read_varint_u_64() {
            Ok(v) => out.value = v,
            Err(e) => {
                out.ok = false;
                out.error = err_name(&e);
            }
        },
        "read_ubit_var_fp" => {
            out.value = r.read_ubit_var_fp().expect("read_ubit_var_fp is infallible") as u64;
        }
        "read_bit_coord" => match r.read_bit_coord() {
            Ok(v) => out.value = v.to_bits() as u64,
            Err(e) => {
                out.ok = false;
                out.error = err_name(&e);
            }
        },
        "read_n_bytes" => match r.read_n_bytes(arg as usize) {
            Ok(v) => {
                out.value = v.len() as u64;
                out.bytes = v;
            }
            Err(e) => {
                out.ok = false;
                out.error = err_name(&e);
            }
        },
        other => panic!("unknown op: {}", other),
    }
    out
}

fn finish_step(r: &mut Bitreader, op: &str, arg: u64, out: StepOut) -> Step {
    Step {
        op: op.to_string(),
        arg,
        value: out.value,
        ok: out.ok,
        error: out.error,
        bytes_hex: hex(&out.bytes),
        bit_pos: r.bit_pos() as u64,
        bits_remaining: r.bits_remaining().unwrap_or(0) as u64,
        bits_left: r.bits_left as u64,
        bits: r.bits,
        total_bits_left: r.total_bits_left as u64,
    }
}

fn make_case(name: &str, data: &[u8], ops: &[(&str, u64)]) -> Case {
    let mut r = Bitreader::new(data);
    let mut steps = Vec::with_capacity(ops.len());
    for &(op, arg) in ops {
        let out = apply(&mut r, op, arg);
        steps.push(finish_step(&mut r, op, arg, out));
    }
    Case {
        name: name.to_string(),
        data_hex: hex(data),
        steps,
    }
}

fn make_case_vec(name: &str, data: &[u8], ops: Vec<(&str, u64)>) -> Case {
    make_case(name, data, &ops)
}

fn make_varint_case(
    name: &str,
    data: &[u8],
    start_ptr: usize,
    calls: usize,
) -> VCase {
    let mut ptr = start_ptr;
    let mut out = Vec::with_capacity(calls);
    for _ in 0..calls {
        match read_bits::read_varint(data, &mut ptr) {
            Ok(v) => out.push(VCall {
                value: v as u64,
                ok: true,
                error: String::new(),
                ptr: ptr as u64,
            }),
            Err(e) => out.push(VCall {
                value: 0,
                ok: false,
                error: err_name(&e),
                ptr: ptr as u64,
            }),
        }
    }
    VCase {
        name: name.to_string(),
        data_hex: hex(data),
        start_ptr: start_ptr as u64,
        calls: out,
    }
}

fn leb128_u32(mut v: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
    out
}

fn leb128_u64(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
    out
}

fn write_bits_value(w: &mut BitWriter, value: u64, nbits: u32) {
    w.write(value, nbits);
}

fn build_cases() -> Vec<Case> {
    let mut cases = Vec::new();

    // read_nbits: every width 0..=64 from a fresh aligned reader.
    for width in 0..=64u64 {
        let name = format!("nbits_fresh_w{}", width);
        cases.push(make_case(
            &name,
            LONG,
            &[("read_nbits", width), ("read_nbits", 8)],
        ));
    }

    // read_nbits: every width 0..=64 at an unaligned starting position.
    for width in 0..=64u64 {
        let offset = width % 7;
        let name = format!("nbits_offset_w{}", width);
        cases.push(make_case(
            &name,
            LONG,
            &[("skip", offset), ("read_nbits", width), ("read_nbits", 8)],
        ));
    }

    // read_nbits: sequential widths 0..=64 across byte boundaries and past EOF.
    let width_seq: Vec<(&str, u64)> = (0..=64u64)
        .map(|w| ("read_nbits", w))
        .chain([("read_nbits", 32), ("read_nbits", 1)])
        .collect();
    for (label, data) in [
        ("long", LONG),
        ("eight", EIGHT),
        ("three", THREE),
        ("empty", EMPTY),
    ] {
        let name = format!("nbits_sequence_{}", label);
        cases.push(make_case(&name, data, &width_seq));
    }

    // read_nbits: unaligned mixed-width sequence at every bit offset 1..=7.
    for offset in 1..=7u64 {
        let name = format!("nbits_unaligned_sequence_{}", offset);
        let ops = vec![
            ("skip", offset),
            ("read_nbits", 1),
            ("read_nbits", 5),
            ("read_nbits", 8),
            ("read_nbits", 9),
            ("read_nbits", 13),
            ("read_nbits", 16),
            ("read_nbits", 17),
            ("read_nbits", 24),
            ("read_nbits", 25),
            ("read_nbits", 31),
            ("read_nbits", 32),
            ("read_nbits", 7),
        ];
        cases.push(make_case_vec(&name, LONG, ops));
    }

    // Truncated / past-EOF reads: zero padding and wrapping bits_left.
    for (label, data) in [
        ("empty", EMPTY),
        ("one01", ONE_01),
        ("oneff", ONE_FF),
        ("two", TWO),
        ("three", THREE),
        ("eight", EIGHT),
    ] {
        let name = format!("nbits_past_eof_{}", label);
        let ops = vec![
            ("read_nbits", 32),
            ("read_nbits", 8),
            ("read_nbits", 1),
            ("read_nbits", 31),
            ("read_nbits", 32),
        ];
        cases.push(make_case_vec(&name, data, ops));
    }

    for (label, data) in [
        ("two", TWO),
        ("three", THREE),
        ("eight", EIGHT),
        ("fifteen", FIFTEEN),
    ] {
        let total = (data.len() * 8) as u64;
        for k in [0u64, 1, 3, 7, 8, 9, 15, 16, 17] {
            if k > total {
                continue;
            }
            let name = format!("nbits_near_eof_{}_k{}", label, k);
            let ops = vec![
                ("skip", total - k),
                ("read_nbits", 1),
                ("read_nbits", 7),
                ("read_nbits", 8),
                ("read_nbits", 8),
            ];
            cases.push(make_case_vec(&name, data, ops));
        }
    }

    // skip edge cases.
    cases.push(make_case(
        "skip_edges_long",
        LONG,
        &[
            ("skip", 0),
            ("skip", 1),
            ("skip", 0),
            ("skip", 7),
            ("skip", 8),
            ("skip", 3),
            ("skip", 17),
            ("skip", 31),
            ("skip", 32),
            ("skip", 1),
        ],
    ));
    cases.push(make_case(
        "skip_exact_eof_eight",
        EIGHT,
        &[
            ("skip", 63),
            ("skip", 1),
            ("skip", 0),
            ("skip", 1),
            ("skip", 8),
        ],
    ));
    cases.push(make_case(
        "skip_past_eof_two",
        TWO,
        &[
            ("skip", 100),
            ("read_nbits", 8),
            ("skip", 5),
            ("read_nbits", 16),
            ("skip", 7),
            ("skip", 0),
        ],
    ));
    cases.push(make_case(
        "skip_after_read_eight",
        EIGHT,
        &[
            ("read_nbits", 8),
            ("skip", 100),
            ("read_nbits", 32),
            ("skip", 1),
        ],
    ));
    cases.push(make_case(
        "skip_on_empty",
        EMPTY,
        &[
            ("skip", 0),
            ("read_nbits", 8),
            ("skip", 1),
            ("skip", 100),
            ("read_nbits", 8),
            ("skip", 1),
        ],
    ));

    // consume / peek / refill edge cases.
    cases.push(make_case(
        "peek_consume_fresh_long",
        LONG,
        &[
            ("peek", 8),
            ("peek", 0),
            ("refill", 0),
            ("peek", 1),
            ("peek", 8),
            ("peek", 32),
            ("peek", 0),
            ("consume", 0),
            ("consume", 5),
            ("peek", 3),
            ("peek", 32),
            ("consume", 59),
            ("peek", 1),
            ("refill", 0),
            ("peek", 8),
            ("consume", 40),
            ("peek", 24),
            ("refill", 0),
        ],
    ));
    cases.push(make_case(
        "peek_consume_unaligned",
        LONG,
        &[
            ("skip", 3),
            ("refill", 0),
            ("peek", 32),
            ("consume", 7),
            ("peek", 9),
            ("refill", 0),
            ("peek", 16),
            ("consume", 1),
            ("peek", 0),
        ],
    ));
    cases.push(make_case(
        "consume_without_refill",
        LONG,
        &[
            ("consume", 3),
            ("peek", 8),
            ("consume", 5),
            ("peek", 1),
            ("refill", 0),
            ("peek", 8),
        ],
    ));
    cases.push(make_case(
        "consume_unchecked_past_eof",
        TWO,
        &[
            ("read_nbits", 16),
            ("consume", 1),
            ("peek", 1),
            ("consume", 5),
            ("refill", 0),
            ("peek", 8),
            ("consume", 3),
            ("refill", 0),
        ],
    ));
    cases.push(make_case(
        "peek_consume_64_long",
        LONG,
        &[
            ("refill", 0),
            ("peek", 64),
            ("consume", 64),
            ("peek", 8),
            ("refill", 0),
            ("read_nbits", 8),
        ],
    ));
    cases.push(make_case(
        "read_nbits_zero_sequence",
        LONG,
        &[
            ("read_nbits", 0),
            ("peek", 8),
            ("read_nbits", 0),
            ("refill", 0),
            ("read_nbits", 0),
            ("read_nbits", 8),
            ("read_nbits", 0),
        ],
    ));

    // skip_varint cases.
    let varint_byte_patterns: &[(&str, &[u8])] = &[
        ("zero", &[0x00]),
        ("one", &[0x01]),
        ("max1", &[0x7f]),
        ("two", &[0x80, 0x01]),
        ("two_zero", &[0x80, 0x00]),
        ("three", &[0x80, 0x80, 0x01]),
        ("four", &[0x80, 0x80, 0x80, 0x01]),
        ("five", &[0x80, 0x80, 0x80, 0x80, 0x01]),
        ("five_cont", &[0xff, 0xff, 0xff, 0xff, 0xff]),
        ("long_stop", &[0xff, 0x81, 0x82, 0x83, 0x84, 0x85, 0x01]),
    ];
    for (label, data) in varint_byte_patterns {
        for offset in [0u64, 3, 7] {
            let name = format!("skip_varint_{}_off{}", label, offset);
            let ops = vec![
                ("skip", offset),
                ("skip_varint", 0),
                ("peek", 8),
                ("read_nbits", 8),
                ("skip_varint", 0),
                ("read_nbits", 8),
            ];
            cases.push(make_case_vec(&name, data, ops));
        }
    }
    for (label, data) in [
        ("empty", EMPTY),
        ("one7f", &[0x7f][..]),
        ("one80", ONE_80),
        ("two80", &[0x80, 0x80][..]),
        ("three80", &[0x80, 0x80, 0x80][..]),
    ] {
        let name = format!("skip_varint_eof_{}", label);
        let ops = vec![
            ("skip", 0),
            ("skip_varint", 0),
            ("peek", 8),
            ("read_nbits", 8),
            ("skip_varint", 0),
        ];
        cases.push(make_case_vec(&name, data, ops));
    }

    // read_u_bit_var: all branch prefixes, unaligned offsets, payload patterns.
    for prefix in [0u64, 1, 15, 16, 17, 31, 32, 33, 47, 48, 49, 63] {
        let extra: u32 = match prefix & 0b110000 {
            0b010000 => 4,
            0b100000 => 8,
            0b110000 => 28,
            _ => 0,
        };
        let payload: u64 = 0xa5c3_f00f_1234_5678u64 ^ prefix.wrapping_mul(0x1111_1111);
        let masked = if extra == 0 {
            0
        } else {
            payload & ((1u64 << extra) - 1)
        };
        for offset in [0u32, 3, 7] {
            let mut w = BitWriter::new();
            if offset > 0 {
                w.write(0b1010101, offset);
            }
            w.write(prefix, 6);
            if extra > 0 {
                w.write(masked, extra);
            }
            w.write(0x5a, 16);
            let data = w.finish();
            let name = format!("ubit_var_p{}_off{}", prefix, offset);
            cases.push(make_case_vec(
                &name,
                &data,
                vec![
                    ("skip", offset as u64),
                    ("read_u_bit_var", 0),
                    ("peek", 8),
                ],
            ));
        }
    }
    {
        let mut ops = Vec::new();
        for i in 0..12u64 {
            if i % 3 == 1 {
                ops.push(("skip", 2));
            }
            ops.push(("read_u_bit_var", 0));
        }
        cases.push(make_case_vec("ubit_var_long_stream", LONG, ops));
    }

    // method read_varint: 1..=5 byte varints, quirk cases, unaligned, truncated.
    let varint_vectors: &[(&str, &[u8])] = &[
        ("v1_00", &[0x00]),
        ("v1_01", &[0x01]),
        ("v1_7f", &[0x7f]),
        ("v2_80_01", &[0x80, 0x01]),
        ("v2_ff_01", &[0xff, 0x01]),
        ("v2_80_7f", &[0x80, 0x7f]),
        ("v3_80_80_01", &[0x80, 0x80, 0x01]),
        ("v3_ff_ff_7f", &[0xff, 0xff, 0x7f]),
        ("v4_80x3_01", &[0x80, 0x80, 0x80, 0x01]),
        ("v4_ffx3_7f", &[0xff, 0xff, 0xff, 0x7f]),
        ("v5_80x4_01", &[0x80, 0x80, 0x80, 0x80, 0x01]),
        ("v5_ffx4_0f", &[0xff, 0xff, 0xff, 0xff, 0x0f]),
        ("v5_cont", &[0xff, 0xff, 0xff, 0xff, 0xff]),
        ("v6_extra_01", &[0xff, 0xff, 0xff, 0xff, 0xff, 0x01]),
        ("v6_extra_7f", &[0x80, 0x80, 0x80, 0x80, 0x80, 0x7f]),
        ("v3_81_82_83", &[0x81, 0x82, 0x83]),
    ];
    for (label, bytes) in varint_vectors {
        for offset in [0u32, 3, 7] {
            let mut w = BitWriter::new();
            if offset > 0 {
                w.write(0b1010101, offset);
            }
            w.write_bytes(bytes);
            w.write(0x5a, 8);
            let data = w.finish();
            let name = format!("method_varint_{}_off{}", label, offset);
            cases.push(make_case_vec(
                &name,
                &data,
                vec![
                    ("skip", offset as u64),
                    ("method_varint", 0),
                    ("method_varint", 0),
                    ("peek", 8),
                ],
            ));
        }
    }
    for (label, data) in [
        ("empty", EMPTY),
        ("one80", ONE_80),
        ("two80", &[0x80, 0x80][..]),
        ("four_ff", &[0xff, 0xff, 0xff, 0xff][..]),
        ("four_80", &[0x80, 0x80, 0x80, 0x80][..]),
    ] {
        let name = format!("method_varint_truncated_{}", label);
        let ops = vec![
            ("method_varint", 0),
            ("peek", 8),
            ("method_varint", 0),
        ];
        cases.push(make_case_vec(&name, data, ops));
    }

    // read_boolean.
    {
        let ops: Vec<(&str, u64)> = (0..16).map(|_| ("read_boolean", 0)).collect();
        cases.push(make_case_vec("read_boolean_long", LONG, ops));
    }
    {
        let mut ops = vec![("skip", 3)];
        for _ in 0..16 {
            ops.push(("read_boolean", 0));
        }
        cases.push(make_case_vec("read_boolean_unaligned", LONG, ops));
    }
    {
        let mut ops = vec![("skip", 0)];
        for _ in 0..5 {
            ops.push(("read_boolean", 0));
        }
        cases.push(make_case_vec("read_boolean_empty", EMPTY, ops));
    }

    // read_varint32: zigzag over 1..=5 byte varints.
    {
        let values: [u32; 9] = [
            0,
            1,
            2,
            3,
            4,
            0x7fff_ffff,
            0x8000_0000,
            0xffff_fffe,
            0xffff_ffff,
        ];
        for offset in [0u32, 3] {
            let mut w = BitWriter::new();
            if offset > 0 {
                w.write(0b1010101, offset);
            }
            for v in values {
                w.write_bytes(&leb128_u32(v));
            }
            let data = w.finish();
            let mut ops = vec![("skip", offset as u64)];
            for _ in values {
                ops.push(("read_varint32", 0));
            }
            let name = format!("read_varint32_values_off{}", offset);
            cases.push(make_case_vec(&name, &data, ops));
        }
        cases.push(make_case_vec(
            "read_varint32_truncated",
            ONE_80,
            vec![("read_varint32", 0), ("peek", 8)],
        ));
    }

    // read_varint_u_64: valid 1..=10 byte varints, malformed overflow, zero-pad truncation.
    {
        let values: [u64; 11] = [
            0,
            1,
            127,
            128,
            300,
            16383,
            16384,
            0xffff_ffff,
            0x1_0000_0000,
            0x7fff_ffff_ffff_ffff,
            0xffff_ffff_ffff_ffff,
        ];
        for offset in [0u32, 3] {
            let mut w = BitWriter::new();
            if offset > 0 {
                w.write(0b1010101, offset);
            }
            for v in values {
                w.write_bytes(&leb128_u64(v));
            }
            let data = w.finish();
            let mut ops = vec![("skip", offset as u64)];
            for _ in values {
                ops.push(("read_varint_u_64", 0));
            }
            let name = format!("read_varint_u64_values_off{}", offset);
            cases.push(make_case_vec(&name, &data, ops));
        }
        let too_big: &[u8] = &[
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02,
        ];
        cases.push(make_case_vec(
            "read_varint_u64_overflow_10th",
            too_big,
            vec![("read_varint_u_64", 0), ("read_nbits", 8)],
        ));
        let mut cont11 = vec![0xffu8; 10];
        cont11.push(0x00);
        cases.push(make_case_vec(
            "read_varint_u64_overflow_11th",
            &cont11,
            vec![("read_varint_u_64", 0), ("read_nbits", 8)],
        ));
        cases.push(make_case_vec(
            "read_varint_u64_truncated",
            ONE_80,
            vec![("read_varint_u_64", 0), ("peek", 8)],
        ));
    }

    // read_ubit_var_fp: all five prefix branches.
    for (label, prefix_bits, payload) in [
        ("bool2", 0b1u64, 0b10u64),
        ("bool4", 0b01u64, 0b1010u64),
        ("bool10", 0b001u64, 0b1011010011u64),
        ("bool17", 0b0001u64, 0b1010_0101_1100_0011_1u64),
        (
            "bool31",
            0b00001u64,
            0b1010_0101_1100_0011_0111_1000_1111_0101u64,
        ),
    ] {
        let (prefix_len, payload_len): (u32, u32) = match label {
            "bool2" => (1, 2),
            "bool4" => (2, 4),
            "bool10" => (3, 10),
            "bool17" => (4, 17),
            _ => (5, 31),
        };
        for offset in [0u32, 3, 7] {
            let mut w = BitWriter::new();
            if offset > 0 {
                w.write(0b1010101, offset);
            }
            w.write(prefix_bits, prefix_len);
            w.write(payload, payload_len);
            w.write(0x5a, 8);
            let data = w.finish();
            let name = format!("ubit_var_fp_{}_off{}", label, offset);
            cases.push(make_case_vec(
                &name,
                &data,
                vec![
                    ("skip", offset as u64),
                    ("read_ubit_var_fp", 0),
                    ("peek", 8),
                ],
            ));
        }
    }
    {
        let mut ops = Vec::new();
        for i in 0..10u64 {
            if i % 2 == 1 {
                ops.push(("skip", 1));
            }
            ops.push(("read_ubit_var_fp", 0));
        }
        cases.push(make_case_vec("ubit_var_fp_long_stream", LONG, ops));
    }

    // read_bit_coord: all i2/f2/sign combinations, unaligned.
    let int_payload: u64 = 0x15a5;
    let frac_payload: u64 = 0x13;
    for (i2, f2) in [(false, false), (true, false), (false, true), (true, true)] {
        let signs: &[bool] = if !i2 && !f2 { &[false] } else { &[false, true] };
        for &sign in signs {
            for offset in [0u32, 5] {
                let mut w = BitWriter::new();
                if offset > 0 {
                    w.write(0b1010101, offset);
                }
                w.write_bool(i2);
                w.write_bool(f2);
                if i2 || f2 {
                    w.write_bool(sign);
                }
                if i2 {
                    w.write(int_payload, 14);
                }
                if f2 {
                    w.write(frac_payload, 5);
                }
                w.write(0x5a, 8);
                let data = w.finish();
                let name = format!(
                    "bit_coord_i{}_f{}_s{}_off{}",
                    i2 as u8, f2 as u8, sign as u8, offset
                );
                cases.push(make_case_vec(
                    &name,
                    &data,
                    vec![
                        ("skip", offset as u64),
                        ("read_bit_coord", 0),
                        ("peek", 8),
                    ],
                ));
            }
        }
    }
    {
        let mut ops = Vec::new();
        for i in 0..8u64 {
            if i % 3 == 1 {
                ops.push(("skip", 3));
            }
            ops.push(("read_bit_coord", 0));
        }
        cases.push(make_case_vec("bit_coord_long_stream", LONG, ops));
    }

    // read_n_bytes: aligned, unaligned, exact EOF, and error cases.
    cases.push(make_case(
        "read_n_bytes_unaligned_long",
        LONG,
        &[
            ("skip", 3),
            ("read_n_bytes", 5),
            ("read_n_bytes", 0),
            ("read_n_bytes", 10),
            ("read_n_bytes", 3),
        ],
    ));
    cases.push(make_case(
        "read_n_bytes_aligned_long",
        LONG,
        &[
            ("skip", 8),
            ("read_n_bytes", 12),
            ("read_n_bytes", 1),
        ],
    ));
    cases.push(make_case(
        "read_n_bytes_eof_eight",
        EIGHT,
        &[
            ("read_n_bytes", 8),
            ("read_n_bytes", 0),
            ("read_n_bytes", 1),
        ],
    ));
    cases.push(make_case(
        "read_n_bytes_unaligned_eof_eight",
        EIGHT,
        &[
            ("skip", 3),
            ("read_n_bytes", 7),
            ("read_n_bytes", 1),
            ("read_n_bytes", 0),
        ],
    ));
    cases.push(make_case(
        "read_n_bytes_eof_three",
        THREE,
        &[("read_n_bytes", 3), ("read_n_bytes", 1)],
    ));
    cases.push(make_case(
        "read_n_bytes_empty",
        EMPTY,
        &[("read_n_bytes", 0), ("read_n_bytes", 1)],
    ));
    cases.push(make_case(
        "read_n_bytes_unaligned_two",
        TWO,
        &[
            ("skip", 1),
            ("read_n_bytes", 2),
            ("read_n_bytes", 1),
        ],
    ));

    cases
}

fn build_varint_cases() -> Vec<VCase> {
    let mut cases = Vec::new();

    let raw: &[(&str, &[u8])] = &[
        ("empty", &[]),
        ("zero", &[0x00]),
        ("one", &[0x01]),
        ("max1", &[0x7f]),
        ("cont_truncated_1", &[0x80]),
        ("two", &[0x80, 0x01]),
        ("cont_truncated_2", &[0x80, 0x80]),
        ("three", &[0x80, 0x80, 0x01]),
        ("cont_truncated_4", &[0x80, 0x80, 0x80, 0x80]),
        ("five_cont_quirk", &[0x80, 0x80, 0x80, 0x80, 0x80]),
        ("five_cont_then_byte", &[0x80, 0x80, 0x80, 0x80, 0x80, 0x01]),
        ("five_ff_quirk", &[0xff, 0xff, 0xff, 0xff, 0xff]),
        ("five_ff_then_byte", &[0xff, 0xff, 0xff, 0xff, 0xff, 0xaa]),
        (
            "multi_varints",
            &[0x81, 0x82, 0x83, 0x84, 0x05, 0xaa],
        ),
        ("trailing_bytes", &[0x01, 0x02, 0x80, 0x01]),
    ];
    for (label, data) in raw {
        let mut starts = vec![0usize, 1, 2, data.len(), data.len() + 1];
        starts.sort_unstable();
        starts.dedup();
        for start in starts {
            let name = format!("standalone_varint_{}_ptr{}", label, start);
            cases.push(make_varint_case(&name, data, start, 3));
        }
    }

    cases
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

fn write_case(out: &mut String, c: &Case) {
    out.push_str("{\"name\":\"");
    push_escaped(out, &c.name);
    out.push_str("\",\"data_hex\":\"");
    push_escaped(out, &c.data_hex);
    out.push_str("\",\"steps\":[");
    for (i, s) in c.steps.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"op\":\"");
        push_escaped(out, &s.op);
        write!(
            out,
            "\",\"arg\":{},\"value\":{},\"ok\":{},\"error\":\"",
            s.arg, s.value, s.ok
        )
        .unwrap();
        push_escaped(out, &s.error);
        out.push_str("\",\"bytes_hex\":\"");
        push_escaped(out, &s.bytes_hex);
        write!(
            out,
            "\",\"bit_pos\":{},\"bits_remaining\":{},\"bits_left\":{},\"bits\":{},\"total_bits_left\":{}}}",
            s.bit_pos, s.bits_remaining, s.bits_left, s.bits, s.total_bits_left
        )
        .unwrap();
    }
    out.push_str("]}");
}

fn write_varint_case(out: &mut String, c: &VCase) {
    out.push_str("{\"name\":\"");
    push_escaped(out, &c.name);
    out.push_str("\",\"data_hex\":\"");
    push_escaped(out, &c.data_hex);
    write!(out, "\",\"start_ptr\":{},\"calls\":[", c.start_ptr).unwrap();
    for (i, call) in c.calls.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write!(
            out,
            "{{\"value\":{},\"ok\":{},\"error\":\"",
            call.value, call.ok
        )
        .unwrap();
        push_escaped(out, &call.error);
        write!(out, "\",\"ptr\":{}}}", call.ptr).unwrap();
    }
    out.push_str("]}");
}

fn main_read_bits() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "spike/golden/read_bits.json".to_string());
    let cases = build_cases();
    let varint_cases = build_varint_cases();

    let mut out = String::new();
    out.push_str("{\"version\":1,\"bitreader_cases\":[");
    for (i, c) in cases.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_case(&mut out, c);
    }
    out.push_str("],\"standalone_varint_cases\":[");
    for (i, c) in varint_cases.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_varint_case(&mut out, c);
    }
    out.push_str("]}\n");

    if let Some(parent) = std::path::Path::new(&path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).expect("create golden dir");
        }
    }
    fs::write(&path, out).expect("write golden json");
    eprintln!(
        "wrote {} bitreader cases, {} standalone varint cases to {}",
        cases.len(),
        varint_cases.len(),
        path
    );
}

use csgoproto::csvc_msg_game_event_list;
use csgoproto::csvc_msg_list_game_events;
use csgoproto::csvc_msg_packet_entities;
use csgoproto::c_msg_c_vars;
use csgoproto::*;
use prost::bytes::Bytes;
use prost::Message as _;

enum J {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(&'static str, J)>),
}

fn jb(v: bool) -> J {
    J::Bool(v)
}

fn ji(v: impl ToString) -> J {
    J::Num(v.to_string())
}

fn jf(v: f32) -> J {
    J::Num(format!("{:?}", v))
}

fn js(v: &str) -> J {
    J::Str(v.to_string())
}

fn j_opt<T>(v: &Option<T>, f: impl FnOnce(&T) -> J) -> J {
    match v {
        Some(x) => f(x),
        None => J::Null,
    }
}

fn j_vec<T>(v: &[T], f: impl Fn(&T) -> J) -> J {
    J::Arr(v.iter().map(f).collect())
}

fn j_bytes(v: &Option<Bytes>) -> J {
    j_opt(v, |b| js(&hex(b.as_ref())))
}

fn j_str(v: &Option<String>) -> J {
    j_opt(v, |s| js(s))
}

fn j_str_vec(v: &[String]) -> J {
    j_vec(v, |s| js(s))
}

fn write_j(j: &J, out: &mut String) {
    match j {
        J::Null => out.push_str("null"),
        J::Bool(v) => out.push_str(if *v { "true" } else { "false" }),
        J::Num(v) => out.push_str(v),
        J::Str(s) => {
            out.push('"');
            push_escaped(out, s);
            out.push('"');
        }
        J::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_j(item, out);
            }
            out.push(']');
        }
        J::Obj(fields) => {
            out.push('{');
            for (i, (key, value)) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('"');
                push_escaped(out, key);
                out.push_str("\":");
                write_j(value, out);
            }
            out.push('}');
        }
    }
}

fn pb_alternate_baseline_json(msg: &csvc_msg_packet_entities::AlternateBaselineT) -> J {
    J::Obj(vec![
        ("entity_index", j_opt(&msg.entity_index, |v| ji(*v))),
        ("baseline_index", j_opt(&msg.baseline_index, |v| ji(*v))),
    ])
}

fn pb_non_transmitted_json(msg: &csvc_msg_packet_entities::NonTransmittedEntitiesT) -> J {
    J::Obj(vec![
        ("header_count", j_opt(&msg.header_count, |v| ji(*v))),
        ("data", j_bytes(&msg.data)),
    ])
}

fn pb_outofpvs_json(msg: &csvc_msg_packet_entities::OutofpvsEntityUpdatesT) -> J {
    J::Obj(vec![
        ("count", j_opt(&msg.count, |v| ji(*v))),
        ("data", j_bytes(&msg.data)),
    ])
}

fn packet_entities_json(name: &str, msg: &CsvcMsgPacketEntities) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("max_entries", j_opt(&msg.max_entries, |v| ji(*v))),
        ("updated_entries", j_opt(&msg.updated_entries, |v| ji(*v))),
        ("legacy_is_delta", j_opt(&msg.legacy_is_delta, |v| jb(*v))),
        ("update_baseline", j_opt(&msg.update_baseline, |v| jb(*v))),
        ("baseline", j_opt(&msg.baseline, |v| ji(*v))),
        ("delta_from", j_opt(&msg.delta_from, |v| ji(*v))),
        ("entity_data", j_bytes(&msg.entity_data)),
        ("pending_full_frame", j_opt(&msg.pending_full_frame, |v| jb(*v))),
        ("active_spawngroup_handle", j_opt(&msg.active_spawngroup_handle, |v| ji(*v))),
        ("max_spawngroup_creationsequence", j_opt(&msg.max_spawngroup_creationsequence, |v| ji(*v))),
        ("last_cmd_number_executed", j_opt(&msg.last_cmd_number_executed, |v| ji(*v))),
        ("last_cmd_number_recv_delta", j_opt(&msg.last_cmd_number_recv_delta, |v| ji(*v))),
        ("server_tick", j_opt(&msg.server_tick, |v| ji(*v))),
        ("serialized_entities", j_bytes(&msg.serialized_entities)),
        ("alternate_baselines", j_vec(&msg.alternate_baselines, pb_alternate_baseline_json)),
        ("has_pvs_vis_bits_deprecated", j_opt(&msg.has_pvs_vis_bits_deprecated, |v| ji(*v))),
        ("cmd_recv_status", j_vec(&msg.cmd_recv_status, |v| ji(*v))),
        ("non_transmitted_entities", j_opt(&msg.non_transmitted_entities, pb_non_transmitted_json)),
        ("cq_starved_command_ticks", j_opt(&msg.cq_starved_command_ticks, |v| ji(*v))),
        ("cq_discarded_command_ticks", j_opt(&msg.cq_discarded_command_ticks, |v| ji(*v))),
        ("outofpvs_entity_updates", j_opt(&msg.outofpvs_entity_updates, pb_outofpvs_json)),
        ("dev_padding", j_bytes(&msg.dev_padding)),
    ])
}

fn create_string_table_json(name: &str, msg: &CsvcMsgCreateStringTable) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("table_name", j_str(&msg.name)),
        ("num_entries", j_opt(&msg.num_entries, |v| ji(*v))),
        ("user_data_fixed_size", j_opt(&msg.user_data_fixed_size, |v| jb(*v))),
        ("user_data_size", j_opt(&msg.user_data_size, |v| ji(*v))),
        ("user_data_size_bits", j_opt(&msg.user_data_size_bits, |v| ji(*v))),
        ("flags", j_opt(&msg.flags, |v| ji(*v))),
        ("string_data", j_bytes(&msg.string_data)),
        ("data_compressed", j_opt(&msg.data_compressed, |v| jb(*v))),
        ("using_varint_bitcounts", j_opt(&msg.using_varint_bitcounts, |v| jb(*v))),
    ])
}

fn update_string_table_json(name: &str, msg: &CsvcMsgUpdateStringTable) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("table_id", j_opt(&msg.table_id, |v| ji(*v))),
        ("num_changed_entries", j_opt(&msg.num_changed_entries, |v| ji(*v))),
        ("string_data", j_bytes(&msg.string_data)),
    ])
}

fn empty_message_json(name: &str, bytes: &[u8]) -> J {
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(bytes))),
    ])
}

fn game_event_list_key_json(msg: &csvc_msg_game_event_list::KeyT) -> J {
    J::Obj(vec![
        ("key_type", j_opt(&msg.r#type, |v| ji(*v))),
        ("name", j_str(&msg.name)),
    ])
}

fn game_event_list_descriptor_json(msg: &csvc_msg_game_event_list::DescriptorT) -> J {
    J::Obj(vec![
        ("eventid", j_opt(&msg.eventid, |v| ji(*v))),
        ("name", j_str(&msg.name)),
        ("keys", j_vec(&msg.keys, game_event_list_key_json)),
    ])
}

fn game_event_list_json(name: &str, msg: &CsvcMsgGameEventList) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("descriptors", j_vec(&msg.descriptors, game_event_list_descriptor_json)),
    ])
}

fn quantized_float_alias_json(msg: &QuantizedFloatEncoderAliasT) -> J {
    J::Obj(vec![
        ("name", j_str(&msg.name)),
        ("bit_count", j_opt(&msg.bit_count, |v| ji(*v))),
        ("encode_flags", j_opt(&msg.encode_flags, |v| ji(*v))),
        ("min_value", j_opt(&msg.min_value, |v| jf(*v))),
        ("max_value", j_opt(&msg.max_value, |v| jf(*v))),
        ("validate", j_opt(&msg.validate, |v| jb(*v))),
    ])
}

fn game_session_config_fields(msg: &CsvcMsgGameSessionConfiguration) -> Vec<(&'static str, J)> {
    vec![
        ("is_multiplayer", j_opt(&msg.is_multiplayer, |v| jb(*v))),
        ("is_loadsavegame", j_opt(&msg.is_loadsavegame, |v| jb(*v))),
        ("is_background_map", j_opt(&msg.is_background_map, |v| jb(*v))),
        ("is_headless", j_opt(&msg.is_headless, |v| jb(*v))),
        ("min_client_limit", j_opt(&msg.min_client_limit, |v| ji(*v))),
        ("max_client_limit", j_opt(&msg.max_client_limit, |v| ji(*v))),
        ("max_clients", j_opt(&msg.max_clients, |v| ji(*v))),
        ("tick_interval", j_opt(&msg.tick_interval, |v| ji(*v))),
        ("hostname", j_str(&msg.hostname)),
        ("savegamename", j_str(&msg.savegamename)),
        ("s1_mapname", j_str(&msg.s1_mapname)),
        ("gamemode", j_str(&msg.gamemode)),
        ("server_ip_address", j_str(&msg.server_ip_address)),
        ("data", j_bytes(&msg.data)),
        ("is_localonly", j_opt(&msg.is_localonly, |v| jb(*v))),
        ("no_steam_server", j_opt(&msg.no_steam_server, |v| jb(*v))),
        ("is_transition", j_opt(&msg.is_transition, |v| jb(*v))),
        ("previouslevel", j_str(&msg.previouslevel)),
        ("landmarkname", j_str(&msg.landmarkname)),
        ("quantized_float_encoder_aliases", j_vec(&msg.quantized_float_encoder_aliases, quantized_float_alias_json)),
        ("max_coord", j_opt(&msg.max_coord, |v| jf(*v))),
    ]
}

fn game_session_config_json(name: &str, msg: &CsvcMsgGameSessionConfiguration) -> J {
    let bytes = msg.encode_to_vec();
    let mut fields = vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
    ];
    fields.extend(game_session_config_fields(msg));
    J::Obj(fields)
}

fn server_info_json(name: &str, msg: &CsvcMsgServerInfo) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("protocol", j_opt(&msg.protocol, |v| ji(*v))),
        ("server_count", j_opt(&msg.server_count, |v| ji(*v))),
        ("is_dedicated", j_opt(&msg.is_dedicated, |v| jb(*v))),
        ("is_hltv", j_opt(&msg.is_hltv, |v| jb(*v))),
        ("c_os", j_opt(&msg.c_os, |v| ji(*v))),
        ("max_clients", j_opt(&msg.max_clients, |v| ji(*v))),
        ("max_classes", j_opt(&msg.max_classes, |v| ji(*v))),
        ("player_slot", j_opt(&msg.player_slot, |v| ji(*v))),
        ("tick_interval", j_opt(&msg.tick_interval, |v| jf(*v))),
        ("game_dir", j_str(&msg.game_dir)),
        ("map_name", j_str(&msg.map_name)),
        ("sky_name", j_str(&msg.sky_name)),
        ("host_name", j_str(&msg.host_name)),
        ("addon_name", j_str(&msg.addon_name)),
        ("game_session_config", j_opt(&msg.game_session_config, |v| J::Obj(game_session_config_fields(v)))),
        ("game_session_manifest", j_bytes(&msg.game_session_manifest)),
    ])
}

fn server_user_cmd_json(msg: &CMsgServerUserCmd) -> J {
    J::Obj(vec![
        ("data", j_bytes(&msg.data)),
        ("cmd_number", j_opt(&msg.cmd_number, |v| ji(*v))),
        ("player_slot", j_opt(&msg.player_slot, |v| ji(*v))),
        ("server_tick_executed", j_opt(&msg.server_tick_executed, |v| ji(*v))),
        ("client_tick", j_opt(&msg.client_tick, |v| ji(*v))),
        ("delta_data", j_bytes(&msg.delta_data)),
        ("delta_processed", j_opt(&msg.delta_processed, |v| jb(*v))),
    ])
}

fn user_commands_json(name: &str, msg: &CsvcMsgUserCommands) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("commands", j_vec(&msg.commands, server_user_cmd_json)),
    ])
}

fn player_info_json(name: &str, msg: &CMsgPlayerInfo) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("player_name", j_str(&msg.name)),
        ("xuid", j_opt(&msg.xuid, |v| ji(*v))),
        ("userid", j_opt(&msg.userid, |v| ji(*v))),
        ("steamid", j_opt(&msg.steamid, |v| ji(*v))),
        ("fakeplayer", j_opt(&msg.fakeplayer, |v| jb(*v))),
        ("ishltv", j_opt(&msg.ishltv, |v| jb(*v))),
        ("clan_member", j_opt(&msg.clan_member, |v| jb(*v))),
        ("clan_officer", j_opt(&msg.clan_officer, |v| jb(*v))),
    ])
}

fn entity_msg_json(name: &str, msg: &CEntityMsg) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("target_entity", j_opt(&msg.target_entity, |v| ji(*v))),
    ])
}

fn vector_fields(msg: &CMsgVector) -> Vec<(&'static str, J)> {
    vec![
        ("x", j_opt(&msg.x, |v| jf(*v))),
        ("y", j_opt(&msg.y, |v| jf(*v))),
        ("z", j_opt(&msg.z, |v| jf(*v))),
        ("w", j_opt(&msg.w, |v| jf(*v))),
    ]
}

fn vector_json(name: &str, msg: &CMsgVector) -> J {
    let bytes = msg.encode_to_vec();
    let mut fields = vec![("name", js(name)), ("bytes_hex", js(&hex(&bytes)))];
    fields.extend(vector_fields(msg));
    J::Obj(fields)
}

fn qangle_json(name: &str, msg: &CMsgQAngle) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("x", j_opt(&msg.x, |v| jf(*v))),
        ("y", j_opt(&msg.y, |v| jf(*v))),
        ("z", j_opt(&msg.z, |v| jf(*v))),
    ])
}

fn quaternion_fields(msg: &CMsgQuaternion) -> Vec<(&'static str, J)> {
    vec![
        ("x", j_opt(&msg.x, |v| jf(*v))),
        ("y", j_opt(&msg.y, |v| jf(*v))),
        ("z", j_opt(&msg.z, |v| jf(*v))),
        ("w", j_opt(&msg.w, |v| jf(*v))),
    ]
}

fn quaternion_json(name: &str, msg: &CMsgQuaternion) -> J {
    let bytes = msg.encode_to_vec();
    let mut fields = vec![("name", js(name)), ("bytes_hex", js(&hex(&bytes)))];
    fields.extend(quaternion_fields(msg));
    J::Obj(fields)
}

fn transform_json(name: &str, msg: &CMsgTransform) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("position", j_opt(&msg.position, |v| J::Obj(vector_fields(v)))),
        ("scale", j_opt(&msg.scale, |v| jf(*v))),
        ("orientation", j_opt(&msg.orientation, |v| J::Obj(quaternion_fields(v)))),
    ])
}

fn rgba_json(name: &str, msg: &CMsgRgba) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("r", j_opt(&msg.r, |v| ji(*v))),
        ("g", j_opt(&msg.g, |v| ji(*v))),
        ("b", j_opt(&msg.b, |v| ji(*v))),
        ("a", j_opt(&msg.a, |v| ji(*v))),
    ])
}

fn cvar_json(msg: &c_msg_c_vars::CVar) -> J {
    J::Obj(vec![
        ("cvar_name", j_str(&msg.name)),
        ("value", j_str(&msg.value)),
    ])
}

fn cvars_fields(msg: &CMsgCVars) -> Vec<(&'static str, J)> {
    vec![("cvars", j_vec(&msg.cvars, cvar_json))]
}

fn cvars_json(name: &str, msg: &CMsgCVars) -> J {
    let bytes = msg.encode_to_vec();
    let mut fields = vec![("name", js(name)), ("bytes_hex", js(&hex(&bytes)))];
    fields.extend(cvars_fields(msg));
    J::Obj(fields)
}

fn game_event_key_json(msg: &csvc_msg_game_event::KeyT) -> J {
    J::Obj(vec![
        ("key_type", j_opt(&msg.r#type, |v| ji(*v))),
        ("val_string", j_str(&msg.val_string)),
        ("val_float", j_opt(&msg.val_float, |v| jf(*v))),
        ("val_long", j_opt(&msg.val_long, |v| ji(*v))),
        ("val_short", j_opt(&msg.val_short, |v| ji(*v))),
        ("val_byte", j_opt(&msg.val_byte, |v| ji(*v))),
        ("val_bool", j_opt(&msg.val_bool, |v| jb(*v))),
        ("val_uint64", j_opt(&msg.val_uint64, |v| ji(*v))),
    ])
}

fn game_event_fields(msg: &CsvcMsgGameEvent) -> Vec<(&'static str, J)> {
    vec![
        ("event_name", j_str(&msg.event_name)),
        ("eventid", j_opt(&msg.eventid, |v| ji(*v))),
        ("keys", j_vec(&msg.keys, game_event_key_json)),
    ]
}

fn game_event_json(name: &str, msg: &CsvcMsgGameEvent) -> J {
    let bytes = msg.encode_to_vec();
    let mut fields = vec![("name", js(name)), ("bytes_hex", js(&hex(&bytes)))];
    fields.extend(game_event_fields(msg));
    J::Obj(fields)
}

fn list_game_event_json(msg: &csvc_msg_list_game_events::EventT) -> J {
    J::Obj(vec![
        ("tick", j_opt(&msg.tick, |v| ji(*v))),
        ("event", j_opt(&msg.event, |v| J::Obj(game_event_fields(v)))),
    ])
}

fn list_game_events_json(name: &str, msg: &CsvcMsgListGameEvents) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("events", j_vec(&msg.events, list_game_event_json)),
    ])
}

fn listen_events_json(name: &str, msg: &CclcMsgListenEvents) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("event_mask", j_vec(&msg.event_mask, |v| ji(*v))),
    ])
}

fn net_tick_json(name: &str, msg: &CnetMsgTick) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("tick", j_opt(&msg.tick, |v| ji(*v))),
        ("host_computationtime", j_opt(&msg.host_computationtime, |v| ji(*v))),
        ("host_computationtime_std_deviation", j_opt(&msg.host_computationtime_std_deviation, |v| ji(*v))),
        ("legacy_host_loss", j_opt(&msg.legacy_host_loss, |v| ji(*v))),
        ("host_unfiltered_frametime", j_opt(&msg.host_unfiltered_frametime, |v| ji(*v))),
        ("hltv_replay_flags", j_opt(&msg.hltv_replay_flags, |v| ji(*v))),
        ("expected_long_tick", j_opt(&msg.expected_long_tick, |v| ji(*v))),
        ("expected_long_tick_reason", j_str(&msg.expected_long_tick_reason)),
        ("host_frame_dropped_pct_x10", j_opt(&msg.host_frame_dropped_pct_x10, |v| ji(*v))),
        ("host_frame_irregular_arrival_pct_x10", j_opt(&msg.host_frame_irregular_arrival_pct_x10, |v| ji(*v))),
    ])
}

fn string_cmd_json(name: &str, msg: &CnetMsgStringCmd) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("command", j_str(&msg.command)),
        ("prediction_sync", j_opt(&msg.prediction_sync, |v| ji(*v))),
    ])
}

fn set_convar_json(name: &str, msg: &CnetMsgSetConVar) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("convars", j_opt(&msg.convars, |v| J::Obj(cvars_fields(v)))),
    ])
}

fn signon_state_json(name: &str, msg: &CnetMsgSignonState) -> J {
    let bytes = msg.encode_to_vec();
    J::Obj(vec![
        ("name", js(name)),
        ("bytes_hex", js(&hex(&bytes))),
        ("signon_state", j_opt(&msg.signon_state, |v| ji(*v))),
        ("spawn_count", j_opt(&msg.spawn_count, |v| ji(*v))),
        ("num_server_players", j_opt(&msg.num_server_players, |v| ji(*v))),
        ("players_networkids", j_str_vec(&msg.players_networkids)),
        ("map_name", j_str(&msg.map_name)),
        ("addons", j_str(&msg.addons)),
    ])
}

fn packet_entities_full() -> CsvcMsgPacketEntities {
    CsvcMsgPacketEntities {
        max_entries: Some(-3),
        updated_entries: Some(42),
        legacy_is_delta: Some(true),
        update_baseline: Some(false),
        baseline: Some(-1),
        delta_from: Some(-17),
        entity_data: Some(Bytes::from_static(b"\x00\x01\xfe\xff")),
        pending_full_frame: Some(true),
        active_spawngroup_handle: Some(0xdead_beefu32),
        max_spawngroup_creationsequence: Some(0x0102_0304u32),
        last_cmd_number_executed: Some(u32::MAX),
        last_cmd_number_recv_delta: Some(-12_345),
        server_tick: Some(987_654),
        serialized_entities: Some(Bytes::from_static(&[1, 2, 3, 4, 5])),
        alternate_baselines: vec![
            csvc_msg_packet_entities::AlternateBaselineT {
                entity_index: Some(7),
                baseline_index: Some(-2),
            },
            csvc_msg_packet_entities::AlternateBaselineT {
                entity_index: Some(0),
                baseline_index: Some(0),
            },
        ],
        has_pvs_vis_bits_deprecated: Some(0x8000_0000u32),
        cmd_recv_status: vec![-1, 0, 1, 300, -300, i32::MAX, i32::MIN],
        non_transmitted_entities: Some(csvc_msg_packet_entities::NonTransmittedEntitiesT {
            header_count: Some(-5),
            data: Some(Bytes::from_static(b"nt")),
        }),
        cq_starved_command_ticks: Some(11),
        cq_discarded_command_ticks: Some(12),
        outofpvs_entity_updates: Some(csvc_msg_packet_entities::OutofpvsEntityUpdatesT {
            count: Some(3),
            data: Some(Bytes::from_static(&[9, 8, 7])),
        }),
        dev_padding: Some(Bytes::from_static(&[0xaa, 0xbb, 0xcc])),
    }
}

fn packet_entities_edge() -> CsvcMsgPacketEntities {
    CsvcMsgPacketEntities {
        max_entries: Some(0),
        updated_entries: Some(0),
        legacy_is_delta: Some(false),
        update_baseline: Some(false),
        baseline: Some(0),
        delta_from: Some(0),
        entity_data: Some(Bytes::new()),
        pending_full_frame: Some(false),
        active_spawngroup_handle: Some(0),
        max_spawngroup_creationsequence: Some(0),
        last_cmd_number_executed: Some(0),
        last_cmd_number_recv_delta: Some(0),
        server_tick: Some(0),
        serialized_entities: Some(Bytes::new()),
        alternate_baselines: vec![csvc_msg_packet_entities::AlternateBaselineT {
            entity_index: None,
            baseline_index: None,
        }],
        has_pvs_vis_bits_deprecated: Some(0),
        cmd_recv_status: vec![],
        non_transmitted_entities: Some(csvc_msg_packet_entities::NonTransmittedEntitiesT {
            header_count: None,
            data: None,
        }),
        cq_starved_command_ticks: Some(0),
        cq_discarded_command_ticks: Some(0),
        outofpvs_entity_updates: Some(csvc_msg_packet_entities::OutofpvsEntityUpdatesT {
            count: None,
            data: None,
        }),
        dev_padding: Some(Bytes::new()),
    }
}

fn game_session_config_full() -> CsvcMsgGameSessionConfiguration {
    CsvcMsgGameSessionConfiguration {
        is_multiplayer: Some(true),
        is_loadsavegame: Some(false),
        is_background_map: Some(true),
        is_headless: Some(false),
        min_client_limit: Some(1),
        max_client_limit: Some(16),
        max_clients: Some(24),
        tick_interval: Some(0x0000_0040u32),
        hostname: Some("cs2-test-server".to_string()),
        savegamename: Some("save-7".to_string()),
        s1_mapname: Some("de_mirage".to_string()),
        gamemode: Some("competitive".to_string()),
        server_ip_address: Some("127.0.0.1:27015".to_string()),
        data: Some(Bytes::from_static(&[0xde, 0xad, 0xbe, 0xef])),
        is_localonly: Some(true),
        no_steam_server: Some(false),
        is_transition: Some(true),
        previouslevel: Some("de_inferno".to_string()),
        landmarkname: Some("A".to_string()),
        quantized_float_encoder_aliases: vec![
            QuantizedFloatEncoderAliasT {
                name: Some("coord".to_string()),
                bit_count: Some(14),
                encode_flags: Some(3),
                min_value: Some(-16384.0),
                max_value: Some(16384.0),
                validate: Some(true),
            },
            QuantizedFloatEncoderAliasT {
                name: Some("scale".to_string()),
                bit_count: Some(0),
                encode_flags: Some(0),
                min_value: Some(0.0),
                max_value: Some(1.5),
                validate: Some(false),
            },
        ],
        max_coord: Some(16384.0),
    }
}

fn build_proto_fixtures(demo_path: Option<&str>) -> J {
    let mut packet_entities: Vec<J> = Vec::new();
    let mut create_string_table: Vec<J> = Vec::new();
    let mut update_string_table: Vec<J> = Vec::new();
    let mut clear_all_string_tables: Vec<J> = Vec::new();
    let mut game_event_list: Vec<J> = Vec::new();
    let mut server_info: Vec<J> = Vec::new();
    let mut user_commands: Vec<J> = Vec::new();
    let mut player_info: Vec<J> = Vec::new();
    let mut entity_msg: Vec<J> = Vec::new();
    let mut vector: Vec<J> = Vec::new();
    let mut qangle: Vec<J> = Vec::new();
    let mut quaternion: Vec<J> = Vec::new();
    let mut transform: Vec<J> = Vec::new();
    let mut rgba: Vec<J> = Vec::new();
    let mut cvars: Vec<J> = Vec::new();
    let mut game_event: Vec<J> = Vec::new();
    let mut list_game_events: Vec<J> = Vec::new();
    let mut listen_events: Vec<J> = Vec::new();
    let mut net_tick: Vec<J> = Vec::new();
    let mut net_string_cmd: Vec<J> = Vec::new();
    let mut net_set_convar: Vec<J> = Vec::new();
    let mut net_signon_state: Vec<J> = Vec::new();
    let mut game_session_config: Vec<J> = Vec::new();

    packet_entities.push(packet_entities_json("full", &packet_entities_full()));
    packet_entities.push(packet_entities_json("edge", &packet_entities_edge()));
    packet_entities.push(packet_entities_json("empty", &CsvcMsgPacketEntities::default()));

    let create_full = CsvcMsgCreateStringTable {
        name: Some("instancebaseline".to_string()),
        num_entries: Some(-7),
        user_data_fixed_size: Some(true),
        user_data_size: Some(16),
        user_data_size_bits: Some(128),
        flags: Some(1),
        string_data: Some(Bytes::from_static(&[0x00, 0x80, 0x01, 0xff])),
        data_compressed: Some(true),
        using_varint_bitcounts: Some(true),
    };
    let create_edge = CsvcMsgCreateStringTable {
        name: Some(String::new()),
        num_entries: Some(0),
        user_data_fixed_size: Some(false),
        user_data_size: Some(0),
        user_data_size_bits: Some(0),
        flags: Some(0),
        string_data: Some(Bytes::new()),
        data_compressed: Some(false),
        using_varint_bitcounts: Some(false),
    };
    create_string_table.push(create_string_table_json("full", &create_full));
    create_string_table.push(create_string_table_json("edge", &create_edge));
    create_string_table.push(create_string_table_json("empty", &CsvcMsgCreateStringTable::default()));

    let update_full = CsvcMsgUpdateStringTable {
        table_id: Some(3),
        num_changed_entries: Some(-2),
        string_data: Some(Bytes::from_static(&[0xaa, 0xbb, 0x00, 0x7f])),
    };
    let update_edge = CsvcMsgUpdateStringTable {
        table_id: Some(0),
        num_changed_entries: Some(0),
        string_data: Some(Bytes::new()),
    };
    update_string_table.push(update_string_table_json("full", &update_full));
    update_string_table.push(update_string_table_json("edge", &update_edge));
    update_string_table.push(update_string_table_json("empty", &CsvcMsgUpdateStringTable::default()));

    clear_all_string_tables.push(empty_message_json("empty", &CsvcMsgClearAllStringTables::default().encode_to_vec()));

    let event_list_full = CsvcMsgGameEventList {
        descriptors: vec![
            csvc_msg_game_event_list::DescriptorT {
                eventid: Some(0),
                name: Some("player_death".to_string()),
                keys: vec![
                    csvc_msg_game_event_list::KeyT { r#type: Some(1), name: Some("userid".to_string()) },
                    csvc_msg_game_event_list::KeyT { r#type: Some(4), name: Some("attacker".to_string()) },
                ],
            },
            csvc_msg_game_event_list::DescriptorT {
                eventid: Some(31),
                name: Some("round_end".to_string()),
                keys: vec![csvc_msg_game_event_list::KeyT { r#type: Some(2), name: Some("winner".to_string()) }],
            },
        ],
    };
    game_event_list.push(game_event_list_json("full", &event_list_full));
    game_event_list.push(game_event_list_json("empty", &CsvcMsgGameEventList::default()));

    let server_full = CsvcMsgServerInfo {
        protocol: Some(13984),
        server_count: Some(2),
        is_dedicated: Some(true),
        is_hltv: Some(false),
        c_os: Some(-1),
        max_clients: Some(64),
        max_classes: Some(218),
        player_slot: Some(-1),
        tick_interval: Some(0.03125),
        game_dir: Some("csgo".to_string()),
        map_name: Some("de_mirage".to_string()),
        sky_name: Some("sky_dust".to_string()),
        host_name: Some("test host".to_string()),
        addon_name: Some("addon_x".to_string()),
        game_session_config: Some(game_session_config_full()),
        game_session_manifest: Some(Bytes::from_static(&[0x10, 0x20, 0x30])),
    };
    server_info.push(server_info_json("full", &server_full));
    server_info.push(server_info_json("empty", &CsvcMsgServerInfo::default()));

    let commands_full = CsvcMsgUserCommands {
        commands: vec![
            CMsgServerUserCmd {
                data: None,
                cmd_number: Some(-1),
                player_slot: Some(3),
                server_tick_executed: Some(120),
                client_tick: Some(119),
                delta_data: Some(Bytes::from_static(&[0x08, 0x96, 0x01])),
                delta_processed: Some(true),
            },
            CMsgServerUserCmd {
                data: Some(Bytes::from_static(&[0x0a, 0x02, 0x01, 0x02])),
                cmd_number: Some(0),
                player_slot: Some(0),
                server_tick_executed: Some(0),
                client_tick: Some(0),
                delta_data: None,
                delta_processed: Some(false),
            },
        ],
    };
    let commands_edge = CsvcMsgUserCommands {
        commands: vec![CMsgServerUserCmd {
            data: Some(Bytes::new()),
            cmd_number: Some(0),
            player_slot: Some(0),
            server_tick_executed: Some(0),
            client_tick: Some(0),
            delta_data: Some(Bytes::new()),
            delta_processed: Some(false),
        }],
    };
    user_commands.push(user_commands_json("full", &commands_full));
    user_commands.push(user_commands_json("edge", &commands_edge));
    user_commands.push(user_commands_json("empty", &CsvcMsgUserCommands::default()));

    let player_full = CMsgPlayerInfo {
        name: Some("Player One".to_string()),
        xuid: Some(76561198000000001),
        userid: Some(7),
        steamid: Some(76561198000000002),
        fakeplayer: Some(false),
        ishltv: Some(true),
        clan_member: Some(true),
        clan_officer: Some(false),
    };
    player_info.push(player_info_json("full", &player_full));
    player_info.push(player_info_json("empty", &CMsgPlayerInfo::default()));

    entity_msg.push(entity_msg_json("full", &CEntityMsg { target_entity: Some(16_777_215) }));
    entity_msg.push(entity_msg_json("zero", &CEntityMsg { target_entity: Some(0) }));
    entity_msg.push(entity_msg_json("empty", &CEntityMsg::default()));

    let vector_full = CMsgVector { x: Some(1.5), y: Some(-2.25), z: Some(0.125), w: Some(3.0) };
    vector.push(vector_json("full", &vector_full));
    vector.push(vector_json("empty", &CMsgVector::default()));

    let qangle_full = CMsgQAngle { x: Some(-0.5), y: Some(45.0), z: Some(180.0) };
    qangle.push(qangle_json("full", &qangle_full));
    qangle.push(qangle_json("empty", &CMsgQAngle::default()));

    let quaternion_full = CMsgQuaternion { x: Some(0.5), y: Some(-0.5), z: Some(0.25), w: Some(0.75) };
    quaternion.push(quaternion_json("full", &quaternion_full));
    quaternion.push(quaternion_json("empty", &CMsgQuaternion::default()));

    let transform_full = CMsgTransform {
        position: Some(CMsgVector { x: Some(-1.0), y: Some(2.0), z: Some(3.5), w: Some(0.25) }),
        scale: Some(1.25),
        orientation: Some(CMsgQuaternion { x: Some(0.125), y: Some(0.25), z: Some(0.5), w: Some(1.0) }),
    };
    transform.push(transform_json("full", &transform_full));
    transform.push(transform_json("empty", &CMsgTransform::default()));

    let rgba_full = CMsgRgba { r: Some(1), g: Some(-2), b: Some(255), a: Some(0) };
    rgba.push(rgba_json("full", &rgba_full));
    rgba.push(rgba_json("empty", &CMsgRgba::default()));

    let cvars_full = CMsgCVars {
        cvars: vec![
            c_msg_c_vars::CVar { name: Some("sv_cheats".to_string()), value: Some("1".to_string()) },
            c_msg_c_vars::CVar { name: Some("mp_roundtime".to_string()), value: Some("1.92".to_string()) },
        ],
    };
    let cvars_edge = CMsgCVars {
        cvars: vec![c_msg_c_vars::CVar { name: Some(String::new()), value: Some(String::new()) }],
    };
    cvars.push(cvars_json("full", &cvars_full));
    cvars.push(cvars_json("edge", &cvars_edge));
    cvars.push(cvars_json("empty", &CMsgCVars::default()));

    let game_event_full = CsvcMsgGameEvent {
        event_name: Some("player_hurt".to_string()),
        eventid: Some(6),
        keys: vec![
            csvc_msg_game_event::KeyT {
                r#type: Some(1),
                val_string: Some("ok".to_string()),
                val_float: Some(1.5),
                val_long: Some(-123456),
                val_short: Some(-7),
                val_byte: Some(255),
                val_bool: Some(true),
                val_uint64: Some(18_446_744_073_709_551_615),
            },
            csvc_msg_game_event::KeyT {
                r#type: Some(2),
                val_string: Some(String::new()),
                val_float: Some(0.0),
                val_long: Some(0),
                val_short: Some(0),
                val_byte: Some(0),
                val_bool: Some(false),
                val_uint64: Some(0),
            },
        ],
    };
    game_event.push(game_event_json("full", &game_event_full));
    game_event.push(game_event_json("empty", &CsvcMsgGameEvent::default()));

    let list_events_full = CsvcMsgListGameEvents {
        events: vec![
            csvc_msg_list_game_events::EventT { tick: Some(100), event: Some(game_event_full) },
            csvc_msg_list_game_events::EventT { tick: Some(0), event: None },
        ],
    };
    list_game_events.push(list_game_events_json("full", &list_events_full));
    list_game_events.push(list_game_events_json("empty", &CsvcMsgListGameEvents::default()));

    let net_tick_full = CnetMsgTick {
        tick: Some(101),
        host_computationtime: Some(202),
        host_computationtime_std_deviation: Some(303),
        legacy_host_loss: Some(404),
        host_unfiltered_frametime: Some(505),
        hltv_replay_flags: Some(606),
        expected_long_tick: Some(707),
        expected_long_tick_reason: Some("slow frame".to_string()),
        host_frame_dropped_pct_x10: Some(808),
        host_frame_irregular_arrival_pct_x10: Some(909),
    };
    net_tick.push(net_tick_json("full", &net_tick_full));
    net_tick.push(net_tick_json("empty", &CnetMsgTick::default()));

    let listen_full = CclcMsgListenEvents { event_mask: vec![1, 0x0102_0304, 0xdead_beef] };
    listen_events.push(listen_events_json("full", &listen_full));
    listen_events.push(listen_events_json("empty", &CclcMsgListenEvents::default()));

    let string_cmd_full = CnetMsgStringCmd { command: Some("say hi".to_string()), prediction_sync: Some(42) };
    net_string_cmd.push(string_cmd_json("full", &string_cmd_full));
    net_string_cmd.push(string_cmd_json("empty", &CnetMsgStringCmd::default()));

    let set_convar_full = CnetMsgSetConVar { convars: Some(cvars_full) };
    net_set_convar.push(set_convar_json("full", &set_convar_full));
    net_set_convar.push(set_convar_json("empty", &CnetMsgSetConVar::default()));

    let signon_full = CnetMsgSignonState {
        signon_state: Some(6),
        spawn_count: Some(1),
        num_server_players: Some(24),
        players_networkids: vec!["[A:1:2:3]".to_string(), "[A:4:5:6]".to_string()],
        map_name: Some("de_mirage".to_string()),
        addons: Some("addon".to_string()),
    };
    let signon_edge = CnetMsgSignonState {
        signon_state: Some(0),
        spawn_count: Some(0),
        num_server_players: Some(0),
        players_networkids: vec![],
        map_name: Some(String::new()),
        addons: Some(String::new()),
    };
    net_signon_state.push(signon_state_json("full", &signon_full));
    net_signon_state.push(signon_state_json("edge", &signon_edge));
    net_signon_state.push(signon_state_json("empty", &CnetMsgSignonState::default()));

    game_session_config.push(game_session_config_json("full", &game_session_config_full()));
    game_session_config.push(game_session_config_json("empty", &CsvcMsgGameSessionConfiguration::default()));

    if let Some(path) = demo_path {
        let mut real_counts: [usize; 256] = [0; 256];
        let mut real_total: usize = 0;
        let messages = collect_demo_net_messages(path);
        for (msg_type, bytes) in messages {
            let idx = msg_type as usize;
            if real_counts[idx] >= 3 {
                continue;
            }
            if msg_type == 44 {
                if let Ok(msg) = CsvcMsgCreateStringTable::decode(bytes.as_slice()) {
                    let name = format!("real_{}", real_counts[idx]);
                    create_string_table.push(create_string_table_json(&name, &msg));
                    real_counts[idx] += 1;
                    real_total += 1;
                }
            } else if msg_type == 45 {
                if let Ok(msg) = CsvcMsgUpdateStringTable::decode(bytes.as_slice()) {
                    let name = format!("real_{}", real_counts[idx]);
                    update_string_table.push(update_string_table_json(&name, &msg));
                    real_counts[idx] += 1;
                    real_total += 1;
                }
            } else if msg_type == 55 {
                if let Ok(msg) = CsvcMsgPacketEntities::decode(bytes.as_slice()) {
                    let name = format!("real_{}", real_counts[idx]);
                    packet_entities.push(packet_entities_json(&name, &msg));
                    real_counts[idx] += 1;
                    real_total += 1;
                }
            }
        }
        if real_total == 0 {
            eprintln!(
                "spike_golden_dump: warning: no real protobuf captures collected from demo '{}' (missing/unreadable file or no matching svc_CreateStringTable/svc_UpdateStringTable/svc_PacketEntities messages); real_* fixtures omitted from golden JSON",
                path
            );
        }
    }

    J::Obj(vec![
        ("version", ji(1)),
        ("packet_entities", J::Arr(packet_entities)),
        ("create_string_table", J::Arr(create_string_table)),
        ("update_string_table", J::Arr(update_string_table)),
        ("clear_all_string_tables", J::Arr(clear_all_string_tables)),
        ("game_event_list", J::Arr(game_event_list)),
        ("server_info", J::Arr(server_info)),
        ("user_commands", J::Arr(user_commands)),
        ("player_info", J::Arr(player_info)),
        ("entity_msg", J::Arr(entity_msg)),
        ("vector", J::Arr(vector)),
        ("qangle", J::Arr(qangle)),
        ("quaternion", J::Arr(quaternion)),
        ("transform", J::Arr(transform)),
        ("rgba", J::Arr(rgba)),
        ("cvars", J::Arr(cvars)),
        ("game_event", J::Arr(game_event)),
        ("list_game_events", J::Arr(list_game_events)),
        ("listen_events", J::Arr(listen_events)),
        ("net_tick", J::Arr(net_tick)),
        ("net_string_cmd", J::Arr(net_string_cmd)),
        ("net_set_convar", J::Arr(net_set_convar)),
        ("net_signon_state", J::Arr(net_signon_state)),
        ("game_session_config", J::Arr(game_session_config)),
    ])
}

fn collect_demo_net_messages(path: &str) -> Vec<(u32, Vec<u8>)> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(_) => return Vec::new(),
    };
    if bytes.len() < 16 || &bytes[..8] != b"PBDEMS2\x00" {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut counts: [usize; 256] = [0; 256];
    let mut ptr = 16usize;
    while ptr + 3 <= bytes.len() {
        let mut p = ptr;
        let cmd = match read_bits::read_varint(&bytes, &mut p) {
            Ok(v) => v,
            Err(_) => break,
        };
        if read_bits::read_varint(&bytes, &mut p).is_err() {
            break;
        }
        let size = match read_bits::read_varint(&bytes, &mut p) {
            Ok(v) => v,
            Err(_) => break,
        };
        ptr = p;
        let msg_type = cmd & !64;
        let compressed = (cmd & 64) == 64;
        if size as usize > bytes.len() - ptr {
            break;
        }
        let payload = &bytes[ptr..ptr + size as usize];
        ptr += size as usize;
        if msg_type == 0 {
            break;
        }
        if msg_type != 7 && msg_type != 8 {
            continue;
        }
        let decompressed;
        let frame_bytes: &[u8] = if compressed {
            match snap::raw::Decoder::new().decompress_vec(payload) {
                Ok(v) => {
                    decompressed = v;
                    &decompressed
                }
                Err(_) => continue,
            }
        } else {
            payload
        };
        let packet = match CDemoPacket::decode(frame_bytes) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let Some(data) = packet.data else { continue };
        let mut r = Bitreader::new(data.as_ref());
        while r.bits_remaining().unwrap_or(0) > 8 {
            let mt = match r.read_u_bit_var() {
                Ok(v) => v,
                Err(_) => break,
            };
            let sz = match r.read_varint() {
                Ok(v) => v,
                Err(_) => break,
            };
            let msg_bytes = match r.read_n_bytes(sz as usize) {
                Ok(v) => v,
                Err(_) => break,
            };
            if mt != 44 && mt != 45 && mt != 55 {
                continue;
            }
            if counts[mt as usize] >= 3 || msg_bytes.len() > 8192 {
                continue;
            }
            let decoded_ok = match mt {
                44 => CsvcMsgCreateStringTable::decode(msg_bytes.as_slice()).is_ok(),
                45 => CsvcMsgUpdateStringTable::decode(msg_bytes.as_slice()).is_ok(),
                _ => CsvcMsgPacketEntities::decode(msg_bytes.as_slice()).is_ok(),
            };
            if decoded_ok {
                counts[mt as usize] += 1;
                out.push((mt, msg_bytes));
            }
        }
        if counts[44] >= 3 && counts[45] >= 3 && counts[55] >= 3 {
            break;
        }
    }
    out
}



fn entity_key(out: &mut String, name: &str) {
    out.push('"');
    push_escaped(out, name);
    out.push_str("\":");
}

fn entity_str_field(out: &mut String, name: &str, value: &str, comma: bool) {
    entity_key(out, name);
    out.push('"');
    push_escaped(out, value);
    out.push('"');
    if comma { out.push(','); }
}

fn entity_u64_field(out: &mut String, name: &str, value: u64, comma: bool) {
    entity_key(out, name);
    write!(out, "{}", value).unwrap();
    if comma { out.push(','); }
}


struct PacketEntCapture {
    tick: i32,
    frame_cmd: u8,
    is_fullpacket: bool,
    message_index: u32,
    bytes: Vec<u8>,
}

fn restricted_inputs<'a>(huf: &'a Vec<(u8, u8)>, friendly: &[String]) -> ParserInputs<'a> {
    let real = rm_user_friendly_names(&friendly.to_vec()).expect("friendly prop names");
    let mut og = ahash::AHashMap::default();
    for (r, f) in real.iter().zip(friendly.iter()) {
        og.insert(r.clone(), f.clone());
    }
    ParserInputs {
        wanted_players: vec![],
        real_name_to_og_name: og,
        wanted_player_props: real,
        wanted_other_props: vec![],
        wanted_events: vec![],
        collect_ticks: true,
        parse_voice: false,
        parse_ents: true,
        wanted_ticks: vec![],
        parse_projectiles: false,
        parse_grenades: false,
        parse_weapons: false,
        vector_props_as_lists: false,
        grenade_classes: None,
        list_props: false,
        only_convars: false,
        huffman_lookup_table: huf,
        order_by_steamid: false,
        wanted_prop_states: ahash::AHashMap::default(),
        fallback_bytes: None,
    }
}

fn find_prop_id(out: &DemoOutput, prop_name: &str, friendly: &str) -> Option<u32> {
    out.prop_controller
        .prop_infos
        .iter()
        .find(|p: &&PropInfo| p.prop_name == prop_name || p.prop_friendly_name == friendly)
        .map(|p| p.id)
}

fn col_len(col: Option<&PropColumn>) -> usize {
    match col {
        Some(c) => c.len(),
        None => 0,
    }
}

fn col_f32(col: Option<&PropColumn>, rows: usize, name: &str) -> Vec<Option<f32>> {
    match col.and_then(|c| c.data.as_ref()) {
        Some(VarVec::F32(v)) => {
            assert_eq!(v.len(), rows, "{name} row count");
            v.clone()
        }
        None => vec![None; rows],
        other => panic!("{name}: expected F32 column, got {:?}", other.map(std::mem::discriminant)),
    }
}

fn col_u64(col: Option<&PropColumn>, rows: usize, name: &str) -> Vec<Option<u64>> {
    match col.and_then(|c| c.data.as_ref()) {
        Some(VarVec::U64(v)) => {
            assert_eq!(v.len(), rows, "{name} row count");
            v.clone()
        }
        None => vec![None; rows],
        other => panic!("{name}: expected U64 column, got {:?}", other.map(std::mem::discriminant)),
    }
}

fn col_i32(col: Option<&PropColumn>, rows: usize, name: &str) -> Vec<Option<i32>> {
    match col.and_then(|c| c.data.as_ref()) {
        Some(VarVec::I32(v)) => {
            assert_eq!(v.len(), rows, "{name} row count");
            v.clone()
        }
        None => vec![None; rows],
        other => panic!("{name}: expected I32 column, got {:?}", other.map(std::mem::discriminant)),
    }
}

fn col_health(col: Option<&PropColumn>, rows: usize) -> (Vec<Option<i32>>, &'static str) {
    match col.and_then(|c| c.data.as_ref()) {
        Some(VarVec::I32(v)) => {
            assert_eq!(v.len(), rows, "health row count");
            (v.clone(), "i32")
        }
        Some(VarVec::U32(v)) => {
            assert_eq!(v.len(), rows, "health row count");
            (v.iter().map(|x| x.map(|v| v as i32)).collect(), "u32")
        }
        None => (vec![None; rows], "none"),
        other => panic!("health: unexpected column variant {:?}", other.map(std::mem::discriminant)),
    }
}

fn col_name(col: Option<&PropColumn>, rows: usize) -> Vec<Option<String>> {
    match col.and_then(|c| c.data.as_ref()) {
        Some(VarVec::StrDict(d)) => {
            assert_eq!(d.codes.len(), rows, "name row count");
            d.iter().map(|s| s.map(|s| s.to_string())).collect()
        }
        Some(VarVec::String(v)) => {
            assert_eq!(v.len(), rows, "name row count");
            v.clone()
        }
        None => vec![None; rows],
        other => panic!("name: unexpected column variant {:?}", other.map(std::mem::discriminant)),
    }
}



fn run_entities_bench(demo_path: &str) -> Result<(), String> {
    let bytes = fs::read(demo_path).map_err(|e| format!("read demo: {}", e))?;
    let huf = create_huffman_lookup_table();
    let friendly: Vec<String> = vec!["X", "Y", "Z", "health"]
        .into_iter()
        .map(|s| s.to_string())
        .collect();
    let run_once = || -> Result<(u64, u64), String> {
        let settings = restricted_inputs(&huf, &friendly);
        let mut parser = Parser::new(settings, ParsingMode::ForceSingleThreaded);
        let t0 = std::time::Instant::now();
        let out = parser
            .parse_demo(&bytes)
            .map_err(|e| format!("restricted parse failed: {:?}", e))?;
        let elapsed = t0.elapsed().as_nanos() as u64;
        let rows = col_len(out.df.get(&TICK_ID));
        if rows != 579_700 {
            return Err(format!("unexpected restricted row count {} (want 579700)", rows));
        }
        std::hint::black_box(&out.df);
        Ok((elapsed, rows as u64))
    };
    let (warm_ns, rows) = run_once()?;
    eprintln!("rust_entities_bench: warmup ns={} rows={}", warm_ns, rows);
    let mut times: Vec<u64> = Vec::with_capacity(5);
    for i in 0..5 {
        let (ns, r) = run_once()?;
        eprintln!("rust_entities_bench: run={} ns={} rows={}", i, ns, r);
        times.push(ns);
    }
    times.sort_unstable();
    eprintln!(
        "rust_entities_bench: min_ns={} median_ns={} max_ns={} rows={}",
        times[0], times[2], times[4], rows
    );
    Ok(())
}

fn capture_replay_context(demo: &[u8], huf: &Vec<(u8, u8)>) -> Result<(Vec<u8>, usize), String> {
    let friendly: Vec<String> = vec!["X", "Y", "Z", "health"]
        .into_iter()
        .map(|s| s.to_string())
        .collect();
    let settings = restricted_inputs(huf, &friendly);
    let parser = Parser::new(settings, ParsingMode::ForceSingleThreaded);
    let shared = parser
        .preparse(demo)
        .map_err(|e| format!("replay preparse failed: {:?}", e))?;
    let settings2 = restricted_inputs(huf, &friendly);
    let mut sp = SecondPassParser::new(&shared, &settings2, 16, true, None)
        .map_err(|e| format!("replay second pass init failed: {:?}", e))?;
    let mut sendtables: Vec<u8> = Vec::new();
    let mut classinfo: Vec<u8> = Vec::new();
    let mut baselines_snapshot: Option<Vec<(u32, Vec<u8>)>> = None;
    let mut ptr = 16usize;
    while ptr + 3 <= demo.len() {
        let mut p = ptr;
        let cmd = match read_bits::read_varint(demo, &mut p) {
            Ok(v) => v,
            Err(read_bits::DemoParserError::OutOfBytesError) => break,
            Err(e) => return Err(format!("replay frame cmd: {:?}", e)),
        };
        let _tick = match read_bits::read_varint(demo, &mut p) {
            Ok(v) => v,
            Err(read_bits::DemoParserError::OutOfBytesError) => break,
            Err(e) => return Err(format!("replay frame tick: {:?}", e)),
        };
        let size = match read_bits::read_varint(demo, &mut p) {
            Ok(v) => v as usize,
            Err(read_bits::DemoParserError::OutOfBytesError) => break,
            Err(e) => return Err(format!("replay frame size: {:?}", e)),
        };
        if p + size > demo.len() {
            return Err("replay frame payload past EOF".to_string());
        }
        let raw = &demo[p..p + size];
        ptr = p + size;
        let msg_type = cmd & !64;
        let compressed = (cmd & 64) == 64;
        if msg_type == 0 {
            break;
        }
        if msg_type != 4 && msg_type != 5 && msg_type != 7 && msg_type != 8 {
            continue;
        }
        let decompressed;
        let payload: &[u8] = if compressed {
            decompressed = snap::raw::Decoder::new()
                .decompress_vec(raw)
                .map_err(|e| format!("replay frame snappy: {}", e))?;
            &decompressed
        } else {
            raw
        };
        if msg_type == 4 {
            sendtables = payload.to_vec();
        } else if msg_type == 5 {
            classinfo = payload.to_vec();
        } else {
            let packet = CDemoPacket::decode(payload)
                .map_err(|e| format!("replay CDemoPacket: {}", e))?;
            let Some(data) = packet.data else { continue };
            let mut r = Bitreader::new(data.as_ref());
            while r.bits_remaining().unwrap_or(0) > 8 {
                let mt = r.read_u_bit_var().map_err(|e| format!("replay net type: {:?}", e))?;
                let sz = r.read_varint().map_err(|e| format!("replay net size: {:?}", e))?;
                let msg_bytes = r
                    .read_n_bytes(sz as usize)
                    .map_err(|e| format!("replay net bytes: {:?}", e))?;
                if mt == 44 {
                    sp.parse_create_stringtable(&msg_bytes)
                        .map_err(|e| format!("replay create_stringtable: {:?}", e))?;
                } else if mt == 45 {
                    sp.update_string_table(&msg_bytes)
                        .map_err(|e| format!("replay update_stringtable: {:?}", e))?;
                } else if mt == 51 {
                    sp.string_tables.clear();
                } else if mt == 55 {
                    let mut entries: Vec<(u32, Vec<u8>)> =
                        sp.baselines.iter().map(|(k, v)| (*k, v.clone())).collect();
                    entries.sort_by_key(|(k, _)| *k);
                    baselines_snapshot = Some(entries);
                    break;
                }
            }
            if baselines_snapshot.is_some() {
                break;
            }
        }
    }
    let entries = baselines_snapshot.ok_or_else(|| "replay: no svc_PacketEntities message found".to_string())?;
    if sendtables.is_empty() || classinfo.is_empty() {
        return Err("replay: missing sendtables/classinfo frame".to_string());
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"BREP0001");
    out.extend_from_slice(&(sendtables.len() as u32).to_le_bytes());
    out.extend_from_slice(&sendtables);
    out.extend_from_slice(&(classinfo.len() as u32).to_le_bytes());
    out.extend_from_slice(&classinfo);
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (k, v) in &entries {
        out.extend_from_slice(&k.to_le_bytes());
        out.extend_from_slice(&(v.len() as u32).to_le_bytes());
        out.extend_from_slice(v);
    }
    Ok((out, entries.len()))
}


struct SparseOracleRow {
    flags: u8,
    tick: u32,
    steamid: u64,
    entity_id: i32,
    name_code: u32,
    x_bits: u32,
    y_bits: u32,
    z_bits: u32,
    health: i32,
}

fn write_entities_sparse_oracle(out_path: &str, demo_path: &str) -> Result<(), String> {
    let bytes = fs::read(demo_path).map_err(|e| format!("read demo: {}", e))?;
    let huf = create_huffman_lookup_table();
    let friendly: Vec<String> = vec!["X", "Y", "Z", "health"]
        .into_iter()
        .map(|s| s.to_string())
        .collect();
    let pre_settings = restricted_inputs(&huf, &friendly);
    let parser = Parser::new(pre_settings, ParsingMode::ForceSingleThreaded);
    let shared = parser
        .preparse(&bytes)
        .map_err(|e| format!("restricted preparse failed: {:?}", e))?;
    let settings = restricted_inputs(&huf, &friendly);
    let mut sp = SecondPassParser::new(&shared, &settings, 16, true, None)
        .map_err(|e| format!("second pass init failed: {:?}", e))?;
    sp.start(&bytes)
        .map_err(|e| format!("restricted parse failed: {:?}", e))?;

    let mut ordered_players: Vec<(u64, i32)> = Vec::new();
    let mut identity_keys: std::collections::HashSet<(u64, i32)> = std::collections::HashSet::new();
    let mut zero_identities: std::collections::HashSet<i32> = std::collections::HashSet::new();
    for p in sp.players.values() {
        let sid = p.steamid.unwrap_or(0);
        let eid = p.controller_entid.or(p.player_entity_id).unwrap_or(-1);
        let key = (sid, eid);
        if !identity_keys.insert(key) {
            return Err(format!(
                "duplicate derived identity key (steamid={}, entity_id={}); sparse oracle derivation is ambiguous",
                sid, eid
            ));
        }
        if sid == 0 && !zero_identities.insert(eid) {
            return Err(format!(
                "duplicate derived identity key for steamid == 0 (entity_id={}); sparse oracle derivation is ambiguous",
                eid
            ));
        }
        ordered_players.push(key);
    }
    if ordered_players.is_empty() {
        return Err("no players in restricted parse; sparse oracle derivation cannot verify ordering".to_string());
    }

    let out = &sp.output;
    let want_health_name = "CCSPlayerPawn.m_iHealth";
    let health_id = sp
        .prop_controller
        .prop_infos
        .iter()
        .find(|p| p.prop_name == want_health_name || p.prop_friendly_name == "health")
        .map(|p| p.id)
        .ok_or_else(|| "health prop id missing".to_string())?;
    let tick_col = out.get(&TICK_ID);
    let rows = col_len(tick_col);
    let tick = col_i32(tick_col, rows, "tick");
    let steamid_col = out.get(&STEAMID_ID);
    let steamid = col_u64(steamid_col, rows, "steamid");
    let x = col_f32(out.get(&PLAYER_X_ID), rows, "X");
    let y = col_f32(out.get(&PLAYER_Y_ID), rows, "Y");
    let z = col_f32(out.get(&PLAYER_Z_ID), rows, "Z");
    let (health, health_variant) = col_health(out.get(&health_id), rows);
    if health_variant != "i32" {
        return Err(format!("unsupported health variant {}", health_variant));
    }
    let name = col_name(out.get(&NAME_ID), rows);

    let n_players = ordered_players.len();
    let mut expected_tick: Option<i32> = None;
    let mut row_in_tick: usize = 0;
    let mut prev_tick: Option<i32> = None;
    for i in 0..rows {
        let t = tick[i].ok_or_else(|| format!("missing tick at row {}", i))?;
        if let Some(pt) = prev_tick {
            if t < pt {
                return Err(format!(
                    "per-tick ordering assumption failed: tick decreases from {} to {} at row {}",
                    pt, t, i
                ));
            }
        }
        if expected_tick != Some(t) {
            if let Some(pt) = expected_tick {
                if row_in_tick != n_players {
                    return Err(format!(
                        "per-tick ordering assumption failed: tick {} had {} rows, expected {}",
                        pt, row_in_tick, n_players
                    ));
                }
            }
            expected_tick = Some(t);
            row_in_tick = 0;
        }
        if row_in_tick >= n_players {
            return Err(format!(
                "per-tick ordering assumption failed: tick {} has more than {} rows",
                t, n_players
            ));
        }
        let sid = steamid[i].unwrap_or(0);
        let (expected_sid, _) = ordered_players[row_in_tick];
        if sid != expected_sid {
            return Err(format!(
                "per-tick ordering assumption failed at row {} (tick {}, offset {}): steamid {} != expected {}",
                i, t, row_in_tick, sid, expected_sid
            ));
        }
        row_in_tick += 1;
        prev_tick = Some(t);
    }
    if expected_tick.is_some() && row_in_tick != n_players {
        return Err(format!(
            "per-tick ordering assumption failed: final tick had {} rows, expected {}",
            row_in_tick, n_players
        ));
    }

    let mut names: Vec<String> = Vec::new();
    let mut name_index: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    let mut name_codes: Vec<u32> = Vec::with_capacity(rows);
    for n in &name {
        match n {
            Some(s) => {
                let code = *name_index.entry(s.clone()).or_insert_with(|| {
                    let c = names.len() as u32;
                    names.push(s.clone());
                    c
                });
                name_codes.push(code);
            }
            None => name_codes.push(u32::MAX),
        }
    }

    let mut states: std::collections::HashMap<(u64, i32), (u8, u32, u32, u32, u32, i32)> =
        std::collections::HashMap::new();
    let mut records: Vec<SparseOracleRow> = Vec::new();
    let mut deriv_tick: Option<i32> = None;
    let mut deriv_row_in_tick: usize = 0;
    for i in 0..rows {
        let t = tick[i].unwrap_or(0);
        if deriv_tick != Some(t) {
            deriv_tick = Some(t);
            deriv_row_in_tick = 0;
        }
        if deriv_row_in_tick >= ordered_players.len() {
            return Err(format!(
                "per-tick ordering assumption failed during derivation at row {} (tick {})",
                i, t
            ));
        }
        let sid = steamid[i].unwrap_or(0);
        let (expected_sid, eid) = ordered_players[deriv_row_in_tick];
        if sid != expected_sid {
            return Err(format!(
                "per-tick ordering assumption failed during derivation at row {} (tick {}, offset {}): steamid {} != expected {}",
                i, t, deriv_row_in_tick, sid, expected_sid
            ));
        }
        deriv_row_in_tick += 1;
        let tick_u = t as u32;
        let mut flags: u8 = 0;
        let name_code = if name[i].is_some() {
            flags |= 1;
            name_codes[i]
        } else {
            u32::MAX
        };
        let x_bits = if x[i].is_some() {
            flags |= 2;
            x[i].unwrap().to_bits()
        } else {
            0
        };
        let y_bits = if y[i].is_some() {
            flags |= 4;
            y[i].unwrap().to_bits()
        } else {
            0
        };
        let z_bits = if z[i].is_some() {
            flags |= 8;
            z[i].unwrap().to_bits()
        } else {
            0
        };
        let h_val = if health[i].is_some() {
            flags |= 16;
            health[i].unwrap()
        } else {
            0
        };
        let key = (sid, eid);
        let state = (flags, name_code, x_bits, y_bits, z_bits, h_val);
        if states.get(&key) == Some(&state) {
            continue;
        }
        states.insert(key, state);
        records.push(SparseOracleRow {
            flags,
            tick: tick_u,
            steamid: sid,
            entity_id: eid,
            name_code,
            x_bits,
            y_bits,
            z_bits,
            health: h_val,
        });
    }

    let mut out_bytes = Vec::new();
    out_bytes.extend_from_slice(b"BSPR0001");
    out_bytes.extend_from_slice(&(records.len() as u64).to_le_bytes());
    out_bytes.extend_from_slice(&(names.len() as u32).to_le_bytes());
    for n in &names {
        out_bytes.extend_from_slice(&(n.len() as u32).to_le_bytes());
        out_bytes.extend_from_slice(n.as_bytes());
    }
    for r in &records {
        out_bytes.push(r.flags);
        out_bytes.extend_from_slice(&r.tick.to_le_bytes());
        out_bytes.extend_from_slice(&r.steamid.to_le_bytes());
        out_bytes.extend_from_slice(&r.entity_id.to_le_bytes());
        out_bytes.extend_from_slice(&r.name_code.to_le_bytes());
        out_bytes.extend_from_slice(&r.x_bits.to_le_bytes());
        out_bytes.extend_from_slice(&r.y_bits.to_le_bytes());
        out_bytes.extend_from_slice(&r.z_bits.to_le_bytes());
        out_bytes.extend_from_slice(&r.health.to_le_bytes());
    }
    fs::write(out_path, &out_bytes).map_err(|e| format!("write sparse oracle: {}", e))?;
    eprintln!(
        "wrote entities sparse oracle: {} rows, {} names -> {}",
        records.len(),
        names.len(),
        out_path
    );
    Ok(())
}

fn write_entities_golden(out_dir: &std::path::Path, demo_path: &str) -> Result<(), String> {
    let bytes = fs::read(demo_path).map_err(|e| format!("read demo: {}", e))?;
    let huf = create_huffman_lookup_table();
    let friendly: Vec<String> = vec!["X", "Y", "Z", "health"]
        .into_iter()
        .map(|s| s.to_string())
        .collect();
    let want_health_name = "CCSPlayerPawn.m_iHealth";
    let settings = restricted_inputs(&huf, &friendly);
    let mut parser = Parser::new(settings, ParsingMode::ForceSingleThreaded);
    let out = parser
        .parse_demo(&bytes)
        .map_err(|e| format!("restricted parse failed: {:?}", e))?;

    let health_id = find_prop_id(&out, want_health_name, "health")
        .ok_or_else(|| "health prop id missing".to_string())?;
    let tick_col = out.df.get(&TICK_ID);
    let rows = col_len(tick_col);
    let tick = col_i32(tick_col, rows, "tick");
    let steamid_col = out.df.get(&STEAMID_ID);
    let steamid = col_u64(steamid_col, rows, "steamid");
    let x = col_f32(out.df.get(&PLAYER_X_ID), rows, "X");
    let y = col_f32(out.df.get(&PLAYER_Y_ID), rows, "Y");
    let z = col_f32(out.df.get(&PLAYER_Z_ID), rows, "Z");
    let (health, health_variant) = col_health(out.df.get(&health_id), rows);
    let name = col_name(out.df.get(&NAME_ID), rows);

    let mut names: Vec<String> = Vec::new();
    let mut name_index: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    let mut name_codes: Vec<u32> = Vec::with_capacity(rows);
    for n in &name {
        match n {
            Some(s) => {
                let code = *name_index.entry(s.clone()).or_insert_with(|| {
                    let c = names.len() as u32;
                    names.push(s.clone());
                    c
                });
                name_codes.push(code);
            }
            None => name_codes.push(u32::MAX),
        }
    }
    assert_eq!(steamid.len(), rows);
    assert_eq!(x.len(), rows);
    assert_eq!(y.len(), rows);
    assert_eq!(z.len(), rows);
    assert_eq!(health.len(), rows);

    let captures = capture_packet_entities(&bytes)?;
    let (replay_context, replay_baseline_count) = capture_replay_context(&bytes, &huf)?;
    fs::create_dir_all(out_dir).map_err(|e| format!("create out dir: {}", e))?;
    fs::write(out_dir.join("replay_context.bin"), &replay_context)
        .map_err(|e| format!("write replay_context.bin: {}", e))?;

    let mut dense = Vec::with_capacity(8 + 8 + 4 + names.iter().map(|n| 4 + n.len()).sum::<usize>() + rows * 33);
    dense.extend_from_slice(b"BDEMPD01");
    dense.extend_from_slice(&(rows as u64).to_le_bytes());
    dense.extend_from_slice(&(names.len() as u32).to_le_bytes());
    for n in &names {
        dense.extend_from_slice(&(n.len() as u32).to_le_bytes());
        dense.extend_from_slice(n.as_bytes());
    }
    for i in 0..rows {
        let mut flags: u8 = 0;
        if name[i].is_some() { flags |= 1; }
        if x[i].is_some() { flags |= 2; }
        if y[i].is_some() { flags |= 4; }
        if z[i].is_some() { flags |= 8; }
        if health[i].is_some() { flags |= 16; }
        dense.push(flags);
        dense.extend_from_slice(&tick[i].unwrap_or(0).to_le_bytes());
        dense.extend_from_slice(&steamid[i].unwrap_or(0).to_le_bytes());
        dense.extend_from_slice(&name_codes[i].to_le_bytes());
        dense.extend_from_slice(&x[i].unwrap_or(0.0f32).to_bits().to_le_bytes());
        dense.extend_from_slice(&y[i].unwrap_or(0.0f32).to_bits().to_le_bytes());
        dense.extend_from_slice(&z[i].unwrap_or(0.0f32).to_bits().to_le_bytes());
        dense.extend_from_slice(&health[i].unwrap_or(0).to_le_bytes());
    }
    let dense_snappy = snap::raw::Encoder::new()
        .compress_vec(&dense)
        .map_err(|e| format!("compress dense golden: {}", e))?;
    fs::write(out_dir.join("dense.bin.snappy"), &dense_snappy)
        .map_err(|e| format!("write dense.bin.snappy: {}", e))?;
    fs::write(out_dir.join("dense.bin"), &dense).map_err(|e| format!("write dense.bin: {}", e))?;

    let write_packet_blobs = |path: &std::path::Path, caps: &[PacketEntCapture]| -> Result<(), String> {
        let mut blobs = Vec::new();
        blobs.extend_from_slice(b"BPEV0001");
        blobs.extend_from_slice(&(caps.len() as u32).to_le_bytes());
        for c in caps {
            blobs.extend_from_slice(&c.tick.to_le_bytes());
            blobs.push(c.frame_cmd);
            blobs.push(if c.is_fullpacket { 1 } else { 0 });
            blobs.extend_from_slice(&c.message_index.to_le_bytes());
            blobs.extend_from_slice(&(c.bytes.len() as u32).to_le_bytes());
            blobs.extend_from_slice(&c.bytes);
        }
        fs::write(path, &blobs).map_err(|e| format!("write {}: {}", path.display(), e))
    };
    write_packet_blobs(&out_dir.join("packet_entities.bin"), &captures)?;
    let sample_n = captures.len().min(32);
    write_packet_blobs(&out_dir.join("packet_entities_sample.bin"), &captures[..sample_n])?;

    let mut meta = String::new();
    meta.push_str("{\"version\":1,");
    entity_str_field(&mut meta, "dense_file", "dense.bin.snappy", true);
    entity_u64_field(&mut meta, "dense_compressed", 1, true);
    entity_u64_field(&mut meta, "dense_raw_bytes", dense.len() as u64, true);
    entity_u64_field(&mut meta, "dense_compressed_bytes", dense_snappy.len() as u64, true);
    entity_str_field(&mut meta, "dense_raw_file", "dense.bin", true);
    entity_str_field(&mut meta, "packet_entities_file", "packet_entities.bin", true);
    entity_str_field(&mut meta, "packet_entities_sample_file", "packet_entities_sample.bin", true);
    entity_u64_field(&mut meta, "packet_entities_sample_messages", sample_n as u64, true);
    entity_str_field(&mut meta, "replay_context_file", "replay_context.bin", true);
    entity_u64_field(&mut meta, "replay_context_bytes", replay_context.len() as u64, true);
    entity_u64_field(&mut meta, "replay_baseline_count", replay_baseline_count as u64, true);
    entity_u64_field(&mut meta, "row_count", rows as u64, true);
    entity_str_field(&mut meta, "health_variant", health_variant, true);
    entity_u64_field(&mut meta, "name_count", names.len() as u64, true);
    entity_key(&mut meta, "names");
    meta.push('[');
    for (i, n) in names.iter().enumerate() {
        if i > 0 { meta.push(','); }
        meta.push('"');
        push_escaped(&mut meta, n);
        meta.push('"');
    }
    meta.push_str("],");
    entity_u64_field(&mut meta, "packet_entity_messages", captures.len() as u64, true);
    let total_pe_bytes: usize = captures.iter().map(|c| c.bytes.len()).sum();
    entity_u64_field(&mut meta, "packet_entity_bytes", total_pe_bytes as u64, true);
    entity_u64_field(&mut meta, "prop_infos_len", out.prop_controller.prop_infos.len() as u64, false);
    meta.push_str("}\n");
    fs::write(out_dir.join("manifest.json"), &meta).map_err(|e| format!("write manifest: {}", e))?;
    eprintln!(
        "wrote entities golden: {} rows, {} names, {} packet-entity messages ({} bytes), dense {} bytes -> {} (snappy {} bytes), sample {} messages -> {}",
        rows,
        names.len(),
        captures.len(),
        total_pe_bytes,
        dense.len(),
        out_dir.display(),
        dense_snappy.len(),
        sample_n,
        out_dir.display()
    );
    Ok(())
}

fn capture_packet_entities(bytes: &[u8]) -> Result<Vec<PacketEntCapture>, String> {
    if bytes.len() < 16 || &bytes[..8] != b"PBDEMS2\0" {
        return Err("not a PBDEMS2 demo".to_string());
    }
    let mut out = Vec::new();
    let mut ptr = 16usize;
    let mut message_index = 0u32;
    while ptr + 3 <= bytes.len() {
        let mut p = ptr;
        let cmd = match read_bits::read_varint(bytes, &mut p) {
            Ok(v) => v,
            Err(_) => break,
        };
        let tick = match read_bits::read_varint(bytes, &mut p) {
            Ok(v) => v as i32,
            Err(_) => break,
        };
        let size = match read_bits::read_varint(bytes, &mut p) {
            Ok(v) => v as usize,
            Err(_) => break,
        };
        if p + size > bytes.len() {
            break;
        }
        let raw = &bytes[p..p + size];
        ptr = p + size;
        let msg_type = cmd & !64;
        let compressed = (cmd & 64) == 64;
        if msg_type == 0 {
            break;
        }
        if msg_type != 7 && msg_type != 8 && msg_type != 13 {
            continue;
        }
        let decompressed;
        let payload: &[u8] = if compressed {
            match snap::raw::Decoder::new().decompress_vec(raw) {
                Ok(v) => {
                    decompressed = v;
                    &decompressed
                }
                Err(_) => continue,
            }
        } else {
            raw
        };
        let packet_data: Option<Vec<u8>> = if msg_type == 13 {
            match CDemoFullPacket::decode(payload) {
                Ok(fp) => fp.packet.as_ref().and_then(|p| p.data.as_ref()).map(|b| b.to_vec()),
                Err(_) => None,
            }
        } else {
            match CDemoPacket::decode(payload) {
                Ok(pk) => pk.data.as_ref().map(|b| b.to_vec()),
                Err(_) => None,
            }
        };
        let Some(data) = packet_data else { continue };
        let mut r = Bitreader::new(&data);
        while r.bits_remaining().unwrap_or(0) > 8 {
            let mt = match r.read_u_bit_var() {
                Ok(v) => v,
                Err(_) => break,
            };
            let sz = match r.read_varint() {
                Ok(v) => v,
                Err(_) => break,
            };
            let msg_bytes = match r.read_n_bytes(sz as usize) {
                Ok(v) => v,
                Err(_) => break,
            };
            if mt == 55 {
                out.push(PacketEntCapture {
                    tick,
                    frame_cmd: msg_type as u8,
                    is_fullpacket: msg_type == 13,
                    message_index,
                    bytes: msg_bytes,
                });
                message_index += 1;
            }
        }
    }
    Ok(out)
}


// ---------------------------------------------------------------------------
// decoder-values fixture generator (task #64)
// ---------------------------------------------------------------------------

struct QfSpec {
    bit_count: u32,
    flags: i32,
    low: f32,
    high: f32,
}

#[derive(Clone, PartialEq)]
enum SnapVal {
    Bool(bool),
    U32(u32),
    I32(i32),
    F32(u32),
    U64(u64),
    Str(Vec<u8>),
    VecXYZ([u32; 3]),
    Other(String),
}

impl SnapVal {
    fn from_variant(v: &DecVariant) -> SnapVal {
        match v {
            DecVariant::Bool(b) => SnapVal::Bool(*b),
            DecVariant::U32(x) => SnapVal::U32(*x),
            DecVariant::I32(x) => SnapVal::I32(*x),
            DecVariant::F32(x) => SnapVal::F32(x.to_bits()),
            DecVariant::U64(x) => SnapVal::U64(*x),
            DecVariant::String(s) => SnapVal::Str(s.as_bytes().to_vec()),
            DecVariant::VecXYZ(v) => SnapVal::VecXYZ([v[0].to_bits(), v[1].to_bits(), v[2].to_bits()]),
            other => SnapVal::Other(format!("{:?}", other)),
        }
    }
    fn to_j_obj_fields(&self) -> Vec<(&'static str, J)> {
        match self {
            SnapVal::Bool(b) => vec![("kind", js("Bool")), ("bv", jb(*b))],
            SnapVal::U32(x) => vec![("kind", js("U32")), ("u32v", ji(*x))],
            SnapVal::I32(x) => vec![("kind", js("I32")), ("i32v", ji(*x))],
            SnapVal::F32(bits) => vec![("kind", js("F32")), ("f32_bits", ji(*bits))],
            SnapVal::U64(x) => vec![("kind", js("U64")), ("u64v", ji(*x))],
            SnapVal::Str(bytes) => vec![("kind", js("String")), ("str_hex", js(&hex(bytes)))],
            SnapVal::VecXYZ(bits) => vec![
                ("kind", js("VecXYZ")),
                ("vecx", ji(bits[0])),
                ("vecy", ji(bits[1])),
                ("vecz", ji(bits[2])),
            ],
            SnapVal::Other(s) => vec![("kind", js("Other")), ("debug", js(s))],
        }
    }
}

fn dec_err_name(e: &DecError) -> &'static str {
    match e {
        DecError::OutOfBytesError => "OutOfBytesError",
        DecError::MalformedMessage => "MalformedMessage",
        DecError::FailedByteRead(_) => "FailedByteRead",
        DecError::IllegalPathOp => "IllegalPathOp",
        DecError::FieldNoDecoder => "FieldNoDecoder",
        DecError::EntityNotFound => "EntityNotFound",
        DecError::ClassNotFound => "ClassNotFound",
        DecError::UnknownPathOP => "UnknownPathOp",
        DecError::StringTableNotFound => "StringTableNotFound",
        _ => "Other",
    }
}

fn decoder_kind_name(dec: &Decoder) -> &'static str {
    match dec {
        Decoder::QuantalizedFloatDecoder(_) => "QuantizedFloat",
        Decoder::Qangle3Decoder(_) => "Qangle3",
        Decoder::VectorNormalDecoder => "VectorNormal",
        Decoder::VectorNoscaleDecoder => "VectorNoscale",
        Decoder::VectorFloatCoordDecoder => "VectorFloatCoord",
        Decoder::Unsigned64Decoder => "Unsigned64",
        Decoder::CentityHandleDecoder => "CentityHandle",
        Decoder::NoscaleDecoder => "Noscale",
        Decoder::BooleanDecoder => "Boolean",
        Decoder::StringDecoder => "String",
        Decoder::SignedDecoder => "Signed",
        Decoder::UnsignedDecoder => "Unsigned",
        Decoder::ComponentDecoder => "Component",
        Decoder::FloatCoordDecoder => "FloatCoord",
        Decoder::FloatSimulationTimeDecoder => "FloatSimulationTime",
        Decoder::Fixed64Decoder => "Fixed64",
        Decoder::Fixed8Decoder => "Fixed8",
        Decoder::Fixed8SignedDecoder => "Fixed8Signed",
        Decoder::Fixed8Unsigned64Decoder => "Fixed8Unsigned64",
        Decoder::QanglePitchYawDecoder => "QanglePitchYaw",
        Decoder::QangleVarDecoder => "QangleVar",
        Decoder::BaseDecoder => "Base",
        Decoder::AmmoDecoder => "Ammo",
        Decoder::QanglePresDecoder => "QanglePres",
        Decoder::GameModeRulesDecoder => "GameModeRules",
        Decoder::BinaryBlockDecoder => "BinaryBlock",
    }
}

fn decoder_spec_j(dec: &Decoder, qf: &Option<QfSpec>) -> J {
    let mut fields: Vec<(&'static str, J)> = Vec::new();
    match dec {
        Decoder::QuantalizedFloatDecoder(idx) => {
            fields.push(("name", js("QuantizedFloat")));
            fields.push(("qf_idx", ji(*idx)));
        }
        Decoder::Qangle3Decoder(bits) => {
            fields.push(("name", js("Qangle3")));
            fields.push(("qbits", ji(*bits)));
        }
        Decoder::VectorNormalDecoder => fields.push(("name", js("VectorNormal"))),
        Decoder::VectorNoscaleDecoder => fields.push(("name", js("VectorNoscale"))),
        Decoder::VectorFloatCoordDecoder => fields.push(("name", js("VectorFloatCoord"))),
        Decoder::Unsigned64Decoder => fields.push(("name", js("Unsigned64"))),
        Decoder::CentityHandleDecoder => fields.push(("name", js("CentityHandle"))),
        Decoder::NoscaleDecoder => fields.push(("name", js("Noscale"))),
        Decoder::BooleanDecoder => fields.push(("name", js("Boolean"))),
        Decoder::StringDecoder => fields.push(("name", js("String"))),
        Decoder::SignedDecoder => fields.push(("name", js("Signed"))),
        Decoder::UnsignedDecoder => fields.push(("name", js("Unsigned"))),
        Decoder::ComponentDecoder => fields.push(("name", js("Component"))),
        Decoder::FloatCoordDecoder => fields.push(("name", js("FloatCoord"))),
        Decoder::FloatSimulationTimeDecoder => fields.push(("name", js("FloatSimulationTime"))),
        Decoder::Fixed64Decoder => fields.push(("name", js("Fixed64"))),
        Decoder::Fixed8Decoder => fields.push(("name", js("Fixed8"))),
        Decoder::Fixed8SignedDecoder => fields.push(("name", js("Fixed8Signed"))),
        Decoder::Fixed8Unsigned64Decoder => fields.push(("name", js("Fixed8Unsigned64"))),
        Decoder::QanglePitchYawDecoder => fields.push(("name", js("QanglePitchYaw"))),
        Decoder::QangleVarDecoder => fields.push(("name", js("QangleVar"))),
        Decoder::BaseDecoder => fields.push(("name", js("Base"))),
        Decoder::AmmoDecoder => fields.push(("name", js("Ammo"))),
        Decoder::QanglePresDecoder => fields.push(("name", js("QanglePres"))),
        Decoder::GameModeRulesDecoder => fields.push(("name", js("GameModeRules"))),
        Decoder::BinaryBlockDecoder => fields.push(("name", js("BinaryBlock"))),
    }
    if let Some(q) = qf {
        fields.push((
            "qf",
            J::Obj(vec![
                ("bit_count", ji(q.bit_count)),
                ("flags", ji(q.flags)),
                ("low_bits", ji(q.low.to_bits())),
                ("high_bits", ji(q.high.to_bits())),
            ]),
        ));
    }
    J::Obj(fields)
}

fn variant_value_j(v: &DecVariant) -> Vec<(&'static str, J)> {
    match v {
        DecVariant::Bool(b) => vec![("kind", js("Bool")), ("bv", jb(*b))],
        DecVariant::U32(x) => vec![("kind", js("U32")), ("u32v", ji(*x))],
        DecVariant::I32(x) => vec![("kind", js("I32")), ("i32v", ji(*x))],
        DecVariant::F32(x) => vec![("kind", js("F32")), ("f32_bits", ji(x.to_bits()))],
        DecVariant::U64(x) => vec![("kind", js("U64")), ("u64v", ji(*x))],
        DecVariant::String(s) => vec![("kind", js("String")), ("str_hex", js(&hex(s.as_bytes())))],
        DecVariant::VecXYZ(v) => vec![
            ("kind", js("VecXYZ")),
            ("vecx", ji(v[0].to_bits())),
            ("vecy", ji(v[1].to_bits())),
            ("vecz", ji(v[2].to_bits())),
        ],
        _ => vec![("kind", js("Other"))],
    }
}

fn decoder_case_j(name: &str, data: &[u8], dec: &Decoder, qfm: &QfMapper, qf: &Option<QfSpec>) -> J {
    let mut br = DecBitreader::new(data);
    let res = br.decode(dec, qfm);
    let bit_pos = br.bit_pos() as u64;
    let rem = br.bits_remaining().unwrap_or(0) as u64;
    let mut fields: Vec<(&'static str, J)> = vec![
        ("name", js(name)),
        ("data_hex", js(&hex(data))),
        ("decoder", decoder_spec_j(dec, qf)),
        ("bit_pos", ji(bit_pos)),
        ("bits_remaining", ji(rem)),
    ];
    match res {
        Ok(v) => {
            fields.push(("ok", jb(true)));
            for (k, val) in variant_value_j(&v) {
                fields.push((k, val));
            }
        }
        Err(e) => {
            fields.push(("ok", jb(false)));
            fields.push(("error", js(dec_err_name(&e))));
        }
    }
    J::Obj(fields)
}

fn build_decoder_cases() -> Vec<J> {
    let mut cases: Vec<J> = Vec::new();
    let datas: Vec<(&str, Vec<u8>)> = vec![
        ("empty", vec![]),
        ("zero", vec![0x00]),
        ("ff", vec![0xff]),
        ("mixed", vec![0x5a, 0xa5, 0x3c]),
        ("seq", vec![0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c]),
        ("eight", vec![0x53, 0xc8, 0x91, 0xf2, 0x77, 0x04, 0xa5, 0x32]),
        ("specials", vec![0xc3, 0x28, 0x00, 0x03, 0x41, 0x42, 0x43, 0x10, 0x41]),
    ];
    let qf_specs: Vec<QfSpec> = vec![
        QfSpec { bit_count: 8, flags: 0, low: 0.0, high: 1.0 },
        QfSpec { bit_count: 8, flags: 1, low: 0.0, high: 1.0 },
        QfSpec { bit_count: 8, flags: 2, low: 0.0, high: 1.0 },
        QfSpec { bit_count: 8, flags: 4, low: -64.0, high: 64.0 },
        QfSpec { bit_count: 10, flags: 5, low: -4.0, high: 12.0 },
        QfSpec { bit_count: 18, flags: 4, low: -4096.0, high: 4096.0 },
        QfSpec { bit_count: 11, flags: 8, low: -1.0, high: 63.0 },
        QfSpec { bit_count: 15, flags: 1, low: 0.0, high: 1024.0 },
        QfSpec { bit_count: 16, flags: 2, low: 0.0, high: 1024.0 },
        QfSpec { bit_count: 7, flags: 1, low: 0.0, high: 360.0 },
        QfSpec { bit_count: 13, flags: 2, low: -25.0, high: 25.0 },
        QfSpec { bit_count: 20, flags: 4, low: 0.0, high: 128.0 },
        QfSpec { bit_count: 31, flags: 0, low: -1.0, high: 1.0 },
        QfSpec { bit_count: 5, flags: 0, low: 0.0, high: 100.0 },
        QfSpec { bit_count: 1, flags: 0, low: 0.0, high: 1.0 },
        QfSpec { bit_count: 8, flags: -8, low: 0.0, high: 1.0 },
        QfSpec { bit_count: 15, flags: 3, low: -2.0, high: 2.0 },
        QfSpec { bit_count: 10, flags: 6, low: -10.0, high: 10.0 },
        QfSpec { bit_count: 12, flags: 7, low: 0.0, high: 255.0 },
        QfSpec { bit_count: 14, flags: 12, low: 1.0, high: 7.0 },
        QfSpec { bit_count: 4, flags: 0, low: 0.0, high: 0.0 },
        QfSpec { bit_count: 17, flags: 0, low: 5.0, high: 5.0 },
    ];
    for (qi, q) in qf_specs.iter().enumerate() {
        let qf = QuantalizedFloat::new(q.bit_count, Some(q.flags), Some(q.low), Some(q.high));
        let mut map = AhashMap::default();
        map.insert(0u32, qf);
        let qfm = QfMapper { idx: 1, map };
        let dec = Decoder::QuantalizedFloatDecoder(0);
        for (dn, data) in &datas {
            let name = format!("qf{}_{}", qi, dn);
            let qopt = Some(QfSpec {
                bit_count: q.bit_count,
                flags: q.flags,
                low: q.low,
                high: q.high,
            });
            cases.push(decoder_case_j(&name, data, &dec, &qfm, &qopt));
        }
    }
    let empty_map = QfMapper { idx: 0, map: AhashMap::default() };
    let simple: Vec<(&str, Decoder)> = vec![
        ("noscale", Decoder::NoscaleDecoder),
        ("float_sim_time", Decoder::FloatSimulationTimeDecoder),
        ("unsigned", Decoder::UnsignedDecoder),
        ("signed", Decoder::SignedDecoder),
        ("vector_noscale", Decoder::VectorNoscaleDecoder),
        ("boolean", Decoder::BooleanDecoder),
        ("component", Decoder::ComponentDecoder),
        ("float_coord", Decoder::FloatCoordDecoder),
        ("string", Decoder::StringDecoder),
        ("qangle_pitch_yaw", Decoder::QanglePitchYawDecoder),
        ("qangle_var", Decoder::QangleVarDecoder),
        ("vector_normal", Decoder::VectorNormalDecoder),
        ("unsigned64", Decoder::Unsigned64Decoder),
        ("fixed64", Decoder::Fixed64Decoder),
        ("fixed8", Decoder::Fixed8Decoder),
        ("fixed8_signed", Decoder::Fixed8SignedDecoder),
        ("fixed8_unsigned64", Decoder::Fixed8Unsigned64Decoder),
        ("vector_float_coord", Decoder::VectorFloatCoordDecoder),
        ("ammo", Decoder::AmmoDecoder),
        ("qangle_pres", Decoder::QanglePresDecoder),
        ("game_mode_rules", Decoder::GameModeRulesDecoder),
        ("centity_handle", Decoder::CentityHandleDecoder),
        ("base", Decoder::BaseDecoder),
    ];
    for (sn, dec) in &simple {
        for (dn, data) in &datas {
            let name = format!("{}_{}", sn, dn);
            cases.push(decoder_case_j(&name, data, dec, &empty_map, &None));
        }
    }
    {
        let bin_cases: Vec<(&str, Vec<u8>)> = vec![
            ("zero", vec![0x00]),
            ("one", vec![0x01, 0x41, 0x00]),
            ("three", vec![0x03, 0x41, 0x42, 0x7f, 0x00]),
            ("two", vec![0x02, 0xc3, 0x28, 0x00]),
            ("five", vec![0x05, 0x00, 0x01, 0x02, 0x03, 0x04, 0x00]),
        ];
        for (dn, data) in &bin_cases {
            let name = format!("binary_block_{}", dn);
            cases.push(decoder_case_j(&name, data, &Decoder::BinaryBlockDecoder, &empty_map, &None));
        }
    }
    for bits in [0u8, 1, 8, 13, 32, 64] {
        let dec = Decoder::Qangle3Decoder(bits);
        for (dn, data) in &datas {
            let name = format!("qangle3_{}_{}", bits, dn);
            cases.push(decoder_case_j(&name, data, &dec, &empty_map, &None));
        }
    }
    cases
}

struct ReplayCtx {
    baselines: Vec<(u32, Vec<u8>)>,
}

fn read_replay_baselines(path: &str) -> Result<ReplayCtx, String> {
    let bytes = fs::read(path).map_err(|e| format!("read replay_context: {}", e))?;
    if bytes.len() < 12 || &bytes[0..8] != b"BREP0001" {
        return Err("bad replay_context magic".to_string());
    }
    let mut off = 8usize;
    let st_len = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
    off += 4 + st_len;
    let ci_len = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
    off += 4 + ci_len;
    let base_count = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
    off += 4;
    let mut out = Vec::with_capacity(base_count);
    for _ in 0..base_count {
        let k = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
        off += 4;
        let blen = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        let v = bytes[off..off + blen].to_vec();
        off += blen;
        out.push((k, v));
    }
    Ok(ReplayCtx { baselines: out })
}

struct SampleMsg {
    tick: i32,
    fullpacket: bool,
    payload: Vec<u8>,
}

fn read_sample_messages(path: &str) -> Result<Vec<SampleMsg>, String> {
    let s = fs::read(path).map_err(|e| format!("read sample: {}", e))?;
    if s.len() < 12 || &s[0..8] != b"BPEV0001" {
        return Err("bad packet sample magic".to_string());
    }
    let count = u32::from_le_bytes(s[8..12].try_into().unwrap()) as usize;
    let mut off = 12usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let tick = i32::from_le_bytes(s[off..off + 4].try_into().unwrap());
        off += 4;
        let _cmd = s[off];
        off += 1;
        let fullpacket = s[off] != 0;
        off += 1;
        let _midx = u32::from_le_bytes(s[off..off + 4].try_into().unwrap());
        off += 4;
        let len = u32::from_le_bytes(s[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        let payload = s[off..off + len].to_vec();
        off += len;
        out.push(SampleMsg { tick, fullpacket, payload });
    }
    Ok(out)
}

fn make_prop_inputs<'a>(
    huf: &'a Vec<(u8, u8)>,
    wanted_player: Vec<String>,
    wanted_other: Vec<String>,
    list_props: bool,
) -> ParserInputs<'a> {
    let mut og = ahash::AHashMap::default();
    for n in wanted_player.iter().chain(wanted_other.iter()) {
        og.insert(n.clone(), n.clone());
    }
    ParserInputs {
        wanted_players: vec![],
        real_name_to_og_name: og,
        wanted_player_props: wanted_player,
        wanted_other_props: wanted_other,
        wanted_events: vec![],
        collect_ticks: false,
        parse_voice: false,
        parse_ents: true,
        wanted_ticks: vec![],
        parse_projectiles: false,
        parse_grenades: false,
        parse_weapons: false,
        vector_props_as_lists: false,
        grenade_classes: None,
        list_props,
        only_convars: false,
        huffman_lookup_table: huf,
        order_by_steamid: false,
        wanted_prop_states: ahash::AHashMap::default(),
        fallback_bytes: None,
    }
}

fn collect_class_decoders(
    cls: &counterstrat_demoparser::second_pass::other_netmessages::Class,
    targets: &std::collections::HashSet<u32>,
    out: &mut std::collections::BTreeSet<String>,
) {
    use counterstrat_demoparser::first_pass::sendtables::Field;
    fn walk(f: &Field, targets: &std::collections::HashSet<u32>, out: &mut std::collections::BTreeSet<String>) {
        match f {
            Field::Value(v) => {
                if targets.contains(&v.prop_id) {
                    out.insert(decoder_kind_name(&v.decoder).to_string());
                }
            }
            Field::Array(a) => walk(&a.field_enum, targets, out),
            Field::Vector(v) => {
                if targets.contains(&u32::MAX) {
                    let _ = v;
                }
                walk(&v.field_enum, targets, out)
            }
            Field::Serializer(s) => {
                for x in &s.serializer.fields {
                    walk(x, targets, out);
                }
            }
            Field::Pointer(p) => {
                if targets.contains(&u32::MAX) {
                    let _ = p;
                }
                for x in &p.serializer.fields {
                    walk(x, targets, out);
                }
            }
            Field::None => {}
        }
    }
    for f in &cls.serializer.fields {
        walk(f, targets, out);
    }
}

fn write_decoder_values(demo_path: &str, out_dir: &std::path::Path) -> Result<(), String> {
    let bytes = fs::read(demo_path).map_err(|e| format!("read demo: {}", e))?;
    let huf = create_huffman_lookup_table();
    let replay = read_replay_baselines(&out_dir.join("replay_context.bin").to_string_lossy())?;
    let sample = read_sample_messages(&out_dir.join("packet_entities_sample.bin").to_string_lossy())?;

    // list_props expected output over the full demo
    let list_inputs = make_prop_inputs(&huf, vec![], vec![], true);
    let mut parser = Parser::new(list_inputs, ParsingMode::ForceSingleThreaded);
    let mut list_out = parser
        .parse_demo(&bytes)
        .map_err(|e| format!("list_props parse failed: {:?}", e))?;
    list_out.uniq_prop_names.sort();
    let list_props_j = j_str_vec(&list_out.uniq_prop_names);

    // wanted prop sets covering the decoder kinds present in test_demo
    let wanted_player: Vec<String> = vec![
        "CCSPlayerPawn.m_iHealth".to_string(),
        "CCSPlayerPawn.m_fFlags".to_string(),
        "CCSPlayerPawn.m_lifeState".to_string(),
        "CCSPlayerPawn.m_flSimulationTime".to_string(),
        "CCSPlayerPawn.m_flElasticity".to_string(),
        "CCSPlayerPawn.m_flFriction".to_string(),
        "CCSPlayerPawn.m_aimPunchAngle".to_string(),
        "CCSPlayerPawn.m_qDeathEyeAngles".to_string(),
        "CCSPlayerPawn.m_szCustomName".to_string(),
        "CCSPlayerPawn.m_vecForce".to_string(),
        "CCSPlayerPawn.m_vLookTargetPosition".to_string(),
        "CCSPlayerPawn.CBodyComponentBaseAnimGraph.m_angRotation".to_string(),
        "CCSPlayerPawn.CBodyComponentBaseAnimGraph.m_vecX".to_string(),
        "CCSPlayerPawn.CBodyComponentBaseAnimGraph.m_hModel".to_string(),
        "CCSPlayerPawn.CBodyComponentBaseAnimGraph.m_PredBoolVariables".to_string(),
        "CCSPlayerPawn.CBodyComponentBaseAnimGraph.m_PredIntVariables".to_string(),
        "CCSPlayerPawn.CBodyComponentBaseAnimGraph.m_PredFloatVariables".to_string(),
        "CCSPlayerPawn.CBodyComponentBaseAnimGraph.m_PredVectorVariables".to_string(),
        "CCSPlayerPawn.CBodyComponentBaseAnimGraph.m_PredQuaternionVariables".to_string(),
        "CCSPlayerPawn.CBodyComponentBaseAnimGraph.m_OwnerOnlyPredNetVectorVariables".to_string(),
        "CCSPlayerPawn.PhysicsRagdollPose_t.m_Transforms".to_string(),
        "CCSPlayerPawn.CCSPlayer_MovementServices.m_vecLadderNormal".to_string(),
        "CCSPlayerController.m_steamID".to_string(),
        "CCSPlayerController.m_iszPlayerName".to_string(),
        "CCSPlayerController.m_flFriction".to_string(),
        "CCSPlayerController.m_vecX".to_string(),
    ];
    let wanted_other: Vec<String> = vec![
        "m_iClip1".to_string(),
        "CCSGameRulesProxy.CCSGameRules.m_totalRoundsPlayed".to_string(),
        "CCSGameRulesProxy.CCSGameRules.m_bFreezePeriod".to_string(),
    ];

    let mut prop_sets_j: Vec<J> = Vec::new();
    {
        let pre_inputs = make_prop_inputs(&huf, wanted_player.clone(), wanted_other.clone(), false);
        let parser = Parser::new(pre_inputs, ParsingMode::ForceSingleThreaded);
        let mut shared = parser.preparse(&bytes).map_err(|e| format!("preparse: {:?}", e))?;
        let mut bl = ahash::AHashMap::default();
        for (k, v) in &replay.baselines {
            bl.insert(*k, v.clone());
        }
        shared.baselines = bl;
        let target_ids: Vec<u32> = shared
            .prop_controller
            .prop_infos
            .iter()
            .filter(|p| p.id < 500_000)
            .map(|p| p.id)
            .collect();
        let target_set: std::collections::HashSet<u32> = target_ids.iter().cloned().collect();
        let mut coverage: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for cls in shared.cls_by_id.iter() {
            collect_class_decoders(cls, &target_set, &mut coverage);
        }
        let infos_j: Vec<J> = shared
            .prop_controller
            .prop_infos
            .iter()
            .map(|p| {
                J::Obj(vec![
                    ("id", ji(p.id)),
                    ("prop_name", js(&p.prop_name)),
                    ("prop_friendly_name", js(&p.prop_friendly_name)),
                    ("prop_type", js(&format!("{:?}", p.prop_type))),
                    ("is_player_prop", jb(p.is_player_prop)),
                ])
            })
            .collect();
        let second_inputs = make_prop_inputs(&huf, wanted_player.clone(), wanted_other.clone(), false);
        let mut sp = SecondPassParser::new(&shared, &second_inputs, 16, true, None)
            .map_err(|e| format!("second pass init: {:?}", e))?;
        let mut prev: HashMap<(i32, u32), SnapVal> = HashMap::new();
        let mut messages_j: Vec<J> = Vec::new();
        for (mi, msg) in sample.iter().enumerate() {
            if msg.fullpacket {
                continue;
            }
            sp.tick = msg.tick;
            sp.parse_packet_ents(&msg.payload, false)
                .map_err(|e| format!("parse sample msg {}: {:?}", mi, e))?;
            let mut cur: HashMap<(i32, u32), SnapVal> = HashMap::new();
            for (eid, ent_opt) in sp.entities.iter().enumerate() {
                if let Some(ent) = ent_opt {
                    for pid in &target_ids {
                        if let Some(v) = ent.props.get(pid) {
                            cur.insert((eid as i32, *pid), SnapVal::from_variant(v));
                        }
                    }
                }
            }
            let mut changes: Vec<((i32, u32), Option<SnapVal>)> = Vec::new();
            for (k, v) in &cur {
                if prev.get(k) != Some(v) {
                    changes.push((*k, Some(v.clone())));
                }
            }
            for k in prev.keys() {
                if !cur.contains_key(k) {
                    changes.push((*k, None));
                }
            }
            changes.sort_by_key(|(k, _)| *k);
            let mut ch_j: Vec<J> = Vec::new();
            for (k, v) in &changes {
                match v {
                    Some(val) => {
                        let mut fields: Vec<(&'static str, J)> =
                            vec![("entity_id", ji(k.0)), ("prop_id", ji(k.1))];
                        for (fk, fv) in val.to_j_obj_fields() {
                            fields.push((fk, fv));
                        }
                        ch_j.push(J::Obj(fields));
                        prev.insert(*k, val.clone());
                    }
                    None => {
                        ch_j.push(J::Obj(vec![
                            ("entity_id", ji(k.0)),
                            ("prop_id", ji(k.1)),
                            ("kind", js("Absent")),
                        ]));
                        prev.remove(k);
                    }
                }
            }
            messages_j.push(J::Obj(vec![
                ("msg_index", ji(mi)),
                ("tick", ji(msg.tick)),
                ("changes", J::Arr(ch_j)),
            ]));
        }
        prop_sets_j.push(J::Obj(vec![
            ("name", js("decoders")),
            ("wanted_player_props", j_str_vec(&wanted_player)),
            ("wanted_other_props", j_str_vec(&wanted_other)),
            ("prop_infos", J::Arr(infos_j)),
            ("coverage", j_str_vec(&coverage.into_iter().collect::<Vec<_>>())),
            ("messages", J::Arr(messages_j)),
        ]));
    }

    let fixture = J::Obj(vec![
        ("version", ji(1)),
        ("decoder_cases", J::Arr(build_decoder_cases())),
        ("list_props", list_props_j),
        ("prop_sets", J::Arr(prop_sets_j)),
    ]);
    let mut out = String::new();
    write_j(&fixture, &mut out);
    out.push('\n');
    let path = out_dir.join("decoder_values.json");
    fs::write(&path, out).map_err(|e| format!("write decoder fixture: {}", e))?;
    eprintln!("wrote decoder values fixture to {}", path.display());
    Ok(())
}


fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "decoders" {
        let demo = args.get(2).map(|s| s.as_str()).unwrap_or("src/parser/test_demo.dem");
        let out_dir = args
            .get(3)
            .map(|s| s.as_str())
            .unwrap_or("parser/testdata/entities");
        if let Err(e) = write_decoder_values(demo, std::path::Path::new(out_dir)) {
            eprintln!("error: {}", e);
            std::process::exit(1);
        }
        return;
    }
    if args.len() > 1 && args[1] == "entities" {
        let demo = args.get(2).map(|s| s.as_str()).unwrap_or("src/parser/test_demo.dem");
        let out_dir = args.get(3).map(|s| s.as_str()).unwrap_or("spike/golden/entities");
        if let Err(e) = write_entities_golden(std::path::Path::new(out_dir), demo) {
            eprintln!("error: {}", e);
            std::process::exit(1);
        }
        return;
    }
    if args.len() > 1 && args[1] == "entities_sparse" {
        let demo = args.get(2).map(|s| s.as_str()).unwrap_or("src/parser/test_demo.dem");
        let out_path = args.get(3).map(|s| s.as_str()).unwrap_or("/tmp/opencode/entities_sparse.bin");
        if let Err(e) = write_entities_sparse_oracle(out_path, demo) {
            eprintln!("error: {}", e);
            std::process::exit(1);
        }
        return;
    }
    if args.len() > 1 && args[1] == "entities_bench" {
        let demo = args.get(2).map(|s| s.as_str()).unwrap_or("src/parser/test_demo.dem");
        if let Err(e) = run_entities_bench(demo) {
            eprintln!("error: {}", e);
            std::process::exit(1);
        }
        return;
    }
    if args.len() > 1 && args[1] == "protos" {
        let path = args
            .get(2)
            .cloned()
            .unwrap_or_else(|| "spike/golden/protos/protos.json".to_string());
        let demo = args.get(3).map(|s| s.as_str());
        let json = build_proto_fixtures(demo);
        let mut out = String::new();
        write_j(&json, &mut out);
        out.push('\n');
        if let Some(parent) = std::path::Path::new(&path).parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).expect("create golden dir");
            }
        }
        fs::write(&path, out).expect("write proto golden json");
        eprintln!("wrote proto goldens to {}", path);
        return;
    }
    main_read_bits();
}
