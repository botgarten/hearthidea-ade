import { useEffect, useMemo, useState } from "react";
import { api, type TestCase, type TestReport } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { onFiles, openFile, sendToAgent } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton, Split, cx } from "../../ui";
import { useT } from "../../lib/i18n";

const ICON = { passed: "test-passed", failed: "test-failed", error: "test-error", skipped: "test-ignored" } as const;

/** Tests tool window: JUnit/Surefire/Go reports and coverage (JaCoCo, Cobertura, LCOV, Go). */
export default function TestsView() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [report, setReport] = useState<TestReport | null>(null);
  const [showPassed, setShowPassed] = useState(true);
  const [sel, setSel] = useState<TestCase | null>(null);
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [tab, setTab] = useState<"results" | "coverage">("results");
  const load = () => api.testReport(root).then(setReport).catch(() => setReport({ suites: [], coverage: [] }));
  useEffect(() => {
    load();
    return onFiles((paths) => paths.some((p) => /(surefire|failsafe|test-results|coverage|jacoco|lcov|cover\.out|\.xml$)/.test(p)) && load());
  }, [root]);
  const totals = useMemo(() => {
    const cases = report?.suites.flatMap((s) => s.cases) ?? [];
    return { all: cases.length, failed: cases.filter((c) => c.outcome === "failed" || c.outcome === "error").length, skipped: cases.filter((c) => c.outcome === "skipped").length, time: cases.reduce((a, c) => a + c.time, 0) };
  }, [report]);
  const jump = (c: TestCase) => {
    const m = c.details?.match(/\(([\w$]+\.(?:java|kt|go|ts|js|py)):(\d+)\)/) ?? c.details?.match(/([\w/.-]+\.(?:go|ts|js|py|rs)):(\d+)/);
    if (m) openFile(m[1].includes("/") ? m[1] : `${c.className.replace(/\./g, "/").replace(/\/[^/]+$/, "")}/${m[1]}`, Number(m[2]));
  };
  const actions = (
    <>
      <IconButton icon="refresh" title={t("Reload Reports")} onClick={load} />
      <IconButton icon="show-passed" title={t("Show Passed")} pressed={showPassed} onClick={() => setShowPassed(!showPassed)} />
      <IconButton icon="ai" title={t("Fix Failing Tests with Agent")} disabled={!totals.failed} onClick={() => {
        const failing = report!.suites.flatMap((s) => s.cases).filter((c) => c.outcome === "failed" || c.outcome === "error").slice(0, 10);
        sendToAgent(`These tests fail. Find the cause and fix it:\n${failing.map((c) => `- ${c.className}.${c.name}: ${c.message ?? ""}`).join("\n")}`);
      }} />
    </>
  );
  return (
    <ToolWindow id="tests" title={t("Tests")} actions={actions} tabs={{ items: [{ id: "results" as const, label: t("Test Results") }, { id: "coverage" as const, label: t("Coverage") }], value: tab, onChange: setTab }}>
      {!report ? <div className="fill" /> : tab === "results" ? (
        !report.suites.length ? (
          <Empty title={t("No test reports found")}><span className="subtle">{t("Run your tests (Maven, Gradle, Go, Jest/Vitest with JUnit reporter); reports are picked up automatically.")}</span></Empty>
        ) : (
          <Split dir="h" initial={420} min={240} storageKey="tests">
            <div className="col fill">
              <div className={cx("banner", totals.failed ? "error" : undefined)}>
                <Icon name={totals.failed ? "test-failed" : "test-passed"} />
                <span className="grow">
                  {totals.failed ? `${totals.failed} ${t("failed")}, ` : ""}{totals.all - totals.failed - totals.skipped} {t("passed")}
                  {totals.skipped ? `, ${totals.skipped} ${t("ignored")}` : ""} · {totals.time.toFixed(2)} s
                </span>
              </div>
              <div className="tree fill" role="tree">
                {report.suites.map((s) => {
                  const cases = s.cases.filter((c) => showPassed || c.outcome !== "passed");
                  if (!cases.length) return null;
                  return (
                    <div key={s.id} role="group">
                      <div className="tree-row" onClick={() => setCollapsed((c) => { const x = new Set(c); x.has(s.id) ? x.delete(s.id) : x.add(s.id); return x; })}>
                        <Icon name={collapsed.has(s.id) ? "chevron-right" : "chevron-down"} size={14} />
                        <Icon name={s.failed ? "test-failed" : "test-passed"} />
                        <span className="ellipsis">{s.name}</span>
                        <span className="subtle small">{s.cases.length}</span>
                      </div>
                      {!collapsed.has(s.id) && cases.map((c) => (
                        <div key={c.id} className={cx("tree-row", sel?.id === c.id && "selected")} style={{ paddingLeft: 40 }} onClick={() => setSel(c)} onDoubleClick={() => jump(c)}>
                          <Icon name={ICON[c.outcome]} />
                          <span className="ellipsis grow">{c.name}</span>
                          <span className="subtle small">{c.time < 1 ? `${Math.round(c.time * 1000)} ms` : `${c.time.toFixed(2)} s`}</span>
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
