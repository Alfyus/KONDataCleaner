"use strict";

// Show unexpected errors in the status bar instead of failing silently.
function report(err) {
  const el = document.getElementById("status");
  if (el) el.textContent = `Error: ${err?.message || err}`;
  console.error(err);
}
window.addEventListener("error", (e) => report(e.error || e.message));
window.addEventListener("unhandledrejection", (e) => report(e.reason));

const STRINGS = {
  en: {
    settings: "Settings",
    language: "Language",
    theme: "Appearance",
    light: "Light",
    dark: "Dark",
    done: "Done",
    addFiles: "Add files",
    addFolder: "Add folder",
    clear: "Clear list",
    pitch: "Drop photos, videos, PDFs and documents here.",
    pitchSub: "See what's hidden inside them before you share them, then remove it. Nothing leaves your computer.",
    dropHere: "Drop to check",
    overwrite: "Replace the original files",
    cleanN: (n) => (n === 1 ? "Clean 1 file" : `Clean ${n} files`),
    nothingToClean: "Nothing to clean",
    cleaning: (d, n) => `Cleaning ${d} of ${n}…`,
    scanning: "Reading files…",
    found: (n) => (n === 1 ? "1 item" : `${n} items`),
    none: "nothing found",
    unsupported: "not supported",
    cleaned: "clean",
    failed: "failed",
    selectHint: "Pick a file on the left to see what it contains.",
    nothingFound: "This file carries no metadata we know of. There's nothing to remove.",
    technical: (n) => (n === 1 ? "Show 1 technical detail" : `Show ${n} technical details`),
    hideTechnical: "Hide technical details",
    savedAs: (n, f) => `Removed <strong>${n}</strong>. Saved as <strong>${f}</strong>.`,
    replaced: (n) => `Removed <strong>${n}</strong> from the original file.`,
    leftover: (n) => `${n} could not be removed.`,
    pickTitle: "Choose files to check",
    pickFolder: "Choose a folder to check",
    allFiles: "Supported files",
    g_location: "Location",
    g_device: "Device",
    g_author: "People and text",
    g_dates: "Dates",
    g_software: "Software",
    g_embedded: "Embedded data",
    g_capture: "Capture settings",
    g_other: "Other",
    e_unsupported: "This file type isn't supported yet.",
    e_encrypted: "This file is password-protected, so it can't be changed.",
    e_malformed: "This file looks damaged or uses a variant we can't read.",
    e_io: "The file couldn't be read or written. Check that it isn't open in another program and that the folder is writable.",
    "n_embedded-images": "This photo contains extra images, like an HDR gain map or a depth map. They're kept as they are.",
    "n_telemetry-track": "This video has a telemetry track, which can hold GPS data from an action camera or dashcam. It's part of the video stream and is not removed.",
  },
  it: {
    settings: "Impostazioni",
    language: "Lingua",
    theme: "Aspetto",
    light: "Chiaro",
    dark: "Scuro",
    done: "Fatto",
    addFiles: "Aggiungi file",
    addFolder: "Aggiungi cartella",
    clear: "Svuota elenco",
    pitch: "Trascina qui foto, video, PDF e documenti.",
    pitchSub: "Guarda cosa nascondono prima di condividerli, poi toglilo. Niente esce dal tuo computer.",
    dropHere: "Rilascia per controllare",
    overwrite: "Sostituisci i file originali",
    cleanN: (n) => (n === 1 ? "Pulisci 1 file" : `Pulisci ${n} file`),
    nothingToClean: "Niente da pulire",
    cleaning: (d, n) => `Pulizia ${d} di ${n}…`,
    scanning: "Lettura dei file…",
    found: (n) => (n === 1 ? "1 dato" : `${n} dati`),
    none: "niente",
    unsupported: "non supportato",
    cleaned: "pulito",
    failed: "errore",
    selectHint: "Scegli un file a sinistra per vedere cosa contiene.",
    nothingFound: "Questo file non contiene metadati che conosciamo. Non c'è niente da togliere.",
    technical: (n) => (n === 1 ? "Mostra 1 dettaglio tecnico" : `Mostra ${n} dettagli tecnici`),
    hideTechnical: "Nascondi i dettagli tecnici",
    savedAs: (n, f) => `Rimossi <strong>${n}</strong>. Salvato come <strong>${f}</strong>.`,
    replaced: (n) => `Rimossi <strong>${n}</strong> dal file originale.`,
    leftover: (n) => `${n} non è stato possibile rimuoverli.`,
    pickTitle: "Scegli i file da controllare",
    pickFolder: "Scegli una cartella da controllare",
    allFiles: "File supportati",
    g_location: "Posizione",
    g_device: "Dispositivo",
    g_author: "Persone e testi",
    g_dates: "Date",
    g_software: "Software",
    g_embedded: "Dati incorporati",
    g_capture: "Impostazioni di scatto",
    g_other: "Altro",
    e_unsupported: "Questo tipo di file non è ancora supportato.",
    e_encrypted: "Il file è protetto da password, quindi non si può modificare.",
    e_malformed: "Il file sembra danneggiato o usa una variante che non sappiamo leggere.",
    e_io: "Impossibile leggere o scrivere il file. Controlla che non sia aperto in un altro programma e che la cartella sia scrivibile.",
    "n_embedded-images": "La foto contiene immagini aggiuntive, come la mappa HDR o di profondità. Restano come sono.",
    "n_telemetry-track": "Il video ha una traccia di telemetria, che può contenere il GPS di action cam o dashcam. Fa parte del flusso video e non viene rimossa.",
  },
};

