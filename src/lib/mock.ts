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
// Design fixtures follow ?lang=en (screenshots for the English website).
const EN = typeof location !== "undefined" && new URLSearchParams(location.search).get("lang") === "en";
const runs = [
  run("a1", "claude", "Claude Code", SHOP, EN ? "Checkout: vouchers" : "Checkout: Gutscheine", "running", { detail: "Editing CheckoutService.java" }),
  run("a2", "codex", "Codex", SHOP, EN ? "Fix flaky tests" : "Flaky Tests fixen", "needsInput", { detail: "Allow npm install?", chatCapable: true }),
  run("a3", "claude", "Claude Code", "/Users/demo/landing", EN ? "New hero section" : "Hero-Section neu", "done"),
  run("a4", "gemini", "Gemini CLI", "/Users/demo/api-gateway", "Rate Limiting", "idle"),
  run("a5", "copilot", "GitHub Copilot CLI", SHOP, EN ? "Voucher expiry check" : "Ablaufprüfung für Gutscheine", "needsInput", { detail: "Waiting for approval: mvn -q test", chat: true, chatCapable: true }),
];
// Native Copilot chat (ACP) demo.
const chatOptions = [
  { id: "mode", name: "Mode", category: "mode", current: "agent", choices: [{ value: "agent", name: "Agent" }, { value: "plan", name: "Plan" }, { value: "autopilot", name: "Autopilot" }] },
  { id: "model", name: "Model", category: "model", current: "claude-sonnet-5.5", choices: [{ value: "auto", name: "Auto" }, { value: "claude-sonnet-5.5", name: "Claude Sonnet 5.5", badge: "1x" }, { value: "claude-opus-5.5", name: "Claude Opus 5.5", badge: "15x" }, { value: "gpt-6.2-sol", name: "GPT-6.2 Sol", badge: "1x" }] },
  { id: "reasoningEffort", name: "Reasoning Effort", current: "medium", choices: ["low", "medium", "high", "xhigh"].map((v) => ({ value: v, name: v })) },
];
const chatView = {
  meta: { options: chatOptions, commands: [{ name: "compact", description: "Summarize conversation history to reduce context window usage." }, { name: "review", description: "Run code review agent to analyze changes", hint: "additional instructions" }, { name: "plan", description: "Create an implementation plan before coding", hint: "prompt" }, { name: "model", description: "Select the AI model for this session", hint: "model" }, { name: "usage", description: "Display session usage metrics and statistics" }],
    agent: "Copilot 1.0.125", busy: true, connected: true, steering: true, images: true, needsLogin: false, usage: { used: 48_200, size: 200_000 } },
  items: [
    { type: "user", id: "i1", at: now - 120_000, steered: false, checkpoint: "c".repeat(40), images: 1, text: EN ? "Reject expired vouchers in the checkout and add a test." : "Lehne abgelaufene Gutscheine im Checkout ab und schreib einen Test dazu." },
    { type: "plan", id: "i2", entries: [{ content: "Read CheckoutService and Voucher", status: "completed", priority: "high" }, { content: "Check expiry in VoucherService.redeem", status: "completed", priority: "high" }, { content: "Add VoucherServiceTest.expiredVoucher", status: "in_progress", priority: "medium" }, { content: "Run the tests", status: "pending", priority: "medium" }] },
    { type: "tool", id: "i3", callId: "t1", title: "Read CheckoutService.java", kind: "read", status: "completed", locations: [SHOP + "/src/main/java/shop/CheckoutService.java"], output: "", diffs: [] },
    { type: "agent", id: "i4", at: now - 90_000, text: EN ? "The voucher is applied in `CheckoutService.checkout` without looking at `validUntil`. I'll check it in `VoucherService.redeem`, so every caller gets the rule:" : "Der Gutschein wird in `CheckoutService.checkout` angewendet, ohne `validUntil` zu prüfen. Ich prüfe das in `VoucherService.redeem`, damit jeder Aufrufer die Regel bekommt:" },
    { type: "tool", id: "i4b", callId: "t9", title: "task_complete", kind: "other", status: "completed", locations: [], diffs: [], output: EN
      ? "**Found the gap.** Expired vouchers pass because nothing reads `validUntil`:\n\n| Place | Checks expiry |\n|---|---|\n| `CheckoutService.checkout` | no |\n| `VoucherService.redeem` | no → *now yes* |\n\n> The test follows next."
      : "**Lücke gefunden.** Abgelaufene Gutscheine gehen durch, weil niemand `validUntil` liest:\n\n| Stelle | Prüft Ablauf |\n|---|---|\n| `CheckoutService.checkout` | nein |\n| `VoucherService.redeem` | nein → *jetzt ja* |\n\n> Der Test folgt als Nächstes." },
    { type: "tool", id: "i5", callId: "t2", title: "Edit VoucherService.java", kind: "edit", status: "completed", locations: [SHOP + "/src/main/java/shop/VoucherService.java"], output: "", diffs: [{ path: SHOP + "/src/main/java/shop/VoucherService.java",
      oldText: "public Discount redeem(String code, Customer customer) {\n    Voucher v = vouchers.findByCode(code)\n        .orElseThrow(() -> new VoucherException(\"unknown\"));\n    return v.discount();\n}",
      newText: "public Discount redeem(String code, Customer customer) {\n    Voucher v = vouchers.findByCode(code)\n        .orElseThrow(() -> new VoucherException(\"unknown\"));\n    if (v.validUntil().isBefore(clock.instant())) {\n        throw new VoucherException(\"expired\");\n    }\n    return v.discount();\n}" }] },
    { type: "tool", id: "i6", callId: "t3", title: "mvn -q test -Dtest=VoucherServiceTest", kind: "execute", status: "pending", locations: [], output: "", diffs: [] },
    { type: "permission", id: "i7", title: "mvn -q test -Dtest=VoucherServiceTest", callId: "t3", options: [{ optionId: "once", name: EN ? "Allow" : "Erlauben", kind: "allow_once" }, { optionId: "always", name: EN ? "Always allow mvn" : "mvn immer erlauben", kind: "allow_always" }, { optionId: "no", name: EN ? "Reject" : "Ablehnen", kind: "reject_once" }], choice: null },
  ],
};
const task = (name: string, kind = "task", port?: number) => ({ id: `Maven::${name}`, tool: "Maven", project: "", title: name, kind, argv: ["mvn", name], script: null, port: port ?? null, healthPath: port ? "/actuator/health" : null, acceptsProfile: true, debuggable: name === "spring-boot:run" || name === "test" });
const changes = [
  { path: "src/main/java/shop/CheckoutService.java", code: " M", added: 24, removed: 7, staged: false, unstaged: true, conflict: false, marker: "M" },
  { path: "src/main/java/shop/Voucher.java", code: "A ", added: 58, removed: 0, staged: true, unstaged: false, conflict: false, marker: "A" },
  { path: "docs/vouchers.md", code: "??", added: 0, removed: 0, staged: false, unstaged: false, conflict: false, marker: "?" },
  { path: "src/test/java/shop/VoucherServiceTest.java", code: "??", added: 0, removed: 0, staged: false, unstaged: false, conflict: false, marker: "?" },
];
// `&conflict`: a merge with conflicts; `&worktree`: the project is an agent's worktree.
const demo = new URLSearchParams(location.search);
if (demo.has("conflict")) changes.unshift({ path: "src/main/java/shop/Cart.java", code: "UU", added: 0, removed: 0, staged: false, unstaged: true, conflict: true, marker: "C" });
const CONFLICT = "package shop;\n\nimport java.math.BigDecimal;\nimport java.util.List;\n\npublic class Cart {\n    private final List<Item> items;\n\n    public Cart(List<Item> items) {\n        this.items = items;\n    }\n\n    public BigDecimal total() {\n<<<<<<< HEAD\n        return items.stream().map(Item::price).reduce(BigDecimal.ZERO, BigDecimal::add);\n=======\n        BigDecimal sum = BigDecimal.ZERO;\n        for (Item i : items) sum = sum.add(i.price());\n        return sum.setScale(2);\n>>>>>>> main\n    }\n\n    public int size() {\n<<<<<<< HEAD\n        return items.size();\n=======\n>>>>>>> main\n    }\n}\n";
const sandbox = { enabled: true, domains: ["registry.npmjs.org", "repo.maven.apache.org"], ports: [5432], folders: [{ path: "~/.m2", write: true }], projects: [], credentials: [{ name: "OPENAI_API_KEY", mode: "proxy", upstream: "https://api.openai.com", header: "Authorization", format: "Bearer {}", enabled: true }], agentKeychain: true, gitSSH: false };
const agents = ["claude:Claude Code", "codex:Codex", "copilot:GitHub Copilot", "gemini:Gemini CLI", "opencode:OpenCode"].map((x, i) => {
  const [kind, displayName] = x.split(":");
  return { kind, displayName, executable: kind, installHint: `npm i -g ${kind}`, loginHint: "", canLogin: true, statusSource: "", modelChoices: i === 0 ? ["opus", "sonnet", "haiku"] : [], effortChoices: i === 0 ? ["low", "medium", "high"] : [], installed: kind !== "gemini", chat: kind === "copilot" || kind === "claude" || kind === "codex", path: `/opt/homebrew/bin/${kind}` };
});


