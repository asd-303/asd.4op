// A host that plays a finished asd.4op.clap and ends with an error as soon as the audio thread does
// what may make it late: take or give back memory, or call the system, as it would to read a file or
// to wait for another thread. `audio_thread.rs` builds and runs it, on Linux only.
//
// Memory: a program's own `malloc` and the like come before those of the C library, also for the
// libraries it loads. So the plugin calls the ones below, and they know which thread is playing.
// System calls: Linux can turn those of one thread into a signal, and the thread switches that on and
// off by writing to a variable. Taking a lock that is free is no system call, so a lock is noticed
// only when the audio thread finds it taken, which is likely while sounds are replaced at any time.
//
// Usage: audio_thread <asd.4op.clap> <sound>...

#define _GNU_SOURCE
#include <clap/clap.h>
#include <dlfcn.h>
#include <execinfo.h>
#include <math.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#include <unistd.h>

#define SAMPLE_RATE 48000
#define MOST_FRAMES 512
#define MOST_EVENTS 1024
#define MOST_SOUNDS 256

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

// ---- The audio thread

static const clap_plugin_t *plugin;
static clap_param_info_t *parameters;
static uint32_t parameter_count;
static uint32_t frames;
static clap_process_status status;
static float loudest;

typedef union {
    clap_event_header_t header;
    clap_event_note_t note;
    clap_event_note_expression_t expression;
    clap_event_param_value_t value;
    clap_event_midi_t midi;
    clap_event_transport_t transport;
} event_t;

static event_t events[MOST_EVENTS];
static uint32_t event_count;

static uint32_t count_events(const clap_input_events_t *list) { return event_count; }
static const clap_event_header_t *event_at(const clap_input_events_t *list, uint32_t index) {
    return &events[index].header;
}
static bool take_event(const clap_output_events_t *list, const clap_event_header_t *event) {
    return true;
}
static const clap_input_events_t input_events = {NULL, count_events, event_at};
static const clap_output_events_t output_events = {NULL, take_event};

// Puts an event into the next block, some samples after the one before.
static void send(event_t event, uint32_t size, uint16_t type) {
    check(event_count < MOST_EVENTS, "there is room for the event");
    uint32_t time = event_count * 5;
    if (time >= frames) time = frames - 1;
    event.header = (clap_event_header_t){size, time, CLAP_CORE_EVENT_SPACE_ID, type, 0};
    events[event_count++] = event;
}

static void send_note(uint16_t type, int16_t key) {
    clap_event_note_t note = {.note_id = -1, .key = key, .velocity = 0.8};
    send((event_t){.note = note}, sizeof note, type);
}

static void send_midi(uint8_t status_byte, uint8_t first, uint8_t second) {
    clap_event_midi_t midi = {.data = {status_byte, first, second}};
    send((event_t){.midi = midi}, sizeof midi, CLAP_EVENT_MIDI);
}

static void send_pressure(int16_t key, double pressure) {
    clap_event_note_expression_t expression = {
        .expression_id = CLAP_NOTE_EXPRESSION_PRESSURE,
        .note_id = -1,
        .key = key,
        .value = pressure,
    };
    send((event_t){.expression = expression}, sizeof expression, CLAP_EVENT_NOTE_EXPRESSION);
}

static void send_value(const clap_param_info_t *parameter, double to) {
    clap_event_param_value_t value = {
        .param_id = parameter->id,
        .note_id = -1,
        .port_index = -1,
        .channel = -1,
        .key = -1,
        .value = to,
    };
    send((event_t){.value = value}, sizeof value, CLAP_EVENT_PARAM_VALUE);
}

static const clap_param_info_t *named(const char *name) {
    for (uint32_t i = 0; i < parameter_count; i++) {
        if (strcmp(parameters[i].name, name) == 0) return &parameters[i];
    }
    check(false, name);
    return NULL;
}

static clap_event_transport_t song(double tempo) {
    static double beats = 0;
    beats += 0.25;
    return (clap_event_transport_t){
        .header = {sizeof(clap_event_transport_t), 0, CLAP_CORE_EVENT_SPACE_ID,
                   CLAP_EVENT_TRANSPORT, 0},
        .flags = CLAP_TRANSPORT_HAS_TEMPO | CLAP_TRANSPORT_HAS_BEATS_TIMELINE |
                 CLAP_TRANSPORT_IS_PLAYING,
        .song_pos_beats = (clap_beattime)(beats * CLAP_BEATTIME_FACTOR),
        .tempo = tempo,
    };
}

