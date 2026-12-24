// `audio_watch.h` for a program in Rust, which this library is loaded before. Such a program cannot
// call the functions there without `unsafe`, but it can yield: a thread that does so begins to play, and
// stops playing with the next time. `audio_thread.rs` builds it.

#include "audio_watch.h"
#include <sys/auxv.h>

int sched_yield(void) {
    static _Thread_local bool prepared;
    if (playing) {
        end_watching();
        return 0;
    }
    if (!prepared) prepare_thread();
    prepared = true;
    begin_watching();
    return 0;
}

__attribute__((constructor)) static void begin(void) {
    static char program[4096];
    check(readlink("/proc/self/exe", program, sizeof program - 1) > 0, "the program has a file");
    plugin_file = program;
    // Its headers are at the beginning of the file.
    plugin_file_start = (const void *)(getauxval(AT_PHDR) & ~0xFFFul);
    snprintf(doing, sizeof doing, "notes from the screen");
    prepare_watching();
}