const PREFS_KEY = "kondata.prefs";
const prefs = { lang: "en", theme: "light", ...loadPrefs() };
let T = STRINGS[prefs.lang] || STRINGS.en;

function loadPrefs() {
  try {
    return JSON.parse(localStorage.getItem(PREFS_KEY)) || {};
  } catch {
    return {};
  }
}

function savePrefs() {
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // not fatal: the choice just won't survive a restart
  }
}
const GROUPS = ["location", "device", "author", "dates", "software", "embedded", "capture", "other"];
const EXTENSIONS = ["jpg", "jpeg", "png", "webp", "mp4", "mov", "m4a", "m4v", "3gp", "mp3",
  "pdf", "docx", "xlsx", "pptx", "odt", "ods", "odp"];

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const dialog = window.__TAURI__.dialog;

const $ = (id) => document.getElementById(id);
const state = {
  items: [],
  selected: null,
  busy: false,
  showTechnical: false,
  done: 0,
  queue: 0,
  // bumped by "Clear list", so a scan that finishes afterwards is thrown away
  generation: 0,
};

function h(tag, attrs = {}, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v == null || v === false) continue;
    if (k === "class") el.className = v;
    else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v === true ? "" : v);
  }
  for (const c of children.flat()) {
    if (c != null && c !== false) el.append(c instanceof Node ? c : String(c));
  }
  return el;
}

function escape(s) {
  return s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}

