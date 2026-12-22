// The audio thread: a second instance of the app's module runs the engine and fills each
// block of 128 frames. It reports the playhead and meters in shared memory when the page is
// cross-origin isolated, and by message otherwise.
import "./worklet-polyfill.js";
import { initSync, WorkletEngine } from "./prowave.js";

// Blocks between two reports (about 16 ms at 48 kHz).
const REPORT_EVERY = 6;

class ProwaveProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const { wasm, shared, stateLength } = options.processorOptions;
    this.stateLength = stateLength;
    this.sequence = shared ? new Int32Array(shared, 0, 1) : null;
    this.shared = shared ? new Float64Array(shared, 8, stateLength) : null;
    this.failed = false;
    this.blocks = 0;
    this.port.onmessage = (event) => this.message(event.data);
    try {
      this.exports = initSync({ module: wasm });
      this.engine = new WorkletEngine(sampleRate);
    } catch (error) {
      this.fail(error);
    }
  }

  fail(error) {
    this.failed = true;
    this.port.postMessage({ error: String(error) });
  }

  message(data) {
    if (this.failed) return;
    try {
      if (data.json !== undefined) this.engine.message(data.json);
      else if (data.media) this.engine.media(data.path, new Uint8Array(data.media));
    } catch (error) {
      this.port.postMessage({ error: String(error) });
    }
  }

  // Views of the engine's buffers, made again when its memory has grown.
  views() {
    const memory = this.exports.memory.buffer;
    if (memory === this.memory) return;
    this.memory = memory;
    this.left = new Float32Array(memory, this.engine.left(), 128);
    this.right = new Float32Array(memory, this.engine.right(), 128);
    this.state = new Float64Array(memory, this.engine.state(), this.stateLength);
  }

  report() {
    if (!this.shared) {
      this.port.postMessage({ state: this.state.slice() });
      return;
    }
    // Odd while the values are being written.
    Atomics.add(this.sequence, 0, 1);
    this.shared.set(this.state);
    Atomics.add(this.sequence, 0, 1);
  }

  process(inputs, outputs) {
    if (this.failed) return false;
    try {
      this.engine.render();
      this.views();
      const output = outputs[0];
      output[0].set(this.left);
      if (output[1]) output[1].set(this.right);
      if (++this.blocks >= REPORT_EVERY) {
        this.blocks = 0;
        this.report();
      }
    } catch (error) {
      this.fail(error);
    }
    return true;
  }
}

registerProcessor("prowave-engine", ProwaveProcessor);
