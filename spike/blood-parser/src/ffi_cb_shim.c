// Temporary workaround for upstream anomalyco/blood#3023 (fix PR #3476):
// wasm-ld rejects @c_symbol CFn imports (data symbol) against @c_fn definitions
// (function symbol). Remove once the upstream fix lands; tracked by issue #60.

#include <stdint.h>

extern int32_t blood_ffi_stream_get_schema(void *stream, void *out);
extern int32_t blood_ffi_stream_get_next(void *stream, void *out);
extern void *blood_ffi_stream_last_error(void *stream);
extern void blood_ffi_stream_release(void *stream);
extern void blood_ffi_schema_release(void *schema);
extern void blood_ffi_schema_release_child(void *schema);
extern void blood_ffi_array_release(void *array);
extern void blood_ffi_array_release_child(void *array);

uint64_t blood_ffi_cb_stream_get_schema(void) {
    return (uint64_t)(uintptr_t)&blood_ffi_stream_get_schema;
}

uint64_t blood_ffi_cb_stream_get_next(void) {
    return (uint64_t)(uintptr_t)&blood_ffi_stream_get_next;
}

uint64_t blood_ffi_cb_stream_last_error(void) {
    return (uint64_t)(uintptr_t)&blood_ffi_stream_last_error;
}

uint64_t blood_ffi_cb_stream_release(void) {
    return (uint64_t)(uintptr_t)&blood_ffi_stream_release;
}

uint64_t blood_ffi_cb_schema_release(void) {
    return (uint64_t)(uintptr_t)&blood_ffi_schema_release;
}

uint64_t blood_ffi_cb_schema_release_child(void) {
    return (uint64_t)(uintptr_t)&blood_ffi_schema_release_child;
}

uint64_t blood_ffi_cb_array_release(void) {
    return (uint64_t)(uintptr_t)&blood_ffi_array_release;
}

uint64_t blood_ffi_cb_array_release_child(void) {
    return (uint64_t)(uintptr_t)&blood_ffi_array_release_child;
}
