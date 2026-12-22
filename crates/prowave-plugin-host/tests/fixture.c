/* Tiny CLAP plug-ins for the host's tests.
 *
 * "Test Gain", an effect: a stereo gain with a parameter "Gain" (0..2, default 1), a latency of
 * 7 samples (reported, not applied) and a state of one double. Its second input port is a
 * side chain, which it adds to its output as it is. Its second parameter, "Crash",
 * ends the process when it is moved past half, and its third, "Hang", makes the audio thread
 * stop for good: what a broken plug-in does while playing. Its fourth, "Probe", makes it write
 * the transport it was given into its output (see p_process), and its fifth, "Reach", makes it
 * try what a plug-in's process may not do and write what happened (see reach; the test names a
 * TCP port and a file in PROWAVE_FIXTURE_PORT and PROWAVE_FIXTURE_FILE). Loading the
 * state 666 ends the process, and loading 667 never returns. On Windows it has a window of
 * its own.
 *
 * "Test Synth", an instrument: each held key is a cosine at its pitch with the note's velocity
 * as its level, times parameter "Level" and MIDI controller 7. A note expression tunes its
 * key (in semitones) and its pressure adds to its level. Key 0 ends the process.
 *
 * Built with CRASH_ON_INIT or HANG_ON_INIT the file does that as it is loaded, as a broken
 * plug-in does while it is being listed. The structures are CLAP 1.2's, written out so the
 * test needs no SDK. */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include <stdio.h>

#if defined(_WIN32)
#include <winsock2.h>
#include <windows.h>
#define EXPORT __declspec(dllexport)
#define STALL() Sleep(100)
#else
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <signal.h>
#include <spawn.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>
#if defined(__APPLE__)
/* A shared library on macOS has no `environ` of its own to link to. */
#include <crt_externs.h>
#define ENVIRONMENT (*_NSGetEnviron())
#else
extern char **environ;
#define ENVIRONMENT environ
#endif
#define EXPORT __attribute__((visibility("default")))
#define STALL() usleep(100000)
#endif

typedef struct { uint32_t major, minor, revision; } version_t;
typedef struct {
    version_t version;
    const char *id, *name, *vendor, *url, *manual_url, *support_url, *plugin_version, *description;
    const char *const *features;
} descriptor_t;
typedef struct host host_t;
typedef struct { uint32_t size, time; uint16_t space, type; uint32_t flags; } event_header_t;
typedef struct {
    event_header_t header;
    uint32_t param_id;
    void *cookie;
    int32_t note_id;
    int16_t port, channel, key;
    double value;
} event_param_t;
typedef struct in_events {
    void *ctx;
    uint32_t (*size)(const struct in_events *);
    const event_header_t *(*get)(const struct in_events *, uint32_t);
} in_events_t;
/* clap_event_transport (clap/events.h), as CLAP 1.2 has it. */
typedef struct {
    event_header_t header;
    uint32_t flags;
    int64_t song_pos_beats, song_pos_seconds;
    double tempo, tempo_inc;
    int64_t loop_start_beats, loop_end_beats, loop_start_seconds, loop_end_seconds;
    int64_t bar_start;
    int32_t bar_number;
    uint16_t tsig_num, tsig_denom;
} transport_t;
typedef struct {
    float **data32;
    double **data64;
    uint32_t channel_count, latency;
    uint64_t constant_mask;
} audio_buffer_t;
typedef struct {
    int64_t steady_time;
    uint32_t frames;
    const void *transport;
    const audio_buffer_t *inputs;
    audio_buffer_t *outputs;
    uint32_t input_count, output_count;
    const in_events_t *in_events;
    const void *out_events;
} process_t;
typedef struct plugin {
    const descriptor_t *desc;
    void *data;
    bool (*init)(const struct plugin *);
    void (*destroy)(const struct plugin *);
    bool (*activate)(const struct plugin *, double, uint32_t, uint32_t);
    void (*deactivate)(const struct plugin *);
    bool (*start_processing)(const struct plugin *);
    void (*stop_processing)(const struct plugin *);
    void (*reset)(const struct plugin *);
    int32_t (*process)(const struct plugin *, const process_t *);
    const void *(*get_extension)(const struct plugin *, const char *);
    void (*on_main_thread)(const struct plugin *);
} plugin_t;
typedef struct {
    uint32_t id, flags;
    void *cookie;
    char name[256], module[1024];
    double min, max, def;
} param_info_t;
typedef struct {
    uint32_t id;
    char name[256];
    uint32_t flags, channel_count;
    const char *port_type;
    uint32_t in_place_pair;
} port_info_t;
typedef struct ostream { void *ctx; int64_t (*write)(const struct ostream *, const void *, uint64_t); } ostream_t;
typedef struct istream { void *ctx; int64_t (*read)(const struct istream *, void *, uint64_t); } istream_t;