// Guided spec demo (KissSDD), at the plan review.
const req = EN
  ? "# Requirements: Vouchers in checkout\n\nCustomers redeem a voucher code in the checkout.\n\n### Requirement 1\n\n**User story:** As a customer, I want to enter a voucher code, so that I pay the discounted price.\n\n1. WHEN a valid code is entered THEN the system SHALL apply the discount to the total.\n2. IF the code has expired THEN the system SHALL reject it with a message.\n\n### Requirement 2\n\n**User story:** As a shop owner, I want each code to be used once per customer, so that vouchers can't be abused.\n\n1. WHEN a customer reuses a code THEN the system SHALL reject it.\n\n## Open questions\n"
  : "# Anforderungen: Gutscheine im Checkout\n\nKunden lösen im Checkout einen Gutscheincode ein.\n\n### Requirement 1\n\n**User Story:** Als Kunde möchte ich einen Gutscheincode eingeben, damit ich den reduzierten Preis zahle.\n\n1. WHEN ein gültiger Code eingegeben wird THEN the system SHALL den Rabatt auf die Summe anwenden.\n2. IF der Code abgelaufen ist THEN the system SHALL ihn mit einer Meldung ablehnen.\n\n### Requirement 2\n\n**User Story:** Als Shop-Betreiber möchte ich, dass jeder Code pro Kunde nur einmal gilt, damit Gutscheine nicht missbraucht werden.\n\n1. WHEN ein Kunde einen Code erneut verwendet THEN the system SHALL ihn ablehnen.\n\n## Offene Fragen\n";
const tech = "# Technical specification\n\n- Java 21, Spring Boot 3.5, Maven\n- Layers: web → service → repository; no business logic in controllers\n- PostgreSQL with Flyway migrations\n- Tests: JUnit 5, AssertJ, Testcontainers; `mvn -q verify`\n- Front end: Angular 19 in `web/`, `npm test`\n";
const plan = `# Implementation plan: ${EN ? "Vouchers in checkout" : "Gutscheine im Checkout"}\n\n## Approach\n\nA \`Voucher\` entity with a Flyway migration, a \`VoucherService\` used by \`CheckoutService.checkout\`, an endpoint \`POST /api/checkout/voucher\`. Unit tests for the service, an integration test with Testcontainers.\n\n## Tasks\n\n- [ ] 1. Voucher entity and migration\n  - _Requirements: 1.1, 1.2_\n- [ ] 2. VoucherService with expiry and single use\n  - _Requirements: 1.2, 2.1_\n- [ ] 3. Apply the voucher in CheckoutService\n  - _Requirements: 1.1_\n- [ ] 4. Endpoint and integration test\n  - _Requirements: 1.1, 2.1_\n`;
const planReview = EN
  ? "Verdict: changes needed\n\n1. **major** – Task 2: single use per customer needs a unique constraint (voucher, customer), not only a check in the service.\n2. **minor** – Task 4: add a test for an expired code at the endpoint.\n"
  : "Verdict: changes needed\n\n1. **major** – Task 2: Einmalige Nutzung pro Kunde braucht einen Unique-Constraint (Gutschein, Kunde), nicht nur eine Prüfung im Service.\n2. **minor** – Task 4: Test für einen abgelaufenen Code am Endpunkt ergänzen.\n";
