#!/usr/bin/env python3
import argparse
import array
import ctypes
import gc
import mmap
import os
import statistics
import struct
import time
from pathlib import Path

import polars as pl
import pyarrow as pa

FFI_OK = 0
FFI_ERR_TOO_SMALL = 4
NAME_NONE = 0xFFFFFFFF


class ArrowSchema(ctypes.Structure):
    pass


class ArrowArray(ctypes.Structure):
    pass


class ArrowArrayStream(ctypes.Structure):
    pass


SchemaRelease = ctypes.CFUNCTYPE(None, ctypes.POINTER(ArrowSchema))
ArrayRelease = ctypes.CFUNCTYPE(None, ctypes.POINTER(ArrowArray))
GetSchema = ctypes.CFUNCTYPE(ctypes.c_int32, ctypes.POINTER(ArrowArrayStream), ctypes.POINTER(ArrowSchema))
GetNext = ctypes.CFUNCTYPE(ctypes.c_int32, ctypes.POINTER(ArrowArrayStream), ctypes.POINTER(ArrowArray))
GetLastError = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.POINTER(ArrowArrayStream))
StreamRelease = ctypes.CFUNCTYPE(None, ctypes.POINTER(ArrowArrayStream))

ArrowSchema._fields_ = [
    ("format", ctypes.c_uint64), ("name", ctypes.c_uint64), ("metadata", ctypes.c_uint64),
    ("flags", ctypes.c_int64), ("n_children", ctypes.c_int64),
    ("children", ctypes.c_uint64), ("dictionary", ctypes.c_uint64),
    ("release", SchemaRelease), ("private_data", ctypes.c_uint64),
]
ArrowArray._fields_ = [
    ("length", ctypes.c_int64), ("null_count", ctypes.c_int64), ("offset", ctypes.c_int64),
    ("n_buffers", ctypes.c_int64), ("n_children", ctypes.c_int64),
    ("buffers", ctypes.c_uint64), ("children", ctypes.c_uint64), ("dictionary", ctypes.c_uint64),
    ("release", ArrayRelease), ("private_data", ctypes.c_uint64),
]
ArrowArrayStream._fields_ = [
    ("get_schema", GetSchema), ("get_next", GetNext), ("get_last_error", GetLastError),
    ("release", StreamRelease), ("private_data", ctypes.c_uint64),
]

_capsule_new = ctypes.pythonapi.PyCapsule_New
_capsule_new.restype = ctypes.py_object
_capsule_new.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_void_p]
_capsule_get_pointer = ctypes.pythonapi.PyCapsule_GetPointer
_capsule_get_pointer.restype = ctypes.c_void_p
_capsule_get_pointer.argtypes = [ctypes.c_void_p, ctypes.c_char_p]

_CAPSULE_OWNERS = {}


def release_stream_if_live(stream):
    raw_release = ctypes.c_uint64.from_address(ctypes.addressof(stream) + 24).value
    if raw_release:
        StreamRelease(raw_release)(ctypes.byref(stream))


_CapsuleDestructor = ctypes.CFUNCTYPE(None, ctypes.c_void_p)


def _capsule_destructor(capsule_ptr):
    stream_addr = _capsule_get_pointer(capsule_ptr, b"arrow_array_stream")
    owner = _CAPSULE_OWNERS.pop(stream_addr, None)
    if owner is not None:
        release_stream_if_live(owner.stream)


_capsule_destructor_cb = _CapsuleDestructor(_capsule_destructor)


class BloodStream:
    def __init__(self, stream):
        self.stream = stream

    def __arrow_c_stream__(self, requested_schema=None):
        stream_addr = ctypes.addressof(self.stream)
        _CAPSULE_OWNERS[stream_addr] = self
        try:
            return _capsule_new(
                stream_addr, b"arrow_array_stream", ctypes.cast(_capsule_destructor_cb, ctypes.c_void_p)
            )
        except Exception:
            _CAPSULE_OWNERS.pop(stream_addr, None)
            raise


def load_library(path):
    lib = ctypes.CDLL(str(path))
    lib.blood_ffi_parse_stream.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ArrowArrayStream)]
    lib.blood_ffi_parse_stream.restype = ctypes.c_int32
    lib.blood_ffi_parse_restricted.argtypes = [
        ctypes.c_void_p, ctypes.c_size_t, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_uint64),
    ]
    lib.blood_ffi_parse_restricted.restype = ctypes.c_int32
    lib.blood_ffi_parse_dense_ipc.argtypes = [
        ctypes.c_void_p, ctypes.c_size_t, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_uint64),
    ]
    lib.blood_ffi_parse_dense_ipc.restype = ctypes.c_int32
    return lib