typedef struct { plugin_t plugin; double gain; double probe; double reach; } gain_t;
typedef struct {
    event_header_t header;
    int32_t note_id;
    int16_t port, channel, key;
    double velocity;
} event_note_t;
typedef struct {
    event_header_t header;
    uint16_t port;
    uint8_t data[3];
} event_midi_t;
typedef struct {
    plugin_t plugin;
    double level, volume, rate;
    double velocity[128], phase[128], tune[128], press[128];
} synth_t;
typedef struct {
    event_header_t header;
    int32_t expression_id, note_id;
    int16_t port, channel, key;
    double value;
} event_expression_t;
typedef struct {
    uint32_t id, supported, preferred;
    char name[256];
} note_port_t;

static const char *const FEATURES[] = {"audio-effect", "stereo", NULL};
static const descriptor_t DESC = {
    {1, 2, 0}, "org.prowave.test-gain", "Test Gain", "Pro Wave", "", "", "", "1.0", "",
    FEATURES,
};
/* The instrument. */
static const char *const SYNTH_FEATURES[] = {"instrument", NULL};
static const descriptor_t SYNTH = {
    {1, 2, 0}, "org.prowave.test-synth", "Test Synth", "Pro Wave", "", "", "", "1.0", "",
    SYNTH_FEATURES,
};

static gain_t *self(const plugin_t *p) { return (gain_t *)p->data; }
static bool p_init(const plugin_t *p) { (void)p; return true; }
static void p_destroy(const plugin_t *p) { free(self(p)); }
static bool p_activate(const plugin_t *p, double sr, uint32_t lo, uint32_t hi) {
    (void)p; (void)sr; (void)lo; (void)hi; return true;
}
static void p_deactivate(const plugin_t *p) { (void)p; }
static bool p_start(const plugin_t *p) { (void)p; return true; }
static void p_stop(const plugin_t *p) { (void)p; }
static void p_reset(const plugin_t *p) { (void)p; }
static void p_main(const plugin_t *p) { (void)p; }

/* ---- what a restricted process may not do ---- */

/* Connects to 127.0.0.1:port without waiting more than 5 s; 1, or -1 and the error. */
static float connects(int port, float *error) {
    struct sockaddr_in to;
    memset(&to, 0, sizeof to);
    to.sin_family = AF_INET;
    to.sin_port = htons((unsigned short)port);
    to.sin_addr.s_addr = htonl(0x7f000001);
    fd_set writable, failed;
    struct timeval limit = {5, 0};
    int code = 0;
#if defined(_WIN32)
    WSADATA data;
    u_long on = 1;
    int size = sizeof code;
    WSAStartup(MAKEWORD(2, 2), &data);
    SOCKET s = socket(AF_INET, SOCK_STREAM, 0);
    if (s == INVALID_SOCKET) { *error = (float)WSAGetLastError(); return -1.0f; }
    ioctlsocket(s, FIONBIO, &on);
    if (connect(s, (struct sockaddr *)&to, sizeof to) != 0 &&
        WSAGetLastError() != WSAEWOULDBLOCK) {
        code = WSAGetLastError();
    } else {
        FD_ZERO(&writable);
        FD_ZERO(&failed);
        FD_SET(s, &writable);
        FD_SET(s, &failed);
        if (select(0, NULL, &writable, &failed, &limit) <= 0) code = WSAETIMEDOUT;
        else getsockopt(s, SOL_SOCKET, SO_ERROR, (char *)&code, &size);
    }
    closesocket(s);
#else
    socklen_t size = sizeof code;
    int s = socket(AF_INET, SOCK_STREAM, 0);
    if (s < 0) { *error = (float)errno; return -1.0f; }
    fcntl(s, F_SETFL, O_NONBLOCK);
    if (connect(s, (struct sockaddr *)&to, sizeof to) != 0 && errno != EINPROGRESS) {
        code = errno;
    } else {
        (void)failed;
        FD_ZERO(&writable);
        FD_SET(s, &writable);
        if (select(s + 1, NULL, &writable, NULL, &limit) <= 0) code = ETIMEDOUT;
        else getsockopt(s, SOL_SOCKET, SO_ERROR, &code, &size);
    }
    close(s);
#endif
    *error = (float)code;
    return code == 0 ? 1.0f : -1.0f;
}

