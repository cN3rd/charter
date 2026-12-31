// Settings: a modeless window over the editor. Built from data so search can filter every page.
// Changes apply at once; a few reach the mock (minimap, waveform, interface size, direction).
(() => {
  const PAGES = [
    { id: "editing", name: "Editing", icon: "ph-pencil-simple-line", rows: [
      { k: "advance", t: "Move on a snap after placing a note", d: "Once the lane keys that placed a note come up, the cursor moves one snap on.", c: "switch", v: true },
      { k: "keep", t: "Keep notes where they sound when a BPM changes", d: "Off, notes stay on their beats and move with the grid.", c: "switch", v: true },
      { k: "snap", t: "Default snap", d: "The snap a song opens on.", c: "select", v: "1/16", opts: ["1/4", "1/8", "1/12", "1/16", "1/24", "1/32", "1/48", "1/64", "1/96", "1/192"] },
      { k: "zoom", t: "Default zoom", d: "How close the notefield opens.", c: "slider", v: 100, min: 12.5, max: 1250, unit: "%", log: true },
    ] },
    { id: "display", name: "Display", icon: "ph-monitor", rows: [
      { k: "ui", t: "Interface size", d: "How large the whole window draws.", c: "slider", v: 100, min: 75, max: 200, step: 5, unit: "%" },
      { k: "dir", t: "Notefield", d: "Which way notes travel past the now line.", c: "segment", v: "up", opts: [["up", "ph-arrow-up", "Up"], ["down", "ph-arrow-down", "Down"], ["left", "ph-arrow-left", "Left"], ["right", "ph-arrow-right", "Right"]] },
      { k: "wave", t: "Waveform", d: "The song's audio in a strip beside the lanes.", c: "switch", v: true },
      { k: "freq", t: "Frequencies", d: "The strip shows how loud each pitch is instead of the waveform.", c: "switch", v: false, needs: "wave", needsText: "Needs Waveform on." },
      { k: "mini", t: "Minimap", d: "The whole chart in a strip beside the notefield.", c: "switch", v: true },
    ] },
    { id: "sounds", name: "Sounds", icon: "ph-speaker-high", rows: [
      { group: "Playback" },
      { k: "ticks", t: "Note ticks", d: "A sound on every note as it passes.", c: "switch", v: false },
      { k: "tickSound", t: "Note tick sound", d: "", c: "select", v: "Click", opts: ["Click", "Beep", "Hit 1", "Hit 2", "Hit 3", "Hit 4"], preview: true, needs: "ticks" },
      { k: "tuned", t: "Tuned lanes", d: "Each lane's tick at its own pitch, lowest on the left.", c: "switch", v: false, needs: "ticks" },
      { k: "metro", t: "Metronome", d: "A click on every beat, accented on each measure's first.", c: "switch", v: true },
      { k: "metroSound", t: "Metronome sound", d: "", c: "select", v: "Wood", opts: ["Wood", "Click", "Beep", "Cowbell", "Clave", "Rim", "Hi-hat", "Sine", "Square"], preview: true, needs: "metro" },
      { k: "metroGrid", t: "Metronome follows the grid", d: "In the timing window, a click on every grid line; the ones between beats quieter.", c: "switch", v: false, needs: "metro" },
      { k: "pitch", t: "Keep pitch at other speeds", d: "Audio from 10% to 200% speed keeps its pitch.", c: "switch", v: true },
      { k: "alt", t: "Alternate speed", d: "The speed R switches to in the timing window, to hear flams.", c: "slider", v: 60, min: 10, max: 400, step: 5, unit: "%" },
      { k: "snip", t: "Snippet length", d: "How much Q and W play before and after the cursor.", c: "slider", v: 200, min: 50, max: 1000, step: 10, unit: " ms" },
      { group: "Latency" },
      { k: "lat", t: "Latency", d: "Audio 18 ms · input 42 ms. Measured 3 days ago.", c: "action", label: "Calibrate…", icon: "ph-timer" },
      { group: "Volume" },
      { k: "vMusic", t: "Music", d: "", c: "slider", v: 100, min: 0, max: 100, step: 1, unit: "%" },
      { k: "vTick", t: "Note ticks", d: "", c: "slider", v: 70, min: 0, max: 100, step: 1, unit: "%" },
      { k: "vMetro", t: "Metronome", d: "", c: "slider", v: 80, min: 0, max: 100, step: 1, unit: "%" },
      { k: "vSub", t: "Subdivisions", d: "The clicks between beats, as a share of the metronome's.", c: "slider", v: 50, min: 0, max: 100, step: 1, unit: "%" },
      { group: "Tools" },
      { k: "ffmpeg", t: "FFmpeg", d: "Converts audio when exporting Tap Tap Revenge tracks. Empty uses the PATH.", c: "path", v: "", found: "/usr/bin/ffmpeg 6.1.1", ok: true, label: "Choose…" },
      { k: "beat", t: "Beat This!", d: "beatthis-cli, for Timing › Find timing with Beat This!", c: "path", v: "", found: "Not found beside charter, in its data folder or on the PATH", ok: false, label: "Choose…", install: "Install" },
      { k: "mapp", t: "Mapperatorinator", d: "timingator-cli, for Timing › Find timing with Mapperatorinator", c: "path", v: "", found: "~/.local/share/charter/timingator-cli 0.4.2", ok: true, label: "Choose…" },
    ] },
    { id: "autosave", name: "Autosave", icon: "ph-floppy-disk", rows: [
      { k: "auto", t: "Autosave unsaved changes", d: "Keeps unsaved changes where the next start finds them.", c: "switch", v: true },
      { k: "wait", t: "Wait before saving", d: "", c: "slider", v: 30, min: 5, max: 600, step: 5, unit: " s", needs: "auto" },
      { k: "snapDir", t: "Snapshots in a folder", d: "Dated copies of a changed song, each song in a folder of its own.", c: "switch", v: false },
      { k: "snapPath", t: "Snapshot folder", d: "", c: "path", v: "~/charter-snapshots", found: "", ok: true, label: "Choose…", needs: "snapDir" },
      { k: "beside", t: "Snapshots beside the song", d: "The same copies in an autosaves folder beside the song's file.", c: "switch", v: false },
      { k: "every", t: "Snapshot every", d: "", c: "slider", v: 5, min: 1, max: 120, step: 1, unit: " min" },
      { k: "kept", t: "Snapshots kept", d: "How many copies each folder keeps.", c: "slider", v: 20, min: 1, max: 500, step: 1, unit: "" },
      { k: "data", t: "Data folder", d: "Autosaves, downloaded tools and app.ron live here.", c: "info", v: "~/.local/share/charter", label: "Open folder" },
    ] },
  ];
  // each row remembers its group, so same-named settings can say which one they are
  PAGES.forEach((p) => { let g = ""; p.rows.forEach((r) => { if (r.group) g = r.group; else r.g = g; }); });
  const dupe = (p, r) => p.rows.filter((x) => x.t === r.t).length > 1;
  const DEFAULTS = {};
  PAGES.forEach((p) => p.rows.forEach((r) => { if (r.k) DEFAULTS[r.k] = r.v; }));
  const val = { ...DEFAULTS };
  let page = "editing", query = "", confirming = false;

  const win = document.getElementById("window");
  const dlg = document.createElement("section");
  dlg.className = "settings-win"; dlg.hidden = true;
  dlg.setAttribute("role", "dialog"); dlg.setAttribute("aria-label", "Settings"); dlg.setAttribute("aria-modal", "false");
  dlg.innerHTML = `
    <header class="sw-head" data-drag>
      <h2><i class="ph ph-gear-six"></i>Settings</h2>
      <span class="sw-hint">Changes apply at once</span>
      <button class="tool sm sw-x" data-act="settings-close" aria-label="Close settings (Esc)"><i class="ph ph-x"></i></button>
    </header>
    <div class="sw-body">
      <nav class="sw-nav" aria-label="Settings pages">
        <label class="sw-search"><i class="ph ph-magnifying-glass" aria-hidden="true"></i><input type="search" placeholder="Find a setting" aria-label="Find a setting"></label>
        <div class="sw-pages"></div>
      </nav>
      <div class="sw-main" tabindex="-1"></div>
    </div>
    <footer class="sw-foot"></footer>`;
  win.appendChild(dlg);
  const $ = (s) => dlg.querySelector(s);

  const fmt = (r, v) => (r.unit === "%" && v % 1 ? v.toFixed(1) : String(Math.round(v))) + (r.unit || "");
  const toPos = (r, v) => r.log ? Math.log(v / r.min) / Math.log(r.max / r.min) : (v - r.min) / (r.max - r.min);
  const fromPos = (r, p) => { let v = r.log ? r.min * Math.pow(r.max / r.min, p) : r.min + p * (r.max - r.min); if (r.step) v = Math.round(v / r.step) * r.step; return Math.max(r.min, Math.min(r.max, r.log ? Math.round(v * 2) / 2 : v)); };
  const off = (r) => r.needs && !val[r.needs];

  function control(r) {
    const dis = off(r) ? " disabled" : "";
    switch (r.c) {
      case "switch": return `<button class="sw-switch${val[r.k] ? " on" : ""}" role="switch" aria-checked="${!!val[r.k]}" data-k="${r.k}" aria-label="${r.t}"${dis}><span></span></button>`;
      case "select": return `<span class="sw-sel"><select data-k="${r.k}" aria-label="${r.t}"${dis}>${r.opts.map((o) => `<option${o === val[r.k] ? " selected" : ""}>${o}</option>`).join("")}</select><i class="ph ph-caret-down"></i></span>${r.preview ? `<button class="tool sm sw-prev" data-preview="${r.k}" aria-label="Preview ${r.t}"${dis}><i class="ph ph-play"></i></button>` : ""}`;
      case "slider": return `<span class="sw-slider${dis ? " dis" : ""}" data-k="${r.k}" style="--p:${toPos(r, val[r.k]) * 100}%"><span class="track"><span class="fill"></span><span class="knob" role="slider" tabindex="${dis ? -1 : 0}" aria-label="${r.t}" aria-valuemin="${r.min}" aria-valuemax="${r.max}" aria-valuenow="${val[r.k]}" aria-valuetext="${fmt(r, val[r.k])}"></span></span><output class="num">${fmt(r, val[r.k])}</output></span>`;
      case "segment": return `<span class="sw-seg" role="radiogroup" aria-label="${r.t}">${r.opts.map(([v, ic, n]) => `<button role="radio" aria-checked="${val[r.k] === v}" class="${val[r.k] === v ? "on" : ""}" data-k="${r.k}" data-v="${v}" title="${n}"><i class="ph ${ic}"></i><span>${n}</span></button>`).join("")}</span>`;
      case "action": return `<button class="btn" data-action="${r.k}"><i class="ph ${r.icon}"></i>${r.label}</button>`;
      case "path": return `<span class="sw-path"><input data-k="${r.k}" value="${val[r.k]}" placeholder="Automatic" aria-label="${r.t} path"${dis}><button class="btn" data-choose="${r.k}"${dis}>${r.label}</button>${r.install ? `<button class="btn primary" data-install="${r.k}">${r.install}</button>` : ""}</span>${r.found ? `<span class="sw-found ${r.ok ? "ok" : "bad"}"><i class="ph ${r.ok ? "ph-check-circle" : "ph-warning-circle"}"></i>${r.found}</span>` : ""}`;
      case "info": return `<span class="sw-info"><code>${r.v}</code><button class="btn" data-open="${r.k}"><i class="ph ph-folder-open"></i>${r.label}</button></span>`;
    }
  }
  function row(r) {
    if (r.group) return `<h3 class="sw-group">${r.group}</h3>`;
    const changed = r.k in DEFAULTS && val[r.k] !== DEFAULTS[r.k];
    return `<div class="sw-row${off(r) ? " off" : ""}${r.c === "path" ? " wide" : ""}" data-row="${r.k}">
      <div class="sw-text"><span class="sw-t"><span>${query ? mark(r.t) : r.t}${query && dupe(PAGES.find((p) => p.rows.includes(r)), r) ? `<span class="sw-ctx"> · ${r.g}</span>` : ""}</span>${changed ? `<span class="sw-dot" title="Changed from default"></span>` : ""}</span>${r.d || (off(r) && r.needsText) ? `<span class="sw-d">${off(r) && r.needsText ? r.needsText : r.d}</span>` : ""}</div>
      <div class="sw-ctl">${control(r)}</div></div>`;
  }
  // match anywhere in a setting's name, ignoring case
  const esc = (q) => q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const wordRe = () => new RegExp(`()(${esc(query)})`, "i");
  const hit = (r) => !query || wordRe().test(r.t);
  const mark = (t) => t.replace(wordRe(), (m, pre, w) => `${pre}<b>${w}</b>`);

  function render() {
    const q = query;
    $(".sw-pages").innerHTML = PAGES.map((p) => {
      const found = q ? p.rows.filter((r) => r.k && hit(r)) : [];
      const head = `<button class="sw-page${p.id === page && !q ? " on" : ""}${q && !found.length ? " dim" : ""}" data-page="${p.id}"><i class="ph ${p.icon}"></i>${p.name}</button>`;
      return head + (found.length ? `<ul class="sw-results">${found.map((r) => `<li><button class="sw-result" data-jump="${r.k}">${mark(r.t)}${dupe(p, r) ? `<span class="sw-ctx"> · ${r.g}</span>` : ""}</button></li>`).join("")}</ul>` : "");
    }).join("");
    let html = "";
    if (q) {
      for (const p of PAGES) {
        const rows = p.rows.filter((r) => r.k && hit(r));
        if (rows.length) html += `<h3 class="sw-group">${p.name}</h3>` + rows.map(row).join("");
      }
      if (!html) html = `<p class="sw-empty">No setting matches “${q}”.</p>`;
    } else {
      const p = PAGES.find((x) => x.id === page);
      html = `<h2 class="sw-title">${p.name}</h2>` + p.rows.map(row).join("");
    }
    $(".sw-main").innerHTML = html;
    $(".sw-foot").innerHTML = confirming
      ? `<span class="sw-confirm"><i class="ph ph-warning"></i>Reset every setting on every page? Latency, recent songs and tool prompts are kept.</span><button class="btn" data-act="reset-cancel">Cancel</button><button class="btn primary" data-act="reset-ok">Restore defaults</button>`
      : `<button class="btn" data-act="reset">Restore defaults…</button><span class="sw-saved"><i class="ph ph-floppy-disk"></i>Saved to app.ron</span><button class="btn" data-act="settings-close">Close</button>`;
    apply();
  }

  // the parts of the mock a setting can reach
  function apply() {
    win.style.zoom = val.ui === 100 ? "" : String(val.ui / 100);
    document.querySelectorAll(".minimap").forEach((m) => { m.style.visibility = val.mini ? "" : "hidden"; });
    document.querySelectorAll(".audio-bg").forEach((c) => { c.style.visibility = val.wave ? "" : "hidden"; });
    document.querySelectorAll(".toggle").forEach((t) => {
      if (/Metronome/.test(t.title)) { t.classList.toggle("on", !!val.metro); t.setAttribute("aria-pressed", String(!!val.metro)); }
      if (/Note ticks/.test(t.title)) { t.classList.toggle("on", !!val.ticks); t.setAttribute("aria-pressed", String(!!val.ticks)); }
      if (/Frequencies/.test(t.title)) { t.classList.toggle("on", !!val.freq); t.setAttribute("aria-pressed", String(!!val.freq)); }
    });
  }

  const set = (k, v) => { val[k] = v; render(); };
  function open(on = dlg.hidden) {
    dlg.hidden = !on;
    document.querySelectorAll(".tool.settings").forEach((b) => b.setAttribute("aria-pressed", String(on)));
    if (on) { render(); $(".sw-search input").focus({ preventScroll: true }); }
  }

  dlg.addEventListener("click", (e) => {
    const t = e.target.closest("button"); if (!t || t.disabled) return;
    if (t.dataset.jump) {
      const el = dlg.querySelector(`[data-row="${t.dataset.jump}"]`);
      if (el) { el.scrollIntoView({ block: "center" }); el.classList.remove("hl"); void el.offsetWidth; el.classList.add("hl"); el.querySelector("button, select, input, .knob")?.focus({ preventScroll: true }); }
      return;
    }
    if (t.dataset.page) { page = t.dataset.page; query = ""; $(".sw-search input").value = ""; return render(); }
    if (t.classList.contains("sw-switch")) return set(t.dataset.k, !val[t.dataset.k]);
    if (t.dataset.v) return set(t.dataset.k, t.dataset.v);
    if (t.dataset.act === "reset") { confirming = true; return render(); }
    if (t.dataset.act === "reset-cancel") { confirming = false; return render(); }
    if (t.dataset.act === "reset-ok") { Object.assign(val, DEFAULTS); confirming = false; return render(); }
    if (t.dataset.preview) { t.classList.add("playing"); setTimeout(() => t.classList.remove("playing"), 400); }
    if (t.dataset.install) { t.textContent = "Downloading… 0%"; let p = 0; const iv = setInterval(() => { p += 10; t.textContent = `Downloading… ${p}%`; if (p >= 100) { clearInterval(iv); const r = PAGES[2].rows.find((x) => x.k === t.dataset.install); r.found = "~/.local/share/charter/beatthis-cli 1.2.0 · checksum verified"; r.ok = true; delete r.install; render(); } }, 120); }
  });
  dlg.addEventListener("change", (e) => { const s = e.target.closest("select[data-k]"); if (s) set(s.dataset.k, s.value); });
  dlg.addEventListener("input", (e) => {
    if (e.target.closest(".sw-search")) { query = e.target.value.trim().toLowerCase(); confirming = false; render(); e.target.focus(); }
  });

  // sliders: drag the track or use arrow keys on the knob
  const rowOf = (k) => PAGES.flatMap((p) => p.rows).find((r) => r.k === k);
  let sdrag = null;
  dlg.addEventListener("pointerdown", (e) => {
    const s = e.target.closest(".sw-slider:not(.dis) .track"); if (!s) return;
    const k = s.parentElement.dataset.k, r = rowOf(k), box = s.getBoundingClientRect();
    sdrag = { k, r, box }; move(e); e.preventDefault();
  });
  const move = (e) => {
    if (!sdrag) return;
    const p = Math.max(0, Math.min(1, (e.clientX - sdrag.box.left) / sdrag.box.width));
    val[sdrag.k] = fromPos(sdrag.r, p);
    const el = dlg.querySelector(`.sw-slider[data-k="${sdrag.k}"]`);
    el.style.setProperty("--p", toPos(sdrag.r, val[sdrag.k]) * 100 + "%");
    el.querySelector("output").textContent = fmt(sdrag.r, val[sdrag.k]);
    if (sdrag.k === "ui") apply();
  };
  addEventListener("pointermove", move);
  addEventListener("pointerup", () => { if (sdrag) { sdrag = null; render(); } });
  dlg.addEventListener("keydown", (e) => {
    const knob = e.target.closest(".knob");
    if (knob && ["ArrowLeft", "ArrowRight", "ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) {
      e.preventDefault(); e.stopPropagation();
      const k = knob.closest(".sw-slider").dataset.k, r = rowOf(k);
      const p = toPos(r, val[k]), d = (e.key === "ArrowLeft" || e.key === "ArrowDown") ? -1 : 1;
      val[k] = e.key === "Home" ? r.min : e.key === "End" ? r.max : fromPos(r, Math.max(0, Math.min(1, p + d * (r.step ? r.step / (r.max - r.min) : .02))));
      render(); dlg.querySelector(`.sw-slider[data-k="${k}"] .knob`).focus();
    }
    if (e.key === "Escape") { e.stopPropagation(); if (confirming) { confirming = false; render(); } else open(false); }
  });

  // drag the window by its header
  let wdrag = null;
  dlg.addEventListener("pointerdown", (e) => {
    if (!e.target.closest("[data-drag]") || e.target.closest("button")) return;
    const r = dlg.getBoundingClientRect(); wdrag = { dx: e.clientX - r.left, dy: e.clientY - r.top };
  });
  addEventListener("pointermove", (e) => { if (wdrag) Object.assign(dlg.style, { left: e.clientX - wdrag.dx + "px", top: e.clientY - wdrag.dy + "px", right: "auto" }); });
  addEventListener("pointerup", () => { wdrag = null; });

  document.addEventListener("click", (e) => {
    if (e.target.closest(".tool.settings, [data-act=open-settings]")) open();
    if (e.target.closest("[data-act=settings-close]")) open(false);
  });
  addEventListener("keydown", (e) => { if (e.ctrlKey && e.key === ",") { e.preventDefault(); open(); } });
  if (location.hash.includes("settings")) {
    open(true);
    const m = location.hash.match(/settings-q=([^&,]*)/);
    if (m) { const i = $(".sw-search input"); i.value = decodeURIComponent(m[1]); i.dispatchEvent(new Event("input", { bubbles: true })); }
  }
  window.charterSettings = { open, val };
})();
