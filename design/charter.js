// Drives the mock: notefield drawing, playback, note entry, selection, snap, zoom, layers and
// the fit preview. Notes, audio and fit are synthetic demo material, not the real song.
(() => {
  const BPM = 135, SPB = 60 / BPM;
  const FIRST = 56, LAST = 74, SONG_BARS = 96, START_BAR = 64;
  const OFFSET_S = 113.801 - (START_BAR - 1) * 4 * SPB; // bar 64 reads 01:53.801
  const SNAPS = [4, 8, 12, 16, 24, 32, 48, 64, 96, 192]; // notes per bar
  const LAYERS = [
    { name: "Layer 1", colour: "#db565d" },
    { name: "Layer 2", colour: "#d5823b", ghosted: true },
    { name: "Layer 0", colour: "#1cb5ec", locked: true },
  ];
  // a beat is a tenth of the notefield height at 100%, so every screen shows about two and a half bars
  const basePpb = () => Math.max(40, Math.min(160, viewport.clientHeight / 10));
  let zoomF = 1;

  const $ = (id) => document.getElementById(id);
  // the cursor readout may exist in several live variants at once
  const cp = (k, html) => document.querySelectorAll(`#cp-${k}, [data-cp="${k}"]`).forEach((e) => { e.innerHTML = html; });
  // live variants may hold several notefields; everything draws into the visible one
  const win = $("window");
  let F, track, viewport, heads;
  const visibleField = () => [...document.querySelectorAll(".field")].find((f) => f.getClientRects().length) || document.querySelector(".field");
  function bindField() {
    F = visibleField();
    track = F.querySelector(".track"); viewport = F.querySelector(".viewport");
    heads = F.querySelectorAll(".col-heads .h");
  }
  bindField();
  // column widths come from the CSS tokens; the heads are rebuilt per view
  const probe = document.createElement("div");
  probe.style.cssText = "position:absolute;visibility:hidden;height:0;pointer-events:none";
  win.appendChild(probe);
  const measure = (v) => { probe.style.width = `var(${v})`; return probe.getBoundingClientRect().width; };

  let ppb = 62, snapI = 3, activeLayer = 0, fit = "pending";
  let beatPos = (START_BAR - FIRST) * 4;               // beats since FIRST
  const step = () => 4 / SNAPS[snapI];
  // timing: anchors pin a beat (since FIRST) to a moment t, measured in beats of the base tempo.
  // The grid between anchors stretches; the audio, drawn in t, never moves.
  const bar = (n, d = 0) => (n - FIRST) * 4 + d;
  const anchors = [60, 64, 65, 66, 68, 72].map((n) => ({ beat: bar(n), t: bar(n) }));
  let preview = [{ beat: bar(65), t: bar(65) + .07 }, { beat: bar(66), t: bar(66) - .06 }];
  function lerp(pts, x, from, to) {
    const i = pts.findIndex((p) => p[from] > x);
    const a = pts[i < 0 ? pts.length - 1 : Math.max(0, i - 1)], b = pts[i < 0 ? pts.length - 1 : Math.max(1, i)];
    if (i <= 0 || a === b) { const e = i === 0 ? pts[0] : pts.at(-1); return e[to] + (x - e[from]); }
    return a[to] + (x - a[from]) * (b[to] - a[to]) / (b[from] - a[from]);
  }
  const warp = (beat) => lerp(anchors, beat, "beat", "t");
  const unwarp = (t) => lerp(anchors, t, "t", "beat");
  const tempoAfter = (i) => i < anchors.length - 1 ? BPM * (anchors[i + 1].beat - anchors[i].beat) / (anchors[i + 1].t - anchors[i].t) : BPM;
  const tempoAt = (beat) => { let i = 0; while (i < anchors.length - 1 && anchors[i + 1].beat <= beat) i++; return beat < anchors[0].beat ? BPM : tempoAfter(i); };
  const ms = (dt) => `${dt >= 0 ? "+" : "−"}${Math.abs(Math.round(dt * SPB * 1000))} ms`;
  const yOf = (beats) => warp(beats) * ppb;
  const yT = (t) => t * ppb;

  // deterministic demo pattern; positions are beats since FIRST
  let seed = 7;
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  let nextId = 0;
  let notes = [];
  const add = (n) => notes.push({ id: nextId++, ...n });
  for (let bar = FIRST; bar < LAST; bar++) {
    const drop = bar >= 64;
    for (let s = 0; s < 16; s += drop ? 2 : 4) {
      if (!drop && rnd() < .35) continue;
      const at = (bar - FIRST) * 4 + s / 4;
      const pair = drop && s % 4 === 0 && rnd() < .55;
      const layer = bar < 62 ? 2 : (bar % 4 === 1 ? 1 : 0);
      add({ at, lane: pair ? 1 : Math.floor(rnd() * 3), layer });
      if (pair) add({ at, lane: 2, layer });
    }
  }
  add({ at: (63 - FIRST) * 4 + 2, lane: 2, layer: 0, hold: 1.5 });
  add({ at: (67 - FIRST) * 4 + 3.5, lane: 0, layer: 0, mine: true });
  const selected = new Set(notes.filter((n) => !n.mine && n.at >= 32 && n.at < 40 && n.lane > 0 && n.layer === 0).map((n) => n.id));
  let flashId = null;

  const el = (cls, style, text) => {
    const e = document.createElement("div");
    e.className = cls; Object.assign(e.style, style); if (text) e.textContent = text;
    track.appendChild(e); return e;
  };

  // synthetic audio: the mix, or one envelope per separated stem
  const ENV = {
    mix: (beats, frac, loud) => loud * (.28 + .62 * Math.exp(-frac * 7) + Math.exp(-((beats * 2) % 1) * 14) * .35),
    drums: (beats, frac, loud) => loud * (.08 + .9 * Math.exp(-frac * 10) + Math.exp(-((beats * 2) % 1) * 18) * .5),
    bass: (beats, frac, loud) => loud * (.35 + .45 * Math.exp(-frac * 2.5)),
    vocals: (beats, frac, loud, bar) => (bar >= 64 ? .25 + .65 * Math.sin((beats % 8) / 8 * Math.PI) ** 2 : .08),
    other: (beats) => .3 + .18 * Math.sin(beats * .4),
  };
  const audioCache = new Map();
  function audio(kind, A, H) {
    const key = `${kind}:${A}x${H}`;
    if (audioCache.has(key)) return audioCache.get(key);
    const cv = document.createElement("canvas");
    cv.className = "audio-bg"; cv.width = A; cv.height = H;
    const g = cv.getContext("2d");
    g.fillStyle = "#141518"; g.fillRect(0, 0, A, H);
    for (let y = 0; y < H; y += 2) {
      const beats = y / ppb, frac = beats % 1, bar = FIRST + beats / 4;
      const loud = bar >= 64 ? 1 : bar >= 62 ? .6 : .38;
      const amp = Math.min(1, ENV[kind](beats, frac, loud, bar) + (Math.sin(y * 1.7) * .5 + .5) * .08);
      const shade = Math.round(amp * 14);
      g.fillStyle = `rgb(${20 + shade},${21 + shade},${24 + shade})`; g.fillRect(0, y, A, 2);
      const w = amp * (A - 14);
      g.fillStyle = `rgba(200,204,212,${.22 + amp * .4})`;
      g.fillRect((A - w) / 2, y, w, 1.4);
    }
    audioCache.set(key, cv); return cv;
  }

  // draft views: stems replace the audio strip; compare puts a reference chart beside the edited one
  const STEMS = [
    { k: "drums", name: "Drums", muted: false }, { k: "bass", name: "Bass", muted: false },
    { k: "vocals", name: "Vocals", muted: false }, { k: "other", name: "Other", muted: false },
  ];
  let stems = "none", stemPct = 0, stemsShown = false, compare = false, refNotes = null;
  let focusStem = "drums"; try { focusStem = localStorage.getItem("charter.stem") || "drums"; } catch {}
  const refSel = new Set();
  const STRIP = 30, MIN_REF = 36, MIN_LANE = 56, MINIMAP = 56, GUTTER = 24;

  // the edited lanes are budgeted last: the plate goes first, then stem strips and reference lanes narrow
  function layout() {
    const R = measure("--ruler-w"), A = measure("--audio-w");
    let L = measure("--lane-w");
    const showStems = stems === "ready" && stemsShown;
    const audioW = showStems ? A + (STEMS.length - 1) * STRIP : A;
    const plateW = measure("--plate-w");
    const fieldW = F.clientWidth;
    let refW = compare ? Math.round(L * .6) : 0;
    const need = () => R + audioW + 3 * refW + 3 * L + MINIMAP + 2 * GUTTER;
    let tight = false;
    if (need() + plateW > fieldW && plateW > 0) tight = true;
    if (need() > fieldW && compare) refW = Math.max(MIN_REF, Math.floor((fieldW - (need() - 3 * refW)) / 3));
    if (need() > fieldW) L = Math.max(MIN_LANE, Math.floor((fieldW - (need() - 3 * L)) / 3));
    const hidePlate = tight || need() + plateW > fieldW;
    F.classList.toggle("tight", hidePlate);
    if (hidePlate) F.style.setProperty("--plate-w", "0px"); else F.style.removeProperty("--plate-w");
    const cols = [{ k: "ruler", w: R, h: "Bar" }];
    if (showStems) STEMS.forEach((st) => cols.push({ k: "stem", w: st.k === focusStem ? A : STRIP, st }));
    else cols.push({ k: "audio", w: A });
    if (compare) for (let i = 0; i < 3; i++) cols.push({ k: "ref", w: refW, lane: i });
    for (let i = 0; i < 3; i++) cols.push({ k: "lane", w: L, lane: i });
    let x = 0; for (const c of cols) { c.x = x; x += c.w; }
    return { cols, total: x, L, overflow: need() > fieldW };
  }
  function headHTML(c) {
    if (c.k === "audio" && stems === "running")
      return `<span class="h audio-h running" style="--p:${stemPct}%">Separating ${stemPct}%</span>`;
    if (c.k === "audio") return `<span class="h audio-h">Audio</span>`;
    if (c.k === "stem" && c.st.k !== focusStem)
      return `<button class="h stem-h strip${c.st.muted ? " muted" : ""}" data-stem-focus="${c.st.k}" title="Focus ${c.st.name}${c.st.muted ? " (muted)" : ""}"><span>${c.st.name}</span></button>`;
    if (c.k === "stem")
      return `<span class="h stem-h focus${c.st.muted ? " muted" : ""}">${c.st.name}<button class="mute" data-stem-mute="${c.st.k}" aria-pressed="${c.st.muted}" aria-label="${c.st.muted ? "Unmute" : "Mute"} ${c.st.name}"><i class="ph ${c.st.muted ? "ph-speaker-simple-slash" : "ph-speaker-simple-high"}"></i></button></span>`;
    if (c.k === "ref") return `<span class="h ref-h"><kbd>${c.lane + 1}</kbd></span>`;
    if (c.k === "lane") return `<span class="h lane-h"><kbd>${c.lane + 1}</kbd></span>`;
    return `<span class="h"${c.title ? ` title="${c.title}"` : ""}>${c.h}</span>`;
  }

  function draw() {
    track.textContent = "";
    const { cols, total, L } = layout();
    const lane = cols.filter((c) => c.k === "lane"), ref = cols.filter((c) => c.k === "ref");
    const lanesX = lane[0].x, gridX = (ref[0] || lane[0]).x;
    const H = Math.max(yOf((LAST - FIRST) * 4), yT((LAST - FIRST) * 4));
    track.style.height = H + "px";
    viewport.style.width = total + "px";
    const hd = F.querySelector(".col-heads");
    hd.style.gridTemplateColumns = cols.map((c) => c.w + "px").join(" ");
    // 4: each lane group says what it is, right above its lanes
    const group = (k, text, cls) => {
      const g = cols.findIndex((c) => c.k === k);
      return g < 0 ? "" : `<span class="grp ${cls}" style="grid-column:${g + 1} / span 3">${text}</span>`;
    };
    hd.classList.toggle("grouped", compare);
    const refLabel = cols.find((c) => c.k === "ref")?.w * 3 < 170 ? "Extreme" : "Extreme · reference";
    hd.innerHTML = (compare ? group("ref", refLabel, "ref") + group("lane", "Hard · editing", "edit") : "") + cols.map(headHTML).join("");
    heads = hd.querySelectorAll(".h");
    F.style.setProperty("--heads-h", hd.offsetHeight + "px");

    for (const c of cols) {
      if (c.k !== "audio" && c.k !== "stem") continue;
      const cv = audio(c.k === "stem" ? c.st.k : "mix", c.w, H);
      cv.classList.toggle("muted", !!c.st?.muted);
      cv.classList.toggle("pending", c.k === "audio" && stems === "running");
      Object.assign(cv.style, { left: c.x + "px", width: c.w + "px", height: H + "px" });
      track.appendChild(cv);
      if (c.k === "stem") el("stem-sep", { left: c.x + "px" });
    }

    for (const c of [...ref, ...lane]) el(c.k === "ref" ? "lane-bg ref" : "lane-bg", { left: c.x + "px", width: c.w + "px" });
    el("lane-bg", { left: total + "px", width: "0px" });
    if (ref.length) el("ref-split", { left: lanesX + "px" });
    const editRule = document.createElement("div"); editRule.className = "edit-rule";
    Object.assign(editRule.style, { left: lanesX + "px", width: lane.length * L + "px" });
    viewport.querySelector(".edit-rule")?.remove(); viewport.appendChild(editRule);

    const st = step(), drawSnap = st * ppb >= 5;
    for (let b = 0; b < (LAST - FIRST) * 4; b++) {
      const y = yOf(b);
      if (b % 4 === 0) {
        el("gl measure", { top: y + "px" });
        el("bar-no", { top: y + "px" }, String(FIRST + b / 4).padStart(3, "0"));
        if (compare) {
          const inBar = (list) => list.filter((n) => n.at >= b && n.at < b + 4 && !n.mine).length;
          // counts take the colours of their group heads: Extreme dim, Hard bright
          const bc = el("bar-count", { top: y + "px" });
          bc.innerHTML = `<span class="e">E${inBar(refNotes)}</span><span class="h">H${inBar(notes)}</span>`;
          bc.title = "Notes in this bar: Extreme, Hard";
        }
      } else {
        el("gl beat", { top: y + "px" }); el("rt beat", { top: y + "px" });
      }
      if (drawSnap) for (let s = st; s < 1 - 1e-9; s += st) {
        el("gl snap", { top: yOf(b + s) + "px", left: gridX + "px" }); el("rt", { top: yOf(b + s) + "px" });
      }
    }
    el("ruler-rail", {});

    // timing lives on the axis: marks span the ruler and the audio they pin, labels sit at the audio's edge
    const audioCols = cols.filter((c) => c.k === "audio" || c.k === "stem");
    // marks start at the ruler's tick rail so bar numbers stay clear
    const railX = cols[0].w - 12;
    const span = { left: railX + "px", width: audioCols.at(-1).x + audioCols.at(-1).w - railX + "px" }, lab = { left: audioCols[0].x + 6 + "px" };
    // solid sodium pairs are anchors, labelled with the tempo after them; dashed pairs are the fit preview
    anchors.forEach((a, i) => {
      const pending = preview.some((p) => p.beat === a.beat);
      const e = el(pending ? "tm ghost" : "tm", { top: yT(a.t) + "px", ...span });
      if (!pending) { e.dataset.kind = "a"; e.dataset.i = i; }
      el("tm-label", { top: yT(a.t) + "px", ...lab }, pending ? "" : tempoAfter(i).toFixed(3));
    });
    preview.forEach((p, i) => {
      const a = anchors.find((x) => x.beat === p.beat);
      const e = el("tm preview", { top: yT(p.t) + "px", ...span }); e.dataset.kind = "p"; e.dataset.i = i;
      el("tm-label preview", { top: yT(p.t) + "px", ...lab }, `fit ${ms(p.t - a.t)}`);
    });
    el("sec-mark", { top: yOf(bar(64)) + "px", ...span }); el("sec-label", { top: yOf(bar(64)) + "px", ...lab }, "Drop");
    el("bm-mark", { top: yOf(bar(65, 2)) + "px", ...span }); el("bm-label", { top: yOf(bar(65, 2)) + "px", ...lab }, "check hold ends");

    if (compare) for (const n of refNotes) {
      const c = ref[n.lane], inset = Math.max(6, c.w * .14), x = c.x + inset, w = c.w - 2 * inset, y = yOf(n.at);
      if (n.hold) el("nt hold-body ref", { left: x + w / 2 - 4 + "px", width: "8px", top: y + "px", height: yOf(n.at + n.hold) - y + "px" });
      const copied = notes.some((m) => m.lane === n.lane && Math.abs(m.at - n.at) < 1e-6);
      const e = el(`nt ref${n.mine ? " mine" : ""}${copied ? " copied" : ""}${refSel.has(n.id) ? " sel" : ""}`, { left: x + "px", width: w + "px", top: y + "px" });
      e.dataset.ref = n.id; e.title = copied ? "Already in Hard" : "Select, then Ctrl+C / Ctrl+V into Hard";
    }

    let top = Infinity, bot = -Infinity, lo = 3, hi = -1;
    const justPasted = pasted;
    for (const n of notes) {
      const inset = Math.max(10, L * .14), x = lanesX + n.lane * L + inset, w = L - 2 * inset, y = yOf(n.at);
      if (n.hold) el("nt hold-body", { left: x + w / 2 - 6 + "px", width: "12px", top: y + "px", height: yOf(n.at + n.hold) - y + "px" });
      const cls = ["nt"];
      if (n.mine) cls.push("mine"); else if (LAYERS[n.layer].ghosted) cls.push("ghosted");
      if (selected.has(n.id)) { cls.push("sel"); top = Math.min(top, y); bot = Math.max(bot, y); lo = Math.min(lo, n.lane); hi = Math.max(hi, n.lane); }
      if (n.id === flashId) cls.push("refused");
      if (justPasted.has(n.id)) cls.push("pasted");
      const e = el(cls.join(" "), { left: x + "px", width: w + "px", top: y + "px", "--layer": LAYERS[n.layer].colour });
      e.dataset.id = n.id;
    }
    if (selected.size > 1) el("marquee", { left: lanesX + lo * L + 6 + "px", width: (hi - lo + 1) * L - 12 + "px", top: top - 14 + "px", height: bot - top + 28 + "px" });
  }

  let pasted = new Set();
  let mini;
  function drawMini() {
    const c = F.querySelector(".minimap canvas"), r = c.getBoundingClientRect(), d = devicePixelRatio;
    c.width = r.width * d; c.height = r.height * d;
    const g = c.getContext("2d"), W = c.width, H = c.height, k = H / SONG_BARS;
    const lw = (W - 16 * d) / 3, x0 = 8 * d;
    let s2 = 31; const r2 = () => (s2 = (s2 * 16807) % 2147483647) / 2147483647;
    g.fillStyle = "rgba(163,166,173,.6)";
    for (let b = 4; b < 92; b++) {
      const dense = (b >= 64 && b < 80) || (b >= 24 && b < 40) ? .9 : .45;
      for (let s = 0; s < 8; s++) for (let l = 0; l < 3; l++) if (r2() < dense * .45) g.fillRect(x0 + l * lw + 2, (b + s / 8) * k, lw - 4, Math.max(1, d));
    }
    g.fillStyle = "#5fdc8f";
    [24, 49, 64, 80].forEach((b) => g.fillRect(0, b * k, W, d));
    mini = true;
  }
  function miniView(barNo) {
    const m = F.querySelector(".minimap");
    let v = m.querySelector(".mv");
    if (!v) { v = document.createElement("div"); v.className = "mv"; m.appendChild(v); }
    const vb = viewport.clientHeight / (4 * ppb), cv = m.querySelector("canvas"), h = cv.clientHeight;
    Object.assign(v.style, { position: "absolute", left: "3px", right: "3px", pointerEvents: "none",
      top: cv.offsetTop + (barNo - vb * .34) / SONG_BARS * h + "px", height: vb / SONG_BARS * h + "px", border: "1.5px solid #f2606f", borderRadius: "3px" });
  }

  const laneList = (ls) => ls.length === 1 ? `lane ${ls[0]}` : `lanes ${ls.slice(0, -1).join(", ")} and ${ls.at(-1)}`;
  function readouts() {
    const nowY = viewport.clientHeight * .34;
    track.style.transform = `translateY(${nowY - yOf(beatPos)}px)`;
    const abs = (FIRST - 1) * 4 + beatPos, barNo = Math.floor(abs / 4) + 1, inBar = abs - (barNo - 1) * 4;
    const b = Math.floor(inBar + 1e-9), tick = Math.round((inBar - b) * 48) % 48;
    $("pos").innerHTML = `${String(barNo).padStart(3, "0")}<i>:</i>${b + 1}<i>:</i>${String(tick).padStart(2, "0")}`;
    const t = OFFSET_S + ((FIRST - 1) * 4 + warp(beatPos)) * SPB, mn = Math.floor(t / 60);
    const bpm = tempoAt(beatPos).toFixed(3);
    $("bpm").textContent = bpm; cp("tempo", `<span class="mk sodium" aria-hidden="true"></span>${bpm} · song`);
    const ts = `${String(mn).padStart(2, "0")}:${(t - mn * 60).toFixed(3).padStart(6, "0")}`;
    $("clock").textContent = ts; cp("time", ts); cp("bar", `${barNo}.${b + 1}`);
    const here = notes.filter((n) => Math.abs(n.at - beatPos) < 1e-6).map((n) => n.lane + 1).sort();
    cp("notes", here.length ? `Tap, ${laneList(here)}` : "None");
    if (mini) miniView(barNo);
  }
  function selection() {
    const n = selected.size + refSel.size;
    $("st-sel").textContent = `${n} selected`;
    cp("sel", n ? `${n} note${n > 1 ? "s" : ""}` : "Nothing selected");
  }
  function say(msg, kind) {
    const st = $("refusal");
    st.className = "st" + (kind === "refused" ? " refused" : "");
    const mk = kind === "refused" ? "red" : kind === "timing" ? "sodium" : "cyan";
    st.innerHTML = `<span class="mk ${mk}" aria-hidden="true"></span>`;
    st.append(msg);
  }
  const all = () => { draw(); readouts(); selection(); };

  // playback
  let playing = false, last = 0;
  function frame(t) {
    if (!playing) return;
    beatPos = unwarp(warp(beatPos) + ((t - last) / 1000) * speed / SPB); last = t;
    if (beatPos > (LAST - FIRST - 2) * 4) beatPos = (60 - FIRST) * 4;
    readouts(); requestAnimationFrame(frame);
  }
  function setPlaying(on) {
    playing = on;
    win.classList.toggle("playing", on);
    const p = $("play");
    p.setAttribute("aria-pressed", String(on)); p.setAttribute("aria-label", on ? "Pause" : "Play");
    p.querySelector("i").className = on ? "ph ph-pause" : "ph ph-play";
    document.querySelector("#st-play b").textContent = on ? "Playing" : "Paused";
    if (on) { last = performance.now(); requestAnimationFrame(frame); }
    else beatPos = Math.round(beatPos / step()) * step(), readouts();
  }
  $("play").addEventListener("click", () => setPlaying(!playing));

  // note entry: lane keys toggle a tap at the cursor; the cursor moves on once a chord is released
  const held = new Set(); let placed = false;
  function toggleNote(lane) {
    const at = playing ? Math.round(beatPos / step()) * step() : beatPos;
    const hit = notes.findIndex((n) => n.lane === lane && Math.abs(n.at - at) < 1e-6);
    if (hit >= 0) {
      const n = notes[hit];
      if (LAYERS[n.layer].locked) { flashId = n.id; say(`${LAYERS[n.layer].name} is locked; the note in lane ${lane + 1} stays.`, "refused"); return draw(); }
      selected.delete(n.id); notes.splice(hit, 1); say(`Removed the tap in lane ${lane + 1}.`);
    } else {
      if (LAYERS[activeLayer].locked) { say(`${LAYERS[activeLayer].name} is locked; choose another layer to place notes.`, "refused"); flashLayer(); return; }
      add({ at, lane, layer: activeLayer }); say(`Placed a tap in lane ${lane + 1} on ${LAYERS[activeLayer].name}.`);
    }
    placed = true; flashId = null; all();
  }
  function flashLayer() {
    const row = document.querySelector(`.layer[data-layer="${activeLayer}"]`);
    row.classList.remove("flash"); void row.offsetWidth; row.classList.add("flash");
  }
  function moveBy(beats) {
    beatPos = Math.min((LAST - FIRST) * 4 - 1, Math.max(0, Math.round((beatPos + beats) / step()) * step()));
    readouts();
  }
  function setSnap(i) {
    snapI = Math.max(0, Math.min(SNAPS.length - 1, i));
    $("snap").textContent = `1/${SNAPS[snapI]}`;
    draw();
  }
  function setZoom(f) {
    zoomF = Math.max(.4, Math.min(3, zoomF * f)); ppb = basePpb() * zoomF;
    audioCache.clear(); $("zoom").textContent = `${Math.round(zoomF * 100)}%`;
    all(); drawMini();
  }
  // playback speed in 5% steps, 25% to 200%; time-stretched, so pitch stays put
  let speed = 1;
  const setSpeed = (v) => { speed = Math.round(Math.max(.25, Math.min(2, v)) * 20) / 20; $("speed").textContent = `${Math.round(speed * 100)}%`; };
  $("speed-down").addEventListener("click", () => setSpeed(speed - .05));
  $("speed-up").addEventListener("click", () => setSpeed(speed + .05));
  $("zoom-out").addEventListener("click", () => setZoom(1 / 1.15));
  $("zoom-in").addEventListener("click", () => setZoom(1.15));
  $("snap-down").addEventListener("click", () => setSnap(snapI - 1));
  $("snap-up").addEventListener("click", () => setSnap(snapI + 1));

  // a focused control keeps its own keys (Space/Enter activate it, typing goes to fields); chart keys
  // act only when focus is on the page or the notefield. Mouse clicks don't move focus onto buttons,
  // so clicking a transport button never steals the lane keys.
  const OWNS_KEYS = "input, textarea, select, button, [role=option], .layer[tabindex], [contenteditable]";
  document.addEventListener("mousedown", (e) => { if (e.target.closest?.("button, .layer[tabindex], .chart")) e.preventDefault(); });
  addEventListener("keydown", (e) => {
    if (e.target.closest?.("input, textarea, select")) return;
    if (e.target.closest?.(OWNS_KEYS) && !e.ctrlKey && !e.altKey && e.key !== "Escape") return;
    const lane = ["1", "2", "3"].indexOf(e.key);
    if (lane >= 0 && e.altKey) { e.preventDefault(); return pickLayer(document.querySelector(`.layer[data-layer="${lane}"]`)); }
    if (e.key === "\\") { e.preventDefault(); return togglePanel(); }
    if (lane >= 0 && !e.ctrlKey && !e.altKey) {
      if (!e.repeat && !held.has(lane)) { held.add(lane); toggleNote(lane); }
      return;
    }
    if (e.ctrlKey && (e.key === "=" || e.key === "+")) { e.preventDefault(); return setZoom(1.15); }
    if (e.ctrlKey && (e.key === "c" || e.key === "x")) { e.preventDefault(); return copySel(e.key === "x"); }
    if (e.ctrlKey && e.key === "v") { e.preventDefault(); return paste(); }
    if (e.ctrlKey && e.key === "-") { e.preventDefault(); return setZoom(1 / 1.15); }
    switch (e.key) {
      case " ": e.preventDefault(); return setPlaying(!playing);
      case "ArrowDown": e.preventDefault(); if (!playing) moveBy(step()); return;
      case "ArrowUp": e.preventDefault(); if (!playing) moveBy(-step()); return;
      case "PageDown": e.preventDefault(); if (!playing) moveBy(4); return;
      case "PageUp": e.preventDefault(); if (!playing) moveBy(-4); return;
      case "ArrowLeft": e.preventDefault(); return setSnap(snapI - 1);
      case "ArrowRight": e.preventDefault(); return setSnap(snapI + 1);
      case "Escape": selected.clear(); refSel.clear(); draw(); return selection();
      case "Delete": case "Backspace": {
        const n = selected.size; if (!n) return;
        for (let i = notes.length - 1; i >= 0; i--) if (selected.has(notes[i].id)) notes.splice(i, 1);
        selected.clear(); say(`Deleted ${n} note${n > 1 ? "s" : ""}.`); return all();
      }
    }
  });
  addEventListener("keyup", (e) => {
    const lane = ["1", "2", "3"].indexOf(e.key);
    if (lane < 0) return;
    held.delete(lane);
    if (!held.size && placed && !playing) { placed = false; moveBy(step()); }
  });

  document.addEventListener("wheel", (e) => {
    if (!e.target.closest?.(".viewport")) return;
    e.preventDefault();
    if (e.ctrlKey) return setZoom(e.deltaY < 0 ? 1.15 : 1 / 1.15);
    if (!playing) moveBy(Math.sign(e.deltaY) * (e.shiftKey ? 4 : step()));
  }, { passive: false });

  document.addEventListener("click", (e) => {
    if (!e.target.closest?.(".track") || e.target.closest(".tm, .nt[data-ref]")) return;
    const t = e.target.closest(".nt[data-id]");
    if (!t) { if (!e.shiftKey) { selected.clear(); draw(); selection(); } return; }
    const id = Number(t.dataset.id);
    refSel.clear();
    if (e.shiftKey) selected.has(id) ? selected.delete(id) : selected.add(id);
    else { selected.clear(); selected.add(id); }
    draw(); selection();
  });

  document.addEventListener("click", (e) => {
    const mm = e.target.closest?.(".minimap"); if (!mm) return;
    const r = mm.querySelector("canvas").getBoundingClientRect();
    const barNo = (e.clientY - r.top) / r.height * SONG_BARS;
    const clamped = Math.max(FIRST, Math.min(LAST - 2, barNo));
    if (clamped !== barNo) say(`The demo only holds bars ${FIRST} to ${LAST - 1}.`);
    beatPos = 0; moveBy((clamped - FIRST) * 4);
  });

  // layers: click a row to make it active
  const pickLayer = (row) => {
      activeLayer = Number(row.dataset.layer);
      document.querySelectorAll(".layer[data-layer]").forEach((r) => r.classList.toggle("active", r.dataset.layer === row.dataset.layer));
      const L = LAYERS[activeLayer], sw = `<span class="swatch sm" style="--c:${L.colour}" aria-hidden="true"></span>`;
      $("st-layer").innerHTML = sw + L.name;
      cp("layer", `${sw}${L.name}, active${L.locked ? ", locked" : ""}`);
  };
  document.addEventListener("click", (e) => {
    const row = e.target.closest?.(".layer[data-layer]");
    if (row && !e.target.closest(".ic")) pickLayer(row);
  });
  document.addEventListener("keydown", (e) => {
    const row = e.target.closest?.(".layer[data-layer]");
    if (row && e.key === "Enter") pickLayer(row);
  });

  document.querySelectorAll(".toggle:not([data-act])").forEach((b) => b.addEventListener("click", () => {
    const on = !b.classList.contains("on");
    b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on));
  }));
  document.querySelector(".tool.rec").addEventListener("click", (e) => {
    const b = e.currentTarget, on = b.getAttribute("aria-pressed") !== "true";
    b.setAttribute("aria-pressed", String(on));
  });

  document.querySelectorAll(".sec h2 > button").forEach((b) => b.addEventListener("click", () => {
    const sec = b.closest(".sec"), open = !sec.classList.contains("open");
    sec.classList.toggle("open", open); b.setAttribute("aria-expanded", String(open));
    sec.querySelector(".plate").hidden = !open;
  }));

  let autoFolded = false;
  function togglePanel(open = $("panel").hidden, remember = true) {
    $("panel").hidden = !open;
    win.classList.toggle("panel-closed", !open);
    if (remember) { autoFolded = false; try { localStorage.setItem("charter.panel", open ? "open" : "closed"); } catch {} }
    $("panel-toggle").setAttribute("aria-expanded", String(open));
    $("panel-toggle").setAttribute("aria-pressed", String(open));
  }
  $("panel-toggle").addEventListener("click", () => togglePanel());
  document.addEventListener("click", (e) => { if (e.target.closest?.("[data-act=panel-close]")) togglePanel(false); });
  let stored = null; try { stored = localStorage.getItem("charter.panel"); } catch {}
  if (location.hash.includes("panel-closed") || stored === "closed") togglePanel(false);
  let storedW = null; try { storedW = localStorage.getItem("charter.laneW"); } catch {}
  if (storedW) queueMicrotask(() => setLaneW(Number(storedW)));
  // the lanes resize when the panel opens or closes
  new ResizeObserver(() => redraw()).observe(document.querySelector(".body"));

  // lane width: automatic until the author sets it, then remembered
  function setLaneW(px) {
    if (px == null) win.style.removeProperty("--lane-w");
    else win.style.setProperty("--lane-w", Math.round(Math.max(40, Math.min(320, px))) + "px");
    try { px == null ? localStorage.removeItem("charter.laneW") : localStorage.setItem("charter.laneW", String(px)); } catch {}
    redraw();
    $("lw").textContent = px == null ? "auto" : `${Math.round(measure("--lane-w"))}px`;
  }
  $("lw-down").addEventListener("click", () => setLaneW(measure("--lane-w") - 8));
  $("lw-up").addEventListener("click", () => setLaneW(measure("--lane-w") + 8));
  $("lw").addEventListener("dblclick", () => setLaneW(null));
  let drag = null;
  document.addEventListener("pointerdown", (e) => {
    const h = e.target.closest?.(".lane-h"); if (!h) return;
    const r = h.getBoundingClientRect(); if (e.clientX < r.right - 8) return;
    if (e.detail === 2) return setLaneW(null);
    drag = { x: e.clientX, w: r.width }; e.preventDefault();
  });
  addEventListener("pointermove", (e) => { if (drag) setLaneW(drag.w + (e.clientX - drag.x)); });
  addEventListener("pointerup", () => { drag = null; });

  // drag any anchor, or a previewed one, along the audio; neighbours stop it
  let adrag = null;
  document.addEventListener("pointerdown", (e) => {
    const m = e.target.closest?.(".tm[data-kind]"); if (!m) return;
    const list = m.dataset.kind === "a" ? anchors : preview, item = list[Number(m.dataset.i)];
    const idx = anchors.findIndex((a) => a.beat === item.beat);
    adrag = { item, t0: item.t, y0: e.clientY, lo: (anchors[idx - 1]?.t ?? -Infinity) + .1, hi: (anchors[idx + 1]?.t ?? Infinity) - .1, refused: false };
    e.preventDefault();
  });
  addEventListener("pointermove", (e) => {
    if (!adrag) return;
    const want = adrag.t0 + (e.clientY - adrag.y0) / ppb;
    adrag.item.t = Math.max(adrag.lo, Math.min(adrag.hi, want));
    if (adrag.item.t !== want && !adrag.refused) { adrag.refused = true; say("An anchor can't pass its neighbour; it stops there.", "refused"); }
    draw(); readouts();
  });
  addEventListener("pointerup", () => {
    if (!adrag) return;
    const { item, t0, refused } = adrag; adrag = null;
    if (item.t !== t0) say(`Anchor at bar ${FIRST + item.beat / 4} moved ${ms(item.t - t0)}${refused ? "; it stopped at its neighbour" : ""}.`, refused ? "refused" : "timing");
  });

  // 2: one clipboard for both charts; paste lands at the cursor on the active layer, never on the reference
  let clip = [];
  function copySel(cut) {
    const fromRef = refSel.size > 0;
    const src = fromRef ? refNotes.filter((n) => refSel.has(n.id)) : notes.filter((n) => selected.has(n.id));
    if (!src.length) return say("Select notes first: click one, Shift+click to add.");
    const t0 = Math.min(...src.map((n) => n.at));
    clip = src.map((n) => ({ dt: n.at - t0, lane: n.lane, hold: n.hold, mine: n.mine }));
    if (cut && !fromRef) { for (let i = notes.length - 1; i >= 0; i--) if (selected.has(notes[i].id)) notes.splice(i, 1); selected.clear(); }
    say(`${cut && !fromRef ? "Cut" : "Copied"} ${src.length} note${src.length > 1 ? "s" : ""}${fromRef ? " from Extreme" : ""}. Ctrl+V pastes at the cursor.`);
    all();
  }
  function paste() {
    if (!clip.length) return say("Nothing copied yet.");
    if (LAYERS[activeLayer].locked) return say(`${LAYERS[activeLayer].name} is locked; choose another layer to paste into.`, "refused");
    pasted = new Set(); let skipped = 0;
    for (const c of clip) {
      const at = beatPos + c.dt;
      if (notes.some((m) => m.lane === c.lane && Math.abs(m.at - at) < 1e-6)) { skipped++; continue; }
      add({ at, lane: c.lane, layer: activeLayer, hold: c.hold, mine: c.mine }); pasted.add(nextId - 1);
    }
    say(`Pasted ${pasted.size} into ${compare ? "Hard" : "the chart"}${skipped ? `; ${skipped} already there` : ""}.`);
    all();
    setTimeout(() => { pasted = new Set(); draw(); }, 1200);
  }

  // Hard starts as Extreme's on-beat notes, one per chord: the usual first pass at a lower difficulty
  const extreme = notes;
  const hard = [];
  for (const n of extreme) if (!n.mine && n.at % 1 === 0 && !hard.some((m) => m.at === n.at)) hard.push({ ...n, id: nextId++ });
  function setCompare(on) {
    compare = on; selected.clear();
    notes = on ? hard : extreme; refNotes = on ? extreme : null;
    F.querySelector(".chart-name").textContent = on ? "Hard" : "Extreme";
    F.querySelector(".field-head h1 .dim").textContent = on ? "Tap Tap Revenge · 3 lanes · drafting from Extreme" : "Tap Tap Revenge · 3 lanes";
    document.querySelectorAll(".chart[data-chart]").forEach((c) => {
      const sel = c.dataset.chart === (on ? "hard" : "extreme");
      c.classList.toggle("sel", sel); c.setAttribute("aria-selected", String(sel));
    });
    document.querySelectorAll("[data-act=compare]").forEach((b) => { b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); });
    refSel.clear();
    say(on ? "Comparing: select Extreme notes, Ctrl+C, then Ctrl+V at the cursor to put them in Hard." : "Back to Extreme alone.");
    all();
    // when space runs out, Compare folds the song panel and gives it back on leaving
    if (on && layout().overflow && !$("panel").hidden) { autoFolded = true; togglePanel(false, false); }
    if (!on && autoFolded) { autoFolded = false; togglePanel(true, false); }
  }
  function setStems() {
    const btn = document.querySelectorAll("[data-act=stems]");
    if (stems === "running") return;
    if (stems === "ready") {
      stemsShown = !stemsShown;
      btn.forEach((b) => { b.classList.toggle("on", stemsShown); b.setAttribute("aria-pressed", String(stemsShown)); });
      return draw();
    }
    stems = "running"; stemPct = 0;
    btn.forEach((b) => b.classList.add("pending"));
    say("Separating the audio into drums, bass, vocals and other on this computer.", "timing");
    const tick = setInterval(() => {
      stemPct = Math.min(100, stemPct + 5);
      if (stemPct === 100) {
        clearInterval(tick); stems = "ready"; stemsShown = true;
        btn.forEach((b) => { b.classList.remove("pending"); b.classList.add("on"); b.setAttribute("aria-pressed", "true"); });
        say("4 stems ready. Click a narrow strip to focus that stem; the speaker mutes it.");
      }
      draw();
    }, 90);
    draw();
  }
  document.addEventListener("click", (e) => {
    if (e.target.closest?.("[data-act=compare]")) return setCompare(!compare);
    if (e.target.closest?.("[data-act=stems]")) return setStems();
    const ch = e.target.closest?.(".chart[data-chart]");
    if (ch) return setCompare(ch.dataset.chart === "hard");
    const mute = e.target.closest?.("[data-stem-mute]");
    if (mute) {
      const st = STEMS.find((x) => x.k === mute.dataset.stemMute); st.muted = !st.muted;
      say(`${st.name} ${st.muted ? "muted" : "audible"}.`); return draw();
    }
    const fs = e.target.closest?.("[data-stem-focus]");
    if (fs) {
      focusStem = fs.dataset.stemFocus; try { localStorage.setItem("charter.stem", focusStem); } catch {}
      say(`${STEMS.find((x) => x.k === focusStem).name} in focus.`); return draw();
    }
    // reference notes select like any note; nothing on the reference side edits Hard
    const r = e.target.closest?.(".nt[data-ref]");
    if (r) {
      const id = Number(r.dataset.ref);
      selected.clear();
      if (e.shiftKey) refSel.has(id) ? refSel.delete(id) : refSel.add(id);
      else { refSel.clear(); refSel.add(id); }
      draw(); selection();
    }
  });

  // links straight into a draft view, e.g. index.html#stems,compare
  queueMicrotask(() => {
    const views = location.hash.slice(1).split(",");
    if (views.includes("stems")) { stems = "ready"; stemsShown = true; document.querySelectorAll("[data-act=stems]").forEach((b) => { b.classList.add("on"); b.setAttribute("aria-pressed", "true"); }); }
    if (views.includes("compare")) setCompare(true); else if (views.includes("stems")) draw();
  });

  const settle = (state, msg) => {
    if (state === "accepted") preview.forEach((p) => { anchors.find((a) => a.beat === p.beat).t = p.t; });
    preview = [];
    fit = state; document.querySelectorAll(".fit-banner").forEach((b) => { b.hidden = true; }); say(msg, "timing"); draw(); readouts(); };
  document.addEventListener("click", (e) => {
    if (e.target.closest?.("#fit-accept, [data-act=fit-accept]")) settle("accepted", "Fit accepted: 2 anchors moved.");
    if (e.target.closest?.("#fit-discard, [data-act=fit-discard]")) settle("discarded", "Fit discarded; timing unchanged.");
  });

  const redraw = () => { bindField(); ppb = basePpb() * zoomF; audioCache.clear(); all(); drawMini(); readouts(); };
  // switching live variants swaps the visible notefield
  new MutationObserver(() => { if (visibleField() !== F) redraw(); })
    .observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["style", "hidden", "class"] });
  addEventListener("resize", redraw);
  document.fonts.ready.then(redraw);
  redraw();
})();