/* Starts a program that does nothing; 1, or -1 and the error. */
static float starts_a_program(float *error) {
#if defined(_WIN32)
    STARTUPINFOA start;
    PROCESS_INFORMATION made;
    char command[] = "cmd.exe /c exit 0";
    memset(&start, 0, sizeof start);
    start.cb = sizeof start;
    if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &start, &made)) {
        *error = (float)GetLastError();
        return -1.0f;
    }
    CloseHandle(made.hProcess);
    CloseHandle(made.hThread);
    return 1.0f;
#else
    char *const arguments[] = {"sh", "-c", "exit 0", NULL};
    pid_t child;
    int code = posix_spawn(&child, "/bin/sh", NULL, NULL, arguments, ENVIRONMENT);
    *error = (float)code;
    if (code != 0) return -1.0f;
    int status = 0;
    waitpid(child, &status, 0);
    return WIFEXITED(status) && WEXITSTATUS(status) == 0 ? 1.0f : -1.0f;
#endif
}

/* Whether `path` opens for `mode`: 1 or -1. */
static float opens(const char *path, const char *mode) {
    FILE *file = fopen(path, mode);
    if (file == NULL) return -1.0f;
    fclose(file);
    return 1.0f;
}

/* Tries what a plug-in's process may not do. In out: [0] a program started, [1] a local
 * socket, [2] a signal to the parent (not on Windows), [3] a TCP connection to the test's
 * port, [4] that connection's error, [5] the test's file read, [6] a file written beside it,
 * [7] whether this is an AppContainer (Windows), [8] the error of starting a program. 1 where
 * it worked, -1 where it was refused, 0 where it was not tried. */
static void reach(float *out) {
    const char *port = getenv("PROWAVE_FIXTURE_PORT");
    const char *file = getenv("PROWAVE_FIXTURE_FILE");
    for (int i = 0; i < 9; i++) out[i] = 0.0f;
    out[0] = starts_a_program(&out[8]);
    if (port != NULL) out[3] = connects(atoi(port), &out[4]);
    if (file != NULL) {
        char beside[1024];
        out[5] = opens(file, "rb");
        snprintf(beside, sizeof beside, "%s.written", file);
        out[6] = opens(beside, "wb");
    }
#if defined(_WIN32)
    HANDLE token = NULL;
    DWORD inside = 0, size = 0;
    out[1] = 1.0f;
    out[7] = -1.0f;
    if (OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) {
        if (GetTokenInformation(token, (TOKEN_INFORMATION_CLASS)29 /* TokenIsAppContainer */,
                                &inside, sizeof inside, &size) && inside != 0)
            out[7] = 1.0f;
        CloseHandle(token);
    }
#else
    int local = socket(AF_UNIX, SOCK_STREAM, 0);
    out[1] = local >= 0 ? 1.0f : -1.0f;
    if (local >= 0) close(local);
    out[2] = kill(getppid(), 0) == 0 ? 1.0f : -1.0f;
#endif
}

static void p_event(gain_t *g, const event_header_t *h) {
    const event_param_t *e = (const event_param_t *)h;
    if (h->space != 0 || h->type != 5) return;
    if (e->param_id == 42) g->gain = e->value;
    if (e->param_id == 43 && e->value > 0.5) abort();
    if (e->param_id == 44 && e->value > 0.5) for (;;) { volatile int stuck = 1; (void)stuck; }
    if (e->param_id == 45) g->probe = e->value;
    if (e->param_id == 46) g->reach = e->value;
}