// Plays so many blocks, the first with the events sent since the last.
static void play(int blocks) {
    static float left[MOST_FRAMES], right[MOST_FRAMES];
    static int64_t played = 0;
    float *sides[] = {left, right};
    for (int block = 0; block < blocks; block++) {
        clap_audio_buffer_t output = {.data32 = sides, .channel_count = 2};
        // The tempo changes all the time.
        clap_event_transport_t transport = song(played / frames % 2 ? 90 : 140);
        clap_process_t process = {
            .steady_time = played,
            .frames_count = frames,
            .transport = &transport,
            .audio_outputs = &output,
            .audio_outputs_count = 1,
            .in_events = &input_events,
            .out_events = &output_events,
        };
        begin_watching();
        status = plugin->process(plugin, &process);
        end_watching();
        check(status != CLAP_PROCESS_ERROR, "playing");
        event_count = 0;
        played += frames;
        for (uint32_t frame = 0; frame < frames; frame++) {
            loudest = fmaxf(loudest, fmaxf(fabsf(left[frame]), fabsf(right[frame])));
        }
    }
}

static void send_chord(uint16_t type, int first, int end) {
    for (int note = first; note < end; note++) send_note(type, 36 + 5 * note);
}

static void move_wheels_and_tempo(void) {
    send_midi(0xB0, 1, 100); // the modulation wheel
    send_midi(0xE0, 0, 100); // bend
    send_midi(0xD0, 90, 0);  // aftertouch, of all keys and of one
    send_midi(0xA0, 41, 70);
    send_pressure(-1, 0.3);
    send_pressure(46, 0.6);
    send((event_t){.transport = song(100)}, sizeof(clap_event_transport_t), CLAP_EVENT_TRANSPORT);
}

// Plays the sound as it is, then in each voice mode without unison and with the most, always with
// more keys than voices. Leaves keys held, so that the next sound replaces one that is heard.
static void perform(void) {
    loudest = 0;
    send_chord(CLAP_EVENT_NOTE_ON, 0, 4);
    play(4);
    const clap_param_info_t *mode = named("Voice Mode"), *unison = named("Unison Voices");
    for (double m = mode->min_value; m <= mode->max_value; m++) {
        for (int most = 0; most < 2; most++) {
            send_value(mode, m);
            send_value(unison, most ? unison->max_value : unison->min_value);
            send_value(named("Voices"), 4);
            send_chord(CLAP_EVENT_NOTE_ON, 0, 8);
            play(2);
            move_wheels_and_tempo();
            play(2);
            // Two are let go and two pressed again, one of them while it is still held.
            send_chord(CLAP_EVENT_NOTE_OFF, 5, 8);
            send_chord(CLAP_EVENT_NOTE_ON, 4, 6);
            play(2);
            send_chord(CLAP_EVENT_NOTE_OFF, 0, 8);
            play(1);
        }
    }
    send_midi(0xB0, 121, 0); // the wheels go back
    send_note(CLAP_EVENT_NOTE_ON, 48);
    send_midi(0xB0, 123, 0); // all keys go up
    play(1);
    send_midi(0xB0, 120, 0); // silence
    play(1);
    send_note(CLAP_EVENT_NOTE_ON, 48);
    send_note(CLAP_EVENT_NOTE_CHOKE, 48);
    send_midi(0x90, 50, 100);
    send_midi(0x80, 50, 0);
    send_chord(CLAP_EVENT_NOTE_ON, 0, 4);
    play(2);
}

static bool ends_with(const char *text, const char *end) {
    size_t length = strlen(text), end_length = strlen(end);
    return length >= end_length && strcmp(text + length - end_length, end) == 0;
}

// The value a parameter has while others change: every part of the sound is on and moves something,
// or the changes might be of what is not played.
static double usual_value(const clap_param_info_t *parameter) {
    const char *name = parameter->name;
    bool all = ends_with(name, " On") || ends_with(name, " Level") || strstr(name, " Amount");
    return all ? parameter->max_value : parameter->default_value;
}

