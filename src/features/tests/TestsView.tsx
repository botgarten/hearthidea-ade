import { useEffect, useMemo, useRef, useState } from "react";
import { api, type BuildRunView, type BuildTask, type LevelStats, type PyramidHint, type PyramidShape, type TestCase, type TestKind, type TestLevel, type TestPurpose, type TestPyramid, type TestReport } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { attempt, notify, onFiles, openFile, sendToAgent, showToolWindow } from "../../lib/actions";
import { lastProfile, useBuildProjects } from "../run/buildState";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton, Split, cx, useMenu, type IconName } from "../../ui";
import { useT } from "../../lib/i18n";

const ICON = { passed: "test-passed", failed: "test-failed", error: "test-error", skipped: "test-ignored" } as const;
/** Scope, from the developer's view (unit) to the user's (system). */
const LEVELS: TestLevel[] = ["unit", "component", "integration", "system"];
const LEVEL_LABEL: Record<TestLevel, string> = { unit: "Unit", component: "Component", integration: "Integration", system: "System" };
const LEVEL_SHORT: Record<TestLevel, string> = { unit: "UNIT", component: "COMP", integration: "IT", system: "SYS" };
const LEVEL_HINT: Record<TestLevel, string> = {
  unit: "One function or class, dependencies replaced by test doubles.",
  component: "One component with its own collaborators: a rendered UI component, a Spring slice, a module.",
  integration: "Components together with real dependencies: database, HTTP, messaging.",
  system: "The whole application, driven like a user does (browser, API, CLI).",
};
const PURPOSES: TestPurpose[] = ["functional", "performance", "reliability", "security", "usability"];
const PURPOSE_LABEL: Record<TestPurpose, string> = { functional: "Correctness", performance: "Performance", reliability: "Reliability", security: "Security", usability: "Usability" };
const KIND_LABEL: Record<TestKind, string> = { smoke: "Smoke", acceptance: "Acceptance", contract: "Contract", snapshot: "Snapshot", property: "Property-based" };
const fmtTime = (s: number) => (s < 1 ? `${Math.round(s * 1000)} ms` : s < 120 ? `${s.toFixed(1)} s` : `${Math.round(s / 60)} min`);

const SHAPE: Record<PyramidShape, { title: string; text: string; icon: IconName; tone: "ok" | "warn" | "bad" | "none" }> = {
  pyramid: { title: "Healthy pyramid", text: "Many fast unit tests, fewer integration tests and a few system tests on top.", icon: "success", tone: "ok" },
  unitOnly: { title: "Unit tests only", text: "Each part works on its own, but nothing checks that the parts work together or that the system works for its users.", icon: "warning", tone: "warn" },
  hourglass: { title: "Hourglass", text: "Unit and system tests, but too few integration tests in between. Failures show up late and are hard to locate.", icon: "warning", tone: "warn" },
  trophy: { title: "Testing trophy", text: "Integration tests dominate. A valid strategy for UI and service code; keep an eye on their run time.", icon: "info", tone: "ok" },
  iceCreamCone: { title: "Ice-cream cone", text: "More system than unit and component tests: slow, brittle feedback. Move checks down the pyramid.", icon: "error", tone: "bad" },
  empty: { title: "No tests found", text: "No test sources were recognised. Adjust the levels in .hearth/tests.json if your project uses other conventions.", icon: "info", tone: "none" },
};

const TESTS_JSON = `{
  "levels": {
    "system": ["e2e/**", "**/*.cy.ts"],
    "integration": ["**/*IT.java", "src/integrationTest/**"],
    "component": [],
    "unit": []
  },
  "purposes": {
    "performance": ["load/**"],
    "security": [],
    "reliability": [],
    "usability": []
  },
  "ignore": ["**/fixtures/**"]
}
`;

