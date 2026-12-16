// Conversations of chat sessions (ACP), kept outside the global store: a streamed reply
// changes one item many times a second and should only re-render its own chat.
import { useEffect, useSyncExternalStore } from "react";
import { api, type ChatItem, type ChatMeta, type ChatView, type HostEvent } from "../../lib/ipc";

const views = new Map<string, ChatView>();
const subs = new Map<string, Set<() => void>>();
const loading = new Set<string>();

function changed(id: string) {
  subs.get(id)?.forEach((f) => f());
}

function load(id: string) {
  if (loading.has(id)) return;
  loading.add(id);
  api.agentChat(id)
    .then((v) => { views.set(id, v); changed(id); })
    .catch(() => {})
    .finally(() => loading.delete(id));
}

function upsert(id: string, item: ChatItem) {
  const v = views.get(id);
  if (!v) return load(id);
  const i = v.items.findIndex((x) => x.id === item.id);
  const items = i < 0 ? [...v.items, item] : v.items.map((x, j) => (j === i ? item : x));
  views.set(id, { ...v, items });
  changed(id);
}

function setMeta(id: string, meta: ChatMeta) {
  const v = views.get(id);
  if (!v) return load(id);
  views.set(id, { ...v, meta });
  changed(id);
}

/** Host events for chats (called from initEvents). */
export function chatEvent(e: HostEvent) {
  if (e.type === "chatItem") upsert(e.id, e.item);
  else if (e.type === "chatMeta") setMeta(e.id, e.meta);
  else if (e.type === "chatReset") load(e.id);
}

/** Applies a meta the backend returned directly (e.g. after changing an option). */
export function chatMetaChanged(id: string, meta: ChatMeta) {
  setMeta(id, meta);
}

export function useChat(id: string): ChatView | null {
  const view = useSyncExternalStore(
    (f) => {
      if (!subs.has(id)) subs.set(id, new Set());
      subs.get(id)!.add(f);
      return () => subs.get(id)?.delete(f);
    },
    () => views.get(id) ?? null,
  );
  useEffect(() => { load(id); }, [id]);
  return view;
}
