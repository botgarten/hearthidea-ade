/**
 * IntelliJ "new UI" (expui) icons, vendored from intellij-community via OpenIDEA
 * (Apache-2.0, see THIRD_PARTY_NOTICES.md), plus OpenIDEA's own icons in the same style.
 * Monochrome icons (the expui greys) are rewritten to `currentColor` so they follow the
 * text colour; coloured icons keep their palette and switch with the theme.
 */
import { memo, type CSSProperties } from "react";

const RAW = import.meta.glob<string>(["./icons/expui/**/*.svg", "./icons/openidea/**/*.svg", "./icons/hearth/**/*.svg"], {
  query: "?raw",
  import: "default",
  eager: true,
});

const ICONS = {
  // tool windows
  project: "expui/toolwindows/project",
  commit: "expui/toolwindows/commit",
  gitignore: "expui/fileTypes/gitignore",
  vcs: "expui/toolwindows/vcs",
  changes: "expui/toolwindows/changes",
  run: "expui/toolwindows/run",
  services: "expui/toolwindows/services",
  terminal: "expui/toolwindows/terminal",
  build: "expui/toolwindows/build",
  find: "expui/toolwindows/find",
  problems: "expui/toolwindows/problems",
  notifications: "expui/toolwindows/notifications",
  structure: "expui/toolwindows/structure",
  hierarchy: "expui/toolwindows/hierarchy",
  todo: "expui/toolwindows/todo",
  bookmarks: "expui/toolwindows/bookmarks",
  "pull-requests": "expui/toolwindows/pullRequests",
  agents: "openidea/toolwindows/agents",
  "agent-chat": "openidea/toolwindows/agentChat",
  plugin: "expui/nodes/plugin",
  maven: "expui/toolwindows/maven",
  "maven-project": "expui/maven/mavenProject",
  "maven-module": "expui/maven/mavenModule",
  "maven-plugin": "expui/maven/mavenPlugin",
  "maven-goal": "expui/maven/mavenGoal",
  "maven-plugin-goal": "expui/maven/mavenPluginGoal",
  "maven-profiles": "expui/maven/mavenProfiles",
  "maven-reload": "expui/maven/mavenLoadChanges",
  library: "expui/nodes/library",
  "library-folder": "expui/nodes/libraryFolder",
  tests: "openidea/toolwindows/unitTests",
  usages: "openidea/toolwindows/usages",
  endpoints: "openidea/toolwindows/endpoints",
  documentation: "openidea/toolwindows/documentation",
  "github-actions": "openidea/toolwindows/githubActions",
  pipeline: "hearth/toolwindows/pipeline",
  spring: "hearth/toolwindows/spring",
  "edit-source": "expui/actions/editSource",
  bean: "expui/nodes/class",
  "node-method": "expui/nodes/method",
  "node-property": "expui/nodes/property",
  checkmark: "hearth/general/checkmark",
  ports: "openidea/toolwindows/ports",
  // general
  add: "expui/general/add",
  "zoom-in": "openidea/general/zoomIn",
  "zoom-out": "openidea/general/zoomOut",
  "actual-zoom": "openidea/general/actualZoom",
  remove: "expui/general/remove",
  close: "expui/general/close",
  "window-close": "expui/general/windowClose",
  "chevron-down": "expui/general/chevronDown",
  "chevron-right": "expui/general/chevronRight",
  "chevron-left": "expui/general/chevronLeft",
  "chevron-up": "expui/general/chevronUp",
  "collapse-all": "expui/general/collapseAll",
  "expand-all": "expui/general/expandAll",
  copy: "expui/general/copy",
  delete: "expui/general/delete",
  edit: "expui/general/edit",
  filter: "expui/general/filter",
  hide: "expui/general/hide",
  show: "expui/general/show",
  history: "expui/general/history",
  locate: "expui/general/locate",
  locked: "expui/general/locked",
  more: "expui/general/moreVertical",
  "more-horizontal": "expui/general/moreHorizontal",
  refresh: "expui/general/refresh",
  search: "expui/general/search",
  settings: "expui/general/settings",
  "soft-wrap": "expui/general/softWrap",
  "scroll-down": "expui/general/scrollDown",
  layout: "expui/general/layout",
  pin: "expui/general/pin",
  "split-h": "expui/general/splitHorizontally",
  "split-v": "expui/general/splitVertically",
  "open-in-tool-window": "expui/general/openInToolWindow",
  "run-anything": "expui/general/runAnything",
  "editor-only": "expui/general/editorOnly",
  "editor-preview": "expui/general/editorPreview",
  "preview-only": "expui/general/previewOnly",
  "list-files": "expui/general/listFiles",
  "green-check": "expui/general/greenCheckmark",
  undo: "expui/general/undo",
  redo: "expui/general/redo",
  "main-menu": "openidea/general/mainMenu",
  "new-file": "openidea/general/newFile",
  "external-link": "expui/ide/externalLink",
  "match-case": "expui/inline/matchCase",
  regex: "expui/inline/regex",
  "exact-words": "expui/inline/exactWords",
  web: "openidea/general/web",
  archive: "openidea/general/archive",
  "hot-reload": "openidea/general/hotReload",
  // status
  success: "expui/status/success",
  error: "expui/status/error",
  warning: "expui/status/warning",
  info: "expui/status/info",
  // run
  "run-play": "expui/run/run",
  "run-all": "expui/actions/runAll",
  rerun: "expui/run/rerun",
  "rerun-auto": "expui/actions/rerunAutomatically",
  stop: "expui/run/stop",
  pause: "expui/run/pause",
  resume: "expui/run/resume",
  debug: "expui/run/debug",
  "debug-tw": "expui/toolwindows/debug",
  "step-over": "expui/run/stepOver",
  "step-into": "expui/run/stepInto",
  "step-out": "expui/run/stepOut",
  "attach-process": "expui/run/attachToProcess",
  "evaluate": "expui/run/evaluateExpression",
  "current-frame": "expui/run/showCurrentFrame",
  "mute-breakpoints": "expui/run/muteBreakpoints",
  breakpoint: "expui/run/viewBreakpoints",
  "node-variable": "expui/nodes/variable",
  "node-field": "expui/nodes/field",
  "test-passed": "expui/run/testPassed",
  "test-failed": "expui/run/testFailed",
  "test-error": "expui/run/testError",
  "test-ignored": "expui/run/testIgnored",
  "test-skipped": "expui/run/testSkipped",
  "test-pending": "expui/run/testNotRunYet",
  "show-passed": "expui/run/showPassed",
  "run-coverage": "expui/run/runWithCoverage",
  "build-task": "expui/externalSystem/task",
  // vcs
  "vcs-commit": "expui/vcs/commit",
  fetch: "expui/vcs/fetch",
  push: "expui/vcs/push",
  update: "expui/vcs/update",
  merge: "expui/vcs/merge",
  revert: "expui/vcs/revert",
  rollback: "expui/vcs/revert",
  ai: "openidea/toolwindows/agents",
  unlocked: "openidea/general/unlocked",
  download: "openidea/general/download",
  help: "openidea/general/help",
  tag: "openidea/vcs/tag",
  diff: "expui/vcs/diff",
  shelve: "expui/vcs/shelve",
  unshelve: "expui/vcs/unshelve",
  abort: "expui/vcs/abort",
  "cherry-pick": "expui/vcs/cherryPick",
  changelist: "expui/vcs/changelist",
  "branch-label": "expui/vcs/branchLabel",
  "current-branch-label": "expui/vcs/currentBranchLabel",
  "local-branch": "expui/github/localBranch",
  "current-branch": "openidea/vcs/currentBranch",
  stash: "openidea/vcs/stash",
  "pr-open": "expui/github/pullRequestOpen",
  "pr-merged": "expui/github/pullRequestMerged",
  "pr-closed": "expui/github/pullRequestClosed",
  review: "expui/github/review",
  send: "expui/github/send",
  timeline: "expui/github/timeline",
  // nodes
  folder: "expui/nodes/folder",
  "folder-excluded": "expui/nodes/excludeRoot",
  "folder-source": "expui/nodes/sourceRoot",
  "folder-test": "expui/nodes/testRoot",
  "folder-resources": "expui/nodes/resourcesRoot",
  module: "expui/nodes/module",
  class: "expui/nodes/class",
  interface: "expui/nodes/interface",
  enum: "expui/nodes/enum",
  method: "expui/nodes/method",
  function: "expui/nodes/function",
  field: "expui/nodes/field",
  variable: "expui/nodes/variable",
  type: "expui/nodes/type",
  symlink: "expui/nodes/symlink",
  // agents
  "agent-claude": "openidea/agents/claude",
  "agent-codex": "openidea/agents/codex",
  "agent-copilot": "openidea/agents/copilot",
  "agent-gemini": "openidea/agents/gemini",
  "agent-opencode": "openidea/agents/opencode",
  "agent-kiro": "openidea/agents/kiro",
  skills: "openidea/agents/skills",
  // file types
  "file-unknown": "expui/fileTypes/unknown",
  "file-any": "expui/fileTypes/anyType",
  "file-text": "expui/fileTypes/text",
  "file-json": "expui/fileTypes/json",
  "file-md": "openidea/fileTypes/markdown",
  "file-image": "expui/fileTypes/image",
  "file-config": "expui/fileTypes/config",
  "file-python": "expui/fileTypes/python",
  "file-js": "expui/fileTypes/javaScript",
  "file-jsx": "openidea/fileTypes/jsx",
  "file-ts": "expui/fileTypes/typeScript",
  "file-tsx": "openidea/fileTypes/tsx",
  "file-npm": "openidea/fileTypes/npm",
  "file-vue": "expui/fileTypes/vue",
  "file-svelte": "openidea/fileTypes/svelte",
  "file-yaml": "expui/fileTypes/yaml",
  "file-toml": "expui/fileTypes/toml",
  "file-html": "expui/fileTypes/html",
  "file-css": "expui/fileTypes/css",
  "file-scss": "openidea/fileTypes/scss",
  "file-xml": "expui/fileTypes/xml",
  "file-shell": "expui/fileTypes/shell",
  "file-sql": "expui/fileTypes/sql",
  "file-graphql": "expui/fileTypes/graphql",
  "file-proto": "expui/fileTypes/protoFile",
  "file-csv": "expui/fileTypes/csv",
  "file-properties": "expui/fileTypes/properties",
  "file-git": "expui/fileTypes/gitignore",
  "file-archive": "expui/fileTypes/archive",
  "file-binary": "expui/fileTypes/binaryData",
  "file-font": "expui/fileTypes/font",
  "file-patch": "expui/fileTypes/patch",
  "file-java": "expui/fileTypes/java",
  "file-kotlin": "expui/fileTypes/kotlin",
  "file-groovy": "expui/fileTypes/groovy",
  "file-gradle": "expui/fileTypes/gradle",
  "file-maven": "expui/fileTypes/maven",
  "file-scala": "expui/language/scala",
  "file-php": "expui/language/php",
  "file-c": "expui/fileTypes/c",
  "file-cpp": "expui/fileTypes/cpp",
  "file-h": "expui/fileTypes/h",
  "file-csharp": "expui/fileTypes/Csharp",
  "file-swift": "expui/fileTypes/swiftLang",
  "file-go": "openidea/fileTypes/go",
  "file-gomod": "openidea/fileTypes/goMod",
  "file-rust": "expui/fileTypes/rust",
  "file-cargo": "expui/fileTypes/cargo",
  "file-ruby": "openidea/fileTypes/ruby",
  "file-lua": "openidea/fileTypes/lua",
  "file-dart": "expui/fileTypes/dart",
  "file-docker": "expui/fileTypes/docker",
  "file-makefile": "expui/fileTypes/makefile",
  "file-terraform": "expui/fileTypes/terraform",
  "file-dotenv": "openidea/fileTypes/dotenv",
  "file-lock": "openidea/fileTypes/lock",
  "file-license": "openidea/fileTypes/license",
  "file-readme": "openidea/fileTypes/readme",
  "file-log": "openidea/fileTypes/log",
  "file-http": "expui/fileTypes/http",
} as const;

