// Starts Pro Wave: the module is fetched once, kept for the audio worklet, and run.
import init from "./prowave.js";

async function boot() {
  if (!window.AudioWorkletNode || !navigator.storage) {
    throw new Error("this browser lacks AudioWorklet or storage (use a secure page: https or localhost)");
  }
  const response = await fetch(new URL("prowave_bg.wasm", document.baseURI));
  if (!response.ok) throw new Error(`prowave_bg.wasm: ${response.status}`);
  globalThis.prowaveWasm = await response.arrayBuffer();
  await init({ module_or_path: globalThis.prowaveWasm.slice(0) });
}

boot().catch((error) => {
  console.error(error);
  const loading = document.getElementById("loading");
  if (loading) loading.textContent = `Pro Wave could not start: ${error.message || error}`;
});