/* The events are followed to the frame: each one holds from its time on. */
static int32_t p_process(const plugin_t *p, const process_t *process) {
    gain_t *g = self(p);
    uint32_t count = process->in_events->size(process->in_events), next = 0;
    for (uint32_t i = 0; i < process->frames; i++) {
        while (next < count) {
            const event_header_t *h = process->in_events->get(process->in_events, next);
            if (h->time > i) break;
            p_event(g, h);
            next++;
        }
        for (uint32_t c = 0; c < 2; c++) {
            float side = process->input_count > 1 ? process->inputs[1].data32[c][i] : 0.0f;
            process->outputs[0].data32[c][i] =
                (float)(process->inputs[0].data32[c][i] * g->gain) + side;
        }
    }
    /* Probe: the first frames of the left channel say what transport the host sent. */
    if (g->probe > 0.5 && process->frames >= 14) {
        float *out = process->outputs[0].data32[0];
        const transport_t *t = (const transport_t *)process->transport;
        for (int i = 0; i < 14; i++) out[i] = -1.0f;
        if (t != NULL && t->header.type == 9 && t->header.size == sizeof(transport_t)) {
            const double k = 2147483648.0;
            out[0] = (float)t->tempo;
            out[1] = (float)((double)t->song_pos_beats / k);
            out[2] = (float)((double)t->song_pos_seconds / k);
            out[3] = (float)t->tsig_num;
            out[4] = (float)t->tsig_denom;
            out[5] = (float)t->bar_number;
            out[6] = (float)((double)t->bar_start / k);
            out[7] = (float)(t->flags & 0xff);
            out[8] = (float)((double)t->loop_start_beats / k);
            out[9] = (float)((double)t->loop_end_beats / k);
        }
    }
    if (g->reach > 0.5 && process->frames >= 9) reach(process->outputs[0].data32[0]);
    return 1;
}

/* ---- the synth ---- */

static synth_t *synth(const plugin_t *p) { return (synth_t *)p->data; }
static void s_destroy(const plugin_t *p) { free(synth(p)); }
static bool s_activate(const plugin_t *p, double sr, uint32_t lo, uint32_t hi) {
    (void)lo; (void)hi; synth(p)->rate = sr; return true;
}
static void s_reset(const plugin_t *p) { memset(synth(p)->velocity, 0, sizeof synth(p)->velocity); }

static void s_note(synth_t *s, int key, double velocity) {
    if (key < 0) {
        for (int k = 0; k < 128; k++) s->velocity[k] = 0.0;
        return;
    }
    if (key == 0 && velocity > 0.0) abort();
    if (velocity > 0.0) {
        s->phase[key & 127] = 0.0;
        s->tune[key & 127] = 0.0;
        s->press[key & 127] = 0.0;
    }
    s->velocity[key & 127] = velocity;
}

static void s_event(synth_t *s, const event_header_t *h) {
    if (h->space != 0) return;
    const event_note_t *n = (const event_note_t *)h;
    if (h->type == 0) s_note(s, n->key, n->velocity);
    if (h->type == 1) s_note(s, n->key, 0.0);
    if (h->type == 2) s_note(s, -1, 0.0);
    if (h->type == 4) {
        const event_expression_t *x = (const event_expression_t *)h;
        if (x->expression_id == 2) s->tune[x->key & 127] = x->value;
        if (x->expression_id == 6) s->press[x->key & 127] = x->value;
    }
    if (h->type == 5 && ((const event_param_t *)h)->param_id == 50)
        s->level = ((const event_param_t *)h)->value;
    if (h->type == 10) {
        const uint8_t *d = ((const event_midi_t *)h)->data;
        if ((d[0] & 0xf0) == 0xb0 && d[1] == 7) s->volume = d[2] / 127.0;
    }
}

