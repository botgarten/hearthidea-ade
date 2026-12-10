import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, type BuildTask, type MavenProject } from "../../lib/ipc";
import { attempt, onFiles, openFile, showToolWindow } from "../../lib/actions";
import { get, set, useStore } from "../../lib/store";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Button, Check, Dialog, Empty, Icon, IconButton, cx, useMenu, type IconName, type MenuItem } from "../../ui";
import { runTask, useBuildProjects } from "../run/buildState";
import { t as tr, useT } from "../../lib/i18n";

const LIFECYCLE = ["clean", "validate", "compile", "test", "package", "verify", "install", "site", "deploy"];

interface Options { profiles: string[]; offline: boolean; skipTests: boolean }

const optionsKey = (root: string) => `hearth2:maven:${root}`;
function loadOptions(root: string): Options {
  try {
    return { profiles: [], offline: false, skipTests: false, ...JSON.parse(localStorage.getItem(optionsKey(root)) ?? "{}") };
  } catch {
    return { profiles: [], offline: false, skipTests: false };
  }
}
const historyKey = (root: string) => `hearth2:mavenGoals:${root}`;
const history = (root: string): string[] => { try { return JSON.parse(localStorage.getItem(historyKey(root)) ?? "[]"); } catch { return []; } };

/** Runs a goal line in a project with the window's options; shows the run like IDEA does. */
async function runGoal(project: MavenProject, goals: string, opts: Options) {
  const root = get().project?.root;
  if (!root) return;
  const id = await attempt(() => api.mavenRun(root, project.path, goals, opts), tr("Can't run the Maven goal"));
  if (!id) return;
  localStorage.setItem(historyKey(root), JSON.stringify([goals, ...history(root).filter((g) => g !== goals)].slice(0, 15)));
  set({ activeBuild: id });
  showToolWindow(/\bspring-boot:run\b/.test(goals) ? "services" : "run");
}

function flat(ps: MavenProject[], out: MavenProject[] = []): MavenProject[] {
  for (const p of ps) { out.push(p); flat(p.modules, out); }
  return out;
}

interface Row {
  key: string;
  depth: number;
  icon: IconName;
  label: ReactNode;
  hint?: ReactNode;
  title?: string;
  /** Has children (shows a chevron). */
  parent?: boolean;
  dim?: boolean;
  check?: { on: boolean; toggle: () => void };
  run?: () => void;
  menu?: MenuItem[];
  /** A goal or phase that can be combined with others (⌘/⇧-click). */
  goal?: { project: MavenProject; line: string };
}

/**
 * Maven tool window (IDEA's): Profiles, then per project Lifecycle, Plugins with their
 * goals, Run Configurations, Dependencies and the modules. Double-click or Enter runs.
 */