const kissSteps = ["functional", "technical", "plan", "review", "implement", "final", "complete"];
const kissDone = new Set(["functional", "technical", "plan"]);
const parseTasks = (md: string) => [...md.matchAll(/^- \[( |x)\] (\d+)\. (.*)$/gm)].map((m, i) => ({ id: m[2], title: m[3], done: m[1] === "x", depth: 0, line: i, details: [], requirements: [] }));
function specView() {
  const steps = kissSteps.map((step, i) => {
    const blocked = i > 1 && kissSteps.slice(0, i).some((x) => !kissDone.has(x));
    return { step, state: kissDone.has(step) ? "done" : blocked ? "blocked" : ["functional", "technical", "review", "final"].includes(step) ? "draft" : "todo" };
  });
  const current = steps.find((s) => s.state !== "done")?.step ?? null;
  const tasks = parseTasks(plan);
  return {
    id: ".hearth/specs/vouchers", slug: "vouchers", name: EN ? "Vouchers in checkout" : "Gutscheine im Checkout",
    record: { name: "", idea: EN ? "Customers redeem voucher codes in the checkout (#57)." : "Kunden lösen im Checkout Gutscheincodes ein (#57).", created: new Date(now - 86400e3).toISOString(), kind: "feature", guided: true, checks: {}, approved: {}, issue: { number: 57, title: EN ? "Vouchers in checkout" : "Gutscheine im Checkout", url: "https://github.com/demo/shop/issues/57" }, iteration: 1 },
    documents: { requirements: req, tasks: plan }, status: { requirements: "approved", design: "missing", tasks: kissDone.has("review") ? "approved" : "draft" },
    tasks, currentPhase: "tasks", complete: !current, findings: [],
    traces: [["1.1", "WHEN a valid code is entered THEN the system SHALL apply the discount"], ["1.2", "IF the code has expired THEN the system SHALL reject it"], ["2.1", "WHEN a customer reuses a code THEN the system SHALL reject it"]].map(([id, text]) => ({ criterion: { id, text, ears: true }, tasks: ["2"], state: "planned" })),
    checklists: { requirements: [], design: [], tasks: [] },
    kiss: { steps, current, techPath: ".hearth/steering/tech.md", tech, planReview: { path: ".hearth/specs/vouchers/review-plan.md", text: planReview, verdict: "changes", stale: false }, codeReview: null, iteration: 1, complete: !current },
  };
}

// Test pyramid demo: sources and reports of a shop with a web front end.
const tf = (path: string, level: string, tests: number, purpose = "functional", kinds: string[] = [], reason = "default") => ({ path, level, purpose, kinds, tests, reason });
const testFiles = [
  tf("src/test/java/shop/CartTest.java", "unit", 14), tf("src/test/java/shop/VoucherTest.java", "unit", 22, "functional", ["property"]),
  tf("src/test/java/shop/PriceCalculatorTest.java", "unit", 31), tf("src/test/java/shop/CheckoutServiceTest.java", "unit", 18),
  tf("web/src/cart/cart.test.ts", "unit", 12, "functional", ["snapshot"]), tf("web/src/format.test.ts", "unit", 9),
  tf("web/src/cart/CartView.test.tsx", "component", 11, "functional", [], "@testing-library/react"),
  tf("src/test/java/shop/CartControllerTest.java", "component", 7, "functional", [], "@WebMvcTest"),
  tf("src/test/java/shop/CheckoutApiIT.java", "integration", 6, "functional", [], "integration naming"),
  tf("src/test/java/shop/OrderPactTest.java", "integration", 3, "functional", ["contract"]),
  tf("src/jmh/java/shop/PriceBenchmark.java", "unit", 2, "performance"),
  tf("web/e2e/checkout.spec.ts", "system", 5, "functional", ["smoke"], "Playwright test folder"),
  tf("web/e2e/a11y.spec.ts", "system", 3, "usability", [], "Playwright test folder"),
  tf("load/k6/checkout.js", "system", 1, "performance"),
];
const lv = (level: string, files: number, tests: number, reported: number, failed: number, time: number) => ({ level, files, tests, reported, failed, skipped: 0, time });
const matrix = ["unit", "component", "integration", "system"].flatMap((level) => ["functional", "performance", "reliability", "security", "usability"].map((purpose) => {
  const fs = testFiles.filter((f) => f.level === level && f.purpose === purpose);
  return { level, purpose, files: fs.length, tests: fs.reduce((a, f) => a + f.tests, 0) };
}));
const tcase = (suite: string, name: string, level: string, outcome = "passed", time = 0.012) => ({ id: `${suite}#${name}`, suite, className: suite, name, time, outcome, level, message: outcome === "failed" ? "expected 90.00 but was 100.00" : null, details: null });
const testReport = {
  suites: [
    { id: "s1", name: "shop.VoucherTest", file: "target/surefire-reports/TEST-shop.VoucherTest.xml", failed: 1, level: "unit", cases: [tcase("shop.VoucherTest", "appliesPercentage", "unit", "failed"), tcase("shop.VoucherTest", "rejectsExpired", "unit")] },
    { id: "s2", name: "shop.CartTest", file: "target/surefire-reports/TEST-shop.CartTest.xml", failed: 0, level: "unit", cases: [tcase("shop.CartTest", "addsItem", "unit"), tcase("shop.CartTest", "removesItem", "unit")] },
    { id: "s3", name: "shop.CartControllerTest", file: "target/surefire-reports/TEST-shop.CartControllerTest.xml", failed: 0, level: "component", cases: [tcase("shop.CartControllerTest", "returnsCart", "component", "passed", 0.4)] },
    { id: "s4", name: "shop.CheckoutApiIT", file: "target/failsafe-reports/TEST-shop.CheckoutApiIT.xml", failed: 0, level: "integration", cases: [tcase("shop.CheckoutApiIT", "placesOrder", "integration", "passed", 3.2)] },
  ],
  coverage: [{ source: "target/site/jacoco/jacoco.xml", covered: 812, total: 1040 }],
  files: testFiles,
  pyramid: {
    levels: [lv("unit", 7, 108, 4, 1, 0.05), lv("component", 2, 18, 1, 0, 0.4), lv("integration", 2, 9, 1, 0, 3.2), lv("system", 3, 9, 0, 0, 0)],
    matrix,
    kinds: [{ kind: "smoke", files: 1, tests: 5 }, { kind: "acceptance", files: 0, tests: 0 }, { kind: "contract", files: 1, tests: 3 }, { kind: "snapshot", files: 1, tests: 12 }, { kind: "property", files: 1, tests: 22 }],
    shape: "pyramid",
    hints: [{ code: "failing", level: "unit", count: 1 }, { code: "notRun", level: "system" }],
    configured: false,
  },
};

