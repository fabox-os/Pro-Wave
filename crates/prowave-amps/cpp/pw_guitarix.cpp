// The bridge from Guitarix's PluginDef units (and its cabinet impulse responses) to Rust.
#include <memory>
#include <mutex>
#include <new>
#include <string>
#include <vector>
#include "pw_gx_common.h"
#include <zita-resampler/resampler.h>
// Guitarix's macros of these names; the code below uses the standard ones.
#undef min
#undef max

#define PW_UNIT(n) PluginDef *pw_make_##n();
#include "units.inc"
#undef PW_UNIT

namespace {

struct Entry { const char *key; PluginDef *(*make)(); };
const Entry UNITS[] = {
#define PW_UNIT(n) {#n, pw_make_##n},
#include "units.inc"
#undef PW_UNIT
};
const int UNIT_COUNT = sizeof(UNITS) / sizeof(UNITS[0]);
const int MAX_BLOCK = 512;

struct Param {
    std::string name;
    float min, max, def, step;
    int kind;  // 0 float, 1 whole number, 2 on/off
    bool log;
    void *ptr[2];
};

struct Collector { std::vector<Param> *params; int channel; size_t next; };
thread_local Collector *collecting = nullptr;

void add(const char *id, const char *name, const char *tp, void *ptr, int kind,
         float def, float low, float up, float step) {
    // Outputs (meters) get their value but no control.
    if (strpbrk(tp ? tp : "", "oO")) return;
    Collector &c = *collecting;
    if (c.channel == 1) {
        if (c.next < c.params->size()) (*c.params)[c.next++].ptr[1] = ptr;
        return;
    }
    std::string label = name ? name : "";
    if (label.empty()) {
        label = id;
        size_t dot = label.rfind('.');
        if (dot != std::string::npos) label = label.substr(dot + 1);
    }
    c.params->push_back({label, low, up, def, step, kind, strchr(tp ? tp : "", 'L') != nullptr,
                         {ptr, nullptr}});
}

float *reg_float(const char *id, const char *name, const char *tp, const char *, float *var,
                 float val, float low, float up, float step, const value_pair *) {
    *var = val;
    add(id, name, tp, var, 0, val, low, up, step);
    return var;
}

int *reg_int(const char *id, const char *name, const char *tp, const char *, int *var, int val,
             int low, int up, const value_pair *) {
    *var = val;
    add(id, name, tp, var, 1, (float)val, (float)low, (float)up, 1);
    return var;
}

bool *reg_bool(const char *id, const char *name, const char *tp, const char *, bool *var,
               bool val) {
    *var = val;
    add(id, name, tp, var, 2, val ? 1.f : 0.f, 0, 1, 1);
    return var;
}

struct Unit {
    PluginDef *def[2] = {nullptr, nullptr};
    std::vector<Param> params;
    float in[2][MAX_BLOCK];
    bool stereo = false;

    ~Unit() {
        for (PluginDef *d : def) {
            if (!d) continue;
            if (d->activate_plugin) d->activate_plugin(false, d);
            if (d->delete_instance) d->delete_instance(d);
        }
    }

    bool start(int index, unsigned rate) {
        for (int ch = 0; ch < 2; ch++) {
            PluginDef *d = UNITS[index].make();
            def[ch] = d;
            if (!d) return false;
            if (d->register_params) {
                Collector c{&params, ch, 0};
                collecting = &c;
                ParamReg reg;
                reg.plugin = d;
                reg.registerFloatVar = reg_float;
                reg.registerIntVar = reg_int;
                reg.registerBoolVar = reg_bool;
                d->register_params(reg);
                collecting = nullptr;
            }
            if (d->set_samplerate) d->set_samplerate(rate, d);
            if (d->activate_plugin && d->activate_plugin(true, d) != 0) return false;
            if (d->clear_state) d->clear_state(d);
            stereo = d->stereo_audio != nullptr;
            if (stereo) break;  // one instance plays both sides
        }
        return def[0]->mono_audio || def[0]->stereo_audio;
    }

    void process(float *l, float *r, int n) {
        for (int done = 0; done < n; done += MAX_BLOCK) {
            int k = std::min(n - done, MAX_BLOCK);
            std::copy(l + done, l + done + k, in[0]);
            std::copy(r + done, r + done + k, in[1]);
            if (stereo) {
                def[0]->stereo_audio(k, in[0], in[1], l + done, r + done, def[0]);
            } else {
                def[0]->mono_audio(k, in[0], l + done, def[0]);
                def[1]->mono_audio(k, in[1], r + done, def[1]);
            }
        }
    }
};

// ---- Cabinets ------------------------------------------------------------------------------

template <int N> struct CabDesc_imp { int ir_count; unsigned int ir_sr; float ir_data[N]; };
#include "gx_cabinet_data.cc"

struct Cab { const char *name; int count; unsigned rate; const float *data; };
#define CAB(label, v) {label, v.ir_count, v.ir_sr, v.ir_data}
const Cab CABS[] = {
    CAB("4x12", cab_data_4x12),         CAB("2x12", cab_data_2x12),
    CAB("1x12", cab_data_1x12),         CAB("4x10", cab_data_4x10),
    CAB("2x10", cab_data_2x10),         CAB("1x15", cab_data_1x15),
    CAB("High Gain", cab_data_HighGain), CAB("Twin", cab_data_Twin),
    CAB("Bassman", cab_data_Bassman),   CAB("Marshall", cab_data_Marshall),
    CAB("AC-30", cab_data_AC30),        CAB("Princeton", cab_data_Princeton),
    CAB("A2", cab_data_A2),             CAB("Mesa", cab_data_mesa),
    CAB("Brilliant", cab_data_briliant), CAB("Vitalize", cab_data_vitalize),
    CAB("Charisma", cab_data_charisma),
};
const int CAB_COUNT = sizeof(CABS) / sizeof(CABS[0]);

// `in` at `from` Hz as samples at `to` Hz (off the audio thread).
std::vector<float> resample(const float *in, int count, unsigned from, unsigned to) {
    if (from == to) return std::vector<float>(in, in + count);
    Resampler r;
    if (r.setup(from, to, 1, 32) != 0) return std::vector<float>(in, in + count);
    std::vector<float> padded(in, in + count);
    padded.resize(count + r.inpsize(), 0.f);
    std::vector<float> out((size_t)((double)count * to / from) + 1, 0.f);
    r.inp_count = r.inpsize() / 2 - 1;  // centres the filter on the first sample
    r.inp_data = nullptr;
    r.out_count = 0;
    r.out_data = nullptr;
    r.process();
    r.inp_count = padded.size();
    r.inp_data = padded.data();
    r.out_count = out.size();
    r.out_data = out.data();
    r.process();
    // Keeps the response's level: more samples each carry less.
    for (float &x : out) x *= (float)from / (float)to;
    return out;
}

struct Cabinet {
    std::vector<std::vector<float>> irs;
    std::vector<float> history[2];
    size_t at = 0, size = 1;

