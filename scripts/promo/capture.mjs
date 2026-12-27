// Operates the real app (dev server, demo data: ?mock) with mouse and keyboard and records each
// scene on a virtual clock: screenshots, pointer path, clicks, keys, camera and captions.
// promo.html plays the result, so pacing, texts and camera moves are edited here.
// Usage: node capture.mjs <chrome> <app-url> <out-dir> [scene,scene]
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { openPage, sleep } from "./cdp.mjs";
import { along } from "./motion.mjs";

const [chrome, app, out, only] = process.argv.slice(2);
const W = 1280, H = 720, SCALE = 2.5;
const SHOP = "/Users/demo/shop";
const FILE = "src/main/java/shop/CheckoutService.java";
const BASE = `${app}/?mock&lang=en&theme=dark&project=${SHOP}`;

class Recorder {
  t = 0; pos = [W * .62, H * .7];
  frames = []; moves = []; clicks = []; keys = []; cams = []; caps = [];
  constructor(name, page) { this.name = name; this.page = page; }

  /** Takes a screenshot at the current time; `fade` blends it in over that many seconds. */
  async snap(fade = 0) {
    await this.page.run((t) => { window.__clock = t * 1000; return new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))); }, this.t);
    await sleep(60);
    const img = await this.page.shot(93);
    if (this.last?.equals(img)) return;
    this.last = img;
    const file = `${this.name}-${String(this.frames.length).padStart(3, "0")}.jpg`;
    await writeFile(join(out, file), img);
    this.frames.push([this.t, file, fade]);
  }
  wait(s) { this.t += s; }
  /** Centre of the first visible element matching the selector (and containing the text). */
  async at(sel, text = "") {
    const find = (sel, text) => {
      const el = [...document.querySelectorAll(sel)].find((e) => e.textContent.includes(text) && e.getBoundingClientRect().width > 0);
      const r = el?.getBoundingClientRect();
      return r && [r.x + r.width / 2, r.y + r.height / 2];
    };
    for (let i = 0; i < 200; i++, await sleep(50)) { const p = await this.page.run(find, sel, text); if (p) return p; }
    throw new Error(`${this.name}: no element ${sel} "${text}"`);
  }
  async move(target, text, dur = .7) {
    const to = Array.isArray(target) ? target : await this.at(target, text);
    this.moves.push([this.t, dur, ...this.pos, ...to]);
    this.pos = to;
    this.t += dur;
    await this.mouse("mouseMoved");
    await this.snap(.1);
  }
  /** Drags from the pointer to a point; the app is recorded on the way. */
  async drag(to, dur = .9) {
    const from = this.pos, t0 = this.t, steps = Math.round(dur * 15);
    this.moves.push([t0, dur, ...from, ...to]);
    await this.mouse("mousePressed", { button: "left", clickCount: 1 });
    for (let i = 1; i <= steps; i++) {
      this.pos = along(from, to, i / steps);
      this.t = t0 + (dur * i) / steps;
      await this.mouse("mouseMoved", { button: "left", buttons: 1 });
      await this.snap();
    }
    await this.mouse("mouseReleased", { button: "left", clickCount: 1 });
    await this.snap(.1);
  }
  /** ⌘-scrolls at the pointer: the app's own zoom, recorded on the way. */
  async zoom(direction, steps, dur) {
    const level = "document.querySelector('.mermaid-zoom-level').textContent";
    for (let i = 0; i < steps; i++) {
      // Chrome divides the delta by the pixel ratio. It may drop an event: repeat until the app has zoomed.
      const before = await this.page.run(level);
      for (let tries = 0; (await this.page.run(level)) === before; tries++) {
        if (tries === 20) throw new Error(`${this.name}: the diagram doesn't zoom`);
        await this.mouse("mouseWheel", { deltaX: 0, deltaY: direction * 25 * SCALE, modifiers: 4 });
        await sleep(80);
      }
      this.t += dur / steps;
      await this.snap();
    }
  }
  mouse(type, extra = {}) { return this.page.send("Input.dispatchMouseEvent", { type, x: this.pos[0], y: this.pos[1], ...extra }); }
  async click(fade = .14) {
    this.wait(.12);
    this.clicks.push([this.t, ...this.pos]);
    for (const type of ["mousePressed", "mouseReleased"]) await this.mouse(type, { button: "left", clickCount: 1 });
    await sleep(350);
    this.wait(.08);
    await this.snap(fade);
  }
  async type(text, cps = 24) {
    for (const [i, c] of [...text].entries()) {
      await this.page.send("Input.insertText", { text: c });
      // A steady but not mechanical rhythm.
      this.t += (1 / cps) * (c === " " ? 1.5 : .75 + ((i * 7) % 5) * .125);
      await this.snap();
    }
  }
  /** Presses a key and shows its cap on screen. */
  async key(key, label, { keyCode, text, settle = 300, fade = .14, show = .9 } = {}) {
    this.keys.push([this.t, show, label]);
    await this.page.send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", key, code: key, text, windowsVirtualKeyCode: keyCode });
    await this.page.send("Input.dispatchKeyEvent", { type: "keyUp", key, code: key, windowsVirtualKeyCode: keyCode });
    await sleep(settle);
    this.wait(.08);
    await this.snap(fade);
  }
  /** Moves the camera to a point (default: whole window); 1 = the window fills the frame. */
  cam(x = W / 2, y = H / 2, zoom = .9, dur = .9) { this.cams.push([this.t, dur, x, y, zoom]); }
  cap(html, side = "left") { this.caps.push([this.t, html, side]); }
  data() { return { dur: this.t, frames: this.frames, moves: this.moves, clicks: this.clicks, keys: this.keys, cams: this.cams, caps: this.caps, start: this.start }; }
}