// Agent plugin marketplace demo.
const caps = (o: any = {}) => ({ name: null, version: null, description: null, commands: [], agents: [], skills: [], outputStyles: [], hooks: [], mcpServers: [], lspServers: [], domains: [], hash: "h", executes: false, ...o });
const entry = (name: string, description: string, o: any = {}) => ({ id: `${name}@claude-plugins-official`, marketplace: "claude-plugins-official", name, displayName: null, description, version: null, author: "Anthropic", category: "development", tags: [], homepage: "https://github.com/anthropics/claude-plugins-official", source: { kind: "relative", path: `./plugins/${name}` }, supported: true, installed: false, installedVersion: null, updateAvailable: false, ...o });
const pluginCatalog = {
  marketplaces: [
    { name: "claude-plugins-official", source: "anthropics/claude-plugins-official", description: "Directory of popular Claude Code extensions", owner: "Anthropic", pluginCount: 316, refreshed: now - 3_600_000, error: null, local: false },
    { name: "team-tools", source: "~/work/team-plugins", description: "Our internal plugins", owner: "Platform team", pluginCount: 4, refreshed: now - 600_000, error: null, local: true },
  ],
  plugins: [
    entry("agent-sdk-dev", "Development kit for working with the Claude Agent SDK", { installed: true, installedVersion: "1.0.0" }),
    entry("code-review", "Automated code review for pull requests using multiple specialized agents", { category: "productivity", updateAvailable: true, installed: true, installedVersion: "0.9.0", version: "1.0.0" }),
    entry("security-guidance", "Security reminder hook that warns about potential security issues when editing files", { category: "security" }),
    entry("playwright", "Browser automation and end-to-end testing MCP server by Microsoft", { category: "testing", author: "Microsoft", source: { kind: "git", url: "https://github.com/microsoft/playwright-mcp.git", sha: "4f1c2d9e0a" } }),
    entry("aikido", "Aikido Security scanning for Claude Code — SAST, secrets, and IaC vulnerability detection powered by the Aikido MCP server.", { category: "security", author: "Aikido" }),
    entry("npm-only", "Published as an npm package", { supported: false, source: { kind: "unsupported", description: "source type “npm”" } }),
  ],
  installed: [
    { id: "agent-sdk-dev@claude-plugins-official", name: "agent-sdk-dev", marketplace: "claude-plugins-official", description: "Development kit for working with the Claude Agent SDK", version: "1.0.0", commit: "a1b2c3d4e5f6", installedAt: now - 86_400_000, agents: ["claude"], capabilities: caps({ commands: ["new-sdk-app"], agents: ["agent-sdk-verifier-py", "agent-sdk-verifier-ts"] }), dir: "~/Library/Application Support/Hearth/plugins/installed/claude-plugins-official/agent-sdk-dev", updateAvailable: false, tampered: false },
    { id: "code-review@claude-plugins-official", name: "code-review", marketplace: "claude-plugins-official", description: "Automated code review", version: "0.9.0", commit: null, installedAt: now - 5 * 86_400_000, agents: ["claude"], capabilities: caps({ commands: ["code-review"] }), dir: "…/code-review", updateAvailable: true, tampered: false },
  ],
  supportedAgents: ["claude"],
};
const pluginPreview = (a: any) => ({
  stagingId: "0".repeat(32), id: `${a.name}@${a.marketplace}`, name: a.name, marketplace: a.marketplace, description: "Security reminder hook", version: "1.2.0", commit: "9f8e7d6c5b4a", files: 6, bytes: 14_200,
  capabilities: caps({ commands: ["security-check"], skills: ["owasp-top-10"], executes: true, hooks: [{ event: "PreToolUse", matcher: "Edit|Write", command: "python3 ${CLAUDE_PLUGIN_ROOT}/hooks/security_reminder.py" }], mcpServers: [{ name: "advisories", transport: "http", target: "https://mcp.example.com/advisories" }], domains: ["mcp.example.com"] }),
  readme: "# Security Guidance\n\nWarns about **injection**, unsafe deserialisation and secrets before Claude edits a file.\n\n```bash\n/security-check src/\n```",
  previouslyApproved: false, installedVersion: null, installedAgents: [],
});

