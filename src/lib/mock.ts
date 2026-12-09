// Browser-only demo backend (dev, `?mock`): lets the UI render in a plain browser for design work.
/* eslint-disable @typescript-eslint/no-explicit-any */
const now = Date.now();
const b64 = (t: string) => btoa(String.fromCharCode(...new TextEncoder().encode(t)));
const run = (id: string, kind: string, kindName: string, dir: string, title: string, status: string, extra: any = {}) => ({
  id, kind, kindName, directory: dir, folderName: dir.split("/").pop(), purpose: "session", title, status,
  clock: { statusSince: now - 60_000, turnStarted: status === "running" ? now - 95_000 : null, lastTurnMs: 42_000 },
  detail: null, sessionId: "s-" + id, options: {}, created: now - 3_600_000, updated: now - 30_000,
  isRunning: status !== "inactive", exitCode: null, error: null, restartPending: false, sandboxed: true, ...extra,
});
const SHOP = "/Users/demo/shop";
const runs = [
  run("a1", "claude", "Claude Code", SHOP, "Checkout: Gutscheine", "running", { detail: "Editing CheckoutService.java" }),
  run("a2", "codex", "Codex", SHOP, "Flaky Tests fixen", "needsInput", { detail: "Allow npm install?" }),
  run("a3", "claude", "Claude Code", "/Users/demo/landing", "Hero-Section neu", "done"),
  run("a4", "gemini", "Gemini CLI", "/Users/demo/api-gateway", "Rate Limiting", "idle"),
];
const task = (name: string, kind = "task", port?: number) => ({ id: `Maven::${name}`, tool: "Maven", project: "", title: name, kind, argv: ["mvn", name], script: null, port: port ?? null, healthPath: port ? "/actuator/health" : null, acceptsProfile: true });
const changes = [
  { path: "src/main/java/shop/CheckoutService.java", code: " M", added: 24, removed: 7, staged: false, unstaged: true, conflict: false, marker: "M" },
  { path: "src/main/java/shop/Voucher.java", code: "A ", added: 58, removed: 0, staged: true, unstaged: false, conflict: false, marker: "A" },
  { path: "docs/vouchers.md", code: "??", added: 0, removed: 0, staged: false, unstaged: false, conflict: false, marker: "?" },
];
const sandbox = { enabled: true, domains: ["registry.npmjs.org", "repo.maven.apache.org"], ports: [5432], folders: [{ path: "~/.m2", write: true }], projects: [], credentials: [{ name: "OPENAI_API_KEY", mode: "proxy", upstream: "https://api.openai.com", header: "Authorization", format: "Bearer {}", enabled: true }], agentKeychain: true, gitSSH: false };
const agents = ["claude:Claude Code", "codex:Codex", "copilot:GitHub Copilot", "gemini:Gemini CLI", "opencode:OpenCode"].map((x, i) => {
  const [kind, displayName] = x.split(":");
  return { kind, displayName, executable: kind, installHint: `npm i -g ${kind}`, loginHint: "", canLogin: true, statusSource: "", modelChoices: i === 0 ? ["opus", "sonnet", "haiku"] : [], effortChoices: i === 0 ? ["low", "medium", "high"] : [], installed: i !== 2, path: `/opt/homebrew/bin/${kind}` };
});