static int32_t s_process(const plugin_t *p, const process_t *process) {
    synth_t *s = synth(p);
    uint32_t count = process->in_events->size(process->in_events), next = 0;
    for (uint32_t i = 0; i < process->frames; i++) {
        while (next < count) {
            const event_header_t *h = process->in_events->get(process->in_events, next);
            if (h->time > i) break;
            s_event(s, h);
            next++;
        }
        double sum = 0.0;
        for (int k = 0; k < 128; k++) {
            if (s->velocity[k] <= 0.0) continue;
            sum += cos(s->phase[k]) * s->velocity[k] * (1.0 + s->press[k]);
            double semitones = k - 69 + s->tune[k];
            s->phase[k] += 6.283185307179586 * 440.0 * pow(2.0, semitones / 12.0) / s->rate;
        }
        for (uint32_t c = 0; c < 2; c++) {
            process->outputs[0].data32[c][i] = (float)(sum * s->level * s->volume);
            /* Outputs 3-4: a quarter of it to the left, half of it to the right. */
            if (process->output_count > 1)
                process->outputs[1].data32[c][i] =
                    (float)(sum * s->level * s->volume * 0.25 * (c + 1));
        }
    }
    return 1;
}

static uint32_t s_params_count(const plugin_t *p) { (void)p; return 1; }
static bool s_params_info(const plugin_t *p, uint32_t index, param_info_t *info) {
    (void)p;
    if (index != 0) return false;
    memset(info, 0, sizeof *info);
    info->id = 50;
    strcpy(info->name, "Level");
    info->min = 0.0;
    info->max = 1.0;
    info->def = 1.0;
    return true;
}
static bool s_params_value(const plugin_t *p, uint32_t id, double *value) {
    if (id != 50) return false;
    *value = synth(p)->level;
    return true;
}
static uint32_t note_count(const plugin_t *p, bool input) { (void)p; return input ? 1 : 0; }
static bool note_get(const plugin_t *p, uint32_t index, bool input, note_port_t *info) {
    (void)p;
    if (index != 0 || !input) return false;
    memset(info, 0, sizeof *info);
    info->supported = 1 | 2;
    info->preferred = 1;
    return true;
}
static const struct {
    uint32_t (*count)(const plugin_t *, bool);
    bool (*get)(const plugin_t *, uint32_t, bool, note_port_t *);
} NOTE_PORTS = {note_count, note_get};
static bool s_state_save(const plugin_t *p, const ostream_t *o) {
    return o->write(o, &synth(p)->level, sizeof(double)) == (int64_t)sizeof(double);
}
static bool s_state_load(const plugin_t *p, const istream_t *i) {
    double value;
    if (i->read(i, &value, sizeof value) != (int64_t)sizeof value) return false;
    synth(p)->level = value;
    return true;
}
static uint32_t s_ports_count(const plugin_t *p, bool input) { (void)p; return input ? 0 : 2; }

static uint32_t params_count(const plugin_t *p) { (void)p; return 5; }
static bool params_info(const plugin_t *p, uint32_t index, param_info_t *info) {
    (void)p;
    if (index > 4) return false;
    memset(info, 0, sizeof *info);
    info->id = 42 + index;
    static const char *const names[] = {"Gain", "Crash", "Hang", "Probe", "Reach"};
    strcpy(info->name, names[index]);
    info->min = 0.0;
    info->max = index == 0 ? 2.0 : 1.0;
    info->def = index == 0 ? 1.0 : 0.0;
    return true;
}
static bool params_value(const plugin_t *p, uint32_t id, double *value) {
    if (id < 42 || id > 46) return false;
    *value = id == 42 ? self(p)->gain : id == 45 ? self(p)->probe : id == 46 ? self(p)->reach : 0.0;
    return true;
}
static bool params_text(const plugin_t *p, uint32_t id, double value, char *out, uint32_t size) {
    (void)p; (void)id;
    if (size < 8) return false;
    strcpy(out, value >= 1.0 ? "loud" : "quiet");
    return true;
}
static bool params_from_text(const plugin_t *p, uint32_t id, const char *text, double *value) {
    (void)p; (void)id; (void)text; (void)value; return false;
}
static void params_flush(const plugin_t *p, const void *in, const void *out) {
    (void)p; (void)in; (void)out;
}
static const struct {
    uint32_t (*count)(const plugin_t *);
    bool (*info)(const plugin_t *, uint32_t, param_info_t *);
    bool (*value)(const plugin_t *, uint32_t, double *);
    bool (*text)(const plugin_t *, uint32_t, double, char *, uint32_t);
    bool (*from_text)(const plugin_t *, uint32_t, const char *, double *);
    void (*flush)(const plugin_t *, const void *, const void *);
} PARAMS = {params_count, params_info, params_value, params_text, params_from_text, params_flush};

