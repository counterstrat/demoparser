//! Dev-only golden-vector dumper for the Blood bitreader port (spike task #46).
//!
//! Runs the real `first_pass/read_bits.rs` implementation through a spread of bitreader and
//! varint inputs and writes the input -> expected-output pairs to `spike/golden/read_bits.json`.

#![allow(dead_code, unused_imports, unused_variables)]

#[path = "../first_pass/read_bits.rs"]
mod read_bits;

use read_bits::{Bitreader, DemoParserError};
use std::fmt::Write as _;
use std::fs;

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

fn main() {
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