const handlers: Record<string, (a: any) => any> = {
  app_info: () => ({ version: "2.0.0-alpha.1", home: "", support: "", nono: "/opt/homebrew/bin/nono", nonoVersion: "0.9", agents }),
  check_update: () => ({ current: "2.0.0", available: false, download: "" }),
  sandbox_settings: () => sandbox,
  save_sandbox_settings: ({ settings }) => Object.assign(sandbox, settings),
  credential_exists: () => true,
  agents_list: () => runs,
  agent_kinds: () => agents,
  agent_scrollback: () => b64([
    "\x1b[38;5;209m✻\x1b[0m \x1b[1mWelcome to Claude Code!\x1b[0m",
    "",
    "\x1b[2m  cwd: /Users/demo/shop   sandbox: nono\x1b[0m",
    "",
    "> Implementiere Gutscheine im Checkout: Code prüfen, Rabatt abziehen, abgelaufene ablehnen.",
    "",
    "\x1b[38;5;114m●\x1b[0m Ich sehe mir zuerst den Checkout an.",
    "",
    "\x1b[38;5;114m●\x1b[0m \x1b[1mRead\x1b[0m(src/main/java/shop/CheckoutService.java)",
    "  \x1b[2m⎿  Read 48 lines\x1b[0m",
    "",
    "\x1b[38;5;114m●\x1b[0m \x1b[1mWrite\x1b[0m(src/main/java/shop/Voucher.java)",
    "  \x1b[2m⎿  Wrote 58 lines to src/main/java/shop/Voucher.java\x1b[0m",
    "",
    "\x1b[38;5;114m●\x1b[0m \x1b[1mUpdate\x1b[0m(src/main/java/shop/CheckoutService.java)",
    "  \x1b[2m⎿  Updated with 24 additions and 7 removals\x1b[0m",
    "",
    "\x1b[38;5;114m●\x1b[0m \x1b[1mBash\x1b[0m(mvn -q test -Dtest=VoucherTest)",
    "  \x1b[2m⎿  Tests run: 12, Failures: 0\x1b[0m",
    "",
    "\x1b[38;5;75m✶\x1b[0m Editing CheckoutService.java… \x1b[2m(1m 40s · esc to interrupt)\x1b[0m",
    "",
  ].join("\r\n")),
  agent_journal: () => ({ nodes: [], current: null }),
  project_open: ({ path }) => ({ root: path, name: path.split("/").pop(), isRepo: true }),
  fs_list: ({ path }) => path === "" ? [
    { name: "docs", path: "docs", dir: true, excluded: false, symlink: false },
    { name: "src", path: "src", dir: true, excluded: false, symlink: false },
    { name: "target", path: "target", dir: true, excluded: true, symlink: false },
    { name: "pom.xml", path: "pom.xml", dir: false, excluded: false, symlink: false },
    { name: "README.md", path: "README.md", dir: false, excluded: false, symlink: false },
  ] : [],
  fs_read: () => ({ text: [
    "package shop;",
    "",
    "import java.math.BigDecimal;",
    "import java.time.Clock;",
    "import java.util.Optional;",
    "",
    "/** Checkout: totals the cart and applies a voucher if one is given. */",
    "public class CheckoutService {",
    "    private final VoucherRepository vouchers;",
    "    private final Clock clock;",
    "",
    "    public CheckoutService(VoucherRepository vouchers, Clock clock) {",
    "        this.vouchers = vouchers;",
    "        this.clock = clock;",
    "    }",
    "",
    "    public Receipt checkout(Cart cart, Optional<String> code) {",
    "        BigDecimal total = cart.total();",
    "        if (code.isPresent()) {",
    "            Voucher voucher = vouchers.find(code.get())",
    "                .orElseThrow(() -> new CheckoutException(\"Unknown voucher\"));",
    "            if (voucher.isExpired(clock.instant())) {",
    "                throw new CheckoutException(\"Voucher expired\");",
    "            }",
    "            total = voucher.applyTo(total);",
    "        }",
    "        return new Receipt(cart.items(), total);",
    "    }",
    "}",
    "",
  ].join("\n"), binary: false, tooLarge: false, size: 900 }),
  git_snapshot: ({ directory }) => ({ isRepo: true, root: directory, branch: "feature/vouchers", upstream: "origin/feature/vouchers", ahead: 2, behind: 0, changes, recentCommits: ["Add voucher model"], merging: false, stashes: [{ index: 0, subject: "WIP on main: experiments" }], remoteUrl: "git@github.com:demo/shop.git" }),
  git_branches: () => [
    { name: "feature/vouchers", isRemote: false, isCurrent: true, upstream: "origin/feature/vouchers", track: "↑2", subject: "Add voucher model", date: new Date().toISOString() },
    { name: "main", isRemote: false, isCurrent: false, upstream: "origin/main", track: "", subject: "Release 1.4", date: new Date(now - 86400e3).toISOString() },
  ],
  git_log: () => Array.from({ length: 30 }, (_, i) => ({ hash: (i * 7919).toString(16).padStart(40, "a"), subject: i === 0 ? "Add voucher model" : `Commit number ${30 - i}`, author: i % 2 ? "Alex" : "Sam", date: new Date(now - i * 3600e3).toISOString(), refs: i === 0 ? "HEAD -> feature/vouchers" : i === 3 ? "origin/main, main" : "" })),
  git_show: () => "diff --git a/x b/x\n@@ -1,2 +1,2 @@\n-old\n+new\n context",
  git_diff: () => "@@ -1,3 +1,4 @@\n package shop;\n+import java.util.*;\n public class X {}\n",
  git_head_content: () => "",
  build_scan: () => [{ path: "", name: "shop", tools: ["Maven"], tasks: [task("spring-boot:run", "service", 8080), task("test"), task("package")], profiles: ["dev", "prod"] }],
  build_runs: () => [
    { id: "b1", root: SHOP, task: task("spring-boot:run", "service", 8080), command: "mvn spring-boot:run", state: { state: "running" }, started: now - 120_000, port: 8080, health: 200, sandboxed: true },
    { id: "b2", root: SHOP, task: task("test"), command: "mvn test", state: { state: "failed", detail: "exit 1" }, started: now - 600_000, finished: now - 540_000, sandboxed: true },
  ],
  build_output: () => "[INFO] Scanning for projects...\n[INFO] BUILD SUCCESS\n  .   ____          _\n Started ShopApplication in 3.2 seconds\n[ERROR] src/main/java/shop/CheckoutService.java:42: cannot find symbol\n",
  ci_remote: () => ({ provider: "GitHub", origin: "", path: "demo/shop", webUrl: "", pipelinesPage: "", readTokenPage: "", writeTokenPage: "", hasReadToken: true, hasWriteToken: true }),
  ci_pipelines: () => [{ id: 1, iid: 812, ref: "feature/vouchers", sha: "abcdef123456", status: "failed", source: "push", createdAt: new Date().toISOString(), name: "CI" }, { id: 2, iid: 811, ref: "feature/vouchers", sha: "bcdef1234567", status: "success", source: "push", createdAt: new Date(now - 7200e3).toISOString(), name: "CI" }],
  ci_jobs: () => [
    { id: 11, name: "compile", stage: "build", status: "success", duration: 84, allowFailure: false },
    { id: 12, name: "docker-image", stage: "build", status: "success", duration: 102, allowFailure: false },
    { id: 13, name: "unit-tests", stage: "test", status: "failed", duration: 131, allowFailure: false },
    { id: 14, name: "integration-tests", stage: "test", status: "success", duration: 244, allowFailure: false },
    { id: 15, name: "lint", stage: "test", status: "failed", duration: 21, allowFailure: true },
    { id: 16, name: "sonar", stage: "quality", status: "running", duration: 40, allowFailure: false },
    { id: 17, name: "deploy-staging", stage: "deploy", status: "manual", allowFailure: false },
    { id: 18, name: "deploy-prod", stage: "deploy", status: "created", allowFailure: false },
  ],
  ci_log: () => Array.from({ length: 40 }, (_, i) => `[INFO] step ${i + 1}: compiling module shop-${i}`).join("\n") + "\n[INFO] Running VoucherTest\n[ERROR] Tests run: 12, Failures: 1\n[ERROR] VoucherTest.expired_voucher_is_rejected:42 expected <REJECTED> but was <APPLIED>\nFAIL VoucherTest\n",
  cr_list: () => [{ number: 42, title: "Vouchers in checkout", author: "sam", source: "feature/vouchers", target: "main", state: "open", draft: false, updatedAt: new Date().toISOString() }],
  specs_list: () => [],
  hooks_load: () => ({ hooks: [], problems: [], hashes: {} }),
  hook_activity: () => [],
  hook_templates: () => [],
  test_report: () => ({ suites: [], coverage: [] }),
  mermaid_scan: () => [],
  search_everywhere: () => [],
  search_text: () => [],
};

export async function mockCall(cmd: string, args: any = {}): Promise<any> {
  await new Promise((r) => setTimeout(r, 20));
  const h = handlers[cmd];
  return h ? structuredClone(h(args)) : null;
}

export const mockEnabled = import.meta.env.DEV && typeof location !== "undefined" && new URLSearchParams(location.search).has("mock");
