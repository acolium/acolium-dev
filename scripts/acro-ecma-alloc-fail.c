/* Shows how a program behaves when memory runs out, one thread at a time:
 *
 *   ALLOC_FAIL_BYTES   the least size of an allocation that may fail (65536)
 *   ALLOC_FAIL_ONE_IN  such an allocation fails at random, one in this many times
 *   ALLOC_FAIL_ABOVE   such an allocation fails when its thread would hold more than this. With
 *                      ALLOC_FAIL_THREAD, only in threads with this name
 *   ALLOC_THREAD_BYTES any allocation ends the process when the thread would hold more than this,
 *                      which finds memory that escapes a limit
 *
 * Smaller allocations never fail. Rust's own collections end the process when they do, and a system
 * that is short of memory rarely refuses them.
 *
 *   cc -O2 -shared -fPIC -o fail.so scripts/acro-ecma-alloc-fail.c
 *   ALLOC_FAIL_ABOVE=8000000 LD_PRELOAD=./fail.so PROGRAM
 */
#define _GNU_SOURCE
#include <errno.h>
#include <malloc.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <unistd.h>

extern void *__libc_malloc(size_t);
extern void *__libc_calloc(size_t, size_t);
extern void *__libc_realloc(void *, size_t);
extern void __libc_free(void *);

static size_t least;
static unsigned one_in;
static size_t most;
static size_t above;
static __thread uint32_t state;
/* What the thread has allocated, less what it has freed. */
static __thread intptr_t held;
static const char *only;

__attribute__((constructor)) static void start(void) {
    only = getenv("ALLOC_FAIL_THREAD");
    const char *bytes = getenv("ALLOC_FAIL_BYTES");
    const char *rate = getenv("ALLOC_FAIL_ONE_IN");
    least = bytes ? strtoul(bytes, 0, 10) : 65536;
    const char *bound = getenv("ALLOC_THREAD_BYTES");
    most = bound ? strtoul(bound, 0, 10) : 0;
    const char *full = getenv("ALLOC_FAIL_ABOVE");
    above = full ? strtoul(full, 0, 10) : 0;
    one_in = rate ? strtoul(rate, 0, 10) : 0;
}

static int is_meant(void) {
    char name[16] = {0};
    return !only || (prctl(PR_GET_NAME, name) == 0 && strcmp(name, only) == 0);
}

static int fails(size_t size) {
    if (size < least) return 0;
    if (above && held + (intptr_t)size > (intptr_t)above && is_meant()) {
        errno = ENOMEM;
        return 1;
    }
    if (!one_in) return 0;
    if (!state) state = (uint32_t)(uintptr_t)&state | 1;
    state ^= state << 13;
    state ^= state >> 17;
    state ^= state << 5;
    if (state % one_in) return 0;
    errno = ENOMEM;
    return 1;
}

/* Checked before the allocation, so that one that is far too large shows its caller. */
static void take(size_t size) {
    if (most && held + (intptr_t)size > (intptr_t)most) {
        static const char text[] = "one thread holds too much memory\n";
        if (write(2, text, sizeof text - 1) < 0) abort();
        abort();
    }
}

static void *given(void *block) {
    if (block) held += malloc_usable_size(block);
    return block;
}

void *malloc(size_t size) {
    take(size);
    return fails(size) ? 0 : given(__libc_malloc(size));
}

void *calloc(size_t count, size_t size) {
    if (size && count > SIZE_MAX / size) return 0;
    take(count * size);
    return fails(count * size) ? 0 : given(__libc_calloc(count, size));
}

void *realloc(void *old, size_t size) {
    size_t before = old ? malloc_usable_size(old) : 0;
    if (size > before) take(size - before);
    /* To shrink a block never fails: the allocators of the systems in question do it in place. */
    if (size > before && fails(size)) return 0;
    void *block = __libc_realloc(old, size);
    if (block || !size) held -= before;
    return given(block);
}

void free(void *block) {
    if (block) held -= malloc_usable_size(block);
    __libc_free(block);
}
