#include <stdint.h>

static uint64_t blood_huf_cache_handle;

uint64_t blood_huf_cache_load(void) {
    return __atomic_load_n(&blood_huf_cache_handle, __ATOMIC_ACQUIRE);
}

int32_t blood_huf_cache_store_if_empty(uint64_t handle) {
    uint64_t expected = 0;
    return __atomic_compare_exchange_n(
        &blood_huf_cache_handle, &expected, handle, 0, __ATOMIC_RELEASE, __ATOMIC_ACQUIRE
    ) ? 1 : 0;
}
