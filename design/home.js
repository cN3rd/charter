// Home: recent songs as cards with a miniature of each chart. Song data is synthetic.
(() => {
  const NOTE = { tap: "#6eaaff", hold: "#3c64aa", mine: "#eb5a5a" };
  const SONGS = [
    { t: "Last Train To Paradise (Dr. Fresch Remix)", a: "KDrew", game: "Tap Tap Revenge", lanes: 3, charts: ["Extreme", "Hard"], dir: "~/charts/ttr/kdrew", path: "/home/cn/charts/ttr/kdrew/Last Train To Paradise.json", when: "Today, 20:41", seed: 7, density: .8 },
    { t: "Glass Animals", a: "Moonwalk Club", game: "StepMania", lanes: 4, charts: ["Challenge", "Hard", "Medium"], dir: "~/charts/sm/glass", path: "/home/cn/charts/sm/glass/Glass Animals.json", when: "Yesterday", seed: 19, density: .6 },
    { t: "Paper Planes Over Osaka", a: "Lumen & Vale", game: "osu!mania", lanes: 7, charts: ["7K Insane"], dir: "~/charts/osu", path: "/home/cn/charts/osu/Paper Planes Over Osaka.json", when: "3 days ago", seed: 31, density: .55 },
    { t: "Neon Harbor", a: "Kiri", game: "Tap Tap Revenge", lanes: 3, charts: ["Extreme"], dir: "/media/usb/ttr", path: "/media/usb/ttr/Neon Harbor.json", when: "Last week", seed: 43, density: .5, away: "Drive not connected" },
    { t: "Slow Burn", a: "The Hollow Keys", game: "Tap Tap Revenge", lanes: 3, charts: ["Hard", "Medium", "Easy"], dir: "~/charts/ttr", path: "/home/cn/charts/ttr/Slow Burn.json", when: "2 weeks ago", seed: 59, density: .35 },
    { t: "Afterimage", a: "Sora Minami", game: "StepMania", lanes: 4, charts: ["Hard"], dir: "~/charts/sm", path: "/home/cn/charts/sm/Afterimage.json", when: "Last month", seed: 71, density: .7 },
  ];
  const $ = (s) => document.querySelector(s);
  const list = $("#cards");

  function mini(canvas, song) {
    const d = devicePixelRatio || 1, r = canvas.getBoundingClientRect();
    canvas.width = Math.max(1, r.width * d); canvas.height = Math.max(1, r.height * d);
    const g = canvas.getContext("2d"), W = canvas.width, H = canvas.height;
    let s = song.seed; const rnd = () => (s = (s * 16807) % 2147483647) / 2147483647;
    g.fillStyle = "#111214"; g.fillRect(0, 0, W, H);
    // lanes sit on the right; the left keeps room for the cover
    const x0 = W * .36, lw = (W * .6) / song.lanes;
    for (let l = 0; l < song.lanes; l++) { g.fillStyle = l % 2 ? "#15161a" : "#141518"; g.fillRect(x0 + l * lw, 0, lw, H); }
    g.fillStyle = "#2c2d31";
    for (let y = H * .1; y < H; y += H / 6) g.fillRect(x0, y, W * .6, d);
    const step = H / 26;
    for (let y = step / 2; y < H; y += step) for (let l = 0; l < song.lanes; l++) {
      const p = rnd(); if (p > song.density * .45) continue;
      const nx = x0 + l * lw + lw * .16, nw = lw * .68, nh = Math.max(2 * d, step * .3);
      if (p < .006) { g.strokeStyle = NOTE.mine; g.lineWidth = 1.5 * d; const cx = nx + nw / 2, cy = y; g.beginPath(); g.moveTo(cx - 3 * d, cy - 3 * d); g.lineTo(cx + 3 * d, cy + 3 * d); g.moveTo(cx + 3 * d, cy - 3 * d); g.lineTo(cx - 3 * d, cy + 3 * d); g.stroke(); continue; }
      if (p < .05) { g.fillStyle = NOTE.hold; g.fillRect(nx + nw * .42, y, nw * .16, step * 3); }
      g.fillStyle = NOTE.tap; g.fillRect(nx, y - nh / 2, nw, nh);
    }
    g.fillStyle = "#e8616f"; g.fillRect(x0, H * .38, W * .6, 1.5 * d);
  }

  function render(q = "") {
    const f = q.trim().toLowerCase();
    const shown = SONGS.filter((x) => !f || `${x.t} ${x.a} ${x.game} ${x.charts.join(" ")}`.toLowerCase().includes(f));
    list.innerHTML = shown.map((x, i) => `
      <li><div class="card${x.away ? " away" : ""}" role="button" tabindex="0" data-i="${SONGS.indexOf(x)}" aria-label="${x.t}, ${x.game}${x.away ? ", " + x.away : ""}">
        <div class="thumb">
          <canvas></canvas>
          <span class="game">${x.game} · ${x.lanes}K</span>
          <figure class="cover" aria-hidden="true"><i class="ph ph-image"></i></figure>
          ${x.away ? `<span class="away-tag"><i class="ph ph-plugs"></i><span>${x.away} · Try again</span></span>` : ""}
          <button class="more" aria-label="More for ${x.t}" title="Open folder · Remove from list"><i class="ph ph-dots-three"></i></button>
        </div>
        <div class="meta">
          <span class="t">${x.t}</span>
          <span class="a">${x.a}</span>
          <span class="charts-row">${x.charts.map((c) => `<span class="cchip">${c}</span>`).join("")}</span>
          <span class="where" title="${x.path}"><i class="ph ph-folder-simple"></i><span>${x.dir}</span><span>${x.when}</span></span>
        </div>
      </div></li>`).join("");
    $("#empty").hidden = shown.length > 0; $("#q").textContent = q;
    list.querySelectorAll(".card").forEach((c) => mini(c.querySelector("canvas"), SONGS[c.dataset.i]));
  }

  $("#search").addEventListener("input", (e) => render(e.target.value));
  document.addEventListener("click", (e) => {
    if (e.target.closest(".more")) return;
    const go = e.target.closest("[data-go]"); if (go) return void (location.href = go.dataset.go);
    const card = e.target.closest(".card");
    if (card) { if (card.classList.contains("away")) card.querySelector(".away-tag span").textContent = "Still not connected · Try again"; else location.href = "index.html"; }
    const tab = e.target.closest(".tab");
    if (tab) {
      document.querySelectorAll(".tab").forEach((t) => { t.classList.toggle("on", t === tab); t.setAttribute("aria-selected", String(t === tab)); });
      $("#pane-recent").hidden = tab.dataset.tab !== "recent"; $("#pane-start").hidden = tab.dataset.tab !== "start";
      document.querySelector(".view-switch").style.visibility = tab.dataset.tab === "recent" ? "" : "hidden";
    }
    const v = e.target.closest("[data-view]");
    if (v) {
      document.querySelectorAll("[data-view]").forEach((b) => { b.classList.toggle("on", b === v); b.setAttribute("aria-pressed", String(b === v)); });
      list.classList.toggle("list", v.dataset.view === "list"); render($("#search").value);
    }
  });
  document.addEventListener("keydown", (e) => {
    const card = e.target.closest?.(".card");
    if (card && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); card.click(); }
    if (e.key === "/" && !e.target.closest?.("input")) { e.preventDefault(); $("#search").focus(); }
  });
  addEventListener("resize", () => render($("#search").value));
  document.fonts?.ready.then(() => render($("#search").value));
  render();
})();