def parse_stream(lib, demo_ptr, demo_len):
    stream = ArrowArrayStream()
    rc = lib.blood_ffi_parse_stream(demo_ptr, demo_len, ctypes.byref(stream))
    if rc != FFI_OK:
        raise RuntimeError(f"blood_ffi_parse_stream failed with {rc}")
    return stream


def parse_ipc(lib, demo_ptr, demo_len, out_buffer):
    needed = ctypes.c_uint64(0)
    cap = len(out_buffer)
    out_ptr = ctypes.addressof(out_buffer) if cap else 0
    rc = lib.blood_ffi_parse_restricted(demo_ptr, demo_len, out_ptr, cap, ctypes.byref(needed))
    return rc, needed.value


def parse_ipc_exact(lib, demo_ptr, demo_len, size):
    out_buffer = ctypes.create_string_buffer(size)
    rc, needed = parse_ipc(lib, demo_ptr, demo_len, out_buffer)
    if rc != FFI_OK:
        raise RuntimeError(f"blood_ffi_parse_restricted failed with {rc} (needed {needed}, size {size})")
    return out_buffer, needed

def parse_dense_ipc(lib, demo_ptr, demo_len, out_buffer):
    needed = ctypes.c_uint64(0)
    cap = len(out_buffer)
    out_ptr = ctypes.addressof(out_buffer) if cap else 0
    rc = lib.blood_ffi_parse_dense_ipc(demo_ptr, demo_len, out_ptr, cap, ctypes.byref(needed))
    return rc, needed.value


def parse_dense_ipc_exact(lib, demo_ptr, demo_len, size):
    out_buffer = ctypes.create_string_buffer(size)
    rc, needed = parse_dense_ipc(lib, demo_ptr, demo_len, out_buffer)
    if rc != FFI_OK:
        raise RuntimeError(f"blood_ffi_parse_dense_ipc failed with {rc} (needed {needed}, size {size})")
    return out_buffer, needed


def load_oracle(path):
    data = Path(path).read_bytes()
    if data[:8] != b"BSPR0001":
        raise ValueError(f"bad oracle magic in {path}")
    off = 8
    nrows = struct.unpack_from("<Q", data, off)[0]
    off += 8
    nnames = struct.unpack_from("<I", data, off)[0]
    off += 4
    names = []
    for _ in range(nnames):
        n = struct.unpack_from("<I", data, off)[0]
        off += 4
        names.append(data[off:off + n].decode())
        off += n
    row_struct = struct.Struct("<BIQiIIIIi")
    end = off + nrows * row_struct.size
    if len(data) != end:
        raise ValueError(f"oracle length mismatch: {len(data)} != {end}")

    ticks = array.array("I")
    steamids = array.array("Q")
    entity_ids = array.array("i")
    name_codes = array.array("I")
    xs = array.array("I")
    ys = array.array("I")
    zs = array.array("I")
    hs = array.array("i")
    bitmap_bytes = (nrows + 7) // 8
    bm_name = bytearray(bitmap_bytes)
    bm_x = bytearray(bitmap_bytes)
    bm_y = bytearray(bitmap_bytes)
    bm_z = bytearray(bitmap_bytes)
    bm_h = bytearray(bitmap_bytes)
    valid_name = valid_x = valid_y = valid_z = valid_h = 0
    for i, (flags, tick, sid, eid, nc, xb, yb, zb, h) in enumerate(row_struct.iter_unpack(data[off:end])):
        ticks.append(tick)
        steamids.append(sid)
        entity_ids.append(eid)
        byte_i = i >> 3
        bit_i = 1 << (i & 7)
        if flags & 1:
            name_codes.append(nc)
            bm_name[byte_i] |= bit_i
            valid_name += 1
        else:
            name_codes.append(0)
        if flags & 2:
            xs.append(xb)
            bm_x[byte_i] |= bit_i
            valid_x += 1
        else:
            xs.append(0)
        if flags & 4:
            ys.append(yb)
            bm_y[byte_i] |= bit_i
            valid_y += 1
        else:
            ys.append(0)
        if flags & 8:
            zs.append(zb)
            bm_z[byte_i] |= bit_i
            valid_z += 1
        else:
            zs.append(0)
        if flags & 16:
            hs.append(h)
            bm_h[byte_i] |= bit_i
            valid_h += 1
        else:
            hs.append(0)

    def values_buffer(values):
        return pa.py_buffer(values.tobytes())

    def nullable_primitive(dtype, values, bitmap, null_count):
        validity = None if null_count == 0 else pa.py_buffer(bytes(bitmap))
        return pa.Array.from_buffers(dtype, nrows, [validity, values_buffer(values)], null_count=null_count)

    name_indices = nullable_primitive(pa.uint32(), name_codes, bm_name, nrows - valid_name)
    name_column = pa.DictionaryArray.from_arrays(name_indices, pa.array(names, type=pa.string()))
    table = pa.table({
        "tick": pa.Array.from_buffers(pa.uint32(), nrows, [None, values_buffer(ticks)], null_count=0),
        "steamid": pa.Array.from_buffers(pa.uint64(), nrows, [None, values_buffer(steamids)], null_count=0),
        "entity_id": pa.Array.from_buffers(pa.int32(), nrows, [None, values_buffer(entity_ids)], null_count=0),
        "name": name_column,
        "X": nullable_primitive(pa.float32(), xs, bm_x, nrows - valid_x),
        "Y": nullable_primitive(pa.float32(), ys, bm_y, nrows - valid_y),
        "Z": nullable_primitive(pa.float32(), zs, bm_z, nrows - valid_z),
        "health": nullable_primitive(pa.int32(), hs, bm_h, nrows - valid_h),
    })
    return pl.from_arrow(table), names


