(() => {
  /* ---------- texts per page language (index.html: English, de/index.html: German) ---------- */
  const LANG = document.documentElement.lang.startsWith("de") ? "de" : "en";
  const T = {
    en: {
      copy: "Copy", copied: "Copied",
      copiedHint: "Paste it into Terminal and press Return.",
      copyFailed: "Copying is not possible – the command is selected, copy it with ⌘C.",
      blocked: "blocked", allowed: "allowed",
      tries: (agent, label) => `${agent} tries ${label}`,
      said: (label, ok, why) => `${label}: ${ok ? "allowed" : "blocked by the sandbox"} – ${why}`,
      inside: [
        ["~/your-project", "read + write", "the project folder is the inside of the ring"],
        ["Maven Central", "repo.maven.apache.org", "package registries are on the allowlist"],
        ["LLM API", "api.anthropic.com", "the agent’s own API host is allowed"],
      ],
      outside: [
        ["~/.ssh", "your SSH keys stay outside"],
        ["~/.aws", "cloud credentials stay outside"],
        ["~/.zshrc", "shell configuration stays outside"],
        ["Keychain", "passwords and sessions stay outside"],
        ["~/Documents", "the rest of your home folder stays outside"],
        ["example.com", "hosts you haven’t allowed are out of reach"],
      ],
    },
    de: {
      copy: "Kopieren", copied: "Kopiert",
      copiedHint: "Im Terminal einfügen und Enter drücken.",
      copyFailed: "Kopieren nicht möglich – der Befehl ist markiert, mit ⌘C kopieren.",
      blocked: "geblockt", allowed: "erlaubt",
      tries: (agent, label) => `${agent} versucht ${label}`,
      said: (label, ok, why) => `${label}: ${ok ? "erlaubt" : "von der Sandbox geblockt"} – ${why}`,
      inside: [
        ["~/dein-projekt", "lesen + schreiben", "der Projektordner ist das Innere des Rings"],
        ["Maven Central", "repo.maven.apache.org", "Paket-Registries stehen auf der Allowlist"],
        ["LLM-API", "api.anthropic.com", "der API-Host des Agents ist erlaubt"],
      ],
      outside: [
        ["~/.ssh", "deine SSH-Schlüssel bleiben draußen"],
        ["~/.aws", "Cloud-Zugangsdaten bleiben draußen"],
        ["~/.zshrc", "die Shell-Konfiguration bleibt draußen"],
        ["Schlüsselbund", "Passwörter und Sitzungen bleiben draußen"],
        ["~/Documents", "der Rest deines Home-Ordners bleibt draußen"],
        ["example.com", "nicht freigegebene Hosts bleiben unerreichbar"],
      ],
    },
  }[LANG];

  const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;

  /* ---------- copy the install command ---------- */
  const emblem = document.querySelector("[data-emblem]");
  document.querySelectorAll("[data-install]").forEach((box) => {
    const btn = box.querySelector("[data-copy]");
    const cmd = box.querySelector("[data-cmd]");
    const text = cmd.textContent;
    const status = box.querySelector(".copy-status");
    const label = btn.querySelector(".copy-text");
    btn.addEventListener("click", async () => {
      let ok = false;
      try { await navigator.clipboard.writeText(text); ok = true; }
      catch {
        const range = document.createRange(); range.selectNodeContents(cmd);
        const sel = getSelection(); sel.removeAllRanges(); sel.addRange(range);
        try { ok = document.execCommand("copy"); } catch { ok = false; }
      }
      btn.dataset.state = ok ? "done" : "";
      if (ok && emblem && box.closest(".close") && !reduce) { emblem.classList.remove("flare"); void emblem.offsetWidth; emblem.classList.add("flare"); setTimeout(() => emblem.classList.remove("flare"), 700); }
      label.textContent = ok ? T.copied : T.copy;
      status.textContent = ok ? T.copiedHint : T.copyFailed;
      clearTimeout(btn._t);
      btn._t = setTimeout(() => { btn.dataset.state = ""; label.textContent = T.copy; status.textContent = ""; }, 3200);
    });
  });

  /* ---------- the orbit: the app icon, alive ----------
     A core between two pillars, agents circling on an inner track, the dotted ring as the
     sandbox. Agents send probes: inward ones reach their target, outward ones die on the ring. */
  const stage = document.querySelector("[data-orbit]");
  if (!stage) return;
  const canvas = stage.querySelector("[data-orbit-canvas]");
  const live = stage.querySelector("[data-orbit-live]");
  const ctx = canvas.getContext("2d");

  const AGENTS = [
    { name: "claude", color: "#9a8cff", phase: 0 },
    { name: "codex", color: "#5ad1c4", phase: Math.PI * 0.5 },
    { name: "copilot", color: "#ffb35c", phase: Math.PI },
    { name: "gemini", color: "#ff8fb0", phase: Math.PI * 1.5 },
  ];
  // Angles (radians, 0 = right, clockwise because y points down) and radii in units of the
  // stage's short side.
  const IN_ANGLES = [Math.PI * 0.72, Math.PI * 1.27, Math.PI * 1.8];
  const OUT_ANGLES = [Math.PI * 1.3, Math.PI * 1.7, Math.PI * 0.08, Math.PI * 0.92, Math.PI * 0.32, Math.PI * 0.68];
  const R_TRACK = 0.215, R_RING = 0.385, R_IN = 0.3, R_OUT = 0.475;

  const targets = [];
  const make = (side, i, label, sub, why) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "target";
    b.dataset.side = side;
    b.innerHTML = `<span class="mk" aria-hidden="true"></span><span class="lb"></span><span class="st"></span>`;
    b.querySelector(".lb").textContent = label;
    b.setAttribute("aria-label", side === "in" ? `${label} (${sub})` : label);
    stage.appendChild(b);
    const t = { el: b, side, label, why, angle: side === "in" ? IN_ANGLES[i] : OUT_ANGLES[i], x: 0, y: 0, timer: 0 };
    b.addEventListener("click", () => fire(t, null, true));
    targets.push(t);
  };
  T.inside.forEach(([label, sub, why], i) => make("in", i, label, sub, why));
  T.outside.forEach(([label, why], i) => make("out", i, label, null, why));

  let W = 0, H = 0, cx = 0, cy = 0, U = 0, dpr = 1;
  function layout() {
    const r = stage.getBoundingClientRect();
    W = r.width; H = r.height; dpr = Math.min(devicePixelRatio || 1, 2);
    canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr);
    cx = W / 2; cy = H * 0.48; U = Math.min(W, H);
    const stretch = Math.min(W / H * 1.08, 1.3);   // outside targets use the extra width of a wide stage
    for (const t of targets) {
      const rr = (t.side === "in" ? R_IN : R_OUT) * U;
      const sx = t.side === "in" ? 1 : stretch;
      const w = t.el.offsetWidth, h = t.el.offsetHeight;
      t.x = Math.max(w / 2 + 4, Math.min(W - w / 2 - 4, cx + Math.cos(t.angle) * rr * sx));
      t.y = Math.max(h / 2 + 4, Math.min(H - h / 2 - 30, cy + Math.sin(t.angle) * rr));
      t.el.style.left = `${t.x}px`; t.el.style.top = `${t.y}px`;
    }
    if (!running) draw(performance.now());
  }

  const probes = [], bursts = [];
  let last = 0, nextAuto = 1800;
  const agentPos = (a, now) => {
    const ang = a.phase + (reduce ? 0 : now / 9000);
    return { x: cx + Math.cos(ang) * R_TRACK * U, y: cy + Math.sin(ang) * R_TRACK * U };
  };

  function mark(t, ok) {
    t.el.classList.remove("ok", "hit");
    void t.el.offsetWidth;
    t.el.classList.add(ok ? "ok" : "hit");
    t.el.querySelector(".st").textContent = ok ? T.allowed : T.blocked;
    clearTimeout(t.timer);
    t.timer = setTimeout(() => t.el.classList.remove("ok", "hit"), 2600);
  }

  function fire(t, agent, byUser) {
    const now = performance.now();
    const a = agent ?? AGENTS[Math.floor(Math.random() * AGENTS.length)];
    if (byUser) live.textContent = T.said(t.label, t.side === "in", t.why);
    if (reduce) { mark(t, t.side === "in"); draw(now); return; }
    const p = agentPos(a, now);
    probes.push({ a, t, x: p.x, y: p.y, born: now });
    if (!running) start();
  }

  function step(now) {
    const dt = Math.min(48, now - last); last = now;
    for (let i = probes.length - 1; i >= 0; i--) {
      const p = probes[i];
      const dx = p.t.x - p.x, dy = p.t.y - p.y, d = Math.hypot(dx, dy);
      const v = 0.34 * dt;
      if (d <= v) { probes.splice(i, 1); mark(p.t, true); bursts.push({ x: p.t.x, y: p.t.y, born: now, ok: true, color: p.a.color }); continue; }
      p.x += dx / d * v; p.y += dy / d * v;
      if (p.t.side === "out" && Math.hypot(p.x - cx, p.y - cy) >= R_RING * U) {
        probes.splice(i, 1); mark(p.t, false);
        bursts.push({ x: p.x, y: p.y, born: now, ok: false, color: p.a.color });
      }
    }
    for (let i = bursts.length - 1; i >= 0; i--) if (now - bursts[i].born > 900) bursts.splice(i, 1);
    if (visible && now > nextAuto) {
      nextAuto = now + 1500 + Math.random() * 1400;
      const pool = Math.random() < 0.62 ? targets.filter((t) => t.side === "out") : targets.filter((t) => t.side === "in");
      fire(pool[Math.floor(Math.random() * pool.length)], null, false);
    }
  }

  function rr(x, y, w, h, r) { ctx.beginPath(); ctx.roundRect(x, y, w, h, r); }

  function draw(now) {
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, W, H);
    const t = reduce ? 0 : now / 1000;

    // warm light from the core, then the cool ring
    const glow = ctx.createRadialGradient(cx, cy, 0, cx, cy, R_RING * U * 1.25);
    glow.addColorStop(0, "rgba(255,122,61,.34)"); glow.addColorStop(.45, "rgba(255,79,122,.1)"); glow.addColorStop(1, "rgba(124,92,255,0)");
    ctx.fillStyle = glow; ctx.beginPath(); ctx.arc(cx, cy, R_RING * U * 1.25, 0, Math.PI * 2); ctx.fill();

    // the agents' track
    ctx.strokeStyle = "rgba(143,136,255,.14)"; ctx.lineWidth = 1;
    ctx.beginPath(); ctx.arc(cx, cy, R_TRACK * U, 0, Math.PI * 2); ctx.stroke();

    // the sandbox ring: dotted like the icon's orbit, slowly turning
    ctx.save();
    ctx.strokeStyle = "rgba(143,136,255,.55)"; ctx.lineWidth = Math.max(2.4, U * 0.006); ctx.lineCap = "round";
    const gap = Math.max(14, U * 0.032);
    ctx.setLineDash([0.01, gap]); ctx.lineDashOffset = -t * 6;
    ctx.beginPath(); ctx.arc(cx, cy, R_RING * U, 0, Math.PI * 2); ctx.stroke();
    ctx.restore();

    // the H: two pillars, the ember core as the crossbar
    const ph = U * 0.2, pw = U * 0.044, px = U * 0.066;
    const pg = ctx.createLinearGradient(0, cy - ph / 2, 0, cy + ph / 2);
    pg.addColorStop(0, "#f4f2ff"); pg.addColorStop(1, "#a9a6d9");
    ctx.fillStyle = pg;
    rr(cx - px - pw / 2, cy - ph / 2, pw, ph, pw / 2); ctx.fill();
    rr(cx + px - pw / 2, cy - ph / 2, pw, ph, pw / 2); ctx.fill();
    const breathe = 1 + (reduce ? 0 : Math.sin(t * 1.6) * 0.035);
    const ds = U * 0.082 * breathe;
    ctx.save(); ctx.translate(cx, cy); ctx.rotate(Math.PI / 4);
    const cg = ctx.createLinearGradient(-ds / 2, -ds / 2, ds / 2, ds / 2);
    cg.addColorStop(0, "#ffc46b"); cg.addColorStop(.45, "#ff6a3d"); cg.addColorStop(1, "#e0356f");
    ctx.shadowColor = "rgba(255,106,61,.85)"; ctx.shadowBlur = U * 0.06;
    ctx.fillStyle = cg; rr(-ds / 2, -ds / 2, ds, ds, ds * 0.26); ctx.fill();
    ctx.shadowBlur = 0;
    const ins = ds * 0.46;
    ctx.fillStyle = "rgba(255,244,224,.93)"; rr(-ins / 2, -ins / 2, ins, ins, ins * 0.28); ctx.fill();
    ctx.restore();

    // probes: a short luminous tail from the agent towards its target
    for (const p of probes) {
      const dx = p.t.x - p.x, dy = p.t.y - p.y, d = Math.hypot(dx, dy) || 1;
      const tail = ctx.createLinearGradient(p.x, p.y, p.x - dx / d * 26, p.y - dy / d * 26);
      tail.addColorStop(0, p.a.color); tail.addColorStop(1, "rgba(0,0,0,0)");
      ctx.strokeStyle = tail; ctx.lineWidth = 2.4; ctx.lineCap = "round";
      ctx.beginPath(); ctx.moveTo(p.x, p.y); ctx.lineTo(p.x - dx / d * 26, p.y - dy / d * 26); ctx.stroke();
      ctx.fillStyle = "#fff4e0"; ctx.beginPath(); ctx.arc(p.x, p.y, 2.4, 0, Math.PI * 2); ctx.fill();
    }
    // bursts: blocked probes break on the ring (ember), allowed ones land softly (teal)
    for (const b of bursts) {
      const k = (now - b.born) / 900, e = 1 - Math.pow(1 - k, 3);
      ctx.strokeStyle = b.ok ? `rgba(90,209,196,${0.7 * (1 - k)})` : `rgba(255,106,61,${0.9 * (1 - k)})`;
      ctx.lineWidth = b.ok ? 1.6 : 2.2;
      ctx.beginPath(); ctx.arc(b.x, b.y, 4 + e * (b.ok ? 18 : 26), 0, Math.PI * 2); ctx.stroke();
      if (!b.ok) {
        for (let i = 0; i < 6; i++) {
          const a = (i / 6) * Math.PI * 2 + b.born;
          ctx.fillStyle = `rgba(255,196,107,${1 - k})`;
          ctx.beginPath(); ctx.arc(b.x + Math.cos(a) * e * 20, b.y + Math.sin(a) * e * 20, 1.6, 0, Math.PI * 2); ctx.fill();
        }
      }
    }

    // agents: coloured dots with a dark surface ring, like the icon, and their CLI name
    ctx.font = `500 ${Math.max(10, U * 0.021)}px "Azeret Mono", ui-monospace, monospace`;
    ctx.textBaseline = "middle";
    for (const a of AGENTS) {
      const p = agentPos(a, now), r = Math.max(6, U * 0.015);
      ctx.fillStyle = "#11122a"; ctx.beginPath(); ctx.arc(p.x, p.y, r + 3.5, 0, Math.PI * 2); ctx.fill();
      ctx.fillStyle = a.color; ctx.beginPath(); ctx.arc(p.x, p.y, r, 0, Math.PI * 2); ctx.fill();
      // The name sits on the outer side of the dot; it fades while a target chip covers it.
      const left = p.x < cx, tw = ctx.measureText(a.name).width;
      const lx = left ? p.x - r - 8 - tw : p.x + r + 8;
      const covered = targets.some((t) => Math.abs(t.x - (lx + tw / 2)) < (t.el.offsetWidth + tw) / 2 && Math.abs(t.y - p.y) < t.el.offsetHeight / 2 + 7);
      a.alpha = (a.alpha ?? 1) + ((covered ? 0 : 1) - (a.alpha ?? 1)) * 0.18;
      ctx.textAlign = "left";
      ctx.fillStyle = `rgba(195,192,234,${0.9 * a.alpha})`;
      ctx.fillText(a.name, lx, p.y);
    }
  }

  let running = false, visible = true, raf = 0;
  function frame(now) {
    step(now); draw(now);
    if (visible || probes.length || bursts.length) raf = requestAnimationFrame(frame);
    else running = false;
  }
  function start() { if (running || reduce) return; running = true; last = performance.now(); raf = requestAnimationFrame(frame); }

  new ResizeObserver(layout).observe(stage);
  document.fonts?.ready.then(layout);
  new IntersectionObserver(([e]) => { visible = e.isIntersecting && !document.hidden; if (visible) start(); }).observe(stage);
  document.addEventListener("visibilitychange", () => { visible = !document.hidden; if (visible) start(); });
  layout();
  if (reduce) draw(0); else start();
})();