// ---------- Scenes ----------

const scenes = {
  // An agent gets a task, works, asks for permission and finishes.
  chat: { url: `${BASE}&view=agents&agent=a5&open=right:project&file=${FILE}`, async play(r) {
    await r.page.run(async () => {
      const { api } = await import("/src/lib/ipc.ts"), { get, set } = await import("/src/lib/store.ts"), { chatEvent } = await import("/src/features/agents/chatStore.ts");
      const full = await api.agentChat("a5");
      window.demo = {
        full,
        item: (item) => chatEvent({ type: "chatItem", id: "a5", item }),
        meta: (p) => chatEvent({ type: "chatMeta", id: "a5", meta: { ...full.meta, ...p } }),
        run: (p) => set({ runs: get().runs.map((x) => (x.id === "a5" ? { ...x, ...p } : x)) }),
      };
      api.agentChat = async () => ({ items: [], meta: { ...full.meta, busy: false, usage: { used: 9_000, size: 200_000 } } });
      api.agentChatSend = async (id, text) => { demo.item({ type: "user", id: "u1", at: Date.now(), steered: false, text }); demo.meta({ usage: { used: 12_000, size: 200_000 } }); demo.run({ status: "running", detail: "Thinking" }); };
      api.agentChatPermission = async (id, item, choice) => { demo.item({ ...full.items.find((x) => x.type === "permission"), choice }); demo.item({ ...full.items.find((x) => x.id === "i6"), status: "in_progress" }); demo.run({ status: "running", detail: "mvn -q test" }); };
      demo.run({ status: "idle", detail: null, title: "New session" });
      chatEvent({ type: "chatReset", id: "a5" });
    });
    await sleep(400);
    const item = (id, patch = {}) => r.page.run((id, patch) => demo.item({ ...demo.full.items.find((x) => x.id === id), ...patch }), id, patch);
    const plan = (done) => r.page.run((done) => { const p = demo.full.items.find((x) => x.type === "plan"); demo.item({ ...p, entries: p.entries.map((e, i) => ({ ...e, status: i < done ? "completed" : i === done ? "in_progress" : "pending" })) }); }, done);

    r.cam(); await r.snap();
    r.wait(.5);
    r.cap('Tell an agent <span class="lit">what you need.</span>', "right");
    r.cam(364, 560, 1.72, 1);
    await r.move("textarea"); await r.click();
    await r.type("Reject expired vouchers in the checkout and add a test.");
    r.wait(.25);
    await r.key("Enter", "↩", { keyCode: 13, text: "\r" });
    r.cam(400, 330, 1.45, 1);
    r.wait(.45); await plan(0); await r.snap(.15);
    r.cap('It works <span class="lit">next to your code.</span>', "right");
    r.wait(.45); await item("i3"); await plan(1); await r.snap(.15);
    r.wait(.35);
    const words = (await r.page.run(() => demo.full.items.find((x) => x.id === "i4").text)).split(" ");
    for (let n = 3; n < words.length + 3; n += 3) { await item("i4", { text: words.slice(0, n).join(" ") }); r.wait(.09); await r.snap(); }
    r.wait(.35); await item("i5"); await sleep(150); await plan(2); await r.snap(.18);
    r.wait(1.1); await item("i6"); await item("i7");
    await r.page.run(() => demo.run({ status: "needsInput", detail: "Waiting for approval: mvn -q test", title: "Voucher expiry check" })); await sleep(150); await r.snap(.18);
    r.cap('It asks <span class="lit">before it acts.</span>', "right");
    r.cam(364, 430, 1.72, .8);
    r.wait(.35); await r.move("button", "Allow", .8); r.wait(.25); await r.click();
    r.wait(.15); await r.move([470, 300], "", .6); await item("i6", { status: "completed" }); await plan(4);
    await item("done", { type: "agent", id: "i9", at: 0, text: "**Done.** Expired vouchers are rejected in `VoucherService.redeem`; `VoucherServiceTest` covers it." });
    await r.page.run(() => { demo.meta({ busy: false }); demo.run({ status: "done", detail: null }); }); await sleep(150); await r.snap(.18);
    r.wait(1.5);
  } },

  // Double Shift, a breakpoint, the debugger.
  code: { url: `${BASE}&view=classic&open=left:project&file=docs/architecture.md`, async play(r) {
    await r.page.run(async (FILE, SHOP) => {
      const { api } = await import("/src/lib/ipc.ts"), { set } = await import("/src/lib/store.ts"), { mockCall } = await import("/src/lib/mock.ts");
      set({ builds: [], tabs: [], activeTab: null });
      const hit = (scope, title, path, kind, line) => ({ scope, title, subtitle: path, path, kind, line, score: 1 });
      const all = [
        hit("symbols", "CheckoutService", FILE, "class", 8), hit("symbols", "checkout(Cart, Optional<String>)", FILE, "method", 17),
        hit("symbols", "CheckoutController", "src/main/java/shop/CheckoutController.java", "class", 12),
        hit("files", "CheckoutService.java", FILE), hit("files", "CheckoutController.java", "src/main/java/shop/CheckoutController.java"),
        hit("files", "CheckoutServiceTest.java", "src/test/java/shop/CheckoutServiceTest.java"), hit("files", "checkout.spec.ts", "web/e2e/checkout.spec.ts"),
      ];
      api.searchEverywhere = async (_, q) => all.filter((x) => x.title.toLowerCase().includes(q.toLowerCase()));
      let line = 18;
      const request = api.debugRequest;
      api.debugRequest = async (s, command, args) => {
        if (command === "next") { line++; mockCall("debug_start", { breakpoints: [] }); return {}; }
        const x = await request(s, command, args);
        if (command === "stackTrace") Object.assign(x.stackFrames[0], { line, source: { name: "CheckoutService.java", path: `${SHOP}/${FILE}` } });
        if (command === "variables" && line > 18) x.variables.push({ name: "total", value: "49.90", type: "java.math.BigDecimal", variablesReference: 0 });
        return x;
      };
    }, FILE, SHOP);
    await sleep(300);
    r.cam(); await r.snap();
    r.wait(.45);
    r.cap('Double Shift. <span class="lit">Find anything.</span>');
    await r.key("Shift", "⇧", { keyCode: 16, settle: 60, show: 1.1 }); r.wait(.1);
    await r.key("Shift", "⇧", { keyCode: 16, show: .92 });
    r.cam(640, 270, 1.6, .8); r.wait(.35);
    await r.type("checkout", 15);
    await r.at(".se-row.active", "CheckoutService"); await sleep(200); await r.snap(); r.wait(.5);
    await r.key("Enter", "↩", { keyCode: 13, text: "\r", settle: 500 });
    r.cam(620, 400, 1.6, .9); r.wait(.35);
    r.cap('Set a breakpoint. <span class="lit">Look inside.</span>', "right");
    const line = await r.at(".cm-lineNumbers .cm-gutterElement", "18"), gutter = await r.at(".cm-gutter-bp");
    await r.move([gutter[0], line[1]], "", .8); await r.click(.08);
    r.wait(.25); r.cam(780, 300, 1.4, .8);
    await r.move(".ib.debug", "", .8); await r.click(.1);
    await r.at(".cm-debug-line", "cart.total()"); await sleep(500); r.wait(.35); await r.snap(.16);
    r.cam(424, 440, 1.5, .9); r.wait(1.1);
    await r.key("F8", "F8", { keyCode: 119, settle: 900 }); await r.at(".cm-debug-line", "code.isPresent()"); await r.snap(); r.wait(.7);
    await r.key("F8", "F8", { keyCode: 119, settle: 900 }); await r.at(".cm-debug-line", "vouchers.find"); await r.snap(); r.wait(1.2);
  } },

  // The plan is reviewed and approved.
  specs: { url: `${BASE}&view=agents&spec=.hearth/specs/vouchers&open=right:commit`, async play(r) {
    await r.page.run(async () => {
      const { api } = await import("/src/lib/ipc.ts"), { reloadSpecs } = await import("/src/features/specs/specState.ts");
      const { specs, specStepApprove } = api;
      const approved = (s) => { Object.assign(s.kiss.planReview, { verdict: "approve", text: "Verdict: approve\n\n1. **minor** – Task 4: add a test for an expired code at the endpoint.\n" }); return s; };
      api.specs = async (...a) => (await specs(...a)).map(approved);
      api.specStepApprove = async (...a) => approved(await specStepApprove(...a));
      await reloadSpecs();
    });
    await sleep(300);
    r.cam(); await r.snap();
    r.wait(.35);
    r.cap('Specs first. <span class="lit">Then code.</span>', "right");
    r.cam(424, 318, 1.5, .9);
    await r.move("button", "Approve Plan", 1.1); r.wait(.4); await r.click(.2);
    r.wait(1.7);
  } },

  // A quick tour of the tool windows, opened from the stripes.
  tour: { url: `${BASE}&view=classic&open=left:project&file=${FILE}`, async play(r) {
    await r.page.run(async () => {
      const { api } = await import("/src/lib/ipc.ts");
      api.buildOutput = async () => "[INFO] Scanning for projects...\n[INFO] BUILD SUCCESS\nStarted ShopApplication in 3.2 seconds\n";
    });
    // Captions stay clear of the window that opens: right ones get theirs below, bottom ones above.
    const stops = [
      ["Spring", "Beans, endpoints, health.", "center"], ["Maven", "Maven goals.", "center"], ["Services", "Services and Docker.", "top"], ["CI/CD", "Pipelines.", "top"],
    ];
    r.cam(640, 360, .97, .01); await r.snap(); r.wait(.15);
    for (const [title, label, side] of stops) {
      await r.move(`.stripe-btn[title^="${title}"]`, "", .42);
      r.cap(`<span class="lit">${label}</span>`, side);
      await r.click(.12); await sleep(450); await r.snap(.1);
      r.wait(.62);
    }
    r.wait(.1);
  } },

  // The architecture diagram: opened, laid out sideways, a service focused and moved.
  arch: { url: `${BASE}&view=classic&size=right:860&file=${FILE}`, async play(r) {
    r.cam(); await r.snap(); r.wait(.35);
    r.cap('See <span class="lit">how it fits together.</span>');
    await r.move('.stripe-btn[title="More Tool Windows"]', "", .6); await r.click();
    await r.move('[role=menuitem], .menu-item', "Architecture", .4); await r.click(.18); await r.at(".arch-node", "Orders"); await sleep(400); await r.snap(.18);
    r.wait(.35);
    r.cam(860, 450, 1.6, 1.1);
    await r.move(".arch-node", "Orders", .6);
    await r.zoom(-1, 14, .8);
    r.wait(.3);
    await r.move(".arch-node", "API gateway", .5); await sleep(200); await r.snap(.15); r.wait(.7);
    const [x, y] = await r.at(".arch-node", "Payments");
    await r.move([x, y], "", .5); r.wait(.15);
    await r.drag([x + 24, y + 75], .9);
    r.wait(1.1);
  } },

  // The test pyramid: the shape first, then the tests behind a level.
  tests: { url: `${BASE}&view=classic&size=bottom:500&file=${FILE}`, async play(r) {
    r.cam(); await r.snap(); r.wait(.25);
    await r.move('.stripe-btn[title^="Tests"]', "", .6); await r.click(.12); await r.at(".tab", "Test Pyramid"); await sleep(300); await r.snap(.12);
    r.cap('Your test pyramid, <span class="lit">from the sources.</span>', "right");
    await r.move("[role=tab], .tab", "Test Pyramid", .45);
    r.cam(338, 372, 1.85, 1);
    await r.click(.16); r.wait(1.9);
    r.cap('Pick a level. <span class="lit">See its tests.</span>', "right");
    r.cam(470, 380, 1.32, .9);
    await r.move(".pyr-row", "Unit", .7); await r.click(.14); r.wait(.8);
    await r.move(".pyr-row", "System", .45); await r.click(.14); r.wait(1.5);
  } },
};