    explicit Cabinet(unsigned rate) {
        for (const Cab &c : CABS) {
            irs.push_back(resample(c.data, c.count, c.rate, rate));
            size = std::max(size, irs.back().size());
        }
        // Twice over, so the newest `size` samples are always in one piece.
        for (auto &h : history) h.assign(size * 2, 0.f);
    }

    void clear() {
        for (auto &h : history) std::fill(h.begin(), h.end(), 0.f);
    }

    void process(int which, float *l, float *r, int n) {
        const std::vector<float> &ir = irs[std::min(std::max(which, 0), CAB_COUNT - 1)];
        float *io[2] = {l, r};
        for (int i = 0; i < n; i++) {
            at = at == 0 ? size - 1 : at - 1;
            for (int ch = 0; ch < 2; ch++) {
                float *h = history[ch].data();
                h[at] = h[at + size] = io[ch][i];
                // Eight running sums, so that the compiler can use the vector registers.
                float part[8] = {0.f};
                const float *x = h + at;
                size_t k = 0;
                for (; k + 8 <= ir.size(); k += 8)
                    for (int j = 0; j < 8; j++) part[j] += ir[k + j] * x[k + j];
                for (; k < ir.size(); k++) part[0] += ir[k] * x[k];
                float sum = 0.f;
                for (float v : part) sum += v;
                io[ch][i] = sum;
            }
        }
    }
};

}  // namespace

extern "C" {

int pw_gx_count() { return UNIT_COUNT; }
const char *pw_gx_key(int i) { return (i >= 0 && i < UNIT_COUNT) ? UNITS[i].key : ""; }

void *pw_gx_new(int index, unsigned rate) {
    if (index < 0 || index >= UNIT_COUNT) return nullptr;
    try {
        // Guitarix's set-up writes shared tables: one unit at a time.
        static std::mutex making;
        std::lock_guard<std::mutex> lock(making);
        std::unique_ptr<Unit> u(new Unit());
        if (!u->start(index, rate)) return nullptr;
        return u.release();
    } catch (...) {
        collecting = nullptr;
        return nullptr;
    }
}
void pw_gx_free(void *u) { delete static_cast<Unit *>(u); }
const char *pw_gx_name(void *u) {
    const char *n = static_cast<Unit *>(u)->def[0]->name;
    return n ? n : "";
}
int pw_gx_params(void *u) { return (int)static_cast<Unit *>(u)->params.size(); }
const char *pw_gx_param(void *u, int i, float *min, float *max, float *def, int *kind, int *log) {
    const Param &p = static_cast<Unit *>(u)->params.at(i);
    *min = p.min;
    *max = p.max;
    *def = p.def;
    *kind = p.kind;
    *log = p.log;
    return p.name.c_str();
}
// Audio thread: a plain store into the unit's own variable.
void pw_gx_set(void *u, int i, float value) {
    Unit *unit = static_cast<Unit *>(u);
    if (i < 0 || i >= (int)unit->params.size()) return;
    for (void *ptr : unit->params[i].ptr) {
        if (!ptr) continue;
        switch (unit->params[i].kind) {
            case 0: *static_cast<float *>(ptr) = value; break;
            case 1: *static_cast<int *>(ptr) = (int)lrintf(value); break;
            default: *static_cast<bool *>(ptr) = value >= 0.5f; break;
        }
    }
}
void pw_gx_process(void *u, float *l, float *r, int n) { static_cast<Unit *>(u)->process(l, r, n); }
void pw_gx_clear(void *u) {
    for (PluginDef *d : static_cast<Unit *>(u)->def)
        if (d && d->clear_state) d->clear_state(d);
}

int pw_cab_count() { return CAB_COUNT; }
const char *pw_cab_name(int i) { return (i >= 0 && i < CAB_COUNT) ? CABS[i].name : ""; }
void *pw_cab_new(unsigned rate) {
    try {
        return new Cabinet(rate);
    } catch (...) {
        return nullptr;
    }
}
void pw_cab_free(void *c) { delete static_cast<Cabinet *>(c); }
void pw_cab_process(void *c, int which, float *l, float *r, int n) {
    static_cast<Cabinet *>(c)->process(which, l, r, n);
}
void pw_cab_clear(void *c) { static_cast<Cabinet *>(c)->clear(); }
}
