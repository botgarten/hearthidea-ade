// Steps promo.html through headless Chrome and writes the frames as JPEGs to a directory.
// Usage: node render.mjs <chrome> <recording-dir> <out-dir> [fps] [part/parts | comma-separated seconds]
// "0/4" renders the first quarter of the frames, so that several processes can share the work.
import { writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { openPage } from "./cdp.mjs";

const [chrome, recording, outDir, fpsArg = "30", only = "0/1"] = process.argv.slice(2);
const fps = Number(fpsArg);
const page = await openPage(chrome, { width: 1920, height: 1080 });
try {
  const url = pathToFileURL(join(import.meta.dirname, "promo.html"));
  url.search = new URLSearchParams({ render: "", rec: pathToFileURL(resolve(recording)).href });
  await page.goto(url.href);
  await page.until("document.readyState === 'complete' && !!window.ready", "promo.html");
  await page.run("window.ready");
  let times;
  if (only.includes("/")) {
    const [part, parts] = only.split("/").map(Number), total = Math.round((await page.run("DURATION")) * fps);
    const from = Math.floor((total * part) / parts), to = Math.floor((total * (part + 1)) / parts);
    times = Array.from({ length: to - from }, (_, i) => [from + i, (from + i) / fps]);
  } else times = only.split(",").map((t, i) => [i, Number(t)]);
  for (const [i, t] of times) {
    await page.run(`seek(${t})`);
    await writeFile(join(outDir, `${String(i).padStart(5, "0")}.jpg`), await page.shot());
  }
} finally {
  await page.close();
}