// Gives every parameter all of its steps, or its ends and its middle, while notes sound.
static void change_every_parameter(void) {
    for (uint32_t i = 0; i < parameter_count; i++) {
        send_value(&parameters[i], usual_value(&parameters[i]));
    }
    play(1);
    for (uint32_t i = 0; i < parameter_count; i++) {
        const clap_param_info_t *parameter = &parameters[i];
        double from = parameter->min_value, to = parameter->max_value;
        double step = parameter->flags & CLAP_PARAM_IS_STEPPED ? 1 : (to - from) / 2;
        send_chord(CLAP_EVENT_NOTE_OFF, 0, 2);
        send_chord(CLAP_EVENT_NOTE_ON, 0, 2);
        play(1);
        for (double value = from; value <= to; value += step) {
            send_value(parameter, value);
            play(1);
        }
        send_value(parameter, usual_value(parameter));
    }
    // A host also hands over values without playing.
    send_value(named("Gain"), named("Gain")->default_value);
    const clap_plugin_params_t *extension = plugin->get_extension(plugin, CLAP_EXT_PARAMS);
    begin_watching();
    extension->flush(plugin, &input_events, &output_events);
    end_watching();
    event_count = 0;
}

static void play_until_silent(void) {
    send_midi(0xB0, 123, 0);
    // Longer than the longest release.
    for (int block = 0; block < 25 * SAMPLE_RATE / (int)frames; block++) {
        play(1);
        if (status == CLAP_PROCESS_SLEEP) break;
    }
    check(status == CLAP_PROCESS_SLEEP, "the notes end after the keys are let go");
    send_chord(CLAP_EVENT_NOTE_ON, 0, 4);
    play(1);
}

static atomic_bool all_replaced;

static void play_while_sounds_are_replaced(void) {
    while (!all_replaced) {
        send_chord(CLAP_EVENT_NOTE_ON, 0, 4);
        play(8);
        send_chord(CLAP_EVENT_NOTE_OFF, 0, 4);
        play(2);
    }
}

static void begin(void) {
    begin_watching();
    bool begun = plugin->start_processing(plugin);
    end_watching();
    check(begun, "it begins to play");
}

static void stop(void) {
    begin_watching();
    plugin->stop_processing(plugin);
    end_watching();
}

// Does what is forbidden and sees that it is noticed.
static void rehearse(void) {
    // Read anew, so that the compiler does not leave out memory that nobody uses.
    void *(*volatile take)(size_t) = malloc;
    void (*volatile give_back)(void *) = free;
    rehearsing = true;
    noticed = 0;
    begin_watching();
    void *memory = take(1);
    end_watching();
    check(noticed == 1, "taking memory is noticed");
    begin_watching();
    give_back(memory);
    end_watching();
    check(noticed == 2, "giving memory back is noticed");
#ifdef __x86_64__
    begin_watching();
    syscall(SYS_getppid);
    end_watching();
    check(noticed == 3, "a system call is noticed");
#endif
    rehearsing = false;
}

static void *audio_thread(void *job) {
#ifdef __x86_64__
    // Other processors learned this in later versions of Linux. The memory is watched on all.
    check(prctl(PR_SET_SYSCALL_USER_DISPATCH, PR_SYS_DISPATCH_ON, 0, 0, &system_calls) == 0,
          "Linux is 5.11 or newer and lets the host watch system calls");
#endif
    rehearse();
    (*(void (**)(void))job)();
    return NULL;
}

// Every job gets a new thread: hosts change theirs too, and what a thread does only the first time
// has to be fit for playing as well.
static pthread_t start_on_audio_thread(void (**job)(void)) {
    pthread_t thread;
    check(pthread_create(&thread, NULL, audio_thread, job) == 0, "an audio thread starts");
    return thread;
}

static void on_audio_thread(void (*job)(void)) { pthread_join(start_on_audio_thread(&job), NULL); }

// ---- The main thread

typedef struct {
    const char *name;
    char *content;
    size_t size, read;
} sound_t;

static sound_t read_sound(const char *path) {
    FILE *file = fopen(path, "rb");
    check(file && fseek(file, 0, SEEK_END) == 0, path);
    sound_t sound = {.name = strrchr(path, '/') ? strrchr(path, '/') + 1 : path};
    sound.size = ftell(file);
    sound.content = malloc(sound.size);
    rewind(file);
    check(fread(sound.content, 1, sound.size, file) == sound.size, path);
    fclose(file);
    return sound;
}

static int64_t read_content(const clap_istream_t *stream, void *buffer, uint64_t size) {
    sound_t *sound = stream->ctx;
    size_t left = sound->size - sound->read;
    if (size > left) size = left;
    memcpy(buffer, sound->content + sound->read, size);
    sound->read += size;
    return size;
}