await mkdir(out, { recursive: true });
if (only) for (const name of Object.keys(scenes)) if (!only.split(",").includes(name)) delete scenes[name];
async function record(name, { url, play }) {
  const page = await openPage(chrome, { width: W, height: H, scale: SCALE });
  try {
    // The demo's clock follows the recording, so "42s ago" doesn't jump; no blinking, no transitions.
    await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `(() => {
      const D = Date, start = D.now(); window.__clock = 0;
      window.Date = class extends D { constructor(...a) { a.length ? super(...a) : super(start + window.__clock); } static now() { return start + window.__clock; } };
      addEventListener("DOMContentLoaded", () => { const s = document.createElement("style"); s.textContent = "*,*::before,*::after{transition:none!important;animation:none!important}.cm-cursorLayer{animation:none!important}"; document.head.append(s); });
    })()` });
    await page.goto(url);
    await page.until("!!document.querySelector('.run-widget .ib')", `${name}: app start`, 40_000);
    await sleep(1500);
    const r = new Recorder(name, page);
    r.start = r.pos;
    await play(r);
    return [name, r.data()];
  } finally {
    await page.close();
  }
}

// Three browsers at a time: more slow each other down. All of them finish before an error is reported.
const queue = Object.entries(scenes), recorded = [], errors = [];
await Promise.all([1, 2, 3].map(async () => {
  for (let next; !errors.length && (next = queue.shift());) await record(...next).then((x) => recorded.push(x), (e) => errors.push(e));
}));
if (errors.length) throw errors[0];
await writeFile(join(out, "recording.js"), `window.RECORDING = ${JSON.stringify(Object.fromEntries(recorded))};\n`);
for (const [name, s] of recorded) console.log(`${name}: ${s.dur.toFixed(1)} s, ${s.frames.length} images`);
