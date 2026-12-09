import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isMac } from "../platform";

export interface ClipEntry {
  id: number;
  text: string;
  /** Milliseconds since the Unix epoch. */
  copiedAt: number;
}

export interface ClipView {
  entries: ClipEntry[];
  shortcut: string;
  shortcutError: string | null;
  paused: boolean;
  openAtLogin: boolean;
  /** Whether Clearspace may type ⌘V into other apps; null where pasting isn't automatic. */
  accessibility: boolean | null;
}

export const HISTORY_LIMIT = 30;

/** The history as the Rust side keeps it; both windows (main and popup) hold one. */
export class ClipboardModel {
  private view: ClipView = { entries: [], shortcut: "", shortcutError: null, paused: false, openAtLogin: false, accessibility: null };
  private listeners = new Set<() => void>();
  /** Called when the popup is opened, after the view is refreshed. */
  onOpen?: () => void;

  constructor() {
    void this.refresh();
    void listen<ClipView>("clearspace://clipboard", (e) => this.set(e.payload));
    void listen<ClipView>("clearspace://clipboard-open", (e) => {
      this.set(e.payload);
      this.onOpen?.();
    });
  }

  subscribe = (l: () => void) => {
    this.listeners.add(l);
    return () => void this.listeners.delete(l);
  };
  getSnapshot = () => this.view;

  private set(view: ClipView) {
    this.view = view;
    this.listeners.forEach((l) => l());
  }

  refresh = async () => this.set(await invoke<ClipView>("clipboard_state"));

  copy = (id: number) => invoke("clipboard_copy", { id });
  /** "pasted", or "copied" when only the clipboard could be set. */
  paste = (id: number) => invoke<"pasted" | "copied">("clipboard_paste", { id });
  hide = () => invoke("clipboard_hide");
  remove = (id: number) => invoke("clipboard_remove", { id });
  clear = () => invoke("clipboard_clear");
  setPaused = (paused: boolean) => invoke("clipboard_set_paused", { paused });
  setShortcut = (shortcut: string) => invoke("clipboard_set_shortcut", { shortcut });
  setOpenAtLogin = (on: boolean) => invoke("clipboard_set_open_at_login", { on }).finally(this.refresh);
  openAccessibility = () => invoke("clipboard_open_accessibility");
}

/** Entries whose text contains every word of the query, ignoring case. */
export function filterEntries(entries: ClipEntry[], query: string) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return entries;
  return entries.filter((e) => {
    const text = e.text.toLowerCase();
    return words.every((w) => text.includes(w));
  });
}

/** One line for a list row: whitespace runs folded to single spaces. */
export const preview = (text: string, max = 300) => text.replace(/\s+/g, " ").trim().slice(0, max);

export function ago(ms: number, now = Date.now()) {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 45) return "just now";
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h} h ago`;
  const d = Math.round(h / 24);
  return d === 1 ? "yesterday" : `${d} days ago`;
}

export function describe(text: string) {
  const lines = text.split("\n").length;
  const chars = text.length.toLocaleString();
  return lines > 1 ? `${lines} lines · ${chars} characters` : `${chars} characters`;
}

// MARK: Shortcuts

const MODIFIER_CODES = /^(Meta|OS|Control|Alt|Shift)(Left|Right)?$/;

/**
 * A key press as a global shortcut ("Super+Alt+V"), or undefined while only modifiers are down
 * or when it has none of ⌘/Ctrl/⌥ (a plain letter can't be a global shortcut).
 */
export function shortcutFromEvent(e: KeyboardEvent): string | undefined {
  if (MODIFIER_CODES.test(e.code) || !(e.metaKey || e.ctrlKey || e.altKey)) return undefined;
  const key = e.code.replace(/^Key/, "").replace(/^Digit/, "");
  return [e.ctrlKey && "Control", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super", key].filter(Boolean).join("+");
}

/** "Super+Alt+V" → "⌥⌘V" on macOS, "Win+Alt+V" elsewhere. */
export function shortcutText(shortcut: string) {
  const parts = shortcut.split("+");
  const key = parts.pop() ?? "";
  const has = (...names: string[]) => parts.some((p) => names.includes(p.toLowerCase()));
  const primary = has("commandorcontrol", "cmdorctrl", "cmdorcontrol", "commandorctrl");
  const command = has("super", "command", "cmd", "meta");
  const control = has("control", "ctrl");
  const alt = has("alt", "option");
  const shift = has("shift");
  const keyText = KEY_TEXT[key] ?? key.replace(/^Key/, "").replace(/^Digit/, "");
  if (isMac) return `${control ? "⌃" : ""}${alt ? "⌥" : ""}${shift ? "⇧" : ""}${command || primary ? "⌘" : ""}${keyText}`;
  return [(control || primary) && "Ctrl", command && "Win", alt && "Alt", shift && "Shift", keyText].filter(Boolean).join("+");
}

const KEY_TEXT: Record<string, string> = {
  Space: "Space",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  Enter: "↩",
  Tab: "⇥",
};

/** A shortcut that takes over a key every app uses (⌘V, ⌘C, ⌘S…), worth a warning. */
export function overridesCommonKey(shortcut: string) {
  const parts = shortcut.split("+").map((p) => p.toLowerCase());
  const key = parts.pop() ?? "";
  const mods = new Set(parts.map((p) => (["super", "command", "cmd", "meta"].includes(p) ? (isMac ? "primary" : "win") : ["control", "ctrl"].includes(p) ? (isMac ? "ctrl" : "primary") : p.startsWith("commandor") || p.startsWith("cmdor") ? "primary" : p)));
  return mods.size === 1 && mods.has("primary") && ["v", "c", "x", "a", "z", "s", "q", "w", "t", "n", "f", "p"].includes(key);
}
