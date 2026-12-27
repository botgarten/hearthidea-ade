// Steps promo.html through headless Chrome and writes the frames as JPEGs to a directory.
// Usage: node render.mjs <chrome> <out-dir> [fps] [part/parts | comma-separated seconds]
// "0/4" renders every fourth frame, so that several processes can share the work.
import { spawn } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const [chrome, outDir, fpsArg = "30", only] = process.argv.slice(2);
const fps = Number(fpsArg);
const page = pathToFileURL(join(import.meta.dirname, "promo.html")).href + "?render";
const profile = await mkdtemp(join(tmpdir(), "hide-promo-"));
const browser = spawn(chrome, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
  "--no-first-run", "--hide-scrollbars", "--allow-file-access-from-files", "--force-device-scale-factor=1",
  "--window-size=1920,1080", page], { stdio: "ignore" });

try {
  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await new Promise((r) => setTimeout(r, 100));
    try {
      const port = (await readFile(join(profile, "DevToolsActivePort"), "utf8")).split("\n")[0];
      target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((x) => x.type === "page");
    } catch { /* Chrome is still starting */ }
  }
  if (!target) throw new Error("Chrome did not start");

  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((ok, fail) => { ws.onopen = ok; ws.onerror = fail; });
  const pending = new Map();
  let id = 0;
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    const p = pending.get(m.id);
    if (!p) return;
    pending.delete(m.id);
    m.error ? p.fail(new Error(m.error.message)) : p.ok(m.result);
  };
  const send = (method, params = {}) => new Promise((ok, fail) => {
    pending.set(++id, { ok, fail });
    ws.send(JSON.stringify({ id, method, params }));
  });
  const run = async (expression) => {
    const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };

  await send("Emulation.setDeviceMetricsOverride", { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });
  while (!(await run("document.readyState === 'complete' && !!window.ready"))) await new Promise((r) => setTimeout(r, 50));
  await run("window.ready");
  const [part, parts] = only?.includes("/") ? only.split("/").map(Number) : [0, 1];
  const times = only && !only.includes("/") ? only.split(",").map(Number)
    : Array.from({ length: Math.round((await run("DURATION")) * fps) }, (_, i) => i / fps);
  for (const [i, t] of times.entries()) {
    if (i % parts !== part) continue;
    await run(`seek(${t})`);
    const { data } = await send("Page.captureScreenshot", { format: "jpeg", quality: 95 });
    await writeFile(join(outDir, `${String(i).padStart(5, "0")}.jpg`), Buffer.from(data, "base64"));
  }
  ws.close();
} finally {
  const gone = new Promise((r) => browser.once("exit", r));
  browser.kill();
  await gone;
  await rm(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
