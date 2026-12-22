// The Web Remote's page: it pairs with the code shown on the computer, then draws the
// transport and the mixer from what the app sends. Names come from the project: they are only
// ever set as text.
"use strict";

const $ = (id) => document.getElementById(id);
const text = {
  code: "Pairing code", connect: "Connect", to_start: "Go to beginning", back: "Rewind",
  stop: "Stop", play: "Play", forward: "Forward", cycle: "Cycle", master: "Master",
  wrong_code: "That is not the code shown on the computer.",
  locked: "Too many wrong codes. Wait, then use the new code.",
  full: "Too many devices are connected.", closed: "The connection ended.",
  mute: "Mute", solo: "Solo", pan: "Pan", volume: "Volume",
};

let socket = null;
let state = null;
let paired = false;
let nextId = 1;
const strips = [];
// Controls under a finger keep what the finger says.
const held = new Set();

function applyText() {
  document.querySelectorAll("[data-text]").forEach((e) => { e.textContent = text[e.dataset.text]; });
  document.querySelectorAll("[data-title]").forEach((e) => {
    e.title = text[e.dataset.title];
    e.setAttribute("aria-label", text[e.dataset.title]);
  });
}

fetch("strings.json").then((r) => r.json()).then((strings) => {
  for (const key of Object.keys(text)) {
    if (typeof strings[key] === "string") text[key] = strings[key];
  }
}).catch(() => {}).finally(applyText);

function call(method, params) {
  if (socket && paired) socket.send(JSON.stringify({ id: nextId++, method, params }));
}

// At most one message per control every 40 ms, and always the last value.
const pending = new Map();
function send(key, params) {
  if (pending.has(key)) { pending.set(key, params); return; }
  pending.set(key, null);
  call("track.set", params);
  setTimeout(() => {
    const last = pending.get(key);
    pending.delete(key);
    if (last) send(key, last);
  }, 40);
}

$("pair").addEventListener("submit", (event) => {
  event.preventDefault();
  $("message").textContent = "";
  const code = $("code").value;
  if (socket) socket.close();
  const ws = new WebSocket(`ws://${location.host}/ws`);
  socket = ws;
  let refused = "";
  ws.onopen = () => ws.send(JSON.stringify({ pair: code }));
  ws.onmessage = (event) => {
    const message = JSON.parse(event.data);
    if (message.type === "paired") {
      paired = true;
      $("pair").hidden = true;
      $("remote").hidden = false;
      call("state.get");
    } else if (message.type === "refused") {
      refused = message.reason;
    } else if (message.type === "state") {
      show(message);
    } else if (message.type === "meters") {
      meters(message);
    }
  };
  ws.onclose = () => {
    if (socket !== ws) return;
    paired = false;
    $("remote").hidden = true;
    $("pair").hidden = false;
    $("code").value = "";
    $("message").textContent = text[refused] || text.closed;
  };
});

setInterval(() => { if (socket && paired) socket.send('{"method":"ping"}'); }, 20000);

$("play").onclick = () => call("transport.play");
$("stop").onclick = () => call("transport.stop");
$("start").onclick = () => call("transport.locate", { beat: 0 });
$("back").onclick = () => state && call("transport.locate",
  { bar: state.position.beat > 1 ? state.position.bar : Math.max(1, state.position.bar - 1) });
$("forward").onclick = () => state && call("transport.locate", { bar: state.position.bar + 1 });
$("cycle").onclick = () => state && call("transport.cycle", { on: !state.cycle });

function element(parent, tag, className, props) {
  const e = document.createElement(tag);
  if (className) e.className = className;
  Object.assign(e, props || {});
  parent.appendChild(e);
  return e;
}

function control(input, key, read) {
  const hold = () => held.add(key);
  const release = () => held.delete(key);
  input.addEventListener("pointerdown", hold);
  input.addEventListener("pointerup", release);
  input.addEventListener("pointercancel", release);
  input.addEventListener("input", () => send(key, read()));
}

function makeStrip(index) {
  const root = element($("mixer"), "div", "strip");
  const s = { root };
  s.color = element(root, "div", "color");
  s.title = element(root, "div", "title");
  s.pan = element(root, "input", "pan", { type: "range", min: -1, max: 1, step: 0.01, title: text.pan });
  const row = element(root, "div", "row");
  s.fader = element(row, "input", "fader", { type: "range", min: -60, max: 6, step: 0.1, title: text.volume });
  s.meter = element(element(row, "div", "meter"), "i");
  s.db = element(root, "div", "db");
  const buttons = element(root, "div", "buttons");
  s.mute = element(buttons, "button", "mute", { textContent: "M", title: text.mute });
  s.solo = element(buttons, "button", "solo", { textContent: "S", title: text.solo });
  const track = index + 1;
  control(s.pan, `pan${track}`, () => ({ track, pan: Number(s.pan.value) }));
  control(s.fader, `vol${track}`, () => ({ track, volume_db: Number(s.fader.value) }));
  s.mute.onclick = () => call("track.set", { track, mute: !state.tracks[index].mute });
  s.solo.onclick = () => call("track.set", { track, solo: !state.tracks[index].solo });
  return s;
}

function makeMaster() {
  const root = element($("mixer"), "div", "strip");
  root.id = "master";
  element(root, "div", "color");
  element(root, "div", "title", { textContent: text.master });
  const row = element(root, "div", "row");
  return { root, meter: element(element(row, "div", "meter"), "i") };
}

let master = null;

function show(next) {
  state = next;
  $("position").textContent = `${next.position.bar}.${next.position.beat}`;
  $("tempo").textContent = `${Math.round(next.tempo * 10) / 10} BPM`;
  $("name").textContent = next.name;
  $("play").classList.toggle("on", next.playing);
  $("cycle").classList.toggle("on", next.cycle);
  if (strips.length !== next.tracks.length || !master) {
    $("mixer").replaceChildren();
    strips.length = 0;
    next.tracks.forEach((_, i) => strips.push(makeStrip(i)));
    master = makeMaster();
  }
  next.tracks.forEach((t, i) => {
    const s = strips[i];
    s.title.textContent = t.name;
    s.color.style.backgroundColor = /^#[0-9a-f]{6}$/.test(t.color) ? t.color : "#888";
    if (!held.has(`vol${i + 1}`)) s.fader.value = t.volume_db;
    if (!held.has(`pan${i + 1}`)) s.pan.value = t.pan;
    s.db.textContent = `${t.volume_db.toFixed(1)} dB`;
    s.mute.classList.toggle("on", t.mute);
    s.solo.classList.toggle("on", t.solo);
  });
}

function level(bar, pair) {
  const peak = Math.max(pair[0], pair[1]);
  const db = 20 * Math.log10(peak + 1e-9);
  bar.style.height = `${Math.max(0, Math.min(1, (db + 60) / 60)) * 100}%`;
  bar.classList.toggle("hot", db > -3);
}

function meters(m) {
  m.tracks.forEach((pair, i) => { if (strips[i]) level(strips[i].meter, pair); });
  if (master) level(master.meter, m.master);
}
