// Ends the program as soon as a thread does, while it plays, what may make it late: take or give back
// memory, or call the system. For a C program or library that is there before the plugin.
//
// Memory: a program's own `malloc` and the like come before those of the C library, also for the
// libraries it loads. So the plugin calls the ones below, and they know which thread is playing.
// System calls: Linux can turn those of one thread into a signal, and the thread switches it on and
// off by writing to a variable. Taking a lock that is free is no system call, so a lock is noticed
// only when the audio thread finds it taken, which is likely while sounds are replaced at any time.

#define _GNU_SOURCE
#include <dlfcn.h>
#include <execinfo.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#include <unistd.h>

static void check(bool holds, const char *what) {
    if (holds) return;
    fprintf(stderr, "FAILED  %s\n", what);
    exit(1);
}

// ---- What is forbidden while playing

static _Thread_local bool playing;
// The kernel reads it before every system call of the audio thread.
static _Thread_local volatile char system_calls = SYSCALL_DISPATCH_FILTER_ALLOW;
// While the host itself does something forbidden, to see that it is noticed.
static _Thread_local bool rehearsing;
static _Thread_local int noticed;

static const void *plugin_file_start;
static const char *plugin_file;
static char doing[512];

static void begin_watching(void) {
    playing = true;
#ifdef __x86_64__
    system_calls = SYSCALL_DISPATCH_FILTER_BLOCK;
#endif
}

static void end_watching(void) {
    system_calls = SYSCALL_DISPATCH_FILTER_ALLOW;
    playing = false;
}

// Says what the plugin did, and from where, and ends the program.
static void forbidden(const char *what) {
    end_watching();
    if (rehearsing) {
        noticed++;
        return;
    }
    fprintf(stderr, "FAILED  %s on the audio thread, with %s\n", what, doing);
    void *calls[64];
    int count = backtrace(calls, 64);
    char command[4096];
    size_t length = snprintf(command, sizeof command, "addr2line -Cfipe '%s'", plugin_file);
    for (int i = 0; i < count; i++) {
        Dl_info in;
        if (!dladdr(calls[i], &in) || in.dli_fbase != plugin_file_start) continue;
        // The call is before the place it returns to.
        size_t place = (const char *)calls[i] - (const char *)in.dli_fbase - 1;
        length += snprintf(command + length, sizeof command - length, " %#zx", place);
    }
    // Without the steps inside of Rust's own library.
    snprintf(command + length, sizeof command - length, " | grep -v /rustc/ >&2");
    fprintf(stderr, "Called from, the innermost first (%s):\n", command);
    if (system(command) != 0) backtrace_symbols_fd(calls, count, STDERR_FILENO);
    _exit(1);
}

static void system_called(int signal, siginfo_t *info, void *context) {
    char what[64];
    snprintf(what, sizeof what, "system call %d", info->si_syscall);
    forbidden(what);
}

// ---- Memory

extern void *__libc_malloc(size_t);
extern void *__libc_calloc(size_t, size_t);
extern void *__libc_realloc(void *, size_t);
extern void *__libc_memalign(size_t, size_t);
extern void __libc_free(void *);

static atomic_ulong taken, given_back;

static void takes_memory(const char *how) {
    taken++;
    if (playing) forbidden(how);
}

void *malloc(size_t size) {
    takes_memory("malloc");
    return __libc_malloc(size);
}

void *calloc(size_t count, size_t size) {
    takes_memory("calloc");
    return __libc_calloc(count, size);
}

void *realloc(void *memory, size_t size) {
    takes_memory("realloc");
    return __libc_realloc(memory, size);
}

void *memalign(size_t alignment, size_t size) {
    takes_memory("memalign");
    return __libc_memalign(alignment, size);
}

void *aligned_alloc(size_t alignment, size_t size) {
    takes_memory("aligned_alloc");
    return __libc_memalign(alignment, size);
}

int posix_memalign(void **memory, size_t alignment, size_t size) {
    takes_memory("posix_memalign");
    *memory = __libc_memalign(alignment, size);
    return *memory ? 0 : 12; // ENOMEM
}

void free(void *memory) {
    given_back++;
    if (playing) forbidden("free");
    __libc_free(memory);
}

// To be called once, before anything plays.
static void prepare_watching(void) {
    struct sigaction action = {.sa_sigaction = system_called, .sa_flags = SA_SIGINFO};
    check(sigaction(SIGSYS, &action, NULL) == 0, "system calls can be watched");
}

// To be called on each thread that will play.
static void prepare_thread(void) {
#ifdef __x86_64__
    // Other processors learned this in later versions of Linux. The memory is watched on all.
    check(prctl(PR_SET_SYSCALL_USER_DISPATCH, PR_SYS_DISPATCH_ON, 0, 0, &system_calls) == 0,
          "Linux is 5.11 or newer and lets the host watch system calls");
#endif
}
