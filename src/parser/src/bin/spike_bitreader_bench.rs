//! Dev-only Rust microbenchmark matching the Blood bitreader kernels (spike task #46).
//!
//! Mirrors `spike/blood-parser/src/read_bits_benches.blood` fixtures and per-iteration workloads:
//! 1 warm-up + 5 timed iterations per kernel, reporting median/min/max wall time and MB/s.

#![allow(dead_code)]

#[path = "../first_pass/read_bits.rs"]
mod read_bits;

use read_bits::{read_varint, Bitreader};
use std::hint::black_box;
use std::time::Instant;

const FIXTURE_LEN: u64 = 65536;
const BITREADER_SEED: u64 = 0x9E37_79B9_7F4A_7C15;
const VARINT_SEED: u64 = 0xD1B5_4A32_D192_ED03;
const WARMUP_ITERS: usize = 1;
const TIMED_ITERS: usize = 5;

fn next_state(state: u64) -> u64 {
    state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407)
}

fn fixture_bytes(len: u64, seed: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(len as usize);
    let mut state = seed;
    for _ in 0..len {
        state = next_state(state);
        out.push((state >> 33) as u8);
    }
    out
}

fn varint_fixture_bytes(len: u64, seed: u64) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(len as usize);
    let mut state = seed;
    let mut varints = 0usize;
    while (out.len() as u64) + 5 <= len {
        state = next_state(state);
        let nbytes = (state % 5) + 1;
        let value = state >> 16;
        for i in 0..nbytes {
            let b = ((value >> (7 * i)) as u8) & 0x7f;
            if i + 1 < nbytes {
                out.push(b | 0x80);
            } else {
                out.push(b);
            }
        }
        varints += 1;
    }
    let remaining = (len as usize) - out.len();
    for _ in 0..remaining {
        out.push(0);
    }
    varints += remaining;
    (out, varints)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

fn bitreader_counts(fixture: &[u8]) -> (usize, usize, usize) {
    let mut r = Bitreader::new(fixture);
    let mut reads32 = 0usize;
    let mut reads8 = 0usize;
    let mut reads16 = 0usize;
    while r.bits_remaining().unwrap_or(0) >= 32 {
        let _ = r.read_nbits(32).unwrap();
        reads32 += 1;
    }
    while r.bits_remaining().unwrap_or(0) >= 8 {
        let _ = r.read_nbits(8).unwrap();
        reads8 += 1;
    }
    if r.bits_remaining().unwrap_or(0) > 0 {
        let _ = r.read_nbits(16).unwrap();
        reads16 += 1;
    }
    (reads32, reads8, reads16)
}

fn varint_counts(fixture: &[u8]) -> (usize, usize) {
    let mut r = Bitreader::new(fixture);
    let total_bits = fixture.len() * 8;
    let mut method_reads = 0usize;
    while r.bit_pos() < total_bits {
        let _ = r.read_varint().unwrap();
        method_reads += 1;
    }
    let mut ptr: usize = 0;
    let mut standalone_reads = 0usize;
    while ptr < fixture.len() {
        let _ = read_varint(fixture, &mut ptr).unwrap_or(0);
        standalone_reads += 1;
    }
    (method_reads, standalone_reads)
}

fn bitreader_once(fixture: &[u8]) -> u64 {
    let mut r = Bitreader::new(fixture);
    let mut step_acc: u64 = 0;
    while r.bits_remaining().unwrap_or(0) >= 32 {
        step_acc ^= r.read_nbits(32).unwrap() as u64;
    }
    while r.bits_remaining().unwrap_or(0) >= 8 {
        step_acc ^= r.read_nbits(8).unwrap() as u64;
    }
    if r.bits_remaining().unwrap_or(0) > 0 {
        step_acc ^= r.read_nbits(16).unwrap() as u64;
    }
    step_acc
}

fn varint_once(fixture: &[u8]) -> u64 {
    let mut r = Bitreader::new(fixture);
    let total_bits = fixture.len() * 8;
    let mut method_acc: u64 = 0;
    while r.bit_pos() < total_bits {
        method_acc = method_acc.wrapping_add(r.read_varint().unwrap() as u64);
    }
    let mut ptr: usize = 0;
    let mut standalone_acc: u64 = 0;
    while ptr < fixture.len() {
        let v = read_varint(fixture, &mut ptr).unwrap_or(0);
        standalone_acc = standalone_acc.wrapping_add(v as u64);
    }
    method_acc.wrapping_add(standalone_acc)
}

struct Stats {
    median_ns: f64,
    min_ns: f64,
    max_ns: f64,
    mean_ns: f64,
}

fn stats(samples: &[u64]) -> Stats {
    let mut sorted: Vec<f64> = samples.iter().map(|&x| x as f64).collect();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let median_ns = sorted[sorted.len() / 2];
    let min_ns = sorted[0];
    let max_ns = sorted[sorted.len() - 1];
    let sum: f64 = sorted.iter().sum();
    Stats {
        median_ns,
        min_ns,
        max_ns,
        mean_ns: sum / sorted.len() as f64,
    }
}

fn measure(name: &str, bytes_per_iter: u64, fixture: &[u8], kernel: fn(&[u8]) -> u64) {
    let warmup = black_box(kernel(black_box(fixture)));
    black_box(warmup);
    let mut samples: Vec<u64> = Vec::with_capacity(TIMED_ITERS);
    let mut acc: u64 = warmup;
    for _ in 0..TIMED_ITERS {
        let start = Instant::now();
        let step = kernel(black_box(fixture));
        acc = acc.wrapping_add(step);
        let elapsed = start.elapsed();
        samples.push(elapsed.as_nanos() as u64);
        black_box(acc);
    }
    let s = stats(&samples);
    let mb_per_sec = (bytes_per_iter as f64) / s.median_ns * 1000.0;
    println!(
        "{name} bytes_per_iter={bytes_per_iter} warmup_iters={WARMUP_ITERS} timed_iters={TIMED_ITERS} \
         iterations_ns={samples:?} median_ns={:.1} min_ns={:.1} max_ns={:.1} mean_ns={:.1} \
         median_mb_per_sec={:.1} step_checksum={} acc={}",
        s.median_ns, s.min_ns, s.max_ns, s.mean_ns, mb_per_sec, warmup, acc
    );
}

fn main() {
    let bitreader_fixture = fixture_bytes(FIXTURE_LEN, BITREADER_SEED);
    let (varint_fixture, varint_count) = varint_fixture_bytes(FIXTURE_LEN, VARINT_SEED);
    let (reads32, reads8, reads16) = bitreader_counts(&bitreader_fixture);
    let (method_varints, standalone_varints) = varint_counts(&varint_fixture);

    println!(
        "fixtures bitreader_len={} bitreader_fnv={:016x} varint_len={} varint_fnv={:016x} \
         varint_count={}",
        bitreader_fixture.len(),
        fnv1a(&bitreader_fixture),
        varint_fixture.len(),
        fnv1a(&varint_fixture),
        varint_count
    );
    println!(
        "ops bench_bitreader reads32={} reads8={} reads16={} | bench_varint method_reads={} \
         standalone_reads={}",
        reads32, reads8, reads16, method_varints, standalone_varints
    );

    measure(
        "bench_bitreader",
        FIXTURE_LEN,
        &bitreader_fixture,
        bitreader_once,
    );
    measure(
        "bench_varint",
        FIXTURE_LEN * 2,
        &varint_fixture,
        varint_once,
    );
}