static uint32_t ports_count(const plugin_t *p, bool input) { (void)p; return input ? 2 : 1; }
static bool ports_get(const plugin_t *p, uint32_t index, bool input, port_info_t *info) {
    (void)p;
    if (index > (input ? 1u : 0u)) return false;
    memset(info, 0, sizeof *info);
    info->channel_count = 2;
    info->id = index;
    info->flags = index == 0;
    info->port_type = "stereo";
    info->in_place_pair = UINT32_MAX;
    return true;
}
static const struct {
    uint32_t (*count)(const plugin_t *, bool);
    bool (*get)(const plugin_t *, uint32_t, bool, port_info_t *);
} PORTS = {ports_count, ports_get};

static uint32_t latency_get(const plugin_t *p) { (void)p; return 7; }
static const struct { uint32_t (*get)(const plugin_t *); } LATENCY = {latency_get};

static bool state_save(const plugin_t *p, const ostream_t *s) {
    return s->write(s, &self(p)->gain, sizeof(double)) == (int64_t)sizeof(double);
}
static bool state_load(const plugin_t *p, const istream_t *s) {
    double value;
    if (s->read(s, &value, sizeof value) != (int64_t)sizeof value) return false;
    if (value == 666.0) abort();
    if (value == 667.0) for (;;) STALL();
    self(p)->gain = value;
    return true;
}
static const struct {
    bool (*save)(const plugin_t *, const ostream_t *);
    bool (*load)(const plugin_t *, const istream_t *);
} STATE = {state_save, state_load};

static const void *s_extension(const plugin_t *p, const char *id);

#if defined(_WIN32)
/* A window of its own: one child of the host's window. */
typedef struct { const char *api; void *handle; } window_t;
static HWND GUI;
static bool g_supported(const plugin_t *p, const char *api, bool floating) {
    (void)p; return !floating && !strcmp(api, "win32");
}
static bool g_create(const plugin_t *p, const char *api, bool floating) {
    return g_supported(p, api, floating);
}
static void g_destroy(const plugin_t *p) {
    (void)p;
    if (GUI) DestroyWindow(GUI);
    GUI = NULL;
}
static bool g_size(const plugin_t *p, uint32_t *w, uint32_t *h) {
    (void)p; *w = 300; *h = 120; return true;
}
static bool g_parent(const plugin_t *p, const window_t *window) {
    (void)p;
    GUI = CreateWindowExA(0, "STATIC", "Test Gain's own window", 0x50000000 /* child, visible */,
                          10, 10, 280, 40, (HWND)window->handle, NULL, NULL, NULL);
    return GUI != NULL;
}
static bool g_show(const plugin_t *p) { (void)p; return true; }
static const struct {
    bool (*supported)(const plugin_t *, const char *, bool);
    void *preferred;
    bool (*create)(const plugin_t *, const char *, bool);
    void (*destroy)(const plugin_t *);
    void *set_scale;
    bool (*get_size)(const plugin_t *, uint32_t *, uint32_t *);
    void *can_resize, *resize_hints, *adjust_size, *set_size;
    bool (*set_parent)(const plugin_t *, const window_t *);
    void *set_transient, *suggest_title;
    bool (*show)(const plugin_t *);
    bool (*hide)(const plugin_t *);
} GUI_EXT = {g_supported, NULL, g_create, g_destroy, NULL, g_size, NULL, NULL, NULL, NULL,
             g_parent, NULL, NULL, g_show, g_show};
#endif

static const void *p_extension(const plugin_t *p, const char *id) {
#if defined(_WIN32)
    if (!strcmp(id, "clap.gui")) return &GUI_EXT;
#endif
    (void)p;
    if (!strcmp(id, "clap.params")) return &PARAMS;
    if (!strcmp(id, "clap.audio-ports")) return &PORTS;
    if (!strcmp(id, "clap.latency")) return &LATENCY;
    if (!strcmp(id, "clap.state")) return &STATE;
    return NULL;
}

