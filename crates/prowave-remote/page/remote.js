// The Web Remote's page: it pairs with the code shown on the computer, then draws the
// transport and the mixer from what the app sends. Names come from the project: they are only
// ever set as text.
"use strict";

const $ = (id) => document.getElementById(id);
const text = {
  code: "Pairing code", connect: "Connect", to_start: "Go to beginning", back: "Rewind",
  stop: "Stop", play: "Play", forward: "Forward", cycle: "Cycle", master: "Stereo Out",
  wrong_code: "That is not the code shown on the computer.",
  locked: "Too many wrong codes. Wait, then use the new code.",
  full: "Too many devices are connected.", closed: "The connection ended.",
  mute: "Mute", solo: "Solo", pan: "Pan", volume: "Volume", record: "Record",
  record_enable: "Record Enable", sends: "Sends", bus: "Bus {}", pre: "Pre Fader",
  effects: "Audio FX", bypass: "Bypass", close: "Close", add_send: "Add Send",
  remove_send: "Remove Send", new_bus: "New Bus",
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
  return nextId - 1;
}

// At most one message per control every 40 ms, and always the last value.
const pending = new Map();
function send(key, method, params) {
  if (pending.has(key)) { pending.set(key, params); return; }
  pending.set(key, null);
  call(method, params);
  setTimeout(() => {
    const last = pending.get(key);
    pending.delete(key);
    if (last) send(key, method, last);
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
    } else if (message.type === "reply") {
      reply(message);
    }
  };
  ws.onclose = () => {
    if (socket !== ws) return;
    paired = false;
    closePanel();
    $("remote").hidden = true;
    $("pair").hidden = false;
    $("code").value = "";
    $("message").textContent = text[refused] || text.closed;
  };
});

setInterval(() => { if (socket && paired) socket.send('{"method":"ping"}'); }, 20000);

$("play").onclick = () => call("transport.play");
$("stop").onclick = () => call("transport.stop");
$("record").onclick = () => state && call("transport.record", { on: !state.recording });
$("start").onclick = () => call("transport.locate", { beat: 0 });
$("back").onclick = () => state && call("transport.locate",
  { bar: state.position.beat > 1 ? state.position.bar : Math.max(1, state.position.bar - 1) });
$("forward").onclick = () => state && call("transport.locate", { bar: state.position.bar + 1 });
$("cycle").onclick = () => state && call("transport.cycle", { on: !state.cycle });
// The strips show their sends or their effects under these two buttons.
for (const id of ["sends", "effects"]) {
  $(id).onclick = () => {
    const shown = $("mixer").classList.toggle(id);
    $(id).classList.toggle("on", shown);
  };
}

function element(parent, tag, className, props) {
  const e = document.createElement(tag);
  if (className) e.className = className;
  Object.assign(e, props || {});
  parent.appendChild(e);
  return e;
}

function control(input, key, method, read) {
  const hold = () => held.add(key);
  const release = () => held.delete(key);
  input.addEventListener("pointerdown", hold);
  input.addEventListener("pointerup", release);
  input.addEventListener("pointercancel", release);
  input.addEventListener("input", () => send(key, method, read()));
}

// The buttons of a strip's effects, made again when they change.
function showEffects(strip, track, inserts) {
  const key = inserts.map((i) => `${i.name}:${i.bypass}`).join(",");
  if (key === strip.effectKey) return;
  strip.effectKey = key;
  strip.effects.replaceChildren();
  inserts.forEach((insert, slot) => {
    element(strip.effects, "button", insert.bypass ? "effect bypassed" : "effect", {
      type: "button",
      textContent: insert.name,
      title: insert.name,
      onclick: () => openPanel(track, slot, insert.name),
    });
  });
}

