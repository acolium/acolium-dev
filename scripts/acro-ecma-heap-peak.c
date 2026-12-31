/* Preloaded into a measured process: at exit, prints the largest sum of live malloc blocks, in
 * usable bytes, to the file named by HEAP_PEAK_FILE. Works alike for both engines, because both
 * use the allocator of the C library. Built by scripts/acro-ecma-cells.py. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <malloc.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>

extern void *__libc_malloc(size_t);
extern void __libc_free(void *);
extern void *__libc_calloc(size_t, size_t);
extern void *__libc_realloc(void *, size_t);
extern void *__libc_memalign(size_t, size_t);

static atomic_long live, peak;

static void add(long bytes) {
    long now = atomic_fetch_add(&live, bytes) + bytes, old = atomic_load(&peak);
    while (now > old && !atomic_compare_exchange_weak(&peak, &old, now)) {}
}
static void *added(void *block) {
    if (block) add((long)malloc_usable_size(block));
    return block;
}
void *malloc(size_t size) { return added(__libc_malloc(size)); }
void *calloc(size_t count, size_t size) { return added(__libc_calloc(count, size)); }
void *memalign(size_t align, size_t size) { return added(__libc_memalign(align, size)); }
void *aligned_alloc(size_t align, size_t size) { return memalign(align, size); }
int posix_memalign(void **out, size_t align, size_t size) {
    *out = memalign(align, size);
    return *out ? 0 : 12;
}
void free(void *block) {
    if (block) add(-(long)malloc_usable_size(block));
    __libc_free(block);
}
void *realloc(void *block, size_t size) {
    long old = block ? (long)malloc_usable_size(block) : 0;
    void *moved = __libc_realloc(block, size);
    if (moved) add((long)malloc_usable_size(moved) - old);
    else if (size == 0) add(-old);
    return moved;
}
__attribute__((destructor)) static void report(void) {
    const char *path = getenv("HEAP_PEAK_FILE");
    FILE *file = path ? fopen(path, "w") : NULL;
    long value = atomic_load(&peak);
    if (file) { fprintf(file, "%ld\n", value); fclose(file); }
}
