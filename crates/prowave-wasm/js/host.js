// What the browser build needs from the page: the audio worklet, the browser's own storage
// (OPFS), downloads and a warning before unsaved work is closed. `prowave-wasm` binds these.
// Nothing here runs when the module loads: the audio worklet imports it too.

export function hasWindow() {
  return typeof window !== "undefined";
}

export function logError(text) {
  console.error(text);
}

export function canvasElement() {
  return document.getElementById("prowave");
}

export function pageReady() {
  const loading = document.getElementById("loading");
  if (loading) loading.remove();
}

let audio = null;

// Starts the engine in an AudioWorklet. Messages sent before it runs are kept for it.
export function audioStart(stateLength) {
  const shared = globalThis.crossOriginIsolated
    ? new SharedArrayBuffer(8 + stateLength * 8)
    : null;
  audio = { queue: [], node: null, context: null, shared, last: null, error: "" };
  const a = audio;
  const run = async () => {
    // `?latency=low` asks for the smallest buffer the browser has: less delay, and clicks
    // when the machine cannot keep up with it.
    const low = new URLSearchParams(location.search).get("latency") === "low";
    a.context = new AudioContext({ latencyHint: low ? 0 : "interactive" });
    // Browsers start audio only after the user touches the page.
    const resume = () => {
      if (a.context.state !== "running") a.context.resume();
    };
    window.addEventListener("pointerdown", resume, true);
    window.addEventListener("keydown", resume, true);
    await a.context.audioWorklet.addModule(new URL("worklet.js", document.baseURI));
    const node = new AudioWorkletNode(a.context, "prowave-engine", {
      numberOfInputs: 0,
      outputChannelCount: [2],
      processorOptions: { wasm: globalThis.prowaveWasm, shared, stateLength },
    });
    node.port.onmessage = (event) => {
      if (event.data.state) a.last = event.data.state;
      if (event.data.error) a.error = String(event.data.error);
    };
    node.onprocessorerror = () => {
      a.error = "the audio engine stopped";
    };
    a.analyser = a.context.createAnalyser();
    a.analyser.fftSize = 32768;
    node.connect(a.analyser);
    node.connect(a.context.destination);
    a.node = node;
    for (const [message, transfer] of a.queue) node.port.postMessage(message, transfer);
    a.queue.length = 0;
  };
  run().catch((e) => {
    a.error = String(e);
  });
  // For tests and troubleshooting.
  globalThis.prowaveAudio = a;
}

function post(message, transfer) {
  if (!audio) return;
  if (audio.node) audio.node.port.postMessage(message, transfer);
  else audio.queue.push([message, transfer]);
}

export function audioSend(json) {
  post({ json }, []);
}

export function audioSendMedia(path, bytes) {
  // `bytes` is a view of this module's memory: the worklet gets a copy.
  const copy = bytes.slice().buffer;
  post({ path, media: copy }, [copy]);
}

// The worklet's latest state: from shared memory, under a sequence number that is odd while
// the worklet writes, or the last message.
export function audioState() {
  if (!audio) return undefined;
  if (!audio.shared) return audio.last || undefined;
  const sequence = new Int32Array(audio.shared, 0, 1);
  const values = new Float64Array(audio.shared, 8);
  for (let attempt = 0; attempt < 8; attempt++) {
    const before = Atomics.load(sequence, 0);
    if (before === 0) return undefined;
    if (before & 1) continue;
    const copy = values.slice();
    if (Atomics.load(sequence, 0) === before) return copy;
  }
  return undefined;
}

export function audioRunning() {
  return !!(audio && audio.node && audio.context.state === "running");
}

export function audioError() {
  return audio ? audio.error : "";
}

// The settings, in the page's local storage. A browser that refuses storage (private windows,
// blocked site data) throws: reading then gives nothing and writing fails.
export function settingRead(key) {
  try {
    return localStorage.getItem("prowave:" + key) ?? undefined;
  } catch {
    return undefined;
  }
}

export function settingWrite(key, value) {
  localStorage.setItem("prowave:" + key, value);
}

async function projects() {
  const root = await navigator.storage.getDirectory();
  return root.getDirectoryHandle("projects", { create: true });
}

export async function storageWrite(name, bytes) {
  const data = bytes.slice();
  const file = await (await projects()).getFileHandle(name, { create: true });
  // Written aside and swapped in on close, so a failed save keeps the previous file.
  const writable = await file.createWritable();
  await writable.write(data);
  await writable.close();
}

export async function storageRead(name) {
  const file = await (await projects()).getFileHandle(name);
  return new Uint8Array(await (await file.getFile()).arrayBuffer());
}

// The names of the stored projects, one per line.
export async function storageList() {
  const names = [];
  for await (const [name, handle] of (await projects()).entries()) {
    if (handle.kind === "file" && !name.endsWith(".crswap")) names.push(name);
  }
  return names.sort((a, b) => a.localeCompare(b)).join("\n");
}

export function downloadFile(name, bytes) {
  const url = URL.createObjectURL(new Blob([bytes.slice()], { type: "application/octet-stream" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}

// Shows the browser's file picker and resolves with the chosen files as [name, bytes] pairs
// (none if it was closed). Must be called soon after a click or a key, as browsers require.
export function pickFiles(accept) {
  return new Promise((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.multiple = true;
    input.style.display = "none";
    const done = (files) => {
      input.remove();
      Promise.all(
        files.map(async (file) => [file.name, new Uint8Array(await file.arrayBuffer())]),
      ).then(resolve, reject);
    };
    input.addEventListener("change", () => done([...input.files]));
    input.addEventListener("cancel", () => done([]));
    document.body.appendChild(input);
    input.click();
  });
}

let dirty = false;
let guarded = false;

export function setUnsaved(value) {
  dirty = value;
  if (guarded) return;
  guarded = true;
  window.addEventListener("beforeunload", (event) => {
    if (dirty) event.preventDefault();
  });
}