_DENSE_MAGIC = b"BDEMPD01"
_DENSE_ROW = struct.Struct("<BiQIIIIi")


def load_dense_oracle(path):
    data = Path(path).read_bytes()
    if data[:8] != _DENSE_MAGIC:
        raise ValueError(f"bad dense oracle magic in {path}")
    off = 8
    nrows = struct.unpack_from("<Q", data, off)[0]
    off += 8
    nnames = struct.unpack_from("<I", data, off)[0]
    off += 4
    names = []
    for _ in range(nnames):
        n = struct.unpack_from("<I", data, off)[0]
        off += 4
        names.append(data[off:off + n].decode())
        off += n
    end = off + nrows * _DENSE_ROW.size
    if len(data) != end:
        raise ValueError(f"dense oracle length mismatch: {len(data)} != {end}")
    return names, off, nrows, data


def f32_is_nan_bits(bits):
    return (bits & 0x7FFFFFFF) > 0x7F800000


def f32_bits_equal(actual_bits, expected_bits):
    if actual_bits == expected_bits:
        return True
    return f32_is_nan_bits(actual_bits) and f32_is_nan_bits(expected_bits)


def compare_dense_export_to_dense_oracle(label, dense_df, dense_path, sparse_df):
    names, rows_off, golden_rows, dense_data = load_dense_oracle(dense_path)
    if dense_df.height != golden_rows:
        raise AssertionError(f"{label}/dense: row count {dense_df.height} != golden {golden_rows}")
    categories = list(dense_df["name"].dtype.categories.to_dict().keys())
    if categories != names:
        raise AssertionError(f"{label}/dense: categories {categories} != golden names {names}")
    golden_name_index = {name: i for i, name in enumerate(names)}

    identity_events = {}
    for tick, steamid, entity_id in sparse_df.select(["tick", "steamid", "entity_id"]).iter_rows():
        events = identity_events.setdefault(steamid, [])
        if events and tick < events[-1][0]:
            raise AssertionError(f"{label}/dense: sparse oracle identity ticks are not sorted for steamid {steamid}")
        if not events or events[-1][1] != entity_id:
            events.append((tick, entity_id))

    rows_view = memoryview(dense_data)[rows_off:]
    golden_iter = _DENSE_ROW.iter_unpack(rows_view)
    columns = dense_df.select(["tick", "steamid", "entity_id", "name", "X", "Y", "Z", "health"]).iter_rows()

    def f32_bits(v):
        return struct.unpack("<I", struct.pack("<f", v))[0]

    identity_pos = {}
    identity_current = {}
    checked = 0
    for i, (row, golden) in enumerate(zip(columns, golden_iter)):
        tick, steamid, entity_id, name, x, y, z, h = row
        gflags, gtick, gsid, gname, gx, gy, gz, gh = golden
        events = identity_events.get(steamid)
        if events is None:
            raise AssertionError(
                f"{label}/dense: row {i} (tick {tick}, steamid {steamid}) has no sparse oracle identity"
            )
        pos = identity_pos.get(steamid, 0)
        current = identity_current.get(steamid)
        while pos < len(events) and events[pos][0] <= tick:
            current = events[pos][1]
            pos += 1
        identity_pos[steamid] = pos
        if current is not None:
            identity_current[steamid] = current
        expected_entity_id = identity_current.get(steamid)
        if expected_entity_id is None:
            raise AssertionError(
                f"{label}/dense: row {i} (tick {tick}, steamid {steamid}) has no sparse oracle identity at or before tick"
            )
        if entity_id != expected_entity_id:
            raise AssertionError(
                f"{label}/dense: row {i} (tick {tick}, steamid {steamid}) entity_id mismatch: "
                f"expected {expected_entity_id}, got {entity_id}"
            )
        flags = 0
        if name is not None:
            flags |= 1
            code = golden_name_index.get(name)
            if code is None:
                raise AssertionError(f"{label}/dense: row {i} name {name!r} not in golden names list")
        else:
            code = NAME_NONE
        if x is not None:
            flags |= 2
            x_bits = f32_bits(x)
        else:
            x_bits = 0
        if y is not None:
            flags |= 4
            y_bits = f32_bits(y)
        else:
            y_bits = 0
        if z is not None:
            flags |= 8
            z_bits = f32_bits(z)
        else:
            z_bits = 0
        if h is not None:
            flags |= 16
            h_val = h
        else:
            h_val = 0
        got_core = (flags, tick, steamid, code, h_val)
        want_core = (gflags, gtick, gsid, gname, gh)
        if got_core != want_core:
            raise AssertionError(
                f"{label}/dense: row {i} mismatch: got {got_core}, want {want_core}"
            )
        for field_name, got_bits, want_bits in (("X", x_bits, gx), ("Y", y_bits, gy), ("Z", z_bits, gz)):
            if not f32_bits_equal(got_bits, want_bits):
                raise AssertionError(
                    f"{label}/dense: row {i} {field_name} bits mismatch: "
                    f"got {got_bits:#010x}, want {want_bits:#010x}"
                )
        checked += 1
    if checked != golden_rows:
        raise AssertionError(f"{label}/dense: checked {checked} rows != golden {golden_rows}")
    if next(golden_iter, None) is not None:
        raise AssertionError(f"{label}/dense: dense oracle has trailing rows")
    return golden_rows, len(names)


