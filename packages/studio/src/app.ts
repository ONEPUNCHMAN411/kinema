// The studio's client. Everything it knows comes from `kin`: the document for structure, the
// probe for evaluated values, the check for findings, the journal for history, and requests
// for what a person has asked for. It never edits the document itself; it writes ops.

type Layer = {
  id: string;
  kind: string;
  start: number;
  duration: number;
  [k: string]: any;
};

type Doc = {
  comps: Record<string, { duration: number; size: [number, number]; layers: Layer[] }>;
  fps: [number, number];
  assets?: Record<string, unknown>;
};

type ProbeLayer = {
  id: string;
  kind: string;
  start: number;
  duration: number;
  opacity: number;
  position: [number, number];
  scale: [number, number];
  rotation: number;
  bbox: [number, number, number, number] | null;
};

type Defect = {
  code: string;
  severity: string;
  comp: string;
  layer: string | null;
  at: { comp: string; frame: number | null };
  hint: string;
};

type Request = {
  id: string;
  status: string;
  comp: string;
  frame: number | null;
  range: { from: number; to: number } | null;
  layers: string[];
  note: string;
  proposed: number | null;
};

type State = {
  doc: Doc;
  probe: { version: number; doc_hash: string; comp: { duration: number; frames: number; size: [number, number] }; layers: ProbeLayer[] };
  check: { errors: number; warnings: number; defects: Defect[] };
  requests: { requests: Request[] };
  log: { log: { seq: number; op: string; reason: string; actor: string }[] };
};

const state: {
  data: State | null;
  comp: string;
  frame: number;
  layer: string | null;
  pin: { box: { x: number; y: number; w: number; h: number }; frame: number; range: { from: number; to: number } | null } | null;
  preview: string | null;
  compare: boolean;
} = {
  data: null,
  comp: "main",
  frame: 0,
  layer: null,
  pin: null,
  preview: null,
  compare: false,
};

const el = <T extends HTMLElement = HTMLElement>(id: string): T => document.getElementById(id) as T;

function fps(): number {
  const f = state.data?.doc.fps ?? [60, 1];
  return f[0] / f[1];
}

function frames(): number {
  const comp = state.data?.doc.comps[state.comp];
  return Math.max(1, Math.round((comp?.duration ?? 1) * fps()));
}

