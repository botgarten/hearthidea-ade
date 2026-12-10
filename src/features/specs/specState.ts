import { useEffect, useState } from "react";
import { api, type AgentKind, type SpecAction, type SpecView } from "../../lib/ipc";
import { get } from "../../lib/store";
import { attempt, onFiles, openTab, sendToAgent, sendToAgentKind } from "../../lib/actions";

let cache: { root: string; specs: SpecView[] } | null = null;
const subs = new Set<() => void>();

export async function reloadSpecs() {
  const root = get().project?.root;
  if (!root) return;
  const specs = await api.specs(root).catch(() => [] as SpecView[]);
  cache = { root, specs };
  subs.forEach((f) => f());
}

export function putSpec(s: SpecView) {
  if (!cache) return;
  cache = { ...cache, specs: cache.specs.map((x) => (x.id === s.id ? s : x)) };
  subs.forEach((f) => f());
}

export function useSpecs(): SpecView[] | null {
  const root = get().project?.root;
  const [, tick] = useState(0);
  useEffect(() => {
    const f = () => tick((n) => n + 1);
    subs.add(f);
    if (!cache || cache.root !== root) reloadSpecs();
    const off = onFiles((paths) => paths.some((p) => p.startsWith(".hearth/specs") || p.startsWith(".kiro/specs") || p.startsWith(".hearth/steering") || p.startsWith(".kiro/steering")) && reloadSpecs());
    return () => {
      subs.delete(f);
      off();
    };
  }, [root]);
  return cache && cache.root === root ? cache.specs : null;
}

/** Builds the prompt for a spec step and hands it to the agent session. */
export async function specStep(id: string | undefined, action: SpecAction, agent?: AgentKind) {
  const { project, prefs } = get();
  if (!project) return;
  const prompt = await attempt(() => api.specPrompt(project.root, id, action, prefs.lang === "de"), "Can't build the prompt");
  if (prompt) await (agent ? sendToAgentKind(agent, prompt) : sendToAgent(prompt));
}

export function openSpec(s: SpecView) {
  openTab({ id: `spec:${s.id}`, kind: "spec", specId: s.id, title: s.name });
}
