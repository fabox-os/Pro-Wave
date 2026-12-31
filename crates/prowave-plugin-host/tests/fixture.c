/* A tiny CLAP audio effect for the host's tests: a stereo gain with a parameter "Gain" (0..2,
 * default 1), a latency of 7 samples (reported, not applied) and a state of one double. Its
 * second parameter, "Crash", ends the process when it is moved past half, and its third,
 * "Hang", makes the audio thread stop for good: what a broken plug-in does while playing. Its
 * fourth, "Probe", makes it write the transport it was given into its output (see p_process).
 * The structures are CLAP 1.2's, written out so the test needs no SDK. */
#include <stdbool.h>
#include <math.h>
#include <float.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if defined(_WIN32)
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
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

typedef struct { plugin_t plugin; double gain; double probe,held,pressure; int32_t note_id; } gain_t;

static const char *const FEATURES[] = {"audio-effect", "stereo", NULL};
static const descriptor_t DESC = {
    {1, 2, 0}, "org.prowave.test-gain", "Test Gain", "Pro Wave", "", "", "", "1.0", "",
    FEATURES,
};
/* A software instrument, excluded from the ordinary effect list. */
static const char *const SYNTH_FEATURES[] = {"instrument", NULL};
static const descriptor_t SYNTH = {
    {1, 2, 0}, "org.prowave.test-synth", "Test Synth", "Pro Wave", "", "", "", "1.0", "",
    SYNTH_FEATURES,
};

static const descriptor_t NATIVE_SYNTH = {
    {1, 2, 0}, "org.prowave.test-native-synth", "Native Note Synth", "Pro Wave", "", "", "", "1.0", "",
    SYNTH_FEATURES,
};

static const descriptor_t MULTI_SYNTH = {
    {1, 2, 0}, "org.prowave.test-multi-synth", "Multi Output Synth", "Pro Wave", "", "", "", "1.0", "",
    SYNTH_FEATURES,
};
static const descriptor_t BAD_LAYOUT = {
    {1, 2, 0}, "org.prowave.test-bad-layout", "Unsupported Layout", "Pro Wave", "", "", "", "1.0", "",
    SYNTH_FEATURES,
};