export default function MavenView() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const builds = useStore((s) => s.builds);
  const { projects: buildProjects } = useBuildProjects();
  const [projects, setProjects] = useState<MavenProject[] | null>(null);
  const [opts, setOpts] = useState<Options>(() => loadOptions(root));
  const [open, setOpen] = useState<Set<string>>(new Set(["profiles"]));
  const [sel, setSel] = useState<string | null>(null);
  /** Multi-selection (⌘/⇧-click); empty = only `sel`. */
  const [picked, setPicked] = useState<string[]>([]);
  const [goalDialog, setGoalDialog] = useState(false);
  const menu = useMenu();
  const treeRef = useRef<HTMLDivElement>(null);

  const reload = useCallback(async () => {
    if (!root) return;
    const p = await attempt(() => api.mavenProjects(root), t("Can't read the Maven projects"));
    setProjects(p ?? []);
    // First load: unfold the top-level projects like IDEA.
    if (p) setOpen((o) => (o.size > 1 ? o : new Set([...o, ...p.map((x) => `p:${x.path}`)])));
  }, [root, t]);

  useEffect(() => { setOpts(loadOptions(root)); setProjects(null); reload(); }, [root, reload]);
  useEffect(() => onFiles((paths) => { if (paths.some((p) => /(^|\/)pom\.xml$/.test(p))) reload(); }), [reload]);
  const update = (o: Partial<Options>) => setOpts((cur) => { const n = { ...cur, ...o }; localStorage.setItem(optionsKey(root), JSON.stringify(n)); return n; });

  const all = useMemo(() => flat(projects ?? []), [projects]);
  const allProfiles = useMemo(() => [...new Set(all.flatMap((p) => p.profiles))].sort(), [all]);
  const toggle = (key: string) => setOpen((o) => { const n = new Set(o); n.has(key) ? n.delete(key) : n.add(key); return n; });
  const running = (task: string) => builds.some((b) => b.root === root && b.task.id.startsWith(task) && b.state.state === "running");

  const rows: Row[] = useMemo(() => {
    const out: Row[] = [];
    const isOpen = (k: string) => open.has(k);
    if (allProfiles.length) {
      out.push({ key: "profiles", depth: 0, icon: "maven-profiles", label: t("Profiles"), parent: true });
      if (isOpen("profiles")) {
        for (const p of allProfiles) {
          const on = opts.profiles.includes(p);
          const flip = () => update({ profiles: on ? opts.profiles.filter((x) => x !== p) : [...opts.profiles, p] });
          out.push({ key: `profile:${p}`, depth: 1, icon: "maven-profiles", label: p, check: { on, toggle: flip }, run: flip });
        }
      }
    }
    const project = (p: MavenProject, depth: number) => {
      const k = `p:${p.path}`;
      const pom = p.path ? `${p.path}/pom.xml` : "pom.xml";
      out.push({
        key: k, depth, icon: depth === 0 ? "maven-project" : "maven-module", parent: true,
        label: p.name, hint: p.name !== p.artifactId ? p.artifactId : undefined,
        title: `${p.groupId}:${p.artifactId}:${p.version} (${p.packaging})`,
        run: () => openFile(pom),
        menu: [
          { label: t("Open pom.xml"), icon: "file-maven", run: () => openFile(pom) },
          { label: t("Execute Maven Goal…"), icon: "run-anything", run: () => { setSel(k); setGoalDialog(true); } },
          { separator: true },
          ...["clean install", "verify", "dependency:tree"].map((g): MenuItem => ({ label: `${t("Run")} '${g}'`, icon: "run-play", run: () => runGoal(p, g, opts) })),
        ],
      });
      if (!isOpen(k)) return;
      const d = depth + 1;
      const folder = (id: string, icon: IconName, label: string, count: number, fill: () => void) => {
        const fk = `${k}:${id}`;
        out.push({ key: fk, depth: d, icon, label, hint: count ? String(count) : undefined, parent: count > 0 });
        if (isOpen(fk)) fill();
      };
      folder("lifecycle", "folder", t("Lifecycle"), LIFECYCLE.length, () => {
        for (const g of LIFECYCLE) {
          out.push({
            key: `${k}:phase:${g}`, depth: d + 1, icon: running(`Maven:${p.path}:goal:${g}`) ? "run-play" : "maven-goal", label: g,
            goal: { project: p, line: g },
            run: () => runGoal(p, g, opts),
            menu: [{ label: `${t("Run")} '${g}'`, icon: "run-play", run: () => runGoal(p, g, opts) }],
          });
        }
      });
      folder("plugins", "folder", t("Plugins"), p.plugins.length, () => {
        for (const pl of p.plugins) {
          const pk = `${k}:plugin:${pl.artifactId}`;
          out.push({
            key: pk, depth: d + 1, icon: "maven-plugin", parent: pl.goals.length > 0, label: pl.prefix,
            hint: `${pl.groupId}:${pl.artifactId}${pl.version ? `:${pl.version}` : ""}`, dim: pl.implicit,
            title: pl.implicit ? t("Bound by the packaging") : undefined,
          });
          if (isOpen(pk)) {
            for (const g of pl.goals) {
              const line = `${pl.prefix}:${g}`;
              out.push({
                key: `${pk}:${g}`, depth: d + 2, icon: running(`Maven:${p.path}:goal:${line}`) ? "run-play" : "maven-plugin-goal", label: line,
                goal: { project: p, line },
                run: () => runGoal(p, line, opts),
                menu: [{ label: `${t("Run")} '${line}'`, icon: "run-play", run: () => runGoal(p, line, opts) }],
              });
            }
          }
        }
      });
      const configs: BuildTask[] = buildProjects
        .filter((b) => b.path === p.path)
        .flatMap((b) => b.tasks)
        .filter((x) => x.tool === "Maven");
      if (configs.length) {
        folder("configs", "build-task", t("Run Configurations"), configs.length, () => {
          for (const c of configs) {
            out.push({ key: `${k}:cfg:${c.id}`, depth: d + 1, icon: c.kind === "service" ? "services" : "build-task", label: c.title, hint: c.argv.slice(3).join(" "), run: () => runTask(c), menu: [{ label: `${t("Run")} '${c.title}'`, icon: "run-play", run: () => runTask(c) }] });
          }
        });
      }
      folder("deps", "library-folder", t("Dependencies"), p.dependencies.length, () => {
        for (const dep of p.dependencies) {
          out.push({
            key: `${k}:dep:${dep.groupId}:${dep.artifactId}:${dep.scope}`, depth: d + 1, icon: "library",
            label: `${dep.groupId}:${dep.artifactId}${dep.version ? `:${dep.version}` : ""}`,
            hint: [dep.scope !== "compile" && dep.scope, dep.optional && t("optional")].filter(Boolean).join(", ") || undefined,
            dim: dep.scope === "test",
            title: dep.version ? undefined : t("Version managed by a parent or BOM"),
          });
        }
      });
      for (const m of p.modules) project(m, d);
    };
    (projects ?? []).forEach((p) => project(p, 0));
    return out;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [projects, open, opts, allProfiles, buildProjects, builds, t]);

  const current = rows.find((r) => r.key === sel);
  const isSel = (key: string) => (picked.length ? picked.includes(key) : sel === key);
  // Selected goals in tree order (Lifecycle order: clean before install), per project.
  const combined = (() => {
    if (picked.length < 2) return [];
    const by = new Map<MavenProject, string[]>();
    for (const r of rows) if (r.goal && picked.includes(r.key)) by.set(r.goal.project, [...(by.get(r.goal.project) ?? []), r.goal.line]);
    return [...by.entries()].map(([project, goals]) => ({ project, line: goals.join(" ") }));
  })();
  const runCombined = () => combined.forEach((c) => runGoal(c.project, c.line, opts));
  const combinedLabel = combined.map((c) => c.line).join(" · ");
  const click = (e: React.MouseEvent, r: Row) => {
    if ((e.metaKey || e.ctrlKey) && r.goal) {
      const base = picked.length ? picked : sel && rows.find((x) => x.key === sel)?.goal ? [sel] : [];
      setPicked(base.includes(r.key) ? base.filter((k) => k !== r.key) : [...base, r.key]);
      setSel(r.key);
      return;
    }
    if (e.shiftKey && sel && r.goal) {
      const a = rows.findIndex((x) => x.key === sel);
      const b = rows.findIndex((x) => x.key === r.key);
      setPicked(rows.slice(Math.min(a, b), Math.max(a, b) + 1).filter((x) => x.goal).map((x) => x.key));
      return;
    }
    setPicked([]);
    setSel(r.key);
    if (r.parent && !r.run) toggle(r.key);
  };
  const currentProject = (() => {
    const key = sel ?? "";
    let best: MavenProject | undefined;
    for (const p of all) if (key === `p:${p.path}` || key.startsWith(`p:${p.path}:`)) if (!best || p.path.length > best.path.length) best = p;
    return best ?? projects?.[0];
  })();

  const onKey = (e: React.KeyboardEvent) => {
    const i = rows.findIndex((r) => r.key === sel);
    const r = rows[i];
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))];
      if (n) { setSel(n.key); setPicked([]); }
    } else if (e.key === "ArrowRight" && r?.parent && !open.has(r.key)) { e.preventDefault(); toggle(r.key); }
    else if (e.key === "ArrowLeft" && r?.parent && open.has(r.key)) { e.preventDefault(); toggle(r.key); }
    else if (e.key === "Enter" && combined.length) { e.preventDefault(); runCombined(); }
    else if (e.key === "Enter" && r) { e.preventDefault(); r.check ? r.check.toggle() : r.run ? r.run() : r.parent && toggle(r.key); }
    else if (e.key === "Escape" && picked.length) { e.preventDefault(); setPicked([]); }
    else if (e.key === " " && r?.check) { e.preventDefault(); r.check.toggle(); }
  };
  useEffect(() => { treeRef.current?.querySelector(".tree-row.selected")?.scrollIntoView({ block: "nearest" }); }, [sel]);

  return (
    <ToolWindow id="maven" title={t("Maven")}>
      <div className="toolbar" role="toolbar" aria-label={t("Maven actions")}>
        <IconButton icon="maven-reload" size="small" title={t("Reload All Maven Projects")} onClick={reload} />
        <IconButton icon="run-play" size="small" tone="success"
          title={combined.length ? `${t("Run")} '${combinedLabel}'` : current?.run && !current.check && !current.key.startsWith("p:") ? `${t("Run")} '${typeof current.label === "string" ? current.label : ""}'` : t("Run Maven Build")}
          disabled={!currentProject}
          onClick={() => (combined.length ? runCombined() : current?.run && !current.check && !current.key.startsWith("p:") ? current.run() : currentProject && runGoal(currentProject, "install", opts))} />
        <IconButton icon="run-anything" size="small" title={t("Execute Maven Goal")} disabled={!currentProject} onClick={() => setGoalDialog(true)} />
        <span className="sep" />
        <IconButton icon="web" size="small" title={t("Toggle Offline Mode")} pressed={opts.offline} onClick={() => update({ offline: !opts.offline })} />
        <IconButton icon="test-skipped" size="small" title={t("Toggle 'Skip Tests' Mode")} pressed={opts.skipTests} onClick={() => update({ skipTests: !opts.skipTests })} />
        <span className="sep" />
        <IconButton icon="expand-all" size="small" title={t("Expand All")} onClick={() => setOpen(new Set([...open, ...collectKeys(all, allProfiles.length > 0)]))} />
        <IconButton icon="collapse-all" size="small" title={t("Collapse All")} onClick={() => setOpen(new Set())} />
        {combined.length > 0 ? (
          <span className="mvn-flags small ellipsis" title={t("Enter or double-click runs the selected goals together")}>
            <span className="mvn-combined">{combinedLabel}</span>
          </span>
        ) : (opts.offline || opts.skipTests || opts.profiles.length > 0) && (
          <span className="mvn-flags small subtle ellipsis">
            {[opts.profiles.length && `-P${opts.profiles.join(",")}`, opts.offline && "-o", opts.skipTests && "-DskipTests"].filter(Boolean).join(" ")}
          </span>
        )}
      </div>
      {projects === null ? (
        <Empty title={t("Reading pom.xml…")} />
      ) : !projects.length ? (
        <Empty title={t("No Maven projects")}>
          <span className="subtle">{t("Projects with a pom.xml in the root or one folder down appear here.")}</span>
        </Empty>
      ) : (
        <div className="tree fill mvn-tree" role="tree" aria-label={t("Maven projects")} tabIndex={0} ref={treeRef} onKeyDown={onKey}>
          {rows.map((r) => (
            <div
              key={r.key}
              role="treeitem"
              aria-level={r.depth + 1}
              aria-expanded={r.parent ? open.has(r.key) : undefined}
              aria-selected={isSel(r.key)}
              className={cx("tree-row", isSel(r.key) && "selected", r.dim && "dim")}
              style={{ paddingLeft: 4 + r.depth * 18 }}
              title={r.title}
              onClick={(e) => click(e, r)}
              onDoubleClick={() => (r.check ? null : combined.length && picked.includes(r.key) ? runCombined() : r.run?.())}
              onContextMenu={(e) => {
                e.preventDefault();
                if (combined.length && picked.includes(r.key)) {
                  menu(e, [{ label: `${t("Run")} '${combinedLabel}'`, icon: "run-play", run: runCombined }, { label: t("Clear Selection"), run: () => setPicked([]) }]);
                  return;
                }
                setPicked([]);
                setSel(r.key);
                if (r.menu) menu(e, r.menu);
              }}
            >
              {r.parent ? (
                <span className="tree-chev" onClick={(e) => { e.stopPropagation(); setSel(r.key); toggle(r.key); }}>
                  <Icon name={open.has(r.key) ? "chevron-down" : "chevron-right"} size={14} />
                </span>
              ) : <span className="tree-chev" />}
              {r.check && <Check on={r.check.on} onChange={() => r.check!.toggle()} />}
              <Icon name={r.icon} />
              <span className="ellipsis mvn-label">{r.label}</span>
              {r.hint && <span className="subtle small ellipsis">{r.hint}</span>}
            </div>
          ))}
        </div>
      )}
      {goalDialog && currentProject && (
        <GoalDialog projects={all} initial={currentProject} opts={opts} onClose={() => setGoalDialog(false)} />
      )}
    </ToolWindow>
  );
}

