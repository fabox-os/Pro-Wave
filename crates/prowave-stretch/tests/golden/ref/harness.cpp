// The original stretcher, run on raw 32-bit float input for the golden files (see gen.sh).
// original_ref <in.f32> <out.f32> <channels> <rate> <timeRatio> <pitchRatio> <formants 0|1> <outFrames>
#include "StaffPadTimeAndPitch.h"
#include <cstdio>
#include <cstdlib>
#include <vector>
struct Src : TimeAndPitchSource {
  std::vector<std::vector<float>> ch; size_t pos = 0;
  void Pull(float* const* out, size_t n) override {
    for (size_t c = 0; c < ch.size(); ++c)
      for (size_t i = 0; i < n; ++i) out[c][i] = pos + i < ch[c].size() ? ch[c][pos + i] : 0.f;
    pos += n;
  }
};
int main(int argc, char** argv) {
  if (argc != 9) return 2;
  FILE* f = fopen(argv[1], "rb"); std::vector<float> in;
  float x; while (fread(&x, 4, 1, f) == 1) in.push_back(x); fclose(f);
  int nch = atoi(argv[3]), sr = atoi(argv[4]);
  Src src; src.ch.resize(nch);
  for (size_t i = 0; i < in.size(); ++i) src.ch[i % nch].push_back(in[i]);
  TimeAndPitchInterface::Parameters p; p.timeRatio = atof(argv[5]); p.pitchRatio = atof(argv[6]);
  p.preserveFormants = atoi(argv[7]);
  size_t outFrames = atol(argv[8]);
  StaffPadTimeAndPitch tp(sr, nch, src, p);
  std::vector<std::vector<float>> out(nch, std::vector<float>(outFrames));
  size_t off = 0;
  while (off < outFrames) {
    size_t n = std::min<size_t>(1234, outFrames - off);
    std::vector<float*> ptr(nch); for (int c = 0; c < nch; ++c) ptr[c] = out[c].data() + off;
    tp.GetSamples(ptr.data(), n); off += n;
  }
  FILE* g = fopen(argv[2], "wb");
  for (size_t i = 0; i < outFrames; ++i) for (int c = 0; c < nch; ++c) fwrite(&out[c][i], 4, 1, g);
  fclose(g);
}