const handlers: Record<string, (a: any) => any> = {
  app_info: () => ({ version: new URLSearchParams(location.search).get("update") || "2.0.0-alpha.1", home: "", support: "", nono: "/opt/homebrew/bin/nono", nonoVersion: "0.9", agents }),
  check_update: () => ({ current: "2.0.0", available: false, download: "", homebrew: false }),
  sandbox_settings: () => sandbox,
  save_sandbox_settings: ({ settings }) => Object.assign(sandbox, settings),
  export_settings: () => null,
  preview_settings_import: () => ({ domains: ["registry.npmjs.org"], ports: [5432], folders: [{ path: "~/.m2", write: true }], preferences: { tabSize: 2 }, rejected: [{ entry: "~/.ssh", reason: "This folder contains credentials and stays blocked." }] }),
  installed_jdks: () => [{ home: "/Library/Java/JavaVirtualMachines/temurin-21.jdk/Contents/Home", version: "21.0.5", name: "temurin-21.jdk" }],
  default_jdk: () => null,
  credential_exists: () => true,
  agents_list: () => runs,
  agent_chat: () => chatView,
  agent_chat_set_option: ({ option, value }) => { const o = chatOptions.find((x) => x.id === option); if (o) o.current = value; return chatView.meta; },
  copilot_config_list: ({ scope }) => (scope === "user" ? { model: "claude-sonnet-5.5", memory: false, allowedUrls: ["github.com", "repo.maven.apache.org"], footer: { showQuota: false } } : {}),
  copilot_config_help: () => [
    { key: "model", description: "AI model to use for Copilot CLI.", values: ["claude-sonnet-5.5", "claude-opus-5.5", "gpt-6.2-sol"] },
    { key: "memory", description: "whether to enable agentic memory (cross-session fact recall); defaults to `true`.", values: [] },
    { key: "askUser", description: "Let the agent ask clarifying questions through the ask_user question form.", values: [] },
    { key: "includeCoAuthoredBy", description: "whether to add a Co-authored-by trailer to git commits; defaults to `true`.", values: [] },
    { key: "footer.showQuota", description: "Show account-wide Copilot plan usage in the footer.", values: [] },
  ],
  agent_kinds: () => agents,
  agent_start: () => "a1",
  agent_scrollback: () => b64([
    "\x1b[38;5;209m✻\x1b[0m \x1b[1mWelcome to Claude Code!\x1b[0m",
    "",
    "\x1b[2m  cwd: /Users/demo/shop   sandbox: nono\x1b[0m",
    "",
    EN ? "> Add vouchers to the checkout: check the code, apply the discount, reject expired ones." : "> Implementiere Gutscheine im Checkout: Code prüfen, Rabatt abziehen, abgelaufene ablehnen.",
    "",
    EN ? "\x1b[38;5;114m●\x1b[0m Let me look at the checkout first." : "\x1b[38;5;114m●\x1b[0m Ich sehe mir zuerst den Checkout an.",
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
  agent_journal: () => {
    const n = (id: string, kind: string, title: string, status: string, path: string, children: any[] = [], extra: any = {}) =>
      ({ id, kind, title, status, path, children, rejected: [], openBelow: children.filter((c: any) => c.status === "open" || c.status === "running" || c.status === "blocked").length, order: 0, ...extra });
    return {
      current: "s2.2",
      nodes: [
        n("s1", "step", (EN ? "Understand the checkout flow and where vouchers fit in" : "Checkout-Ablauf verstehen und wo Gutscheine hineinpassen"), "done", "s1", [
          n("d1", "decision", (EN ? "Model vouchers as their own aggregate instead of a field on Order" : "Gutscheine als eigenes Aggregat statt als Feld an Order modellieren"), "done", "s1.d1", [], {
            why: (EN ? "Vouchers have their own lifecycle (issued, redeemed, expired) and are shared across orders; a field on Order would duplicate the rules in every place that creates an order." : "Gutscheine haben einen eigenen Lebenszyklus (ausgegeben, eingelöst, abgelaufen) und gelten über Bestellungen hinweg; ein Feld an Order würde die Regeln überall verdoppeln, wo Bestellungen entstehen."),
            rejected: (EN ? ["Add a voucherCode column to Order", "Reuse the existing Discount entity"] : ["Spalte voucherCode an Order", "Vorhandene Discount-Entity wiederverwenden"]),
          }),
        ]),
        n("s2", "step", (EN ? "Implement the voucher model, repository and the REST endpoint for applying a voucher to the cart" : "Gutschein-Modell, Repository und REST-Endpunkt zum Einlösen im Warenkorb umsetzen"), "running", "s2", [
          n("s2.1", "step", (EN ? "Voucher entity with percentage and fixed amount" : "Voucher-Entity mit Prozent- und Festbetrag"), "done", "s2.s2.1"),
          n("s2.2", "step", (EN ? "POST /cart/voucher validates expiry and minimum order value" : "POST /cart/voucher prüft Ablauf und Mindestbestellwert"), "running", "s2.s2.2"),
          n("q1", "question", (EN ? "Should expired vouchers return 410 Gone or 422 Unprocessable Entity?" : "Sollen abgelaufene Gutscheine 410 Gone oder 422 Unprocessable Entity liefern?"), "open", "s2.q1"),
          n("d2", "decision", (EN ? "Store amounts as BigDecimal with scale 2" : "Beträge als BigDecimal mit Scale 2 speichern"), "done", "s2.d2", [], { why: (EN ? "Avoids rounding errors with percentages." : "Vermeidet Rundungsfehler bei Prozenten."), revoked: { reason: (EN ? "Use the Money value object that already exists." : "Das vorhandene Value Object Money verwenden."), replacedBy: null } }),
        ]),
        n("s3", "step", (EN ? "Tests for VoucherService and the controller slice" : "Tests für VoucherService und den Controller-Slice"), "planned", "s3"),
        n("q2", "question", (EN ? "Do vouchers stack?" : "Lassen sich Gutscheine kombinieren?"), "answered", "q2", [], { answer: (EN ? "No – one voucher per order, the product owner confirmed it." : "Nein – ein Gutschein pro Bestellung, vom Product Owner bestätigt.") }),
      ],
    };
  },
  project_open: ({ path }) => ({ root: path, name: path.split("/").pop(), isRepo: true }),
  fs_list: ({ path }) => path === "" ? [
    { name: "docs", path: "docs", dir: true, excluded: false, symlink: false },
    { name: "src", path: "src", dir: true, excluded: false, symlink: false },
    { name: "target", path: "target", dir: true, excluded: true, symlink: false },
    { name: "pom.xml", path: "pom.xml", dir: false, excluded: false, symlink: false },
    { name: "README.md", path: "README.md", dir: false, excluded: false, symlink: false },
  ] : [],
  fs_read: ({ path }) => path.endsWith("Cart.java") ? { text: CONFLICT, binary: false, tooLarge: false, size: 700 } : ({ text: [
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
  git_snapshot: ({ directory }) => ({ isRepo: true, root: directory, branch: "feature/vouchers", upstream: "origin/feature/vouchers", ahead: 2, behind: 0, changes, recentCommits: ["Add voucher model"], merging: demo.has("conflict"), mergeMessage: demo.has("conflict") ? "Merge branch 'main' into feature/vouchers" : null, stashes: [{ index: 0, subject: "WIP on main: experiments" }], remoteUrl: "git@github.com:demo/shop.git" }),
  git_branches: () => [
    { name: "feature/vouchers", isRemote: false, isCurrent: true, upstream: "origin/feature/vouchers", track: "↑2", subject: "Add voucher model", date: new Date().toISOString() },
    { name: "main", isRemote: false, isCurrent: false, upstream: "origin/main", track: "", subject: "Release 1.4", date: new Date(now - 86400e3).toISOString() },
  ],
  git_log: () => Array.from({ length: 30 }, (_, i) => ({ hash: (i * 7919).toString(16).padStart(40, "a"), subject: i === 0 ? "Add voucher model" : `Commit number ${30 - i}`, author: i % 2 ? "Alex" : "Sam", date: new Date(now - i * 3600e3).toISOString(), refs: i === 0 ? "HEAD -> feature/vouchers" : i === 3 ? "origin/main, main" : "" })),
  git_ignore: ({ directory }) => `${directory}/.gitignore`,
  git_show: () => "diff --git a/x b/x\n@@ -1,2 +1,2 @@\n-old\n+new\n context",
  git_diff: () => "@@ -17,7 +17,9 @@\n     public Receipt checkout(Cart cart, Optional<String> code) {\n-        BigDecimal total = cart.sum();\n+        BigDecimal total = cart.total();\n         if (code.isPresent()) {\n+            // Expired vouchers are refused\n+            Voucher voucher = vouchers.find(code.get());\n         }\n@@ -40,3 +42,2 @@\n     }\n-    private int unused = 0;\n }\n",
  git_head_content: () => "",
  git_blame: () => Array.from({ length: 29 }, (_, i) => {
    const [hash, author, days, summary] = i > 18 && i < 26 ? ["00000000", "Not Committed Yet", 0, ""] : i > 10 ? ["4be1c0de", "Alex", 12, "Inject the clock"] : ["a91f3c27", "Sam", 210, "Add checkout"];
    return { line: i + 1, hash, author, time: Math.floor(now / 1000) - (days as number) * 86400, summary };
  }),
  checkpoint_list: () => [{ id: "c".repeat(40), at: now - 120_000, title: "Reject expired vouchers in the checkout and add a test." }, { id: "d".repeat(40), at: now - 3_900_000, title: "Before going back" }],
  checkpoint_diff: () => "diff --git a/src/main/java/shop/VoucherService.java b/src/main/java/shop/VoucherService.java\n--- a/src/main/java/shop/VoucherService.java\n+++ b/src/main/java/shop/VoucherService.java\n@@ -12,3 +12,6 @@\n     Voucher v = vouchers.findByCode(code);\n+    if (v.validUntil().isBefore(clock.instant())) {\n+        throw new VoucherException(\"expired\");\n+    }\n     return v.discount();\n }\n",
  checkpoint_restore: () => ({ undo: "e".repeat(40), restored: 2, deleted: 1 }),
  worktree_list: ({ directory }) => (demo.has("worktree") ? [{ path: directory, repo: "/Users/demo/main", branch: "agent/reject-expired-vouchers", base: "main", admin: "x" }] : []),
  lsp_query: ({ query }) => query.type === "hover" ? { contents: { kind: "markdown", value: "```java\nBigDecimal Cart.total()\n```\nSum of all items in the cart." } } : query.type === "format" ? [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } }, newText: "// formatted\n" }] : null,
  build_scan: () => [{ path: "", name: "shop", tools: ["Maven"], tasks: [task("spring-boot:run", "service", 8080), task("test"), task("package")], profiles: ["dev", "prod"] }],
  maven_projects: () => {
    const plug = (prefix: string, goals: string[], implicit = true, groupId = "org.apache.maven.plugins", artifactId = `maven-${prefix}-plugin`, version?: string) => ({ groupId, artifactId, version, prefix, goals, implicit });
    const base = [plug("clean", ["clean"]), plug("compiler", ["compile", "testCompile"]), plug("deploy", ["deploy", "deploy-file"]), plug("install", ["install", "install-file"]), plug("jar", ["jar", "test-jar"]), plug("resources", ["copy-resources", "resources", "testResources"]), plug("site", ["deploy", "site"]), plug("surefire", ["test"], false, undefined, undefined, "3.2.5")];
    const dep = (groupId: string, artifactId: string, version: string | null, scope = "compile") => ({ groupId, artifactId, version, scope, optional: false });
    const module = (name: string, deps: ReturnType<typeof dep>[], extra: ReturnType<typeof plug>[] = []) => ({ path: name, name: `shop-${name}`, groupId: "com.demo", artifactId: `shop-${name}`, version: "1.4.0-SNAPSHOT", packaging: "jar", plugins: [...base, ...extra].sort((a, b) => a.prefix.localeCompare(b.prefix)), dependencies: deps, profiles: [], modules: [] });
    return [{
      path: "", name: "Demo Shop", groupId: "com.demo", artifactId: "shop", version: "1.4.0-SNAPSHOT", packaging: "pom",
      plugins: [plug("clean", ["clean"]), plug("deploy", ["deploy"]), plug("install", ["install"]), plug("site", ["site"])],
      dependencies: [], profiles: ["dev", "prod"],
      modules: [
        module("api", [dep("org.springframework.boot", "spring-boot-starter-web", "3.3.1"), dep("com.demo", "shop-core", "1.4.0-SNAPSHOT"), dep("org.junit.jupiter", "junit-jupiter", null, "test")],
          [plug("spring-boot", ["build-image", "repackage", "run", "start", "stop"], false, "org.springframework.boot", "spring-boot-maven-plugin", "3.3.1")]),
        module("core", [dep("jakarta.validation", "jakarta.validation-api", "3.1.0"), dep("org.assertj", "assertj-core", "3.26.0", "test")]),
      ],
    }];
  },
  maven_run: () => "b1",
  debug_start: ({ breakpoints }) => {
    mockEmit("debug", { session: "d1", event: "breakpoints", body: { path: breakpoints[0]?.path, breakpoints: (breakpoints[0]?.breakpoints ?? []).map(() => ({ verified: true })) } });
    mockEmit("debug", { session: "d1", event: "output", body: { category: "stdout", output: "Started ShopApplication in 3.2 seconds (process running for 3.6)\n" } });
    mockEmit("debug", { session: "d1", event: "stopped", body: { reason: "breakpoint", threadId: 1 } });
    return "d1";
  },
  debug_request: ({ command }) => ({
    threads: { threads: [{ id: 1, name: "http-nio-8080-exec-1" }, { id: 2, name: "main" }] },
    stackTrace: { stackFrames: [
      { id: 11, name: "CheckoutService.checkout(Cart, Optional)", line: 18, column: 1, source: { name: "App.java", path: "/demo/shop/src/main/java/shop/App.java" } },
      { id: 12, name: "CheckoutController.checkout(Long)", line: 31, column: 1, source: { name: "CheckoutController.java", path: "/demo/shop/src/main/java/shop/CheckoutController.java" } },
      { id: 13, name: "DirectMethodHandleAccessor.invoke(Object, Object[])", line: 103, column: 1, source: { name: "DirectMethodHandleAccessor.java" } },
    ] },
    scopes: { scopes: [{ name: "Local", variablesReference: 100 }] },
    variables: { variables: [
      { name: "this", value: "CheckoutService@4211", type: "shop.CheckoutService", variablesReference: 101 },
      { name: "cart", value: "Cart@4302 \"3 items, total=49.90\"", type: "shop.Cart", variablesReference: 102 },
      { name: "code", value: "Optional[SPRING10]", type: "java.util.Optional", variablesReference: 103 },
    ] },
    evaluate: { result: "44.91", type: "double" },
  } as Record<string, unknown>)[command] ?? {},
  docker_engines: () => ({ limaInstalled: true, engines: [
    { id: "docker:unix:///lima/docker.sock", name: "Lima: docker", kind: "docker", running: true, detail: "unix:///lima/docker.sock", canStart: false },
    { id: "lima:default", name: "Lima: default", kind: "lima", running: false, detail: "VM stopped", canStart: true },
  ] }),
  docker_containers: () => [
    { id: "3f2a9c1b7d4e", name: "shop-db-1", image: "postgres:17", state: "running", status: "Up 12 minutes", ports: "0.0.0.0:5432->5432/tcp", hostPorts: [5432], created: "", command: "docker-entrypoint.sh postgres", compose: "shop" },
    { id: "8c1d2e3f4a5b", name: "mailpit", image: "axllent/mailpit", state: "running", status: "Up 12 minutes", ports: "0.0.0.0:8025->8025/tcp", hostPorts: [8025], created: "", command: "/mailpit", compose: null },
    { id: "a1b2c3d4e5f6", name: "redis", image: "redis:7", state: "exited", status: "Exited (0) 2 hours ago", ports: "", hostPorts: [], created: "", command: "redis-server", compose: null },
  ],
  docker_logs: () => "PostgreSQL init process complete; ready for start up.\n2026-12-10 14:02:11 UTC [1] LOG:  database system is ready to accept connections\n",
  docker_images: () => ["postgres:17", "redis:7", "nginx:latest"],
  build_start: () => "b1",
  spring_index: () => {
    const loc = (cls: string, line: number) => ({ uri: `file:///demo/shop/src/main/java/${cls.replace(/\./g, "/")}.java`, range: { start: { line, character: 0 }, end: { line, character: 10 } } });
    const ann = (t: string) => ({ annotationType: t, isMetaAnnotation: false });
    const ip = (name: string, type: string, cls: string, line: number) => ({ name, type, location: loc(cls, line), annotations: [] });
    const mapping = (m: string, path: string, line: number) => ({ path, httpMethods: [m], contentTypes: [], acceptTypes: [], symbolLabel: `@${path} -- ${m}`, range: { start: { line, character: 2 }, end: { line, character: 30 } }, children: [] });
    return [{ name: "shop", uri: "file:///demo/shop/", indexed: true, beans: [
      { name: "checkoutService", type: "shop.CheckoutService", location: loc("shop.CheckoutService", 7), annotations: [ann("org.springframework.stereotype.Service")], supertypes: ["java.lang.Object"], injectionPoints: [ip("vouchers", "shop.VoucherRepository", "shop.CheckoutService", 8), ip("clock", "java.time.Clock", "shop.CheckoutService", 9)], children: [] },
      { name: "checkoutController", type: "shop.web.CheckoutController", location: loc("shop.web.CheckoutController", 12), annotations: [ann("org.springframework.web.bind.annotation.RestController")], supertypes: [], injectionPoints: [ip("checkout", "shop.CheckoutService", "shop.web.CheckoutController", 14)],
        children: [mapping("GET", "/api/cart", 20), mapping("POST", "/api/checkout", 28), mapping("GET", "/api/vouchers/{code}", 36)] },
      { name: "voucherRepository", type: "shop.VoucherRepository", location: loc("shop.VoucherRepository", 5), annotations: [ann("org.springframework.stereotype.Repository")], supertypes: ["org.springframework.data.jpa.repository.JpaRepository"], injectionPoints: [], isInterface: true, children: [] },
      { name: "shopConfig", type: "shop.ShopConfig", location: loc("shop.ShopConfig", 9), annotations: [ann("org.springframework.context.annotation.Configuration")], isConfiguration: true, supertypes: [], injectionPoints: [], children: [] },
      { name: "clock", type: "java.time.Clock", location: loc("shop.ShopConfig", 12), annotations: [ann("org.springframework.context.annotation.Bean")], supertypes: [], injectionPoints: [], children: [] },
    ] }];
  },
  spring_actuator: ({ endpoint }) => {
    const cls = (c: string) => `file [/demo/shop/target/classes/${c.replace(/\./g, "/")}.class]`;
    const bean = (type: string, deps: string[] = [], extra: Record<string, unknown> = {}) => ({ aliases: [], scope: "singleton", type, resource: type.startsWith("shop.") ? cls(type) : null, dependencies: deps, ...extra });
    const data: Record<string, unknown> = {
      beans: { contexts: { application: { parentId: null, beans: {
        shopApplication: bean("shop.ShopApplication$$SpringCGLIB$$0"),
        checkoutService: bean("shop.CheckoutService", ["voucherRepository", "clock"]),
        checkoutController: bean("shop.web.CheckoutController", ["checkoutService"]),
        voucherRepository: bean("jdk.proxy2.$Proxy112", ["jpaSharedEM_entityManagerFactory"], { resource: cls("shop.VoucherRepository") }),
        clock: bean("java.time.Clock$SystemClock", [], { resource: "class path resource [shop/ShopConfig.class]" }),
        shopConfig: bean("shop.ShopConfig$$SpringCGLIB$$0"),
        cartSession: bean("shop.web.CartSession", [], { scope: "session" }),
        jpaSharedEM_entityManagerFactory: bean("jdk.proxy2.$Proxy98", ["entityManagerFactory"]),
        entityManagerFactory: bean("org.springframework.orm.jpa.LocalContainerEntityManagerFactoryBean", ["dataSource"], { resource: "class path resource [org/springframework/boot/autoconfigure/orm/jpa/HibernateJpaConfiguration.class]" }),
        dataSource: bean("com.zaxxer.hikari.HikariDataSource", [], { resource: "class path resource [org/springframework/boot/autoconfigure/jdbc/DataSourceConfiguration$Hikari.class]" }),
        requestMappingHandlerMapping: bean("org.springframework.web.servlet.mvc.method.annotation.RequestMappingHandlerMapping"),
      } } } },
      mappings: { contexts: { application: { mappings: { dispatcherServlets: { dispatcherServlet: [
        ...[["GET", "/api/cart", "cart"], ["POST", "/api/checkout", "checkout"], ["GET", "/api/vouchers/{code}", "voucher"], ["DELETE", "/api/cart/{id}", "removeItem"]].map(([m, p, n]) => ({
          handler: `shop.web.CheckoutController#${n}()`, predicate: `{${m} [${p}]}`,
          details: { handlerMethod: { className: "shop.web.CheckoutController", name: n, descriptor: "()V" }, requestMappingConditions: { methods: [m], patterns: [p] } },
        })),
        { handler: "org.springframework.boot.autoconfigure.web.servlet.error.BasicErrorController#error(HttpServletRequest)", predicate: "{ [/error]}", details: { handlerMethod: { className: "org.springframework.boot.autoconfigure.web.servlet.error.BasicErrorController", name: "error" }, requestMappingConditions: { methods: [], patterns: ["/error"] } } },
        { handler: "ResourceHttpRequestHandler [classpath [static/]]", predicate: "/**", details: null },
      ] } } } } },
      health: { status: "UP", components: { db: { status: "UP", details: { database: "PostgreSQL", validationQuery: "isValid()" } }, diskSpace: { status: "UP", details: { total: 494384795648, free: 123456789012, threshold: 10485760 } }, ping: { status: "UP" } } },
      env: { activeProfiles: ["dev"], propertySources: [
        { name: "server.ports", properties: { "local.server.port": { value: 8080 } } },
        { name: "systemEnvironment", properties: { MANAGEMENT_ENDPOINTS_WEB_EXPOSURE_INCLUDE: { value: "beans,env,health,info,mappings", origin: "System Environment Property" }, HOME: { value: "******" } } },
        { name: "Config resource 'class path resource [application-dev.properties]' via location 'optional:classpath:/'", properties: { "spring.datasource.url": { value: "jdbc:postgresql://localhost/shop", origin: "class path resource [application-dev.properties] - 1:24" } } },
        { name: "Config resource 'class path resource [application.properties]' via location 'optional:classpath:/'", properties: { "spring.application.name": { value: "shop", origin: "class path resource [application.properties] - 1:25" }, "server.port": { value: "8080", origin: "class path resource [application.properties] - 2:13" } } },
      ] },
      info: {},
    };
    return { status: "ok", data: data[endpoint as string], url: `http://127.0.0.1:8080/actuator/${endpoint}` };
  },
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
  specs_list: () => [specView()],
  spec_step_approve: (a) => { kissDone.add(a.step as string); return specView(); },
  spec_step_revoke: (a) => { kissDone.delete(a.step as string); return specView(); },
  spec_next_iteration: () => { kissDone.clear(); return specView(); },
  spec_prompt: () => "prompt",
  fs_trash: () => null,
  ci_issues: () => [{ number: 57, title: "Vouchers in checkout", body: "Customers should be able to redeem voucher codes.", url: "https://github.com/demo/shop/issues/57" }, { number: 61, title: "Fix rounding of VAT in invoices", body: "", url: "" }],
  hooks_load: () => ({ hooks: [], problems: [], hashes: {} }),
  hook_activity: () => [],
  hook_templates: () => [],
  test_report: () => testReport,
  plugin_catalog: () => pluginCatalog,
  plugin_marketplace_refresh: () => pluginCatalog,
  plugin_marketplace_add: () => pluginCatalog,
  plugin_marketplace_remove: () => pluginCatalog,
  plugin_preview: (a) => pluginPreview(a),
  plugin_preview_discard: () => null,
  plugin_install: () => pluginCatalog,
  plugin_set_agents: () => pluginCatalog,
  plugin_uninstall: () => pluginCatalog,
  mermaid_scan: () => [{
    id: "docs/architecture.md#0", file: "docs/architecture.md", index: 0, line: 5, kind: "flowchart", title: "System",
    source: [
      "flowchart TB",
      "  subgraph Customers",
      "    Customer([\"Customer<br/>user\"]):::person",
      "    Courier([\"Courier<br/>user\"]):::person",
      "  end",
      "  subgraph Apps",
      "    Shop[\"Shop app<br/>mobile_app · React Native\"]",
      "    CApp[\"Courier app<br/>mobile_app · Kotlin\"]",
      "  end",
      "  subgraph Platform",
      "    GW[\"API gateway<br/>gateway · Kong\"]",
      "    Orders[\"Orders<br/>service · Go\"]",
      "    ODB[(\"Order DB<br/>database · PostgreSQL\")]",
      "    Pay[\"Payments<br/>service · Kotlin\"]",
      "    Ev[(\"Events<br/>event_bus · Kafka\")]",
      "    Disp[\"Dispatch<br/>service · Go\"]",
      "  end",
      "  PSP[\"Payment provider<br/>external_api\"]:::external",
      "  Customer -->|orders groceries| Shop",
      "  Courier -->|delivers| CApp",
      "  Shop -->|HTTPS| GW",
      "  CApp -->|HTTPS| GW",
      "  GW -->|routes| Orders",
      "  GW -->|routes| Disp",
      "  Orders -->|reads/writes| ODB",
      "  Orders -->|charge| Pay",
      "  Orders -.->|OrderPlaced| Ev",
      "  Ev -.->|OrderPlaced| Disp",
      "  Pay -->|card payment| PSP",
    ].join("\n"),
  }, {
    id: "docs/architecture.md#1", file: "docs/architecture.md", index: 1, line: 40, kind: "sequenceDiagram", title: "Checkout",
    source: "sequenceDiagram\n  participant C as Customer\n  participant O as Orders\n  participant P as Payments\n  C->>O: place order\n  O->>P: charge\n  P-->>O: ok\n  O-->>C: confirmed",
  }],
  search_everywhere: () => [],
  search_text: () => [],
};

const mockListeners = new Map<string, Set<(p: unknown) => void>>();
export function mockOn(event: string, f: (p: unknown) => void) {
  if (!mockListeners.has(event)) mockListeners.set(event, new Set());
  mockListeners.get(event)!.add(f);
  return () => { mockListeners.get(event)?.delete(f); };
}
const mockEmit = (event: string, payload: unknown) => setTimeout(() => mockListeners.get(event)?.forEach((f) => f(payload)), 300);

export async function mockCall(cmd: string, args: any = {}): Promise<any> {
  await new Promise((r) => setTimeout(r, 20));
  const h = handlers[cmd];
  return h ? structuredClone(h(args)) : null;
}

export const mockEnabled = import.meta.env.DEV && typeof location !== "undefined" && new URLSearchParams(location.search).has("mock");