function size(bytes) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 ** 2) return `${Math.round(bytes / 1024)} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
}

/** `BodySerialNumber` → `Body serial number`, `GPSAltitude` → `GPS altitude` */
function label(name) {
  if (!/^[A-Z][A-Za-z0-9]+$/.test(name) || !/[a-z]/.test(name)) return name;
  const words = name.replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2").split(" ");
  return words.map((w, i) => (i > 0 && !/^[A-Z0-9]+$/.test(w) ? w.toLowerCase() : w)).join(" ");
}

const sensitive = (item) => item.fields.filter((f) => f.sensitive).length;
const cleanable = (item) => !item.error && !item.result && item.fields.length > 0;
const current = () => state.items.find((i) => i.path === state.selected);

// --- loading ------------------------------------------------------------------

async function add(paths) {
  if (!paths || paths.length === 0 || state.busy) return;
  state.busy = true;
  const generation = state.generation;
  setStatus(T.scanning);
  try {
    const found = await invoke("scan", { paths });
    if (generation !== state.generation) return;
    const known = new Set(state.items.map((i) => i.path));
    const fresh = found.filter((i) => !known.has(i.path));
    state.items.push(...fresh);
    if (!current() && fresh.length) state.selected = fresh[0].path;
  } finally {
    state.busy = false;
    setStatus("");
    render();
  }
}

async function pickFiles() {
  const picked = await dialog.open({
    multiple: true,
    title: T.pickTitle,
    filters: [{ name: T.allFiles, extensions: EXTENSIONS }],
  });
  add(Array.isArray(picked) ? picked : picked ? [picked] : []);
}

async function pickFolder() {
  const picked = await dialog.open({ directory: true, title: T.pickFolder });
  if (picked) add([picked]);
}

// --- cleaning -----------------------------------------------------------------

async function clean() {
  const targets = state.items.filter(cleanable);
  if (!targets.length || state.busy) return;

  state.busy = true;
  state.done = 0;
  state.queue = targets.length;
  render();
  if (targets.some((t) => t.path === state.selected)) {
    // two frames, so the bars start from zero width and actually animate
    requestAnimationFrame(() => requestAnimationFrame(() => $("detail").classList.add("redacted")));
  }

  try {
    await invoke("clean", { paths: targets.map((t) => t.path), overwrite: $("overwrite").checked });
  } finally {
    state.busy = false;
    $("clear").disabled = false;
    renderList();
    renderFoot();
  }
}

listen("cleaned", ({ payload }) => {
  const item = state.items.find((i) => i.path === payload.path);
  if (!item) return;
  item.result = payload;
  state.done += 1;
  renderList();
  renderFoot();
  // let the bars finish before the panel switches to the result
  if (item.path === state.selected) setTimeout(renderDetail, 520);
});

// --- rendering ----------------------------------------------------------------

function render() {
  const has = state.items.length > 0;
  $("empty").hidden = has;
  $("work").hidden = !has;
  $("foot").hidden = !has;
  $("clear").disabled = state.busy;
  renderList();
  renderDetail();
  renderFoot();
}

function renderList() {
  const rows = state.items.map((item) => {
    let count;
    if (item.result?.error) count = h("span", { class: "row-count fail" }, T.failed);
    else if (item.result) count = h("span", { class: "row-count done" }, T.cleaned);
    else if (item.error) count = h("span", { class: "row-count off" }, T.unsupported);
    else if (sensitive(item)) count = h("span", { class: "row-count" }, h("mark", {}, sensitive(item)));
    else count = h("span", { class: "row-count none" }, T.none);

    return h(
      "button",
      {
        class: "row",
        "aria-current": item.path === state.selected ? "true" : null,
        "data-path": item.path,
        onclick: () => select(item.path),
      },
      h("span", { class: "row-name", title: item.path }, item.name),
      h("span", { class: "row-meta" }, [item.format, size(item.size)].filter(Boolean).join(", ")),
      count,
    );
  });
  $("list").replaceChildren(...rows);
}

function renderDetail() {
  const panel = $("detail");
  panel.classList.remove("redacted");
  const item = current();
  if (!item) {
    panel.replaceChildren(h("p", { class: "empty-detail" }, T.selectHint));
    return;
  }

  const head = [
    h("h2", {}, item.name),
    h("p", { class: "where" }, [item.format, size(item.size)].filter(Boolean).join(", "), item.folder ? h("br") : null, item.folder),
  ];

  if (item.error) {
    panel.replaceChildren(...head, h("p", { class: "note error" }, T[`e_${item.error.code}`] || item.error.detail));
    return;
  }

  const body = [];
  const r = item.result;
  if (r?.error) {
    body.push(h("p", { class: "note error" }, T[`e_${r.error.code}`] || r.error.detail));
  } else if (r) {
    const what = T.found(Math.max(0, item.fields.length - r.kept));
    const file = r.output.split(/[\\/]/).pop();
    const p = h("p", { class: "result" });
    p.innerHTML = r.output === r.path ? T.replaced(escape(what)) : T.savedAs(escape(what), escape(file));
    if (r.remaining) p.append(" ", T.leftover(r.remaining));
    body.push(p);
  }

  for (const n of item.notes) {
    if (T[`n_${n}`]) body.push(h("p", { class: "note" }, T[`n_${n}`]));
  }

  if (!item.fields.length) {
    body.push(h("p", { class: "empty-detail" }, T.nothingFound));
  } else if (!r || r.error) {
    body.push(...fieldGroups(item));
  }

  panel.replaceChildren(...head, ...body);
}

function fieldGroups(item) {
  const technical = item.fields.filter((f) => !f.sensitive);
  const visible = state.showTechnical ? item.fields : item.fields.filter((f) => f.sensitive);
  let i = 0;

  const out = GROUPS.map((g) => {
    const fields = visible.filter((f) => f.group === g);
    if (!fields.length) return null;
    return h(
      "section",
      { class: "group" },
      h("h3", {}, T[`g_${g}`]),
      h(
        "dl",
        { class: "fields" },
        fields.flatMap((f) => {
          const value = h("span", { class: "value" }, f.sensitive ? h("mark", {}, f.value) : f.value);
          value.style.setProperty("--i", i++);
          return [h("dt", {}, label(f.name)), h("dd", {}, value)];
        }),
      ),
    );
  }).filter(Boolean);

  if (technical.length) {
    out.push(
      h(
        "button",
        {
          class: "quiet more",
          onclick: () => {
            state.showTechnical = !state.showTechnical;
            renderDetail();
          },
        },
        state.showTechnical ? T.hideTechnical : T.technical(technical.length),
      ),
    );
  }
  return out;
}

function renderFoot() {
  const n = state.items.filter(cleanable).length;
  const btn = $("clean");
  btn.disabled = state.busy || n === 0;
  btn.textContent = n ? T.cleanN(n) : T.nothingToClean;
  $("overwrite").disabled = state.busy;
  if (state.busy && state.queue) setStatus(T.cleaning(Math.min(state.done + 1, state.queue), state.queue));
  else if (!state.busy) setStatus("");
}

function setStatus(text) {
  $("status").textContent = text;
}

function select(path) {
  state.selected = path;
  renderList();
  renderDetail();
}

// --- wiring -------------------------------------------------------------------

function applyPrefs() {
  T = STRINGS[prefs.lang] || STRINGS.en;
  document.documentElement.lang = prefs.lang;
  document.documentElement.dataset.theme = prefs.theme;
  document.querySelectorAll("[data-t]").forEach((el) => (el.textContent = T[el.dataset.t]));
  for (const input of document.querySelectorAll(".settings input")) {
    input.checked = prefs[input.name] === input.value;
  }
}

document.querySelector(".settings").addEventListener("change", (e) => {
  prefs[e.target.name] = e.target.value;
  savePrefs();
  applyPrefs();
  render();
});
$("open-settings").addEventListener("click", () => {
  if (!$("settings").open) $("settings").showModal();
});

$("add-files").addEventListener("click", pickFiles);
$("add-folder").addEventListener("click", pickFolder);
$("clean").addEventListener("click", clean);
$("clear").addEventListener("click", () => {
  if (state.busy && state.queue && state.done < state.queue) return;
  state.generation += 1;
  state.items = [];
  state.selected = null;
  state.showTechnical = false;
  render();
});

document.addEventListener("keydown", (e) => {
  if (!state.items.length || e.target.closest("input, dialog")) return;
  const at = state.items.findIndex((i) => i.path === state.selected);
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    const next = state.items[Math.max(0, Math.min(state.items.length - 1, at + (e.key === "ArrowDown" ? 1 : -1)))];
    select(next.path);
    document.querySelector(`.row[aria-current="true"]`)?.focus();
  } else if ((e.key === "Delete" || e.key === "Backspace") && at >= 0 && !state.busy) {
    state.items.splice(at, 1);
    state.selected = state.items[Math.min(at, state.items.length - 1)]?.path ?? null;
    render();
  }
});

window.__TAURI__.webview.getCurrentWebview().onDragDropEvent(({ payload }) => {
  const drop = $("drop");
  if (payload.type === "enter" || payload.type === "over") drop.hidden = false;
  else if (payload.type === "leave") drop.hidden = true;
  else if (payload.type === "drop") {
    drop.hidden = true;
    add(payload.paths);
  }
});

applyPrefs();
render();
invoke("launch_paths").then(add);