def assert_frame_matches(label, actual, expected):
    if actual.shape != expected.shape:
        raise AssertionError(f"{label}: shape {actual.shape} != {expected.shape}")
    if actual.schema != expected.schema:
        raise AssertionError(f"{label}: schema {actual.schema} != {expected.schema}")
    if actual["name"].dtype != pl.Categorical:
        raise AssertionError(f"{label}: name dtype is {actual['name'].dtype}, want Categorical")
    actual_categories = actual["name"].dtype.categories.to_dict()
    expected_categories = expected["name"].dtype.categories.to_dict()
    if actual_categories != expected_categories:
        raise AssertionError(f"{label}: categories {actual_categories} != {expected_categories}")
    if not actual.equals(expected):
        raise AssertionError(f"{label}: values differ from Rust restricted oracle")


def import_c_native(stream):
    return pl.DataFrame(BloodStream(stream))


def import_c_pyarrow(stream):
    capsule = BloodStream(stream).__arrow_c_stream__()
    reader = pa.RecordBatchReader._import_from_c_capsule(capsule)
    return pl.from_arrow(reader)


def import_ipc_polars(data):
    return pl.read_ipc_stream(data)


def import_ipc_pyarrow(data):
    reader = pa.ipc.open_stream(data)
    return pl.from_arrow(reader.read_all())


def import_c_by_variant(stream, variant):
    return import_c_native(stream) if variant == "c_native" else import_c_pyarrow(stream)


def import_ipc_by_variant(data, variant):
    return import_ipc_polars(data) if variant == "ipc_polars" else import_ipc_pyarrow(data)