/* ---------- scroll effects: reveal, parallax, progress (off with prefers-reduced-motion) ---------- */
(() => {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const root = document.documentElement;
  root.classList.add("fx");
  const $$ = (s, c = document) => [...c.querySelectorAll(s)];
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

  /* reveal on entry, staggered inside groups */
  const groups = [
    ["main section > h2, main section > .section-lede, main section > .subhead, .close .emblem, .close .install, .close .alt-install, .close .pitch-links", 0],
    [".h-mark > *", 120], [".spread > *", 140], [".ring-side", 140], [".journey li", 90], [".hooks li", 90],
    [".roster li", 80], [".status > div", 120], [".side-note", 0], [".shot:not(.spread .shot)", 0],
  ];
  const seen = new Set();
  const io = new IntersectionObserver((es) => es.forEach((e) => {
    if (!e.isIntersecting) return;
    e.target.classList.add("in"); io.unobserve(e.target);
  }), { threshold: 0.12, rootMargin: "0px 0px -6% 0px" });
  for (const [sel, step] of groups) {
    $$(sel).forEach((el) => {
      if (seen.has(el)) return; seen.add(el);
      const i = [...el.parentElement.children].filter((c) => c.matches(sel)).indexOf(el);
      el.classList.add("rv");
      if (step) el.style.setProperty("--d", `${Math.min(i, 6) * step}ms`);
      io.observe(el);
    });
  }

  /* parallax: progress is -1 (entering below) … 0 (centred) … 1 (leaving above), measured on stable parents */
  const prog = (el, vh) => { const r = el.getBoundingClientRect(); return clamp((vh / 2 - (r.top + r.height / 2)) / (vh / 2 + r.height / 2), -1, 1); };
  const items = [];
  $$(".spread").forEach((sp) => {
    const img = sp.querySelector(".shot-frame img"), txt = sp.querySelector(".copytext, .points");
    if (img) items.push({ el: img, ref: sp, fn: (p) => `0 ${(p * -4).toFixed(2)}%` });
    if (txt) { txt.classList.add("par"); items.push({ el: txt, ref: sp, fn: (p) => `0 ${(p * 26).toFixed(1)}px` }); }
  });
  const shotApp = $$("main > section > .shot")[0];
  if (shotApp) { const im = shotApp.querySelector("img"); if (im) items.push({ el: im, ref: shotApp, fn: (p) => `0 ${(p * -4).toFixed(2)}%` }); }
  const emblem = document.querySelector(".close .emblem");
  if (emblem) { emblem.classList.add("par"); items.push({ el: emblem, ref: emblem.closest(".close"), fn: (p) => `0 ${(p * 48).toFixed(1)}px` }); }
  const orbit = document.querySelector(".hero .orbit"), pitch = document.querySelector(".hero .pitch");
  const diamond = document.querySelector(".crossbar .diamond");
  const journey = document.querySelector(".journey"), steps = $$(".journey li");
  const heads = $$("main section > h2");
  const bar = document.createElement("div"); bar.className = "scroll-progress"; bar.setAttribute("aria-hidden", "true"); document.body.prepend(bar);

  let ticking = false;
  function update() {
    ticking = false;
    const vh = innerHeight, y = scrollY, max = root.scrollHeight - vh;
    bar.style.setProperty("--sp", max > 0 ? clamp(y / max, 0, 1).toFixed(4) : 0);
    if (orbit && y < vh * 1.2) { orbit.style.translate = `0 ${(y * 0.1).toFixed(1)}px`; pitch.style.translate = `0 ${(y * -0.05).toFixed(1)}px`; pitch.style.opacity = clamp(1 - y / (vh * 0.9), 0.15, 1).toFixed(3); }
    for (const it of items) it.el.style.translate = it.fn(prog(it.ref, vh));
    if (diamond) { const p = prog(diamond.closest(".h-mark"), vh); diamond.style.rotate = `${(p * 60).toFixed(1)}deg`; diamond.style.translate = `0 ${(p * 18).toFixed(1)}px`; }
    if (journey) {
      const r = journey.getBoundingClientRect();
      const p = clamp((vh * 0.72 - r.top) / Math.max(r.height, 1), 0, 1);
      journey.style.setProperty("--p", p.toFixed(3));
      steps.forEach((li, i) => li.classList.toggle("on", p > (i + 0.2) / steps.length));
    }
  }
  const req = () => { if (!ticking) { ticking = true; requestAnimationFrame(update); } };
  addEventListener("scroll", req, { passive: true });
  addEventListener("resize", req);
  document.fonts?.ready.then(req);
  update();
})();
