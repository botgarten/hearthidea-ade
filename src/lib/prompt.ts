import { set } from "./store";

export interface ConfirmData { title: string; message?: string; ok?: string; danger?: boolean; resolve: (ok: boolean) => void }
export interface InputData { title: string; label?: string; value?: string; ok?: string; select?: [number, number]; resolve: (v: string | null) => void }

/** In-app replacements for window.confirm / window.prompt (IDEA-style dialogs). */
export function confirmDialog(title: string, message?: string, opts: { ok?: string; danger?: boolean } = {}): Promise<boolean> {
  return new Promise((resolve) => set({ dialog: { kind: "confirm", data: { title, message, ...opts, resolve } satisfies ConfirmData } }));
}

export function inputDialog(title: string, opts: { label?: string; value?: string; ok?: string; select?: [number, number] } = {}): Promise<string | null> {
  return new Promise((resolve) => set({ dialog: { kind: "input", data: { title, ...opts, resolve } satisfies InputData } }));
}