function makeStrip(index) {
  const root = element($("mixer"), "div", "strip");
  const s = { root };
  s.color = element(root, "div", "color");
  s.title = element(root, "div", "title");
  s.pan = element(root, "input", "pan", { type: "range", min: -1, max: 1, step: 0.01, title: text.pan });
  s.effects = element(root, "div", "effectlist");
  s.effectKey = null;
  s.sends = element(root, "div", "sendlist");
  s.sendControls = [];
  s.sendKey = null;
  const row = element(root, "div", "row");
  s.fader = element(row, "input", "fader", { type: "range", min: -60, max: 6, step: 0.1, title: text.volume });
  s.meter = element(element(row, "div", "meter"), "i");
  s.db = element(root, "div", "db");
  const buttons = element(root, "div", "buttons");
  s.mute = element(buttons, "button", "mute", { textContent: "M", title: text.mute });
  s.solo = element(buttons, "button", "solo", { textContent: "S", title: text.solo });
  s.arm = element(buttons, "button", "arm", { textContent: "R", title: text.record_enable });
  const track = index + 1;
  control(s.pan, `pan${track}`, "track.set", () => ({ track, pan: Number(s.pan.value) }));
  control(s.fader, `vol${track}`, "track.set",
    () => ({ track, volume_db: Number(s.fader.value) }));
  s.arm.onclick = () => call("track.arm", { track, on: !state.tracks[index].armed });
  s.mute.onclick = () => call("track.set", { track, mute: !state.tracks[index].mute });
  s.solo.onclick = () => call("track.set", { track, solo: !state.tracks[index].solo });
  return s;
}

// The sends of a strip: one knob per send and a list to add one, made again when the strip's
// sends or the buses change.
function showSends(strip, track, t) {
  const sends = t.sends;
  const buses = state.buses.filter((b) => !sends.some((s) => s.bus === b.bus));
  const key = JSON.stringify([sends.map((s) => [s.bus, s.name, s.pre]), buses, state.new_bus,
    t.sendable]);
  if (key !== strip.sendKey) {
    strip.sendKey = key;
    strip.sends.replaceChildren();
    strip.sendControls = sends.map((send) => {
      const line = element(strip.sends, "div", send.pre ? "send pre" : "send");
      const name = send.name || text.bus.replace("{}", send.bus);
      const head = element(line, "div", "sendname");
      element(head, "span", "", { textContent: name });
      element(head, "button", "remove", {
        type: "button",
        textContent: "\u2715",
        title: `${text.remove_send}: ${name}`,
        onclick: () => call("send.remove", { track, bus: send.bus }),
      }).setAttribute("aria-label", `${text.remove_send}: ${name}`);
      const input = element(line, "input", "", { type: "range", min: 0, max: 1, step: 0.005 });
      input.setAttribute("aria-label", name);
      control(input, `send${track}_${send.bus}`, "send.set",
        () => ({ track, bus: send.bus, level: Number(input.value) }));
      return input;
    });
    if (t.sendable && sends.length < 8) addSend(strip, track, buses);
  }
  sends.forEach((send, i) => {
    const input = strip.sendControls[i];
    if (!held.has(`send${track}_${send.bus}`)) input.value = send.level;
    const level = send.db <= -60 ? "-\u221E dB" : `${send.db.toFixed(1)} dB`;
    input.title = send.pre ? `${level}, ${text.pre}` : level;
  });
}

function addSend(strip, track, buses) {
  const list = element(strip.sends, "select", "add");
  list.setAttribute("aria-label", text.add_send);
  element(list, "option", "", { value: "", textContent: `+ ${text.add_send}` });
  for (const b of buses) {
    element(list, "option", "", {
      value: b.bus,
      textContent: `${text.bus.replace("{}", b.bus)} \u2013 ${b.name}`,
    });
  }
  if (state.new_bus) {
    element(list, "option", "", { value: state.new_bus, textContent: text.new_bus });
  }
  list.onchange = () => {
    if (list.value) call("send.add", { track, bus: Number(list.value) });
    list.value = "";
  };
}

function makeMaster() {
  const root = element($("mixer"), "div", "strip");
  root.id = "master";
  element(root, "div", "color");
  element(root, "div", "title", { textContent: text.master });
  const effects = element(root, "div", "effectlist");
  const row = element(root, "div", "row");
  const fader = element(row, "input", "fader", { type: "range", min: -60, max: 6, step: 0.1, title: text.volume });
  control(fader, "master", "master.set", () => ({ volume_db: Number(fader.value) }));
  const meter = element(element(row, "div", "meter"), "i");
  return { root, fader, meter, effects, effectKey: null, db: element(root, "div", "db") };
}

let master = null;

