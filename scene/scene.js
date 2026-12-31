/* Pure function of time t. All timings and positions live in window.WORDS.plan;
   all resolved cds design tokens live in window.DESIGN. */
(function () {
  const plan = window.WORDS.plan;
  const design = window.DESIGN || {};
  const look = design.look || {};
  const brand = design.brand || {};
  const ui = design.ui || {};
  const journey = design.journey || {};
  const motion = design.motion || {};
  const page = design.page || {};

  const by = (id) => document.getElementById(id);
  const clamp = (p) => Math.min(1, Math.max(0, p));
  const span = (t, from, to) => clamp((t - from) / Math.max(to - from, 0.001));
  const smooth = (p) => {
    const e = motion.easing || "ease-in-out";
    if (e === "linear") return p;
    if (e === "ease-in") return p * p;
    if (e === "ease-out") return 1 - (1 - p) * (1 - p);
    if (e === "stepped") return Math.floor(p * 4) / 4;
    return p * p * (3 - 2 * p);
  };
  const mix = (a, b, p) => a + (b - a) * p;
  const px = (v) => v + "px";
  const place = (el, x, y, w, h) => {
    el.style.left = px(x);
    el.style.top = px(y);
    el.style.width = px(w);
    el.style.height = px(h);
  };
  const at = (list, t) => {
    let found = list[0];
    for (const item of list) if (item.at <= t) found = item;
    return found;
  };
  const during = (list, t) => list.find((i) => t >= i.from && t < i.to);

  const film = by("film");
  const setVar = (name, val) => { if (val) film.style.setProperty(name, val); };
  setVar("--ground", look.ground);
  setVar("--ink-on-ground", look.ink);
  setVar("--bar", look.surface);
  setVar("--term", look.surfaceAlt);
  setVar("--ink-muted", look.inkMuted);
  setVar("--accent", look.accent);
  setVar("--border", look.border);
  if (look.polarity === "dark") {
    setVar("--band", look.surface || "#1e293b");
    setVar("--band-ink", look.ink || "#f1f5f9");
  } else {
    setVar("--band", look.ink || "#1c1b19");
    setVar("--band-ink", look.ground || "#f6f3ec");
  }
  const palette = look.palette || [];
  palette.slice(0, 16).forEach((c, i) => film.style.setProperty("--c" + i, c));
  const colour = (c) =>
    c === "ink" ? "var(--ink)" : c === "ground" ? "var(--term)" : c[0] === "#" ? c : "var(--" + c + ")";

  // Every face of the design is asked for at once: the engine waits for fonts that are loading,
  // not for one that nothing has drawn with yet.
  if (document.fonts) document.fonts.forEach((f) => f.load());
  if (Array.isArray(look.displayFace) && look.displayFace.length) {
    by("bar").style.fontFamily = look.displayFace.join(", ");
  }
  if (Array.isArray(look.bodyFace) && look.bodyFace.length) {
    film.style.fontFamily = look.bodyFace.join(", ");
  }
  if (Array.isArray(look.monoFace) && look.monoFace.length) {
    by("term").style.fontFamily = look.monoFace.join(", ");
    by("keys").style.fontFamily = look.monoFace.join(", ");
  }

  const winEl = by("window");
  if (typeof look.radiusPx === "number") winEl.style.borderRadius = px(look.radiusPx);
  if (typeof look.borderWidthPx === "number") {
    winEl.style.borderWidth = px(look.borderWidthPx);
    winEl.style.borderStyle = look.borderStyle || "solid";
  }
  if (look.elevation === "flat") {
    winEl.style.boxShadow = "none";
  } else if (look.elevation === "hairline") {
    winEl.style.boxShadow = "none";
  } else if (look.elevation === "hard-shadow") {
    winEl.style.boxShadow = "8px 8px 0px " + (look.border || "#111111");
  } else if (look.shadow) {
    winEl.style.boxShadow = look.shadow;
  }

  const W = plan.width, H = plan.height, win = plan.window;
  const unit = H / 1080;
  document.documentElement.style.width = document.body.style.width = film.style.width = px(W);
  document.documentElement.style.height = document.body.style.height = film.style.height = px(H);
  by("area").style.height = px(plan.area);
  by("band").style.height = px(H - plan.area);
  if (typeof look.spaceBasePx === "number") {
    by("band").style.boxSizing = "border-box";
    by("band").style.padding =
      px(Math.round(look.spaceBasePx * 0.5 * unit)) + " " + px(Math.round(look.spaceBasePx * 2 * unit));
  }

  const sayEl = by("say");
  const basePx = typeof look.typeBasePx === "number" ? look.typeBasePx : 16;
  sayEl.style.fontSize = px(Math.round(44 * (basePx / 16) * unit));
  if (typeof look.weightBody === "number") sayEl.style.fontWeight = String(look.weightBody);
  if (typeof look.lineHeight === "number") sayEl.style.lineHeight = String(look.lineHeight);
  const align = page.textAlignment === "centre" ? "center" : (page.textAlignment || "center");
  sayEl.style.textAlign = align;

  const titlePrefix = brand.shortName || brand.displayName;
  by("name").textContent = titlePrefix ? titlePrefix + " — " + window.WORDS.title : window.WORDS.title;
  if (typeof look.weightDisplay === "number") by("bar").style.fontWeight = String(look.weightDisplay);
  if (typeof look.lineHeightDisplay === "number") by("bar").style.lineHeight = String(look.lineHeightDisplay);
  if (typeof look.trackingDisplayEm === "number") {
    by("name").style.letterSpacing = look.trackingDisplayEm + "em";
  }

  place(winEl, win.x, win.y, win.w, win.h);
  by("bar").style.height = px(win.title);
  const ratio = typeof look.typeRatio === "number" ? look.typeRatio : 1.25;
  by("bar").style.fontSize = px(Math.round(win.title * 0.46 * (ratio / 1.25)));
  const inner = plan.screens.length ? by("term") : by("page");
  place(inner, win.pad, win.pad, win.w - 2 * win.pad, win.h - win.title - 2 * win.pad);
  if (!plan.screens.length) winEl.style.background = "#ffffff";
  if (look.inkMuted) by("progress").style.color = look.inkMuted;

  const ringEl = by("ring");
  if (ui.focusIndicator === "border-highlight") {
    ringEl.style.borderRadius = "6px";
  } else if (ui.focusIndicator === "background-fill") {
    ringEl.style.background = "rgba(232, 163, 23, 0.22)";
  } else if (ui.focusIndicator === "underline") {
    ringEl.style.borderRadius = "0px";
  }

  by("pointer").style.width = by("pointer").style.height = px(Math.round(48 * unit));
  const keys = by("keys");
  keys.style.right = px(Math.round(40 * unit));
  keys.style.top = px(Math.round(plan.area - 90 * unit));
  keys.style.padding = px(Math.round(12 * unit)) + " " + px(Math.round(24 * unit));
  keys.style.fontSize = px(Math.round(32 * unit));
  if (look.inkMuted) keys.style.color = look.inkMuted;
  const cut = by("cut");
  place(cut, Math.round(40 * unit), Math.round(plan.area - 90 * unit), Math.round(92 * unit), Math.round(60 * unit));
  for (const i of cut.children) {
    i.style.borderWidth = px(14 * unit) + " 0 " + px(14 * unit) + " " + px(22 * unit);
  }

  const picture = (n) => {
    const img = document.createElement("img");
    img.src = "assets/p" + n + ".png";
    img.style.visibility = "hidden";
    img.alt = "";
    return img;
  };
  const pages = new Map();
  for (const p of plan.pages) {
    if (pages.has(p.v)) continue;
    const img = picture(p.v);
    place(img, 0, 0, win.w - 2 * win.pad, win.h - win.title - 2 * win.pad);
    by("page").appendChild(img);
    pages.set(p.v, img);
  }
  const overlays = plan.overlays.map((o) => {
    const img = picture(o.picture);
    place(img, o.rect.x - win.x - win.pad, o.rect.y - win.y - win.title - win.pad, o.rect.w, o.rect.h);
    by("page").appendChild(img);
    return img;
  });

  const visualParts = [];
  for (const p of Object.values(design.parts || {})) {
    if (!p || !p.asset) continue;
    const img = document.createElement("img");
    img.className = "visual-part";
    img.src = p.asset;
    img.alt = "";
    img.dataset.role = p.role || "";
    img.style.position = "absolute";
    img.style.pointerEvents = "none";
    img.style.visibility = "hidden";
    let rx = win.x + win.pad;
    let ry = win.y + win.title + win.pad;
    let rw = Math.round(win.w * 0.35);
    let rh = Math.round((win.h - win.title) * 0.25);
    const marks = Array.isArray(p.marks) ? p.marks : [];
    const placeMark = marks.find((m) => m.kind === "place");
    if (Array.isArray(p.place)) {
      // Drawn on a picture of this window: it lies exactly over it.
      [rx, ry, rw, rh] = p.place;
    } else if (placeMark && Array.isArray(placeMark.position)) {
      const pos = placeMark.position;
      if (pos.length >= 2) { rx = pos[0]; ry = pos[1]; }
      if (pos.length >= 4) { rw = pos[2]; rh = pos[3]; }
    }
    place(img, rx, ry, rw, rh);
    by("world").appendChild(img);
    let from = typeof p.from === "number" ? p.from : null;
    let to = typeof p.to === "number" ? p.to : null;
    if (from === null) {
      const tm = marks.find((m) => m.kind === "time" && typeof m.position === "number");
      if (tm) {
        from = tm.position / 1000;
        to = typeof tm.length === "number" && tm.length > 0 ? from + tm.length / 1000 : plan.seconds;
      }
    }
    visualParts.push({ img, from, to });
  }
  // The pointer and its ring stay above what was drawn.
  by("world").appendChild(ringEl);
  by("world").appendChild(by("pointer"));

  const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
  function terminal(t) {
    const screen = at(plan.screens, t).v;
    const box = (x, y, n) =>
      "left:" + px(x * win.cellW) + ";top:" + px(y * win.cellH) + ";width:" + px(n * win.cellW) +
      ";height:" + px(win.cellH) + ";";
    let html = "";
    screen.rows.forEach((row, y) => {
      for (const run of row) {
        const tag = run.b ? "b" : "span";
        let style = box(run.x, y, [...run.t].length);
        if (run.fg) style += "color:" + colour(run.fg) + ";";
        if (run.bg) style += "background:" + colour(run.bg) + ";";
        html += "<" + tag + ' style="' + style + '">' + escape(run.t) + "</" + tag + ">";
      }
    });
    if (screen.cursor) {
      html += '<span class="cursor" style="' + box(screen.cursor[0], screen.cursor[1], 1) + '"></span>';
    }
    const term = by("term");
    term.style.fontSize = px(win.font);
    term.style.lineHeight = px(win.cellH);
    term.innerHTML = html;
  }

  function camera(t) {
    let view = { x: W / 2, y: plan.area / 2, s: 1 };
    for (const m of plan.camera) {
      if (t < m.from) break;
      const p = smooth(span(t, m.from, m.to));
      const s = Math.exp(mix(Math.log(m.a.s), Math.log(m.b.s), p));
      const q = Math.abs(m.a.s - m.b.s) < 0.001 ? p : (1 / s - 1 / m.a.s) / (1 / m.b.s - 1 / m.a.s);
      view = { x: mix(m.a.x, m.b.x, q), y: mix(m.a.y, m.b.y, q), s };
    }
    by("world").style.transform =
      "translate(" + px(W / 2) + "," + px(plan.area / 2) + ") scale(" + view.s + ") translate(" +
      px(-view.x) + "," + px(-view.y) + ")";
  }

  const pointerPathLinear = Array.isArray(motion.path) && motion.path.length === 1 && motion.path[0] === "linear";
  const hidePointer = ui.inputMode === "keyboard-only" || ui.inputMode === "touch-first" || ui.inputMode === "touch-only";
  const hideKeys = Array.isArray(ui.shortcutHints) && ui.shortcutHints.length === 0;

  function pointer(t) {
    const arrow = by("pointer"), ring = by("ring");
    let here = null;
    for (const m of plan.pointer) {
      if (t < m.from) {
        here = here || { x: m.x0, y: m.y0 };
        break;
      }
      const p = smooth(span(t, m.from, m.to));
      const lift = pointerPathLinear
        ? 0
        : Math.min(90, Math.hypot(m.x1 - m.x0, m.y1 - m.y0) * 0.18) * Math.sin(Math.PI * p);
      here = { x: mix(m.x0, m.x1, p), y: mix(m.y0, m.y1, p) - lift };
    }
    arrow.style.visibility = (!hidePointer && here) ? "visible" : "hidden";
    if (here && !hidePointer) {
      arrow.style.transform = "translate(" + px(here.x - 6 * unit) + "," + px(here.y - 4 * unit) + ")";
    }
    const click = plan.clicks.find((c) => t >= c.at && t < c.at + 0.45);
    ring.style.visibility = click ? "visible" : "hidden";
    if (click) {
      const p = span(t, click.at, click.at + 0.45);
      const d = mix(16, 74, p) * unit;
      place(ring, click.x - d / 2, click.y - d / 2, d, d);
      ring.style.opacity = String(1 - p * p);
    }
  }

  function updateProgress(t) {
    const cue = journey.progressCue || "none";
    const steps = plan.stepMarks || [];
    const label = by("progress");
    const barWrap = by("progress-bar");
    if (cue === "none" || !steps.length) {
      label.textContent = "";
      barWrap.style.visibility = "hidden";
      return;
    }
    let idx = 1;
    for (let i = 0; i < steps.length; i++) {
      if (t >= steps[i].from) idx = i + 1;
    }
    if (cue === "count") {
      label.textContent = idx + " / " + steps.length;
      barWrap.style.visibility = "hidden";
    } else if (cue === "steps") {
      label.textContent = steps[idx - 1].id + " (" + idx + "/" + steps.length + ")";
      barWrap.style.visibility = "hidden";
    } else if (cue === "bar") {
      label.textContent = "";
      barWrap.style.visibility = "visible";
      barWrap.firstElementChild.style.width = (clamp(t / Math.max(plan.seconds, 0.001)) * 100).toFixed(1) + "%";
    }
  }

  window.film = {
    seek(t) {
      camera(t);
      if (plan.screens.length) terminal(t);
      const page = plan.pages.length ? at(plan.pages, t).v : null;
      for (const [n, img] of pages) img.style.visibility = n === page ? "visible" : "hidden";
      plan.overlays.forEach((o, i) => {
        overlays[i].style.visibility = t >= o.from && t < o.to ? "visible" : "hidden";
      });
      for (const vp of visualParts) {
        const on = vp.from === null || (t >= vp.from && (vp.to === null || t < vp.to));
        vp.img.style.visibility = on ? "visible" : "hidden";
      }
      pointer(t);
      updateProgress(t);
      const sentence = during(plan.sentences, t);
      sayEl.textContent = sentence ? sentence.text : "";
      sayEl.style.opacity = sentence
        ? String(Math.min(span(t, sentence.from, sentence.from + 0.2), 1 - span(t, sentence.to - 0.15, sentence.to)))
        : "0";
      const key = during(plan.keys, t);
      keys.style.visibility = (!hideKeys && key) ? "visible" : "hidden";
      keys.textContent = key ? key.text : "";
      cut.style.visibility = during(plan.cuts, t) ? "visible" : "hidden";
    },
  };
  window.film.seek(0);
})();