static const struct {
    uint32_t (*count)(const plugin_t *);
    bool (*info)(const plugin_t *, uint32_t, param_info_t *);
    bool (*value)(const plugin_t *, uint32_t, double *);
    bool (*text)(const plugin_t *, uint32_t, double, char *, uint32_t);
    bool (*from_text)(const plugin_t *, uint32_t, const char *, double *);
    void (*flush)(const plugin_t *, const void *, const void *);
} S_PARAMS = {s_params_count, s_params_info, s_params_value, params_text, params_from_text,
              params_flush};
static bool s_ports_get(const plugin_t *p, uint32_t index, bool input, port_info_t *info) {
    (void)p;
    if (input || index > 1) return false;
    memset(info, 0, sizeof *info);
    info->channel_count = 2;
    info->id = index;
    info->flags = index == 0;
    info->port_type = "stereo";
    info->in_place_pair = UINT32_MAX;
    return true;
}
static const struct {
    uint32_t (*count)(const plugin_t *, bool);
    bool (*get)(const plugin_t *, uint32_t, bool, port_info_t *);
} S_PORTS = {s_ports_count, s_ports_get};
static const struct {
    bool (*save)(const plugin_t *, const ostream_t *);
    bool (*load)(const plugin_t *, const istream_t *);
} S_STATE = {s_state_save, s_state_load};

static const void *s_extension(const plugin_t *p, const char *id) {
    (void)p;
    if (!strcmp(id, "clap.params")) return &S_PARAMS;
    if (!strcmp(id, "clap.audio-ports")) return &S_PORTS;
    if (!strcmp(id, "clap.note-ports")) return &NOTE_PORTS;
    if (!strcmp(id, "clap.state")) return &S_STATE;
    return NULL;
}

typedef struct factory {
    uint32_t (*count)(const struct factory *);
    const descriptor_t *(*descriptor)(const struct factory *, uint32_t);
    const plugin_t *(*create)(const struct factory *, const host_t *, const char *);
} factory_t;

static uint32_t f_count(const factory_t *f) { (void)f; return 2; }
static const descriptor_t *f_descriptor(const factory_t *f, uint32_t index) {
    (void)f;
    return index == 0 ? &DESC : index == 1 ? &SYNTH : NULL;
}
static const plugin_t *f_create(const factory_t *f, const host_t *host, const char *id) {
    (void)f; (void)host;
    if (!strcmp(id, SYNTH.id)) {
        synth_t *s = calloc(1, sizeof *s);
        if (!s) return NULL;
        s->level = 1.0;
        s->volume = 1.0;
        s->rate = 48000.0;
        s->plugin = (plugin_t){&SYNTH, s, p_init, s_destroy, s_activate, p_deactivate, p_start,
                               p_stop, s_reset, s_process, s_extension, p_main};
        return &s->plugin;
    }
    if (strcmp(id, DESC.id)) return NULL;
    gain_t *g = calloc(1, sizeof *g);
    if (!g) return NULL;
    g->gain = 1.0;
    g->plugin = (plugin_t){&DESC, g, p_init, p_destroy, p_activate, p_deactivate, p_start, p_stop,
                           p_reset, p_process, p_extension, p_main};
    return &g->plugin;
}
static const factory_t FACTORY = {f_count, f_descriptor, f_create};

static bool e_init(const char *path) {
    (void)path;
#if defined(CRASH_ON_INIT)
    abort();
#endif
#if defined(HANG_ON_INIT)
    for (;;) STALL();
#endif
    return true;
}
static void e_deinit(void) {}
static const void *e_factory(const char *id) {
    return strcmp(id, "clap.plugin-factory") ? NULL : &FACTORY;
}

EXPORT const struct {
    version_t version;
    bool (*init)(const char *);
    void (*deinit)(void);
    const void *(*get_factory)(const char *);
} clap_entry = {{1, 2, 0}, e_init, e_deinit, e_factory};