static const descriptor_t BAD_TYPE = {
    {1, 2, 0}, "org.prowave.test-bad-type", "Unsupported Port Type", "Pro Wave", "", "", "", "1.0", "",
    SYNTH_FEATURES,
};
static const descriptor_t BAD_ID = {
    {1, 2, 0}, "org.prowave.test-bad-id", "Duplicate Port IDs", "Pro Wave", "", "", "", "1.0", "",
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

typedef struct { event_header_t header;int32_t note_id;int16_t port,channel,key;double velocity;} event_note_t;
typedef struct {event_header_t header;uint16_t port;uint8_t data[3];} event_midi_t;
typedef struct {event_header_t header;int32_t expression,note_id;int16_t port,channel,key;double value;} event_expression_t;
static int32_t synth_process(gain_t*g,const process_t*p){
    bool multi=g->plugin.desc==&MULTI_SYNTH;
    if(p->input_count!=0||p->output_count!=(multi?3u:1u)||p->outputs[0].channel_count!=2)return 0;
    if(multi){
        if(p->outputs[1].channel_count!=1||p->outputs[2].channel_count!=2)return 0;
        float *buffers[]={p->outputs[0].data32[0],p->outputs[0].data32[1],p->outputs[1].data32[0],
                         p->outputs[2].data32[0],p->outputs[2].data32[1]};
        for(int i=0;i<5;i++)for(int j=0;j<i;j++)if(buffers[i]==buffers[j])return 0;
    }
    uint32_t count=p->in_events->size(p->in_events),at=0;
    for(uint32_t frame=0;frame<p->frames;++frame){
        while(at<count){const event_header_t*h=p->in_events->get(p->in_events,at);if(!h||h->time<frame)return 0;if(h->time!=frame)break;at++;
            if(h->space!=0)continue;
            if(h->type==0||h->type==1){if(h->size!=sizeof(event_note_t))return 0;const event_note_t*e=(const event_note_t*)h;if(e->port!=0||e->channel!=3||e->key!=61)return 0;
                if(h->type==0){if(e->note_id==7777)abort();g->note_id=e->note_id;g->held=e->velocity;g->pressure=1.;}
                else if(g->note_id==e->note_id){g->held=0.;g->note_id=-1;}}
            else if(h->type==4){if(g->plugin.desc!=&NATIVE_SYNTH||h->size!=sizeof(event_expression_t))return 0;const event_expression_t*e=(const event_expression_t*)h;
                if(e->expression!=6||e->note_id!=-1||e->port!=0||e->key!=-1||e->value<0.||e->value>1.)return 0;
                if(e->channel==3&&g->note_id!=-1)g->pressure=e->value;}
            else if(h->type==5){const event_param_t*e=(const event_param_t*)h;if(e->param_id==42)g->gain=e->value;if(e->param_id==45)g->probe=e->value;}
            else if(h->type==10){if(g->plugin.desc==&NATIVE_SYNTH||h->size!=sizeof(event_midi_t))return 0;const event_midi_t*e=(const event_midi_t*)h;if(e->port!=0||(e->data[0]&15)!=3)return 0;if((e->data[0]&0xf0)==0xb0&&e->data[1]==7)g->gain=(double)e->data[2]/127.;}
        }
        float v=(float)(g->held*g->gain*g->pressure);
        p->outputs[0].data32[0][frame]=v;p->outputs[0].data32[1][frame]=-v;
        if(multi){
            p->outputs[1].data32[0][frame]=v*0.25f;
            p->outputs[2].data32[0][frame]=v*0.5f;
            p->outputs[2].data32[1][frame]=v*0.25f;
            if(g->probe==1.){
                p->outputs[1].data32[0][frame]=NAN;
                p->outputs[2].data32[1][frame]=INFINITY;
            }else if(g->probe==0.5){
                p->outputs[0].data32[0][frame]=FLT_MAX;
                p->outputs[0].data32[1][frame]=0.f;
                p->outputs[1].data32[0][frame]=FLT_MAX;
                p->outputs[2].data32[0][frame]=-FLT_MAX;
                p->outputs[2].data32[1][frame]=-FLT_MAX;
            }else if(g->probe==0.75){
                p->outputs[0].data32[0][frame]=FLT_MAX;
                p->outputs[1].data32[0][frame]=FLT_MAX;
                p->outputs[2].data32[0][frame]=FLT_MAX;
            }
        }
    }
    return at==count?1:0;
}
static int32_t p_process(const plugin_t *p, const process_t *process) {
    gain_t *g = self(p);
    if(p->desc!=&DESC)return synth_process(g,process);
    uint32_t n = process->in_events->size(process->in_events);
    for (uint32_t i = 0; i < n; i++) {
        const event_header_t *h = process->in_events->get(process->in_events, i);
        const event_param_t *e = (const event_param_t *)h;
        if (h->space != 0 || h->type != 5) continue;
        if (e->param_id == 42) g->gain = e->value;
        if (e->param_id == 43 && e->value > 0.5) abort();
        if (e->param_id == 44 && e->value > 0.5) for (;;) { volatile int stuck = 1; (void)stuck; }
        if (e->param_id == 45) g->probe = e->value;
    }
    for (uint32_t c = 0; c < 2; c++)
        for (uint32_t i = 0; i < process->frames; i++)
            process->outputs[0].data32[c][i] = (float)(process->inputs[0].data32[c][i] * g->gain);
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
    return 1;
}

static uint32_t params_count(const plugin_t *p) { (void)p; return 4; }
static bool params_info(const plugin_t *p, uint32_t index, param_info_t *info) {
    (void)p;
    if (index > 3) return false;
    memset(info, 0, sizeof *info);
    info->id = 42 + index;
    strcpy(info->name, index == 0 ? "Gain" : index == 1 ? "Crash" : index == 2 ? "Hang" : "Probe");
    info->min = 0.0;
    info->max = index == 0 ? 2.0 : 1.0;
    info->def = index == 0 ? 1.0 : 0.0;
    return true;
}
static bool params_value(const plugin_t *p, uint32_t id, double *value) {
    if (id < 42 || id > 45) return false;
    *value = id == 42 ? self(p)->gain : id == 45 ? self(p)->probe : 0.0;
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

static uint32_t ports_count(const plugin_t *p, bool input) {
    if(p->desc!=&DESC&&input)return 0;
    if(p->desc==&MULTI_SYNTH||p->desc==&BAD_ID)return 3;
    if(p->desc==&BAD_LAYOUT)return 33;
    return 1;
}
static bool ports_get(const plugin_t *p, uint32_t index, bool input, port_info_t *info) {
    if (index >= ports_count(p,input)) return false;
    memset(info, 0, sizeof *info);
    info->channel_count = index==1&&p->desc==&MULTI_SYNTH?1:2;
    info->id=p->desc==&BAD_ID?0:index;
    info->flags = index==0?1:0;
    info->port_type = p->desc==&BAD_TYPE?"cv":info->channel_count==1?"mono":"stereo";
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
    self(p)->gain = value;
    return true;
}
static const struct {
    bool (*save)(const plugin_t *, const ostream_t *);
    bool (*load)(const plugin_t *, const istream_t *);
} STATE = {state_save, state_load};

typedef struct{uint32_t id,supported,preferred;char name[256];} note_port_t;
static uint32_t note_ports_count(const plugin_t*p,bool input){return p->desc!=&DESC&&input?1:0;}
static bool note_ports_get(const plugin_t*p,uint32_t index,bool input,note_port_t*info){if(index||!note_ports_count(p,input))return false;memset(info,0,sizeof(*info));info->supported=p->desc==&NATIVE_SYNTH?1:3;info->preferred=1;strcpy(info->name,"Notes");return true;}
static const struct{uint32_t(*count)(const plugin_t*,bool);bool(*get)(const plugin_t*,uint32_t,bool,note_port_t*);} NOTE_PORTS={note_ports_count,note_ports_get};
static const void *p_extension(const plugin_t *p, const char *id) {
    (void)p;
    if (!strcmp(id, "clap.params")) return &PARAMS;
    if (!strcmp(id, "clap.audio-ports")) return &PORTS;
    if (!strcmp(id,"clap.note-ports")&&p->desc!=&DESC)return &NOTE_PORTS;
    if (!strcmp(id, "clap.latency")) return &LATENCY;
    if (!strcmp(id, "clap.state")) return &STATE;
    return NULL;
}

typedef struct factory {
    uint32_t (*count)(const struct factory *);
    const descriptor_t *(*descriptor)(const struct factory *, uint32_t);
    const plugin_t *(*create)(const struct factory *, const host_t *, const char *);
} factory_t;

static uint32_t f_count(const factory_t *f) { (void)f; return 7; }
static const descriptor_t *f_descriptor(const factory_t *f, uint32_t index) {
    (void)f;
    return index == 0 ? &DESC : index == 1 ? &SYNTH : index == 2 ? &NATIVE_SYNTH : index == 3 ? &MULTI_SYNTH : index == 4 ? &BAD_LAYOUT : index == 5 ? &BAD_TYPE : index == 6 ? &BAD_ID : NULL;
}
static const plugin_t *f_create(const factory_t *f, const host_t *host, const char *id) {
    (void)f; (void)host;
    const descriptor_t*desc=!strcmp(id,DESC.id)?&DESC:!strcmp(id,SYNTH.id)?&SYNTH:!strcmp(id,NATIVE_SYNTH.id)?&NATIVE_SYNTH:!strcmp(id,MULTI_SYNTH.id)?&MULTI_SYNTH:!strcmp(id,BAD_LAYOUT.id)?&BAD_LAYOUT:!strcmp(id,BAD_TYPE.id)?&BAD_TYPE:!strcmp(id,BAD_ID.id)?&BAD_ID:NULL;
    if(!desc)return NULL;
    gain_t *g = calloc(1, sizeof *g);
    if (!g) return NULL;
    g->gain = 1.0;g->note_id=-1;g->pressure=1.;
    g->plugin = (plugin_t){desc, g, p_init, p_destroy, p_activate, p_deactivate, p_start, p_stop,
                           p_reset, p_process, p_extension, p_main};
    return &g->plugin;
}
static const factory_t FACTORY = {f_count, f_descriptor, f_create};

static bool e_init(const char *path) { (void)path; return true; }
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
