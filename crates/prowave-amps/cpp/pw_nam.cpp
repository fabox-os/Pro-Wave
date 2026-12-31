// The bridge from NeuralAmpModelerCore to Rust, with zita-resampler around a model that wants
// another sample rate than the project's.
#include <NAM/get_dsp.h>
#include <zita-resampler/resampler.h>
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <memory>
#include <vector>

namespace {

const int MAX_BLOCK = 512;
const int HLEN = 24;   // the resampling filters' half length

struct Model {
    std::unique_ptr<nam::DSP> dsp;
    bool converts = false;
    Resampler in, out;
    std::vector<float> to_model, from_model, fifo, silence;
    size_t queued = 0;
    int held = 0;  // samples held back so that the output never runs dry
    int latency = 0;

    void model(float *x, float *y, int n) {
        float *ins[1] = {x};
        float *outs[1] = {y};
        dsp->process(ins, outs, n);
    }

    void reset_converters() {
        for (Resampler *r : {&in, &out}) {
            r->reset();
            r->inp_count = r->inpsize() / 2 - 1;
            r->inp_data = nullptr;
            r->out_count = 1 << 16;
            r->out_data = nullptr;
            r->process();
        }
        std::fill(fifo.begin(), fifo.end(), 0.f);
        queued = held;
    }

    // `x` (n <= MAX_BLOCK samples at the project's rate) in place; no allocation.
    void process(float *x, int n) {
        if (!converts) {
            std::copy(x, x + n, to_model.begin());
            model(to_model.data(), x, n);
            return;
        }
        in.inp_count = n;
        in.inp_data = x;
        in.out_count = to_model.size();
        in.out_data = to_model.data();
        in.process();
        int made = (int)(to_model.size() - in.out_count);
        for (int done = 0; done < made; done += MAX_BLOCK) {
            int k = std::min(made - done, MAX_BLOCK);
            model(to_model.data() + done, from_model.data() + done, k);
        }
        out.inp_count = made;
        out.inp_data = from_model.data();
        out.out_count = fifo.size() - queued;
        out.out_data = fifo.data() + queued;
        out.process();
        queued = fifo.size() - out.out_count;
        int have = (int)std::min<size_t>(queued, n);
        std::fill(x, x + n, 0.f);
        std::copy(fifo.begin(), fifo.begin() + have, x + (n - have));
        std::copy(fifo.begin() + have, fifo.begin() + queued, fifo.begin());
        queued -= have;
    }
};

// How late an impulse comes out of the two converters.
int converter_latency(unsigned rate, unsigned model_rate) {
    Resampler up, down;
    up.setup(rate, model_rate, 1, HLEN);
    down.setup(model_rate, rate, 1, HLEN);
    for (Resampler *r : {&up, &down}) {
        r->inp_count = r->inpsize() / 2 - 1;
        r->inp_data = nullptr;
        r->out_count = 1 << 16;
        r->out_data = nullptr;
        r->process();
    }
    std::vector<float> a(1024, 0.f), b(8192, 0.f), c(1024, 0.f);
    a[0] = 1.f;
    up.inp_count = a.size();
    up.inp_data = a.data();
    up.out_count = b.size();
    up.out_data = b.data();
    up.process();
    down.inp_count = b.size() - up.out_count;
    down.inp_data = b.data();
    down.out_count = c.size();
    down.out_data = c.data();
    down.process();
    auto peak = std::max_element(c.begin(), c.end(),
                                 [](float p, float q) { return std::fabs(p) < std::fabs(q); });
    return (int)(peak - c.begin());
}

}  // namespace

extern "C" {

// A model for `rate`, or null with the reason in `error`. `path` is UTF-8.
void *pw_nam_load(const char *path, unsigned rate, char *error, int error_len) {
    try {
        std::unique_ptr<Model> m(new Model());
        m->dsp = nam::get_dsp(std::filesystem::u8path(path));
        if (!m->dsp) throw std::runtime_error("the file has no model");
        if (m->dsp->NumInputChannels() != 1 || m->dsp->NumOutputChannels() != 1)
            throw std::runtime_error("only mono models are played");
        double expected = m->dsp->GetExpectedSampleRate();
        unsigned model_rate = expected > 0 ? (unsigned)std::lround(expected) : rate;
        if (model_rate < 8000 || model_rate > 384000)
            throw std::runtime_error("the model's sample rate is out of range");
        m->converts = model_rate != rate;
        size_t most = (size_t)std::ceil((double)MAX_BLOCK * model_rate / rate) + 8;
        m->to_model.assign(std::max<size_t>(most, MAX_BLOCK), 0.f);
        m->from_model.assign(m->to_model.size(), 0.f);
        m->dsp->Reset(model_rate, MAX_BLOCK);
        if (m->converts) {
            if (m->in.setup(rate, model_rate, 1, HLEN) || m->out.setup(model_rate, rate, 1, HLEN))
                throw std::runtime_error("this pair of sample rates cannot be converted");
            // Each filter waits for HLEN samples of its input; in the project's samples:
            m->held = 2 * (int)std::ceil(HLEN * std::max(1.0, (double)rate / model_rate)) + 8;
            m->fifo.assign(MAX_BLOCK * 2 + m->held * 2, 0.f);
            m->latency = converter_latency(rate, model_rate) + m->held;
            m->reset_converters();
        }
        return m.release();
    } catch (const std::exception &e) {
        std::snprintf(error, (size_t)error_len, "%s", e.what());
        return nullptr;
    } catch (...) {
        std::snprintf(error, (size_t)error_len, "the model could not be read");
        return nullptr;
    }
}
void pw_nam_free(void *m) { delete static_cast<Model *>(m); }
int pw_nam_latency(void *m) { return static_cast<Model *>(m)->latency; }
// The model's loudness in dB, or 1000 when the file does not say.
float pw_nam_loudness(void *m) {
    nam::DSP &d = *static_cast<Model *>(m)->dsp;
    return d.HasLoudness() ? (float)d.GetLoudness() : 1000.f;
}
void pw_nam_process(void *m, float *x, int n) {
    Model *model = static_cast<Model *>(m);
    for (int done = 0; done < n; done += MAX_BLOCK)
        model->process(x + done, std::min(n - done, MAX_BLOCK));
}
}