def check_capsule_keepalive(lib, label, demo_ptr, demo_len, expected):
    owner = BloodStream(parse_stream(lib, demo_ptr, demo_len))
    stream_addr = ctypes.addressof(owner.stream)
    capsule = owner.__arrow_c_stream__()
    del owner
    gc.collect()
    if stream_addr not in _CAPSULE_OWNERS:
        raise AssertionError(f"{label}/capsule-keepalive: capsule did not retain the stream owner")
    reader = pa.RecordBatchReader._import_from_c_capsule(capsule)
    df = pl.from_arrow(reader)
    assert_frame_matches(f"{label}/capsule-keepalive", df, expected)
    del df, reader
    gc.collect()
    del capsule
    gc.collect()
    if stream_addr in _CAPSULE_OWNERS:
        raise AssertionError(f"{label}/capsule-keepalive: capsule destructor did not drop the stream owner")

    stream = parse_stream(lib, demo_ptr, demo_len)
    unused_addr = ctypes.addressof(stream)
    owner = BloodStream(stream)
    unused_capsule = owner.__arrow_c_stream__()
    del owner
    gc.collect()
    del unused_capsule
    gc.collect()
    if unused_addr in _CAPSULE_OWNERS:
        raise AssertionError(f"{label}/capsule-cleanup: capsule destructor did not drop the stream owner")
    if ctypes.c_uint64.from_address(unused_addr + 24).value != 0:
        raise AssertionError(f"{label}/capsule-cleanup: capsule destructor did not release the stream")


def timed_ms(samples):
    return {
        "min": min(samples) / 1e6,
        "median": statistics.median(samples) / 1e6,
        "max": max(samples) / 1e6,
        "runs": len(samples),
    }


def run_demo(lib, name, demo_path, oracle_path, dense_path, runs):
    demo_len = demo_path.stat().st_size
    with open(demo_path, "rb") as f:
        demo_map = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_COPY)
    demo_view = (ctypes.c_char * demo_len).from_buffer(demo_map)
    demo_ptr = ctypes.addressof(demo_view)
    try:
        expected, oracle_names = load_oracle(oracle_path)

        small = ctypes.create_string_buffer(1 << 20)
        rc_small, needed = parse_ipc(lib, demo_ptr, demo_len, small)
        if rc_small != FFI_ERR_TOO_SMALL:
            raise AssertionError(f"{name}: expected grow-and-retry too-small code, got {rc_small}")
        if needed <= len(small):
            raise AssertionError(f"{name}: expected needed {needed} > initial 1 MiB buffer")
        ipc_buffer, _ = parse_ipc_exact(lib, demo_ptr, demo_len, needed)
        ipc_bytes = ipc_buffer.raw[:needed]
        print(
            f"{name}: {demo_len} bytes demo, {expected.height} oracle rows, "
            f"{len(oracle_names)} categories, grow-retry needed {needed} bytes",
            flush=True,
        )

        for label in ("c_native", "c_pyarrow", "ipc_polars", "ipc_pyarrow"):
            if label.startswith("c_"):
                stream = parse_stream(lib, demo_ptr, demo_len)
                df = import_c_by_variant(stream, label)
                release_stream_if_live(stream)
            else:
                df = import_ipc_by_variant(ipc_bytes, label)
            assert_frame_matches(f"{name}/{label}", df, expected)
            del df
        gc.collect()

        check_capsule_keepalive(lib, name, demo_ptr, demo_len, expected)

        dense_small = ctypes.create_string_buffer(1 << 20)
        rc_dense_small, dense_needed = parse_dense_ipc(lib, demo_ptr, demo_len, dense_small)
        if rc_dense_small != FFI_ERR_TOO_SMALL:
            raise AssertionError(f"{name}/dense: expected grow-and-retry too-small code, got {rc_dense_small}")
        if dense_needed <= len(dense_small):
            raise AssertionError(f"{name}/dense: expected needed {dense_needed} > initial 1 MiB buffer")
        dense_buffer, _ = parse_dense_ipc_exact(lib, demo_ptr, demo_len, dense_needed)
        dense_bytes = dense_buffer.raw[:dense_needed]
        dense_df = import_ipc_polars(dense_bytes)
        if dense_df.schema != expected.schema:
            raise AssertionError(f"{name}/dense: schema {dense_df.schema} != {expected.schema}")
        dense_rows, dense_names_count = compare_dense_export_to_dense_oracle(name, dense_df, dense_path, expected)
        del dense_df, dense_bytes, dense_buffer, dense_small
        gc.collect()
        print(
            f"{name}/dense: {dense_rows} rows, {dense_names_count} names match {dense_path} "
            f"(grow-retry needed {dense_needed} bytes)",
            flush=True,
        )

        results = {}
        for variant in ("c_native", "c_pyarrow", "ipc_polars", "ipc_pyarrow"):
            parse_samples = []
            import_samples = []
            total_samples = []
            for _ in range(runs):
                if variant.startswith("c_"):
                    t0 = time.perf_counter_ns()
                    stream = parse_stream(lib, demo_ptr, demo_len)
                    t1 = time.perf_counter_ns()
                    df = import_c_by_variant(stream, variant)
                    t2 = time.perf_counter_ns()
                    parse_samples.append(t1 - t0)
                    import_samples.append(t2 - t1)
                    total_samples.append(t2 - t0)
                    release_stream_if_live(stream)
                else:
                    buf = ctypes.create_string_buffer(needed)
                    t0 = time.perf_counter_ns()
                    rc, got = parse_ipc(lib, demo_ptr, demo_len, buf)
                    if rc != FFI_OK or got != needed:
                        raise AssertionError(f"{name}/{variant}: parse_ipc rc={rc} got={got} want={needed}")
                    t1 = time.perf_counter_ns()
                    data = buf.raw[:needed]
                    df = import_ipc_by_variant(data, variant)
                    t2 = time.perf_counter_ns()
                    parse_samples.append(t1 - t0)
                    import_samples.append(t2 - t1)
                    total_samples.append(t2 - t0)
                    del data, buf
                del df
                gc.collect()
            results[variant] = {
                "parse": timed_ms(parse_samples),
                "import": timed_ms(import_samples),
                "total": timed_ms(total_samples),
            }
            print(f"{name}/{variant}: {results[variant]}", flush=True)
        return results
    finally:
        del demo_view
        demo_map.close()


