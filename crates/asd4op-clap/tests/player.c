// A small host for a finished asd.4op.clap: loads the file, plays a note and listens. Rust can only
// load a file with `unsafe`, so this is in C. `scripts/play-clap.sh` builds and runs it.
//
// Usage: player <the library> <the plugin, which on a Mac is the folder around the library>

#include <clap/clap.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include <windows.h>
static const void *entry_of(const char *library) {
    HMODULE module = LoadLibraryA(library);
    if (!module) fprintf(stderr, "error %lu\n", GetLastError());
    return module ? (const void *)GetProcAddress(module, "clap_entry") : NULL;
}
#else
#include <dlfcn.h>
static const void *entry_of(const char *library) {
    void *module = dlopen(library, RTLD_NOW | RTLD_LOCAL);
    if (!module) fprintf(stderr, "%s\n", dlerror());
    return module ? dlsym(module, "clap_entry") : NULL;
}
#endif

#define FRAMES 512

static void check(bool holds, const char *what) {
    printf("%s %s\n", holds ? "ok     " : "FAILED ", what);
    if (!holds) exit(1);
}

static const void *no_extension(const clap_host_t *host, const char *id) { return NULL; }
static void ignore(const clap_host_t *host) {}

static uint32_t event_count(const clap_input_events_t *events) { return events->ctx ? 1 : 0; }
static const clap_event_header_t *event_at(const clap_input_events_t *events, uint32_t index) {
    return events->ctx;
}
static bool take_event(const clap_output_events_t *events, const clap_event_header_t *event) {
    return true;
}

// Plays on, beginning with the event if there is one, and returns the loudest sample.
static float play(const clap_plugin_t *plugin, clap_event_note_t *event, int blocks) {
    static float left[FRAMES], right[FRAMES];
    static int64_t played = 0;
    float *sides[] = {left, right};
    float loudest = 0;
    for (int block = 0; block < blocks; block++) {
        clap_audio_buffer_t output = {.data32 = sides, .channel_count = 2};
        clap_input_events_t in = {block == 0 ? event : NULL, event_count, event_at};
        clap_output_events_t out = {NULL, take_event};
        clap_process_t process = {
            .steady_time = played,
            .frames_count = FRAMES,
            .audio_outputs = &output,
            .audio_outputs_count = 1,
            .in_events = &in,
            .out_events = &out,
        };
        if (plugin->process(plugin, &process) == CLAP_PROCESS_ERROR) check(false, "playing");
        played += FRAMES;
        for (int side = 0; side < 2; side++) {
            for (int frame = 0; frame < FRAMES; frame++) {
                if (!isfinite(sides[side][frame])) check(false, "every sample is a number");
                loudest = fmaxf(loudest, fabsf(sides[side][frame]));
            }
        }
    }
    return loudest;
}

int main(int count, char **arguments) {
    check(count == 3, "usage: player <library> <plugin>");
    const clap_plugin_entry_t *entry = entry_of(arguments[1]);
    check(entry != NULL, "the file loads and has clap_entry");
    check(entry->init(arguments[2]), "it starts");
    const clap_plugin_factory_t *factory = entry->get_factory(CLAP_PLUGIN_FACTORY_ID);
    check(factory && factory->get_plugin_count(factory) == 1, "there is one plugin in it");
    const clap_plugin_descriptor_t *about = factory->get_plugin_descriptor(factory, 0);
    check(strcmp(about->name, "asd.4op") == 0, "which is asd.4op");

    clap_host_t host = {
        .clap_version = CLAP_VERSION_INIT,
        .name = "player",
        .vendor = "",
        .url = "",
        .version = "1",
        .get_extension = no_extension,
        .request_restart = ignore,
        .request_process = ignore,
        .request_callback = ignore,
    };
    const clap_plugin_t *plugin = factory->create_plugin(factory, &host, about->id);
    check(plugin && plugin->init(plugin), "an asd.4op is made");
    check(plugin->activate(plugin, 48000, 1, FRAMES), "it gets ready for 48 kHz");
    check(plugin->start_processing(plugin), "and begins");

    clap_event_note_t note = {
        .header = {sizeof note, 0, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_NOTE_ON, 0},
        .note_id = -1,
        .key = 60,
        .velocity = 0.8,
    };
    check(play(plugin, NULL, 20) == 0, "it is silent before the first note");
    float loudest = play(plugin, &note, 50);
    printf("note    the loudest sample is %f\n", loudest);
    check(loudest > 0.01f && loudest <= 1, "the note sounds");
    note.header.type = CLAP_EVENT_NOTE_OFF;
    play(plugin, &note, 400);
    check(play(plugin, NULL, 20) < 0.0001f, "and ends after the key is let go");

    plugin->stop_processing(plugin);
    plugin->deactivate(plugin);
    plugin->destroy(plugin);
    entry->deinit();
    puts("All passed.");
    return 0;
}
