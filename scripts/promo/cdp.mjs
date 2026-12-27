// A headless Chrome page driven over the DevTools protocol, without dependencies.
import { spawn } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export async function openPage(chrome, { width, height, scale = 1 }) {
  const profile = await mkdtemp(join(tmpdir(), "hide-promo-"));
  const browser = spawn(chrome, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
    "--no-first-run", "--hide-scrollbars", "--allow-file-access-from-files", `--window-size=${width},${height}`, "about:blank"], { stdio: "ignore" });
  const close = async () => {
    const gone = browser.exitCode === null ? new Promise((r) => browser.once("exit", r)) : null;
    browser.kill();
    await gone;
    await rm(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  };
  try {
    let target;
    for (let i = 0; i < 150 && !target; i++) {
      await sleep(100);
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
      const m = JSON.parse(data), p = pending.get(m.id);
      if (!p) return;
      pending.delete(m.id);
      m.error ? p.fail(new Error(m.error.message)) : p.ok(m.result);
    };
    ws.onclose = () => { for (const p of pending.values()) p.fail(new Error("Chrome closed the connection")); };
    const send = (method, params = {}) => new Promise((ok, fail) => {
      pending.set(++id, { ok, fail });
      ws.send(JSON.stringify({ id, method, params }));
    });
    /** Evaluates an expression, or calls a function with JSON arguments, in the page. */
    const run = async (code, ...args) => {
      const expression = typeof code === "function" ? `(${code})(${args.map((a) => JSON.stringify(a)).join(",")})` : code;
      const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
      return r.result.value;
    };
    const until = async (code, what = code, ms = 20_000) => {
      for (const end = Date.now() + ms; Date.now() < end; await sleep(50)) if (await run(code).catch(() => false)) return;
      throw new Error(`Timed out: ${what}`);
    };
    const shot = async (quality = 95) => Buffer.from((await send("Page.captureScreenshot", { format: "jpeg", quality })).data, "base64");
    await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: false });
    return { send, run, until, shot, close, goto: (url) => send("Page.navigate", { url }) };
  } catch (e) {
    await close();
    throw e;
  }
}