function hintText(h: PyramidHint, t: (s: string) => string) {
  switch (h.code) {
    case "noUnit": return t("No unit tests: every check needs the slower, larger test setups.");
    case "noIntegration": return t("No integration tests: nothing checks that components work together with real dependencies (database, HTTP, messaging).");
    case "noSystem": return t("No system tests: no test walks through the application the way a user does.");
    case "topHeavy": return t("More system than integration tests: the middle of the pyramid is thin.");
    case "onlyFunctional": return t("Only correctness is tested: no performance, reliability, security or usability tests were found.");
    case "notRun": return `${t(LEVEL_LABEL[h.level])}: ${t("tests found in the sources, but no report. Run them to see results here.")}`;
    case "failing": return `${t(LEVEL_LABEL[h.level])}: ${h.count} ${t("failing")}`;
  }
}

/** The pyramid as centered bars, unit at the bottom; the width is the number of tests. */
function PyramidChart({ p, onPick, picked }: { p: TestPyramid; onPick: (l: TestLevel | null) => void; picked: TestLevel | null }) {
  const t = useT();
  const useSources = p.levels.some((l) => l.tests > 0);
  const value = (l: LevelStats) => (useSources ? l.tests : l.reported);
  const max = Math.max(1, ...p.levels.map(value));
  const total = p.levels.reduce((a, l) => a + value(l), 0) || 1;
  return (
    <div className="pyr-figure">
      <div className="pyr-role" aria-hidden>
        <span>{t("User")}</span><span className="pyr-role-line" /><span>{t("Tester")}</span><span className="pyr-role-line" /><span>{t("Developer")}</span>
      </div>
      <div className="pyr-chart" role="list" aria-label={t("Test pyramid")}>
        {[...LEVELS].reverse().map((lvl) => {
          const l = p.levels.find((x) => x.level === lvl)!;
          const v = value(l);
          const share = Math.round((100 * v) / total);
          return (
            <button key={lvl} role="listitem" className={cx("pyr-row", picked === lvl && "selected")} onClick={() => onPick(picked === lvl ? null : lvl)}
              title={`${t(LEVEL_LABEL[lvl])}: ${t(LEVEL_HINT[lvl])}\n${v} ${t("tests")} (${share}%) · ${l.files} ${t("files")}${l.reported ? ` · ${l.reported} ${t("run")}, ${l.failed} ${t("failed")}` : ""}`}>
              <span className="pyr-label">{t(LEVEL_LABEL[lvl])}</span>
              <span className="pyr-track">
                {v > 0 ? <span className="pyr-bar" style={{ width: `max(6px, ${(100 * v) / max}%)` }} /> : <span className="pyr-missing">{t("none")}</span>}
              </span>
              <span className="pyr-value">{v > 0 ? <>{v}<span className="subtle"> · {share}%</span></> : ""}</span>
            </button>
          );
        })}
        <div className="pyr-axis subtle small">{useSources ? t("Tests in the sources") : t("Tests in the reports")}</div>
      </div>
    </div>
  );
}