function show(next) {
  state = next;
  $("position").textContent = `${next.position.bar}.${next.position.beat}`;
  $("tempo").textContent = `${Math.round(next.tempo * 10) / 10} BPM`;
  $("name").textContent = next.name;
  $("play").classList.toggle("on", next.playing);
  $("record").classList.toggle("on", next.recording);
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
    s.arm.hidden = !t.armable;
    s.arm.classList.toggle("on", t.armed);
    showSends(s, i + 1, t);
    showEffects(s, i + 1, t.inserts);
  });
  showEffects(master, 0, next.master.inserts);
  if (!held.has("master")) master.fader.value = next.master.volume_db;
  master.db.textContent = `${next.master.volume_db.toFixed(1)} dB`;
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

// The panel of one effect: its bypass and settings. It is asked for again every half second,
// so that it follows what is done on the computer.
let panel = null;

function ask(method, params) {
  const id = call(method, { track: panel.track, slot: panel.slot, name: panel.name, ...params });
  panel.asked.add(id);
}

function openPanel(track, slot, name) {
  closePanel();
  panel = { track, slot, name, asked: new Set(), key: null, controls: [] };
  panel.poll = setInterval(() => ask("plugins.get"), 500);
  ask("plugins.get");
}

function closePanel() {
  if (!panel) return;
  clearInterval(panel.poll);
  panel = null;
  $("panel").hidden = true;
}

function reply(message) {
  if (!panel || !panel.asked.delete(message.id)) return;
  // A setting that plays its automation is refused; anything else means the effect is gone.
  if (message.error) {
    if (!/automation|busy/.test(message.error)) closePanel();
  } else if (message.result && message.result.type === "plugin") {
    showPanel(message.result);
  }
}

$("panel-close").onclick = closePanel;
$("panel-bypass").onclick = () => panel && ask("plugin.bypass",
  { on: !$("panel-bypass").classList.contains("on") });

function showPanel(view) {
  $("panel").hidden = false;
  $("panel-title").textContent = `${view.strip} \u00B7 ${view.name}`;
  $("panel-bypass").classList.toggle("on", view.bypass);
  $("panel-bypass").setAttribute("aria-pressed", view.bypass);
  $("panel-note").textContent = view.note || "";
  const key = JSON.stringify(view.settings.map((s) => [s.name, s.choices]));
  if (key !== panel.key) {
    panel.key = key;
    $("panel-settings").replaceChildren();
    panel.controls = view.settings.map((setting, k) => makeSetting(setting, k));
  }
  view.settings.forEach((setting, k) => {
    const c = panel.controls[k];
    c.input.disabled = setting.locked;
    c.text.textContent = setting.choices ? "" : setting.text;
    if (!held.has(c.key)) c.input.value = setting.choices
      ? nearest(setting.choices, setting.value) : setting.value;
  });
}

function nearest(choices, value) {
  const gap = (c) => Math.abs(c.value - value);
  return choices.reduce((best, c) => (gap(c) < gap(best) ? c : best), choices[0]).value;
}

function makeSetting(setting, k) {
  const line = element($("panel-settings"), "label", "setting");
  const head = element(line, "div", "settingname");
  element(head, "span", "", { textContent: setting.name });
  const value = element(head, "span", "value");
  const key = `fx${k}`;
  const at = () => ({
    track: panel.track, slot: panel.slot, name: panel.name, param: k,
  });
  let input;
  if (setting.choices) {
    input = element(line, "select");
    for (const c of setting.choices) {
      element(input, "option", "", { value: c.value, textContent: c.name });
    }
    input.onchange = () => ask("plugin.set", { param: k, value: Number(input.value) });
  } else {
    input = element(line, "input", "", { type: "range", min: 0, max: 1, step: 0.001 });
    const move = (ended) => send(key, "plugin.set",
      { ...at(), value: Number(input.value), ended });
    input.addEventListener("pointerdown", () => held.add(key));
    input.addEventListener("input", () => move(false));
    const release = () => {
      if (!held.delete(key) || !panel) return;
      move(true);
    };
    input.addEventListener("pointerup", release);
    input.addEventListener("pointercancel", release);
    input.addEventListener("change", () => { held.delete(key); move(true); });
  }
  return { input, text: value, key };
}