def default_demos(repo_root):
    substitute = Path(
        os.path.expanduser(
            "~/Downloads/iem-cologne-major-2026-spirit-vs-falcons-bo3-wEPPcZigNVs8eZdF9kjqcz/"
            "spirit-vs-falcons-m2-mirage.dem"
        )
    )
    demos = [
        (
            "test_demo",
            repo_root / "src/parser/test_demo.dem",
            Path("/tmp/opencode/sparse_test_demo.bin"),
            Path("/tmp/opencode/dense_test_demo/dense.bin"),
        ),
    ]
    if substitute.exists():
        demos.append(
            (
                "large_mirage",
                substitute,
                Path("/tmp/opencode/sparse_large.bin"),
                Path("/tmp/opencode/dense_large/dense.bin"),
            )
        )
    return demos


def main():
    repo_root = Path(__file__).resolve().parent.parent
    parser = argparse.ArgumentParser(description="Blood cdylib Arrow C Data / IPC Python comparison")
    parser.add_argument("--lib", default=str(Path(__file__).resolve().with_name("libblood_parser.so")))
    parser.add_argument("--demo", action="append", default=[], metavar="NAME=DEMO=ORACLE=DENSE")
    parser.add_argument("--runs", type=int, default=5)
    args = parser.parse_args()

    if args.demo:
        demos = []
        for spec in args.demo:
            parts = spec.split("=")
            if len(parts) != 4:
                parser.error("--demo expects NAME=DEMO_PATH=ORACLE_PATH=DENSE_PATH")
            demos.append((parts[0], Path(parts[1]), Path(parts[2]), Path(parts[3])))
    else:
        demos = default_demos(repo_root)

    lib = load_library(args.lib)
    for name, demo_path, oracle_path, dense_path in demos:
        if not demo_path.exists():
            raise FileNotFoundError(demo_path)
        if not oracle_path.exists():
            raise FileNotFoundError(
                f"{oracle_path} missing; generate with "
                f"target/release/spike_golden_dump entities_sparse {demo_path} {oracle_path}"
            )
        if not dense_path.exists():
            raise FileNotFoundError(
                f"{dense_path} missing; generate with "
                f"target/release/spike_golden_dump entities {demo_path} {dense_path.parent}"
            )
        run_demo(lib, name, demo_path, oracle_path, dense_path, args.runs)


if __name__ == "__main__":
    main()