export type IconName = keyof typeof ICONS;

const MONO = /#6C707E|#CED0D6|#818594|#6c707e|#ced0d6/;

interface Variant {
  light: string;
  dark: string | null;
  mono: boolean;
}
const cache = new Map<string, Variant | null>();

function raw(path: string): string | undefined {
  return RAW[`./icons/${path}.svg`];
}

function variant(name: IconName, size: number): Variant | null {
  const key = `${name}@${size >= 18 ? 20 : 16}`;
  if (cache.has(key)) return cache.get(key)!;
  const base = ICONS[name];
  const light = (size >= 18 && raw(`${base}@20x20`)) || raw(base);
  if (!light) {
    cache.set(key, null);
    return null;
  }
  const dark = (size >= 18 && raw(`${base}@20x20_dark`)) || raw(`${base}_dark`) || null;
  const mono = MONO.test(light) && !/#(?!6C707E|6c707e|CED0D6|ced0d6|818594|fff|FFF|ffffff|FFFFFF)[0-9a-fA-F]{6}\b/.test(light.replace(/fill-opacity|stroke-opacity/g, ""));
  const v: Variant = mono
    ? { light: light.replace(/#6C707E|#6c707e|#818594|#CED0D6|#ced0d6/g, "currentColor"), dark: null, mono }
    : { light, dark, mono };
  cache.set(key, v);
  return v;
}

function sized(svg: string, size: number): string {
  return svg.replace(/<svg\b([^>]*)>/, (_m, attrs: string) => {
    const a = attrs.replace(/\s(width|height)="[^"]*"/g, "");
    return `<svg${a} width="${size}" height="${size}" aria-hidden="true" focusable="false">`;
  });
}

export const Icon = memo(function Icon({
  name,
  size = 16,
  className,
  style,
  title,
}: {
  name: IconName;
  size?: number;
  className?: string;
  style?: CSSProperties;
  title?: string;
}) {
  const v = variant(name, size);
  const cls = ["hi-icon", className].filter(Boolean).join(" ");
  const st: CSSProperties = { width: size, height: size, ...style };
  if (!v) return <span className={cls} style={st} title={title} />;
  if (v.mono || !v.dark) {
    return <span className={cls} style={{ ...st, color: v.mono ? "var(--icon-color, currentColor)" : undefined }} title={title} dangerouslySetInnerHTML={{ __html: sized(v.light, size) }} />;
  }
  return (
    <span className={cls} style={st} title={title}>
      <span className="hi-icon-light" dangerouslySetInnerHTML={{ __html: sized(v.light, size) }} />
      <span className="hi-icon-dark" dangerouslySetInnerHTML={{ __html: sized(v.dark, size) }} />
    </span>
  );
});

const EXT: Record<string, IconName> = {
  json: "file-json", md: "file-md", markdown: "file-md", mdx: "file-md", txt: "file-text",
  png: "file-image", jpg: "file-image", jpeg: "file-image", gif: "file-image", webp: "file-image", svg: "file-image", ico: "file-image",
  py: "file-python", js: "file-js", mjs: "file-js", cjs: "file-js", jsx: "file-jsx", ts: "file-ts", tsx: "file-tsx",
  vue: "file-vue", svelte: "file-svelte", yml: "file-yaml", yaml: "file-yaml", toml: "file-toml", html: "file-html", htm: "file-html",
  css: "file-css", scss: "file-scss", sass: "file-scss", less: "file-css", xml: "file-xml", sh: "file-shell", bash: "file-shell", zsh: "file-shell",
  sql: "file-sql", graphql: "file-graphql", gql: "file-graphql", proto: "file-proto", csv: "file-csv", properties: "file-properties",
  zip: "file-archive", tar: "file-archive", gz: "file-archive", jar: "file-archive", woff: "file-font", woff2: "file-font", ttf: "file-font",
  patch: "file-patch", diff: "file-patch", java: "file-java", kt: "file-kotlin", kts: "file-kotlin", groovy: "file-groovy", gradle: "file-gradle",
  scala: "file-scala", php: "file-php", c: "file-c", cc: "file-cpp", cpp: "file-cpp", hpp: "file-h", h: "file-h", cs: "file-csharp",
  swift: "file-swift", go: "file-go", rs: "file-rust", rb: "file-ruby", lua: "file-lua", dart: "file-dart", tf: "file-terraform",
  lock: "file-lock", log: "file-log", http: "file-http", env: "file-dotenv", conf: "file-config", cfg: "file-config", ini: "file-config",
  pdf: "file-binary", exe: "file-binary", bin: "file-binary",
};
const NAMES: Record<string, IconName> = {
  "package.json": "file-npm", "pom.xml": "file-maven", mvnw: "file-maven", "cargo.toml": "file-cargo", "cargo.lock": "file-lock",
  "go.mod": "file-gomod", dockerfile: "file-docker", makefile: "file-makefile", ".gitignore": "file-git", ".gitattributes": "file-git",
  license: "file-license", "license.md": "file-license", readme: "file-readme", "readme.md": "file-readme", ".env": "file-dotenv",
  gradlew: "file-gradle", "build.gradle.kts": "file-gradle", "settings.gradle.kts": "file-gradle",
};

export function fileIcon(name: string): IconName {
  const lower = name.toLowerCase();
  if (NAMES[lower]) return NAMES[lower];
  if (lower.startsWith(".env")) return "file-dotenv";
  if (lower.startsWith("dockerfile")) return "file-docker";
  const ext = lower.includes(".") ? lower.slice(lower.lastIndexOf(".") + 1) : "";
  return EXT[ext] ?? "file-any";
}

export function agentIcon(kind: string): IconName {
  const k = `agent-${kind}` as IconName;
  return k in ICONS ? k : "terminal";
}