function collectKeys(all: MavenProject[], profiles: boolean): string[] {
  const keys = profiles ? ["profiles"] : [];
  for (const p of all) {
    const k = `p:${p.path}`;
    keys.push(k, `${k}:lifecycle`, `${k}:plugins`, `${k}:configs`, `${k}:deps`);
  }
  return keys;
}

/** IDEA's "Execute Maven Goal" (Run Anything for Maven): a goal line in a chosen project. */
function GoalDialog({ projects, initial, opts, onClose }: { projects: MavenProject[]; initial: MavenProject; opts: Options; onClose: () => void }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [line, setLine] = useState("");
  const [path, setPath] = useState(initial.path);
  const recent = history(root);
  const project = projects.find((p) => p.path === path) ?? initial;
  const go = () => {
    if (!line.trim()) return;
    onClose();
    runGoal(project, line.trim(), opts);
  };
  return (
    <Dialog title={t("Execute Maven Goal")} onClose={onClose} width={520}
      footer={<><Button onClick={onClose}>{t("Cancel")}</Button><Button variant="primary" disabled={!line.trim()} onClick={go}>{t("Run")}</Button></>}>
      <div className="col" style={{ gap: 10 }}>
        <label className="col" style={{ gap: 4 }}>
          <span className="small muted">{t("Command line")}</span>
          <input className="field mono" autoFocus list="mvn-goal-history" value={line} placeholder="clean install -pl api -am"
            onChange={(e) => setLine(e.target.value)} onKeyDown={(e) => e.key === "Enter" && go()} />
          <datalist id="mvn-goal-history">{recent.map((g) => <option key={g} value={g} />)}</datalist>
        </label>
        <label className="col" style={{ gap: 4 }}>
          <span className="small muted">{t("Working directory")}</span>
          <select className="select" value={path} onChange={(e) => setPath(e.target.value)}>
            {projects.map((p) => <option key={p.path} value={p.path}>{p.name}{p.path ? ` (${p.path})` : ""}</option>)}
          </select>
        </label>
        {recent.length > 0 && (
          <div className="mvn-recent">
            {recent.slice(0, 6).map((g) => <button key={g} className="chip mono" onClick={() => setLine(g)}>{g}</button>)}
          </div>
        )}
        <span className="small subtle">{t("Runs in the build sandbox. Options that load other POMs or settings (-f, -s, -gs) aren't available.")}</span>
      </div>
    </Dialog>
  );
}