static void load(sound_t *sound) {
    const clap_plugin_state_t *state = plugin->get_extension(plugin, CLAP_EXT_STATE);
    clap_istream_t stream = {sound, read_content};
    sound->read = 0;
    check(state->load(plugin, &stream), sound->name);
}

static const void *no_extension(const clap_host_t *host, const char *id) { return NULL; }
static void ignore(const clap_host_t *host) {}

int main(int count, char **arguments) {
    check(count >= 4 && count - 2 <= MOST_SOUNDS, "usage: audio_thread <asd.4op.clap> <sound>...");
    plugin_file = arguments[1];
    static sound_t sounds[MOST_SOUNDS];
    int sound_count = count - 2;
    for (int i = 0; i < sound_count; i++) sounds[i] = read_sound(arguments[2 + i]);

    struct sigaction action = {.sa_sigaction = system_called, .sa_flags = SA_SIGINFO};
    check(sigaction(SIGSYS, &action, NULL) == 0, "system calls can be watched");

    void *library = dlopen(plugin_file, RTLD_NOW | RTLD_LOCAL);
    if (!library) fprintf(stderr, "%s\n", dlerror());
    check(library != NULL, "the file loads");
    const clap_plugin_entry_t *entry = dlsym(library, "clap_entry");
    Dl_info in;
    check(entry && dladdr(entry, &in), "it has clap_entry");
    plugin_file_start = in.dli_fbase;
    check(entry->init(plugin_file), "it starts");
    const clap_plugin_factory_t *factory = entry->get_factory(CLAP_PLUGIN_FACTORY_ID);
    clap_host_t host = {
        .clap_version = CLAP_VERSION_INIT,
        .name = "audio_thread",
        .vendor = "",
        .url = "",
        .version = "1",
        .get_extension = no_extension,
        .request_restart = ignore,
        .request_process = ignore,
        .request_callback = ignore,
    };
    plugin = factory->create_plugin(factory, &host, factory->get_plugin_descriptor(factory, 0)->id);
    check(plugin && plugin->init(plugin), "an asd.4op is made");

    const clap_plugin_params_t *extension = plugin->get_extension(plugin, CLAP_EXT_PARAMS);
    parameter_count = extension->count(plugin);
    parameters = calloc(parameter_count, sizeof *parameters);
    for (uint32_t i = 0; i < parameter_count; i++) {
        check(extension->get_info(plugin, i, &parameters[i]), "every parameter is known");
    }

    // Loading needs memory. If none of that is seen here, the plugin gets it from elsewhere, and
    // the rest would prove nothing.
    unsigned long taken_before = taken, given_back_before = given_back;
    load(&sounds[0]);
    check(taken > taken_before, "the memory that the plugin takes is seen");
    check(given_back > given_back_before, "and what it gives back");

    static const uint32_t sizes[] = {64, MOST_FRAMES};
    for (int size = 0; size < 2; size++) {
        frames = sizes[size];
        check(plugin->activate(plugin, SAMPLE_RATE, 1, frames), "it gets ready to play");
        on_audio_thread(begin);
        for (int i = 0; i < sound_count; i++) {
            snprintf(doing, sizeof doing, "%s, %u samples at a time", sounds[i].name, frames);
            load(&sounds[i]);
            on_audio_thread(perform);
            check(loudest > 0, doing);
        }

        snprintf(doing, sizeof doing, "sounds replaced at any time, %u samples at a time", frames);
        all_replaced = false;
        void (*job)(void) = play_while_sounds_are_replaced;
        pthread_t thread = start_on_audio_thread(&job);
        for (int i = 0; i < sound_count; i++) load(&sounds[i]);
        all_replaced = true;
        pthread_join(thread, NULL);

        snprintf(doing, sizeof doing, "every parameter changed, %u samples at a time", frames);
        loudest = 0;
        on_audio_thread(change_every_parameter);
        check(loudest > 0, doing);
        snprintf(doing, sizeof doing, "notes that end, %u samples at a time", frames);
        on_audio_thread(play_until_silent);
        on_audio_thread(stop);
        plugin->deactivate(plugin);
    }
    plugin->destroy(plugin);
    entry->deinit();
    printf("Played %d sounds and changed %u parameters.\n", sound_count, parameter_count);
    return 0;
}