/** Scope × purpose: which levels test which quality. Shade grows with the number of tests. */
function Matrix({ p, pick, picked }: { p: TestPyramid; pick: (l: TestLevel, x: TestPurpose | null) => void; picked: { level: TestLevel | null; purpose: TestPurpose | null } }) {
  const t = useT();
  const max = Math.max(1, ...p.matrix.map((c) => c.tests));
  return (
    <table className="pyr-matrix">
      <caption className="subtle small">{t("Scope × purpose: tests per level and quality")}</caption>
      <thead>
        <tr><th />{PURPOSES.map((x) => <th key={x} scope="col">{t(PURPOSE_LABEL[x])}</th>)}</tr>
      </thead>
      <tbody>
        {[...LEVELS].reverse().map((lvl) => (
          <tr key={lvl}>
            <th scope="row">{t(LEVEL_LABEL[lvl])}</th>
            {PURPOSES.map((x) => {
              const c = p.matrix.find((m) => m.level === lvl && m.purpose === x);
              const n = c?.tests ?? 0;
              const on = picked.level === lvl && picked.purpose === x;
              return (
                <td key={x}>
                  <button className={cx("pyr-cell", !n && "zero", on && "selected")} disabled={!n}
                    style={n ? { ["--w" as string]: `${Math.round(18 + 62 * Math.sqrt(n / max))}%` } : undefined}
                    title={`${t(LEVEL_LABEL[lvl])} · ${t(PURPOSE_LABEL[x])}: ${n} ${t("tests")} ${t("in")} ${c?.files ?? 0} ${t("files")}`}
                    onClick={() => pick(lvl, on ? null : x)}>
                    {n || "·"}
                  </button>
                </td>
              );
            })}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function PyramidPane({ report, root }: { report: TestReport; root: string }) {
  const t = useT();
  const p = report.pyramid!;
  const [picked, setPicked] = useState<{ level: TestLevel | null; purpose: TestPurpose | null; kind: TestKind | null }>({ level: null, purpose: null, kind: null });
  const shape = SHAPE[p.shape];
  const files = (report.files ?? []).filter((f) => (!picked.level || f.level === picked.level) && (!picked.purpose || f.purpose === picked.purpose) && (!picked.kind || f.kinds.includes(picked.kind)));
  const filterLabel = [picked.level && t(LEVEL_LABEL[picked.level]), picked.purpose && t(PURPOSE_LABEL[picked.purpose]), picked.kind && t(KIND_LABEL[picked.kind])].filter(Boolean).join(" · ");
  const configure = async () => {
    const exists = await api.read(root, ".hearth/tests.json").then(() => true).catch(() => false);
    if (!exists) {
      await api.create(root, ".hearth", true).catch(() => {});
      const ok = await attempt(() => api.write(root, ".hearth/tests.json", TESTS_JSON).then(() => true), t("Can't create .hearth/tests.json"));
      if (!ok) return;
    }
    openFile(".hearth/tests.json");
  };
  const ask = () => {
    const lines = p.levels.map((l) => `- ${LEVEL_LABEL[l.level]}: ${l.tests} tests in ${l.files} files${l.reported ? `, ${l.reported} run, ${l.failed} failing` : ""}`);
    const quality = PURPOSES.map((x) => `${PURPOSE_LABEL[x]} ${p.matrix.filter((c) => c.purpose === x).reduce((a, c) => a + c.tests, 0)}`).join(", ");
    sendToAgent(
      `Our test pyramid (scope: unit → component → integration → system) currently looks like this (shape: ${SHAPE[p.shape].title}):\n${lines.join("\n")}\n` +
      `Tests by purpose: ${quality}.\n\n` +
      `Findings:\n${p.hints.map((h) => `- ${hintText(h, (s) => s)}`).join("\n") || "- none"}\n\n` +
      `Propose and write the most valuable missing tests to balance the pyramid. Prefer integration tests where components meet real dependencies, ` +
      `keep system tests to the critical user journeys, consider non-functional tests where risk is high, and follow the project's existing test conventions and frameworks.`,
    );
  };
  return (
    <Split dir="h" initial={520} min={340} storageKey="tests-pyramid">
      <div className="pyr-pane">
        <div className={cx("pyr-verdict", `tone-${shape.tone}`)}>
          <Icon name={shape.icon} />
          <div className="col">
            <b>{t(shape.title)}</b>
            <span className="subtle">{t(shape.text)}</span>
          </div>
        </div>
        <PyramidChart p={p} picked={picked.level} onPick={(level) => setPicked({ level, purpose: null, kind: null })} />
        <table className="table pyr-table">
          <thead>
            <tr><th>{t("Scope")}</th><th>{t("Files")}</th><th>{t("Tests")}</th><th>{t("Run")}</th><th>{t("Failed")}</th><th>{t("Skipped")}</th><th>{t("Time")}</th></tr>
          </thead>
          <tbody>
            {[...LEVELS].reverse().map((lvl) => {
              const l = p.levels.find((x) => x.level === lvl)!;
              return (
                <tr key={lvl} className={cx(picked.level === lvl && !picked.purpose && "sel")} onClick={() => setPicked({ level: picked.level === lvl ? null : lvl, purpose: null, kind: null })}>
                  <td title={t(LEVEL_HINT[lvl])}>{t(LEVEL_LABEL[lvl])}</td><td>{l.files}</td><td>{l.tests}</td><td>{l.reported || "—"}</td>
                  <td>{l.failed ? <span className="row"><Icon name="test-failed" />{l.failed}</span> : l.reported ? 0 : "—"}</td>
                  <td>{l.reported ? l.skipped : "—"}</td><td>{l.reported ? fmtTime(l.time) : "—"}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <Matrix p={p} picked={picked} pick={(level, purpose) => setPicked({ level: purpose ? level : null, purpose, kind: null })} />
        <div className="pyr-kinds">
          <span className="subtle small">{t("Test types")}</span>
          {p.kinds.map((k) => (
            <button key={k.kind} className={cx("chip button", picked.kind === k.kind && "selected", !k.tests && "pyr-kind-zero")} disabled={!k.tests}
              title={`${k.tests} ${t("tests")} ${t("in")} ${k.files} ${t("files")}`}
              onClick={() => setPicked({ level: null, purpose: null, kind: picked.kind === k.kind ? null : k.kind })}>
              {t(KIND_LABEL[k.kind])}<span className="subtle">{k.tests}</span>
            </button>
          ))}
        </div>
        {p.hints.length > 0 && (
          <ul className="pyr-hints">
            {p.hints.map((h, i) => (
              <li key={i}><Icon name={h.code === "failing" ? "test-failed" : h.code === "notRun" ? "test-pending" : "warning"} /><span>{hintText(h, t)}</span></li>
            ))}
          </ul>
        )}
        <div className="row wrap pyr-actions">
          <button className="link" onClick={ask}><Icon name="ai" /> {t("Ask Agent to Balance the Pyramid")}</button>
          <button className="link" onClick={configure}><Icon name="settings" /> {p.configured ? t("Edit Test Levels…") : t("Configure Test Levels…")}</button>
        </div>
      </div>
      <div className="col fill">
        <div className="pyr-files-head subtle small">
          <span className="ellipsis">{filterLabel || t("All tests")} · {files.length} {t("test files")}</span>
          {filterLabel && <button className="link" onClick={() => setPicked({ level: null, purpose: null, kind: null })}>{t("Show all")}</button>}
        </div>
        <div className="tree fill tests-files" role="tree">
          {files.map((f) => (
            <div key={f.path} className="tree-row" onDoubleClick={() => openFile(f.path)}
              title={`${f.path}\n${t("Scope")}: ${t(LEVEL_LABEL[f.level])} (${f.reason})\n${t("Purpose")}: ${t(PURPOSE_LABEL[f.purpose])}${f.kinds.length ? `\n${f.kinds.map((k) => t(KIND_LABEL[k])).join(", ")}` : ""}`}>
              <span className={cx("lvl-tag", `lvl-${f.level}`)}>{LEVEL_SHORT[f.level]}</span>
              <span className="label">{f.path.split("/").pop()}</span>
              {f.purpose !== "functional" && <span className="lvl-tag">{t(PURPOSE_LABEL[f.purpose])}</span>}
              <span className="detail">{f.path.split("/").slice(0, -1).join("/")}</span>
              <span className="count">{f.tests}</span>
            </div>
          ))}
          {!files.length && <Empty title={t("No test files")} />}
        </div>
      </div>
    </Split>
  );
}

/** A test task: Maven/Gradle/Go/npm/make tasks named "test". */
const isTestTask = (task: BuildTask) => task.kind === "task" && /:test$/.test(task.id);
/** A build run that runs tests (a test task, or a Maven goal line with `test`/`verify`). */
const isTestRun = (r: BuildRunView) => isTestTask(r.task) || (r.task.tool === "Maven" && r.task.argv.some((a) => a === "test" || a === "verify"));
/** Maven module of a Surefire report (`module/target/surefire-reports/TEST-….xml` → `module`). */
function surefireModule(file: string): string | null {
  const m = /^(?:(.*)\/)?target\/surefire-reports\//.exec(file);
  return m ? (m[1] ?? "") : null;
}

/** Tests tool window: test pyramid (unit, integration, end-to-end), JUnit-style reports and coverage. */
export default function TestsView() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [report, setReport] = useState<TestReport | null>(null);
  const [showPassed, setShowPassed] = useState(true);
  const [sel, setSel] = useState<TestCase | null>(null);
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  // `?tests=pyramid` opens a tab directly (design fixtures).
  const [tab, setTab] = useState<"pyramid" | "results" | "coverage" | null>(() => (new URLSearchParams(location.search).get("tests") as "pyramid" | null) || null);
  const [level, setLevel] = useState<TestLevel | "all">("all");
  const load = () => api.testReport(root).then(setReport).catch(() => setReport({ suites: [], coverage: [] }));
  useEffect(() => {
    load();
    return onFiles((paths) => paths.some((p) => /(surefire|failsafe|test-results|coverage|jacoco|lcov|cover\.out|\.xml$|tests\.json$|[._-](test|spec|it|cy)\.|Test\.|IT\.|_test\.)/.test(p)) && load());
  }, [root]);
  // Results first when there are reports, else the pyramid from the sources.
  const current = tab ?? (report?.suites.length ? "results" : "pyramid");
  const cases = useMemo(() => report?.suites.flatMap((s) => s.cases) ?? [], [report]);
  const totals = useMemo(() => {
    const c = cases.filter((x) => level === "all" || x.level === level);
    return { all: c.length, failed: c.filter((x) => x.outcome === "failed" || x.outcome === "error").length, skipped: c.filter((x) => x.outcome === "skipped").length, time: c.reduce((a, x) => a + x.time, 0) };
  }, [cases, level]);
  const perLevel = useMemo(() => Object.fromEntries(LEVELS.map((l) => [l, cases.filter((c) => c.level === l).length])) as Record<TestLevel, number>, [cases]);
  const jump = (c: TestCase) => {
    const m = c.details?.match(/\(([\w$]+\.(?:java|kt|go|ts|js|py)):(\d+)\)/) ?? c.details?.match(/([\w/.-]+\.(?:go|ts|js|py|rs)):(\d+)/);
    if (m) openFile(m[1].includes("/") ? m[1] : `${c.className.replace(/\./g, "/").replace(/\/[^/]+$/, "")}/${m[1]}`, Number(m[2]));
  };
  const failing = cases.filter((c) => c.outcome === "failed" || c.outcome === "error");

  // ---------- Running tests (in the build sandbox, console in Run) ----------
  const menu = useMenu();
  const { projects } = useBuildProjects();
  const testTasks = useMemo(() => projects.flatMap((p) => p.tasks.filter(isTestTask).map((task) => ({ task, project: p }))), [projects]);
  const running = useStore((s) => s.builds.filter((b) => b.root === root && b.state.state === "running" && isTestRun(b)));
  const wasRunning = useRef(false);
  useEffect(() => {
    // Reports can land after the file watcher's batch; reload once the run ends.
    if (wasRunning.current && !running.length) load();
    wasRunning.current = running.length > 0;
  }, [running.length]);
  const started = (id: string | undefined | null) => {
    if (!id) return;
    set({ activeBuild: id });
    setTab("results");
  };
  const startTask = async (task: BuildTask) => started(await attempt(() => api.buildStart(root, task.id, lastProfile(task.id)), t("Can't start the tests")));
  const runTests = (e: React.MouseEvent) => {
    if (!testTasks.length) return notify("info", t("No test task found"), t("HearthIDEA runs the test task of Maven, Gradle, Go, npm (\"test\" script) or make."));
    if (testTasks.length === 1) return startTask(testTasks[0].task);
    menu(e, testTasks.map(({ task, project }) => ({ label: `${project.name || project.path || "/"} · ${task.title}`, icon: "run-play" as IconName, run: () => startTask(task) })));
  };
  // Failed Surefire classes per Maven module: `mvn test -Dtest=A,B`.
  const failedMaven = useMemo(() => {
    const byModule = new Map<string, Set<string>>();
    for (const s of report?.suites ?? []) {
      const mod = surefireModule(s.file);
      if (mod === null) continue;
      for (const c of s.cases) {
        if (c.outcome !== "failed" && c.outcome !== "error") continue;
        if (!/^[\w$.]+$/.test(c.className)) continue;
        byModule.set(mod, (byModule.get(mod) ?? new Set()).add(c.className));
      }
    }
    return [...byModule.entries()];
  }, [report]);
  const rerunFailed = async () => {
    for (const [mod, classes] of failedMaven) {
      const goals = `test -Dtest=${[...classes].join(",")} -Dsurefire.failIfNoSpecifiedTests=false`;
      started(await attempt(() => api.mavenRun(root, mod, goals, { profiles: [], offline: false, skipTests: false }), t("Can't start the tests")));
    }
  };

  const actions = (
    <>
      {running.length ? (
        <IconButton icon="stop" tone="danger" title={t("Stop Tests")} onClick={() => running.forEach((r) => api.buildStop(r.id).catch(() => {}))} />
      ) : (
        <IconButton icon="run-all" tone="success" title={testTasks.length > 1 ? t("Run Tests…") : t("Run Tests")} onClick={runTests} />
      )}
      <IconButton icon="rerun" title={t("Rerun Failed Tests")} disabled={!failedMaven.length || running.length > 0} onClick={rerunFailed} />
      <IconButton icon="refresh" title={t("Reload Reports")} onClick={load} />
      <IconButton icon="show-passed" title={t("Show Passed")} pressed={showPassed} onClick={() => setShowPassed(!showPassed)} />
      <IconButton icon="ai" title={t("Fix Failing Tests with Agent")} disabled={!failing.length} onClick={() => {
        sendToAgent(`These tests fail. Find the cause and fix it:\n${failing.slice(0, 10).map((c) => `- [${LEVEL_LABEL[c.level]}] ${c.className}.${c.name}: ${c.message ?? ""}`).join("\n")}`);
      }} />
    </>
  );
  const tabs = [
    { id: "pyramid" as const, label: t("Test Pyramid") },
    { id: "results" as const, label: t("Test Results") },
    { id: "coverage" as const, label: t("Coverage") },
  ];
  return (
    <ToolWindow id="tests" title={t("Tests")} actions={actions} tabs={{ items: tabs, value: current, onChange: setTab }}>
      {!report ? <div className="fill" /> : current === "pyramid" ? (
        report.pyramid ? <PyramidPane report={report} root={root} /> : <Empty title={t("No test sources found")} />
      ) : current === "results" ? (
        !report.suites.length ? (
          <Empty title={running.length ? t("Running tests…") : t("No test reports found")}>
            <span className="subtle">{t("Run your tests (Maven, Gradle, Go, Jest/Vitest/Playwright with JUnit reporter); reports are picked up automatically.")}</span>
            {!running.length && testTasks.length > 0 && <button className="btn" style={{ marginTop: 8 }} onClick={runTests}>{t("Run Tests")}</button>}
          </Empty>
        ) : (
          <Split dir="h" initial={420} min={240} storageKey="tests">
            <div className="col fill">
              {running.length > 0 && (
                <div className="banner">
                  <Icon name="refresh" className="spin" />
                  <span className="grow ellipsis">{t("Running tests…")} {running.map((r) => r.task.title).join(", ")}</span>
                  <button className="link" onClick={() => showToolWindow("run")}>{t("Show Console")}</button>
                </div>
              )}
              <div className={cx("banner", totals.failed ? "error" : undefined)}>
                <Icon name={totals.failed ? "test-failed" : "test-passed"} />
                <span className="grow">
                  {totals.failed ? `${totals.failed} ${t("failed")}, ` : ""}{totals.all - totals.failed - totals.skipped} {t("passed")}
                  {totals.skipped ? `, ${totals.skipped} ${t("ignored")}` : ""} · {totals.time.toFixed(2)} s
                </span>
              </div>
              <div className="lvl-filter" role="radiogroup" aria-label={t("Test level")}>
                {(["all", ...LEVELS] as const).map((l) => (
                  <button key={l} role="radio" aria-checked={level === l} className={cx("chip button", level === l && "selected")} onClick={() => setLevel(l)}>
                    {l === "all" ? t("All") : t(LEVEL_LABEL[l])}<span className="subtle">{l === "all" ? cases.length : perLevel[l]}</span>
                  </button>
                ))}
              </div>
              <div className="tree fill" role="tree">
                {report.suites.map((s) => {
                  const shown = s.cases.filter((c) => (showPassed || c.outcome !== "passed") && (level === "all" || c.level === level));
                  if (!shown.length) return null;
                  return (
                    <div key={s.id} role="group">
                      <div className="tree-row" onClick={() => setCollapsed((c) => { const x = new Set(c); x.has(s.id) ? x.delete(s.id) : x.add(s.id); return x; })}>
                        <Icon name={collapsed.has(s.id) ? "chevron-right" : "chevron-down"} size={14} />
                        <Icon name={s.failed ? "test-failed" : "test-passed"} />
                        <span className="ellipsis">{s.name}</span>
                        <span className={cx("lvl-tag", `lvl-${s.level}`)} title={t(LEVEL_LABEL[s.level])}>{LEVEL_SHORT[s.level]}</span>
                        <span className="subtle small">{s.cases.length}</span>
                      </div>
                      {!collapsed.has(s.id) && shown.map((c) => (
                        <div key={c.id} className={cx("tree-row", sel?.id === c.id && "selected")} style={{ paddingLeft: 40 }} onClick={() => setSel(c)} onDoubleClick={() => jump(c)}>
                          <Icon name={ICON[c.outcome]} />
                          <span className="ellipsis grow">{c.name}</span>
                          <span className="subtle small">{fmtTime(c.time)}</span>
                        </div>
                      ))}
                    </div>
                  );
                })}
              </div>
            </div>
            <div className="col fill">
              {!sel ? <Empty title={t("Select a test")} /> : (
                <pre className="console wrap selectable">
                  <div className={sel.outcome === "passed" ? "ok" : sel.outcome === "skipped" ? "sys" : "err"}>{sel.className}.{sel.name}</div>
                  <div className="sys">{t(LEVEL_LABEL[sel.level])}</div>
                  {sel.message && <div className="err">{sel.message}</div>}
                  {sel.details ?? (sel.outcome === "passed" ? t("Test passed.") : "")}
                </pre>
              )}
            </div>
          </Split>
        )
      ) : !report.coverage.length ? (
        <Empty title={t("No coverage data")}><span className="subtle">JaCoCo, Cobertura, LCOV, Go cover profiles</span></Empty>
      ) : (
        <div className="fill" style={{ overflow: "auto" }}>
          <table className="table">
            <thead><tr><th>{t("Element")}</th><th style={{ width: 220 }}>{t("Line, %")}</th></tr></thead>
            <tbody>
              {[...report.coverage].sort((a, b) => a.covered / a.total - b.covered / b.total).map((c) => {
                const pct = c.total ? (100 * c.covered) / c.total : 0;
                return (
                  <tr key={c.source} onDoubleClick={() => openFile(c.source)}>
                    <td className="ellipsis">{c.source}</td>
                    <td>
                      <span className="row">
                        <span className="coverage-bar"><span style={{ width: `${pct}%` }} /></span>
                        <span className="small">{pct.toFixed(0)}% ({c.covered}/{c.total})</span>
                      </span>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </ToolWindow>
  );
}
