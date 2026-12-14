import { lazy, type ComponentType, type LazyExoticComponent } from "react";
import type { IconName } from "../ui";
import type { ToolWindowId } from "../lib/store";

export interface ToolWindowDef {
  id: ToolWindowId;
  title: string;
  icon: IconName;
  shortcut?: string;
  view: LazyExoticComponent<ComponentType>;
  /** Shown only with a project; some need a Git repository. */
  needsRepo?: boolean;
  /** Shown only when the project has a pom.xml. */
  needsMaven?: boolean;
  /** Shown only when the project has a Spring Boot app. */
  needsSpring?: boolean;
}

const v = (f: () => Promise<{ default: ComponentType }>) => lazy(f);

/** Order is the stripe order. */
export const TOOL_WINDOWS: ToolWindowDef[] = [
  { id: "agents", title: "Agents", icon: "agents", shortcut: "⌘2", view: v(() => import("../features/agents/AgentsView")) },
  { id: "project", title: "Project", icon: "project", shortcut: "⌘1", view: v(() => import("../features/project/ProjectView")) },
  { id: "commit", title: "Commit", icon: "commit", shortcut: "⌘0", view: v(() => import("../features/vcs/CommitView")), needsRepo: true },
  { id: "specs", title: "Specs", icon: "documentation", view: v(() => import("../features/specs/SpecsView")) },
  { id: "hooks", title: "Agent Hooks", icon: "skills", view: v(() => import("../features/hooks/HooksView")) },
  { id: "chat", title: "Agent Chat", icon: "agent-chat", shortcut: "⌘⇧C", view: v(() => import("../features/agents/ChatView")) },
  { id: "journal", title: "Journal", icon: "timeline", view: v(() => import("../features/journal/JournalView")) },
  { id: "architecture", title: "Architecture", icon: "hierarchy", view: v(() => import("../features/architecture/ArchitectureView")) },
  { id: "maven", title: "Maven", icon: "maven", view: v(() => import("../features/maven/MavenView")), needsMaven: true },
  { id: "spring", title: "Spring", icon: "spring", view: v(() => import("../features/spring/SpringView")), needsSpring: true },
  { id: "notifications", title: "Notifications", icon: "notifications", view: v(() => import("../features/notifications/NotificationsView")) },
  { id: "run", title: "Run", icon: "run", shortcut: "⌘4", view: v(() => import("../features/run/RunView")) },
  { id: "debug", title: "Debug", icon: "debug-tw", shortcut: "⌘5", view: v(() => import("../features/debug/DebugView")) },
  { id: "services", title: "Services", icon: "services", shortcut: "⌘8", view: v(() => import("../features/services/ServicesView")) },
  { id: "git", title: "Git", icon: "vcs", shortcut: "⌘9", view: v(() => import("../features/vcs/GitView")), needsRepo: true },
  { id: "ci", title: "CI/CD", icon: "pipeline", view: v(() => import("../features/ci/CIView")), needsRepo: true },
  { id: "terminal", title: "Terminal", icon: "terminal", shortcut: "⌥F12", view: v(() => import("../features/terminal/TerminalView")) },
  { id: "find", title: "Find", icon: "find", shortcut: "⌘3", view: v(() => import("../features/find/FindView")) },
  { id: "tests", title: "Tests", icon: "tests", view: v(() => import("../features/tests/TestsView")) },
];

export const byId = Object.fromEntries(TOOL_WINDOWS.map((w) => [w.id, w])) as Record<ToolWindowId, ToolWindowDef>;
