import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { ClipboardList, Search, ShieldAlert } from "lucide-react";
import { ago, ClipboardModel, filterEntries, preview } from "./model";
import { isMac } from "../platform";

const model = new ClipboardModel();

/**
 * The small window opened from the menu bar icon or the global shortcut: type to filter,
 * ↑/↓ to choose, Return or a click to paste into the app underneath, Esc to close.
 */
export function ClipboardPopup() {
  const view = useSyncExternalStore(model.subscribe, model.getSnapshot);
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const entries = filterEntries(view.entries, query);
  const current = entries[Math.min(selected, entries.length - 1)];

  useEffect(() => {
    model.onOpen = () => {
      setQuery("");
      setSelected(0);
      list.current?.scrollTo({ top: 0 });
      requestAnimationFrame(() => input.current?.focus());
    };
    input.current?.focus();
  }, []);

  useEffect(() => setSelected(0), [query]);

  useEffect(() => {
    list.current?.querySelector(".clip-row.selected")?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  const paste = (id: number) => void model.paste(id);

  const onKey = (e: React.KeyboardEvent) => {
    const step = (d: number) => {
      e.preventDefault();
      setSelected((s) => Math.max(0, Math.min(entries.length - 1, s + d)));
    };
    switch (e.key) {
      case "ArrowDown":
        return step(1);
      case "ArrowUp":
        return step(-1);
      case "PageDown":
        return step(8);
      case "PageUp":
        return step(-8);
      case "Enter":
        e.preventDefault();
        if (current) paste(current.id);
        return;
      case "Escape":
        e.preventDefault();
        if (query) setQuery("");
        else void model.hide();
        return;
      case "Backspace":
        // ⌘⌫ / Ctrl+⌫ forgets the chosen copy.
        if ((isMac ? e.metaKey : e.ctrlKey) && current) {
          e.preventDefault();
          void model.remove(current.id);
        }
        return;
    }
  };

  return (
    <div className="clip-popup" onKeyDown={onKey}>
      <label className="clip-popup-search">
        <Search size={14} className="muted" />
        <input ref={input} value={query} placeholder="Search copies" spellCheck={false} autoFocus onChange={(e) => setQuery(e.target.value)} />
        <span className="muted small numeric">{view.entries.length}</span>
      </label>
      <div className="clip-popup-list" ref={list}>
        {entries.map((entry, i) => (
          <button
            key={entry.id}
            className={"clip-row" + (entry === current ? " selected" : "")}
            onMouseMove={() => i !== selected && setSelected(i)}
            onClick={() => paste(entry.id)}
            title={entry.text.length > 400 ? entry.text.slice(0, 400) + "…" : entry.text}
          >
            <span className="clip-row-text">{preview(entry.text, 200)}</span>
            <span className="clip-row-time">{ago(entry.copiedAt)}</span>
          </button>
        ))}
        {entries.length === 0 && (
          <div className="clip-popup-empty">
            <ClipboardList size={26} strokeWidth={1.5} />
            <span>{query ? `Nothing matches “${query}”.` : view.paused ? "Recording is paused." : "Copy some text and it shows up here."}</span>
          </div>
        )}
      </div>
      <footer className="clip-popup-footer">
        {view.accessibility === false ? (
          <button className="clip-popup-warn" onClick={() => void model.openAccessibility()} title="Clearspace needs Accessibility to type ⌘V for you">
            <ShieldAlert size={12} /> Allow Accessibility to paste automatically
          </button>
        ) : (
          <span>
            <kbd>↩</kbd> {view.accessibility ? "Paste" : "Copy"} <kbd>↑↓</kbd> Choose <kbd>esc</kbd> Close
          </span>
        )}
      </footer>
    </div>
  );
}