function timecode(frame: number): string {
  const rate = fps();
  const s = Math.floor(frame / rate);
  const ff = Math.round(frame % rate);
  const hh = Math.floor(s / 3600);
  const mm = Math.floor((s % 3600) / 60);
  const ss = Math.floor(s % 60);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(hh)}:${pad(mm)}:${pad(ss)}:${pad(ff)}`;
}

function banner(message: string, bad = false): void {
  document.querySelector(".banner")?.remove();
  const div = document.createElement("div");
  div.className = bad ? "banner bad" : "banner";
  div.textContent = message;
  document.body.appendChild(div);
  setTimeout(() => div.remove(), bad ? 6000 : 2600);
}

async function api<T = any>(path: string, body?: unknown): Promise<T> {
  const res = await fetch(path, body === undefined ? undefined : {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  const data = await res.json();
  if (!res.ok || data?.ok === false) {
    throw new Error(data?.error?.message ?? data?.message ?? `${res.status}`);
  }
  return data as T;
}

async function load(): Promise<void> {
  const data = await api<State>(`/api/state?comp=${encodeURIComponent(state.comp)}`);
  state.data = data;
  if (!data.doc.comps[state.comp]) state.comp = Object.keys(data.doc.comps)[0] ?? "main";
  state.frame = Math.min(state.frame, frames() - 1);
  if (state.layer && !data.probe.layers.some((l) => l.id === state.layer)) state.layer = null;
  render();
}

// ---------------------------------------------------------------- render

function render(): void {
  const data = state.data;
  if (!data) return;
  el("where").textContent = `${state.comp} · ${timecode(state.frame)}`;
  const meta = el("meta");
  meta.innerHTML =
    `<b>v${data.probe.version}</b> · ${data.probe.doc_hash.slice(0, 8)} · ` +
    `<span class="${data.check.errors ? "bad" : ""}">${data.check.errors} err</span> · ` +
    `<span class="${data.check.warnings ? "warn" : ""}">${data.check.warnings} warn</span> · ` +
    `${frames()} frames @ ${fps()}`;
  renderRail();
  renderStage();
  renderInspector();
  renderPins();
  const scrub = el<HTMLInputElement>("scrub");
  scrub.max = String(frames() - 1);
  scrub.value = String(state.frame);
}

function renderRail(): void {
  const data = state.data!;
  const comps = el("comps");
  comps.innerHTML = "";
  for (const [id, comp] of Object.entries(data.doc.comps)) {
    const li = document.createElement("li");
    li.className = id === state.comp ? "on" : "";
    li.innerHTML = `<span class="dot"></span><span>${id}</span><span class="tag">${comp.duration.toFixed(1)}s</span>`;
    li.onclick = () => {
      state.comp = id;
      state.layer = null;
      state.frame = 0;
      state.preview = null;
      load().catch((e) => banner(String(e), true));
    };
    comps.appendChild(li);
  }

  const layers = el("layers");
  layers.innerHTML = "";
  const comp = data.doc.comps[state.comp];
  for (const layer of comp?.layers ?? []) {
    const li = document.createElement("li");
    li.className = layer.id === state.layer ? "on" : "";
    const defects = data.check.defects.filter((d) => d.comp === state.comp && d.layer === layer.id).length;
    li.innerHTML =
      `<span class="dot"></span><span>${layer.id}</span>` +
      `<span class="tag">${layer.kind}${defects ? ` · ${defects}` : ""}</span>`;
    li.onclick = () => {
      state.layer = layer.id;
      render();
    };
    layers.appendChild(li);
  }

  const history = el("history");
  history.innerHTML = "";
  const entries = [...(data.log.log ?? [])].sort((a, b) => b.seq - a.seq).slice(0, 12);
  for (const entry of entries) {
    const li = document.createElement("li");
    const op = typeof entry.op === "string" ? entry.op : ((entry.op as any)?.op ?? "op");
    li.innerHTML = `<b>${entry.seq}</b> ${op} — ${entry.reason || ""}`;
    history.appendChild(li);
  }
}

function imageUrl(frame: number, ops: string | null): string {
  const params = new URLSearchParams({ comp: state.comp, f: String(frame) });
  if (ops) params.set("ops", ops);
  return `/api/frame?${params.toString()}`;
}

function renderStage(): void {
  const data = state.data!;
  const img = el<HTMLImageElement>("frame");
  // A frame that cannot be rendered is a finding, not a broken image: say which one.
  img.onerror = () => {
    const hint = document.getElementById("hint");
    if (hint) hint.textContent = "this frame could not be rendered — `kin check` says why (COMPOSE-STALE means the shot has no bake)";
  };
  img.onload = () => {
    const hint = document.getElementById("hint");
    if (hint) hint.textContent = "drag a box to pin it · click to select a layer";
  };
  const wanted = imageUrl(state.frame, state.compare ? state.preview : null);
  if (img.dataset.src !== wanted) {
    img.dataset.src = wanted;
    img.src = wanted;
  }
  const monitor = el("monitor");
  monitor.classList.toggle("compare", state.compare && !!state.preview);
  let after = document.getElementById("after") as HTMLImageElement | null;
  if (state.compare && state.preview) {
    if (!after) {
      after = document.createElement("img");
      after.id = "after";
      after.alt = "proposed";
      monitor.insertBefore(after, el("overlay"));
    }
    const src = imageUrl(state.frame, state.preview);
    if (after.dataset.src !== src) {
      after.dataset.src = src;
      after.src = src;
    }
  } else if (after) {
    after.remove();
  }

  el("tc").textContent = timecode(state.frame);
  const defects = data.check.defects.filter((d) => d.comp === state.comp);
  const caption = data.check.errors || data.check.warnings
    ? `${data.check.errors} errors · ${data.check.warnings} warnings · ${defects.length} in ${state.comp}` +
      (state.compare ? " · right: the proposed fix, unsaved" : "")
    : "no findings";
  el("caption").textContent = caption;
  renderTimeline();
  drawOverlay();
}

function renderTimeline(): void {
  const data = state.data!;
  const comp = data.doc.comps[state.comp];
  const duration = comp?.duration || 1;
  const total = frames();
  const ruler = el("ruler");
  ruler.innerHTML = "";
  for (let i = 0; i <= 4; i++) {
    const span = document.createElement("span");
    const t = (duration * i) / 4;
    span.style.left = `${(i / 4) * 100}%`;
    span.textContent = timecode(Math.round(t * fps()));
    ruler.appendChild(span);
  }

  const tracks = el("tracks");
  tracks.innerHTML = "";
  const layers = comp?.layers ?? [];
  layers.slice(0, 5).forEach((layer, i) => {
    const div = document.createElement("div");
    div.className = "track" + (layer.id === state.layer ? " on" : "");
    div.style.left = `${(layer.start / duration) * 100}%`;
    div.style.width = `${Math.max(0.5, (layer.duration / duration) * 100)}%`;
    div.style.top = `${i * 16}px`;
    div.innerHTML = `<span>${layer.id}</span>`;
    div.onclick = (e) => {
      e.stopPropagation();
      state.layer = layer.id;
      render();
    };
    tracks.appendChild(div);
  });

  const marks = el("marks");
  marks.innerHTML = "";
  for (const req of data.requests.requests) {
    if (req.comp !== state.comp) continue;
    const at = req.frame ?? (req.range ? Math.round(req.range.from * fps()) : null);
    if (at === null) continue;
    const pin = document.createElement("div");
    pin.className = "mark-pin";
    pin.style.left = `${(at / total) * 100}%`;
    pin.title = `${req.id}: ${req.note}`;
    marks.appendChild(pin);
  }
  for (const defect of data.check.defects) {
    if (defect.comp !== state.comp || typeof defect.at.frame !== "number") continue;
    const dot = document.createElement("div");
    dot.className = `mark-check ${defect.severity === "error" ? "error" : ""}`;
    dot.style.left = `${(defect.at.frame / total) * 100}%`;
    dot.title = `${defect.code}: ${defect.hint}`;
    marks.appendChild(dot);
  }

  const head = el("playhead");
  head.style.left = `${(state.frame / total) * 100}%`;
}

function drawOverlay(): void {
  const canvas = el<HTMLCanvasElement>("overlay");
  const rect = canvas.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.max(1, Math.round(rect.width * dpr));
  canvas.height = Math.max(1, Math.round(rect.height * dpr));
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.scale(dpr, dpr);
  ctx.clearRect(0, 0, rect.width, rect.height);
  const box = geometry();
  if (!box) return;

  // Pins that belong on this frame: an exact frame, or a range that contains the playhead.
  const t = state.frame / fps();
  for (const req of state.data!.requests.requests) {
    if (req.comp !== state.comp) continue;
    const here = req.frame === state.frame || (req.range && t >= req.range.from && t <= req.range.to);
    if (!here) continue;
    const full = { x: 0, y: 0, w: box.comp[0], h: box.comp[1] };
    ctx.strokeStyle = "rgba(43,80,255,0.9)";
    ctx.lineWidth = 1.5;
    ctx.setLineDash([5, 4]);
    const r = toScreen(full, box);
    ctx.strokeRect(r.x + 0.5, r.y + 0.5, r.w, r.h);
    ctx.setLineDash([]);
    ctx.fillStyle = "#2b50ff";
    ctx.fillRect(r.x - 1, r.y - 9, 54, 9);
    ctx.fillStyle = "#fff";
    ctx.font = "9px Inter, system-ui, sans-serif";
    ctx.fillText(req.id, r.x + 3, r.y - 2);
  }

  if (state.pin?.box) {
    const r = toScreen(state.pin.box, box);
    ctx.strokeStyle = "#2b50ff";
    ctx.lineWidth = 1;
    ctx.strokeRect(r.x + 0.5, r.y + 0.5, r.w, r.h);
    ctx.fillStyle = "rgba(43,80,255,0.12)";
    ctx.fillRect(r.x, r.y, r.w, r.h);
  }
}

type Geometry = { rect: DOMRect; comp: [number, number] };

/// Where the film is on screen, and how many comp pixels it is. Null when no frame is loaded.
function geometry(): Geometry | null {
  const img = el<HTMLImageElement>("frame");
  if (!img.complete || !img.naturalWidth) return null;
  const comp = state.data?.doc.comps[state.comp]?.size ?? [img.naturalWidth, img.naturalHeight];
  return { rect: img.getBoundingClientRect(), comp: [comp[0], comp[1]] };
}

function toScreen(box: { x: number; y: number; w: number; h: number }, g: Geometry) {
  const k = g.rect.width / g.comp[0];
  return { x: box.x * k, y: box.y * k, w: box.w * k, h: box.h * k };
}

// ---------------------------------------------------------------- inspector

function renderInspector(): void {
  const data = state.data!;
  const host = el("inspector");
  // A redraw never takes away the field someone is typing in: losing focus there would also
  // lose the change event that commits it.
  if (host.contains(document.activeElement) && document.activeElement !== document.body) {
    return;
  }
  const title = el("inspectorTitle");
  if (!state.layer) {
    title.textContent = "layer";
    host.innerHTML = `<p class="empty">select a layer in the rail or on the frame</p>`;
    return;
  }
  const probe = data.probe.layers.find((l) => l.id === state.layer);
  if (!probe) {
    host.innerHTML = `<p class="empty">${state.layer} is not on screen at this frame</p>`;
    title.textContent = state.layer;
    return;
  }
  title.textContent = `${probe.id} · ${probe.kind}`;
  const rows: [string, string, number][] = [
    ["opacity", "opacity", probe.opacity],
    ["start", "start", probe.start],
    ["duration", "duration", probe.duration],
  ];
  host.innerHTML = "";
  for (const [label, prop, value] of rows) {
    const row = document.createElement("div");
    row.className = "field";
    row.innerHTML = `<label for="f-${prop}">${label}</label>`;
    const input = document.createElement("input");
    input.id = `f-${prop}`;
    input.type = "number";
    input.step = prop === "opacity" ? "0.05" : "0.1";
    input.value = String(Number(value.toFixed(3)));
    // Enter, a click elsewhere, and the browser's own change event all commit the same value
    // once: a field that only listens for `change` can lose an edit to a redraw.
    let committed = value;
    const commit = () => {
      const next = Number(input.value);
      if (!Number.isFinite(next) || next === committed) return;
      committed = next;
      edit(prop, next).catch((e) => banner(String(e), true));
    };
    input.onchange = commit;
    input.onblur = commit;
    input.onkeydown = (e) => {
      if (e.key === "Enter") {
        commit();
        input.blur();
      }
    };
    row.appendChild(input);
    host.appendChild(row);
  }
  const pos = document.createElement("div");
  pos.className = "field";
  pos.innerHTML = `<label>position</label><span class="state">${probe.position.map((n) => n.toFixed(1)).join(", ")}</span>`;
  host.appendChild(pos);
  const scale = document.createElement("div");
  scale.className = "field";
  scale.innerHTML = `<label>scale</label><span class="state">${probe.scale.map((n) => n.toFixed(3)).join(", ")}</span>`;
  host.appendChild(scale);

  const pin = document.createElement("button");
  pin.textContent = "pin this layer";
  pin.onclick = () => openComposer({ layer: probe.id });
  host.appendChild(pin);
}

async function edit(prop: string, value: number): Promise<void> {
  const version = state.data!.probe.version;
  const result = await api("/api/apply", {
    expect_version: version,
    ops: [
      {
        op: "set-prop",
        path: `comp:${state.comp}/layer:${state.layer}/${prop}`,
        value,
        reason: `studio: ${prop}`,
      },
    ],
  });
  banner(`${state.layer}.${prop} → ${value} (v${result.version})`);
  await load();
}

// ---------------------------------------------------------------- pins

function openComposer(seed: { layer?: string | null }): void {
  const form = el<HTMLFormElement>("composer");
  form.hidden = false;
  const where = el("composerWhere");
  const bits: string[] = [`${state.comp} · ${timecode(state.frame)}`];
  if (state.pin?.box) bits.push("box");
  if (state.pin?.range) bits.push(`${state.pin.range.from.toFixed(2)}–${state.pin.range.to.toFixed(2)}s`);
  if (state.layer) bits.push(state.layer);
  if (seed.layer) bits.push(seed.layer);
  where.textContent = bits.join(" · ");
  el<HTMLTextAreaElement>("note").focus();
}

function closeComposer(): void {
  el<HTMLFormElement>("composer").hidden = true;
  el<HTMLTextAreaElement>("note").value = "";
  state.pin = null;
  renderStage();
}

async function submitComposer(event: Event): Promise<void> {
  event.preventDefault();
  const note = el<HTMLTextAreaElement>("note").value.trim();
  if (!note) return;
  const nearby = (state.data!.check.defects ?? [])
    .filter((d) => d.comp === state.comp && typeof d.at.frame === "number" && Math.abs((d.at.frame as number) - state.frame) <= 24)
    .map((d) => d.code);
  const payload: any = {
    note,
    comp: state.comp,
    checks: [...new Set(nearby)],
    layers: state.layer ? [state.layer] : [],
  };
  if (state.pin?.range) {
    payload.from = state.pin.range.from;
    payload.to = state.pin.range.to;
  } else {
    payload.frame = state.frame;
  }
  if (state.pin?.box && state.pin.box.w > 0) payload.box = state.pin.box;
  try {
    const created = await api("/api/requests", payload);
    banner(`pinned ${created.id}`);
    closeComposer();
    await load();
  } catch (e) {
    banner(String(e), true);
  }
}

function renderPins(): void {
  const host = el("pins");
  host.innerHTML = "";
  const requests = state.data!.requests.requests.filter((r) => r.comp === state.comp);
  if (!requests.length) {
    host.innerHTML = `<p class="empty">nothing pinned in ${state.comp}. drag a box, or select a layer and press "pin this layer".</p>`;
    return;
  }
  for (const req of requests) {
    const card = document.createElement("div");
    card.className = `pin ${req.status === "applied" ? "done" : req.status === "rejected" ? "rejected" : ""}`;
    const at = req.frame !== null ? timecode(req.frame) : req.range ? `${req.range.from.toFixed(2)}–${req.range.to.toFixed(2)}s` : "comp";
    card.innerHTML = `<div class="head"><b>${req.id}</b>${at}<span class="state">${req.status}${req.proposed ? ` · ${req.proposed} ops` : ""}</span></div><div class="note"></div>`;
    card.querySelector(".note")!.textContent = req.note;
    const row = document.createElement("div");
    row.className = "row";

    const go = document.createElement("button");
    go.className = "quiet";
    go.textContent = "go";
    go.onclick = () => {
      if (req.frame !== null) state.frame = req.frame;
      else if (req.range) state.frame = Math.round(req.range.from * fps());
      state.layer = req.layers?.[0] ?? state.layer;
      render();
    };
    row.appendChild(go);

    if (req.status === "proposed") {
      const compare = document.createElement("button");
      compare.className = state.compare && state.preview === req.id ? "primary" : "";
      compare.textContent = state.compare && state.preview === req.id ? "after (on)" : "before / after";
      compare.onclick = () => {
        state.compare = !(state.compare && state.preview === req.id);
        state.preview = state.compare ? req.id : null;
        render();
      };
      row.appendChild(compare);

      const accept = document.createElement("button");
      accept.className = "primary";
      accept.textContent = "accept";
      accept.onclick = async () => {
        try {
          const out = await api("/api/requests/resolve", { id: req.id, accept: true });
          banner(`accepted ${req.id} at v${out.version}`);
          state.compare = false;
          state.preview = null;
          await load();
        } catch (e) {
          banner(String(e), true);
        }
      };
      row.appendChild(accept);

      const reason = document.createElement("textarea");
      reason.rows = 1;
      reason.placeholder = "why not?";
      const reject = document.createElement("button");
      reject.className = "quiet";
      reject.textContent = "reject";
      reject.onclick = async () => {
        try {
          await api("/api/requests/resolve", { id: req.id, accept: false, reason: reason.value.trim() || "not the fix" });
          banner(`rejected ${req.id}`);
          await load();
        } catch (e) {
          banner(String(e), true);
        }
      };
      card.appendChild(reason);
      row.appendChild(reject);
    }
    card.appendChild(row);
    host.appendChild(card);
  }
}

// ---------------------------------------------------------------- input

function bindMonitor(): void {
  const canvas = el<HTMLCanvasElement>("overlay");
  let drag: { x0: number; y0: number; x1: number; y1: number } | null = null;

  const compPoint = (event: PointerEvent): [number, number] | null => {
    const g = geometry();
    if (!g) return null;
    const k = g.comp[0] / g.rect.width;
    const x = (event.clientX - g.rect.left) * k;
    const y = (event.clientY - g.rect.top) * k;
    if (x < 0 || y < 0 || x > g.comp[0] || y > g.comp[1]) return null;
    return [x, y];
  };

  canvas.addEventListener("pointerdown", (event) => {
    const p = compPoint(event);
    if (!p) return;
    // Capture keeps the drag alive outside the canvas; it is a nicety, not a requirement, so a
    // pointer the browser will not hand over must not stop the drag.
    try {
      canvas.setPointerCapture(event.pointerId);
    } catch {
      /* no capture: the drag still works inside the canvas */
    }
    drag = { x0: p[0], y0: p[1], x1: p[0], y1: p[1] };
  });

  canvas.addEventListener("pointermove", (event) => {
    if (!drag) return;
    const p = compPoint(event);
    if (!p) return;
    drag.x1 = p[0];
    drag.y1 = p[1];
    const w = Math.abs(drag.x1 - drag.x0);
    const h = Math.abs(drag.y1 - drag.y0);
    state.pin = {
      box: { x: Math.min(drag.x0, drag.x1), y: Math.min(drag.y0, drag.y1), w, h },
      frame: state.frame,
      range: null,
    };
    drawOverlay();
  });

  canvas.addEventListener("pointerup", (event) => {
    if (!drag) return;
    const w = Math.abs(drag.x1 - drag.x0);
    const h = Math.abs(drag.y1 - drag.y0);
    const released = drag;
    drag = null;
    if (w < 8 || h < 8) {
      // A click, not a box: select the topmost layer under the pointer.
      const p = compPoint(event);
      state.pin = null;
      if (p) {
        const hit = [...(state.data?.probe.layers ?? [])]
          .reverse()
          .find((l) => {
            const b = l.bbox;
            return b && p[0] >= b[0] && p[1] >= b[1] && p[0] <= b[0] + b[2] && p[1] <= b[1] + b[3];
          });
        if (hit) state.layer = hit.id;
      }
      render();
      return;
    }
    state.pin = {
      box: {
        x: Math.min(released.x0, released.x1),
        y: Math.min(released.y0, released.y1),
        w,
        h,
      },
      frame: state.frame,
      range: null,
    };
    renderStage();
    openComposer({});
  });
}

function bindTimeline(): void {
  const timeline = el("timeline");
  let anchor: number | null = null;

  const frameAt = (event: PointerEvent): number => {
    const rect = timeline.getBoundingClientRect();
    const t = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
    return Math.round(t * (frames() - 1));
  };

  timeline.addEventListener("pointerdown", (event) => {
    const f = frameAt(event);
    anchor = f;
    state.frame = f;
    state.pin = null;
    render();
  });

  timeline.addEventListener("pointermove", (event) => {
    if (anchor === null) return;
    const f = frameAt(event);
    state.frame = f;
    if (Math.abs(f - anchor) > 2) {
      const [a, b] = anchor < f ? [anchor, f] : [f, anchor];
      state.pin = { box: { x: 0, y: 0, w: 0, h: 0 }, frame: a, range: { from: a / fps(), to: b / fps() } };
    }
    render();
  });

  timeline.addEventListener("pointerup", () => {
    if (state.pin?.range) openComposer({});
    anchor = null;
  });
}

function bindChrome(): void {
  el("undo").onclick = async () => {
    try {
      // An explicit empty body makes this a POST; `api` sends a GET when it has none.
      const out = await api("/api/undo", {});
      banner(`undone (v${out.version})`);
      await load();
    } catch (e) {
      banner(String(e), true);
    }
  };
  el("refresh").onclick = () => load().catch((e) => banner(String(e), true));
  el("cancelPin").onclick = () => closeComposer();
  el<HTMLFormElement>("composer").onsubmit = (e) => {
    e.preventDefault();
    submitComposer(e).catch((err) => banner(String(err), true));
  };
  document.querySelectorAll<HTMLButtonElement>("[data-step]").forEach((btn) => {
    btn.onclick = () => {
      const step = Number(btn.dataset.step);
      state.frame = Math.min(frames() - 1, Math.max(0, state.frame + step));
      render();
    };
  });
  el<HTMLInputElement>("scrub").oninput = (e) => {
    state.frame = Number((e.target as HTMLInputElement).value);
    render();
  };
  window.addEventListener("keydown", (e) => {
    if ((e.target as HTMLElement)?.tagName === "TEXTAREA" || (e.target as HTMLElement)?.tagName === "INPUT") return;
    if (e.key === "ArrowLeft") {
      state.frame = Math.max(0, state.frame - (e.shiftKey ? 10 : 1));
      render();
    } else if (e.key === "ArrowRight") {
      state.frame = Math.min(frames() - 1, state.frame + (e.shiftKey ? 10 : 1));
      render();
    }
  });
  window.addEventListener("resize", () => drawOverlay());
}

bindMonitor();
bindTimeline();
bindChrome();
load().catch((e) => banner(String(e), true));
