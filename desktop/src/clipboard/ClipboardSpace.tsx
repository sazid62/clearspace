import { useEffect, useState, useSyncExternalStore } from "react";
import { Check, ClipboardList, Copy, Keyboard, ShieldAlert, ShieldCheck, Trash2, X } from "lucide-react";
import { Checkbox, ConfirmDialog, Hero, SearchField } from "../clean/ui";
import { ago, ClipboardModel, describe, filterEntries, HISTORY_LIMIT, overridesCommonKey, shortcutFromEvent, shortcutText } from "./model";
import { isMac } from "../platform";

export const clipboard = new ClipboardModel();

function useClipboard() {
  useEffect(() => {
    // Coming back from System Settings shows the new Accessibility state.
    window.addEventListener("focus", clipboard.refresh);
    return () => window.removeEventListener("focus", clipboard.refresh);
  }, []);
  return useSyncExternalStore(clipboard.subscribe, clipboard.getSnapshot);
}

export function ClipboardSidebar() {
  const view = useClipboard();
  return (
    <div className="list clip-sidebar">
      <div className="section-title">Clipboard History</div>
      <label className="clip-setting">
        <Checkbox checked={!view.paused} onChange={(on) => void clipboard.setPaused(!on)} />
        <span>Record copies</span>
      </label>
      <label className="clip-setting">
        <Checkbox checked={view.openAtLogin} onChange={(on) => void clipboard.setOpenAtLogin(on)} />
        <span>Open at login</span>
      </label>

      <div className="section-title">Shortcut</div>
      <ShortcutRecorder shortcut={view.shortcut} error={view.shortcutError} />
      <p className="clip-help">Opens the history over any app. The menu bar icon does the same.</p>

      {view.accessibility === true && (
        <div className="fda ok clip-access">
          <ShieldCheck size={12} /> Pastes into other apps
        </div>
      )}
      {view.accessibility === false && (
        <>
          <button className="fda warn clip-access" onClick={() => void clipboard.openAccessibility()}>
            <ShieldAlert size={12} /> Allow Accessibility
          </button>
          <p className="clip-help">Without it, choosing a copy puts it on the clipboard and you press ⌘V yourself.</p>
        </>
      )}
    </div>
  );
}

/** Click, then press the new keys; Esc cancels. */
function ShortcutRecorder({ shortcut, error }: { shortcut: string; error: string | null }) {
  const [recording, setRecording] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return setRecording(false);
      const next = shortcutFromEvent(e);
      if (!next) return;
      setRecording(false);
      clipboard.setShortcut(next).then(
        () => setProblem(null),
        (message) => setProblem(String(message)),
      );
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording]);

  const shown = problem ?? error;
  return (
    <>
      <button className={"clip-shortcut" + (recording ? " recording" : "")} onClick={() => setRecording((r) => !r)} onBlur={() => setRecording(false)}>
        <Keyboard size={14} className="muted" />
        <span className="clip-shortcut-keys">{recording ? `Press keys with ${isMac ? "⌘, ⌃ or ⌥" : "Ctrl or Alt"}…` : shortcutText(shortcut)}</span>
      </button>
      {shown && <p className="clip-help error">{error && !problem ? `${shortcutText(shortcut)} is taken by another app. Pick another.` : shown}</p>}
      {!shown && overridesCommonKey(shortcut) && <p className="clip-help warn">{shortcutText(shortcut)} now opens the history in every app instead of its usual job.</p>}
    </>
  );
}

export function ClipboardDetail() {
  const view = useClipboard();
  const [query, setQuery] = useState("");
  const [copied, setCopied] = useState<number | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const entries = filterEntries(view.entries, query);

  useEffect(() => {
    if (copied === null) return;
    const t = setTimeout(() => setCopied(null), 1200);
    return () => clearTimeout(t);
  }, [copied]);

  const copy = (id: number) => void clipboard.copy(id).then(() => setCopied(id));

  return (
    <div className="detail-content">
      <header className="detail-header" data-tauri-drag-region>
        <div className="detail-titles" data-tauri-drag-region>
          <div className="detail-title">Clipboard History</div>
          <div className="detail-subtitle">
            {view.paused ? "Paused · " : ""}
            {view.entries.length} of {HISTORY_LIMIT} latest copies · {shortcutText(view.shortcut)} opens them anywhere
          </div>
        </div>
        <div className="toolbar">
          <SearchField value={query} onChange={setQuery} placeholder="Search copies" />
          <button className="icon-button" title="Clear history" disabled={!view.entries.length} onClick={() => setConfirmClear(true)}>
            <Trash2 size={15} />
          </button>
        </div>
      </header>
      <div className="clip-list">
        {entries.map((entry) => (
          <div key={entry.id} className="clip-card" role="button" tabIndex={0} onClick={() => copy(entry.id)} onKeyDown={(e) => e.key === "Enter" && copy(entry.id)} title="Click to copy">
            <pre className="clip-card-text">{entry.text}</pre>
            <div className="clip-card-meta">
              <span>{ago(entry.copiedAt)}</span>
              <span>{describe(entry.text)}</span>
              <span className="clip-card-actions">
                {copied === entry.id ? (
                  <span className="clip-copied">
                    <Check size={12} /> Copied
                  </span>
                ) : (
                  <span className="hover-only clip-hint">
                    <Copy size={12} /> Copy
                  </span>
                )}
                <button
                  className="icon-button hover-only"
                  title="Remove from history"
                  onClick={(e) => {
                    e.stopPropagation();
                    void clipboard.remove(entry.id);
                  }}
                >
                  <X size={13} />
                </button>
              </span>
            </div>
          </div>
        ))}
        {entries.length === 0 && (
          <div className="empty">
            <Hero icon={ClipboardList} tint="linear-gradient(135deg, #ffb340, #ff7a00)" />
            <h1>{query ? "No matches" : "Nothing copied yet"}</h1>
            <p>{query ? `No copy contains “${query}”.` : `Text you copy in any app shows up here, the latest ${HISTORY_LIMIT} kept. Press ${shortcutText(view.shortcut)} or click the menu bar icon to paste one.`}</p>
          </div>
        )}
      </div>
      <ConfirmDialog
        open={confirmClear}
        title="Clear clipboard history?"
        lines={[`All ${view.entries.length} copies are forgotten.`]}
        note="What's on the clipboard right now stays there."
        confirm="Clear History"
        destructive
        onConfirm={() => {
          setConfirmClear(false);
          void clipboard.clear();
        }}
        onClose={() => setConfirmClear(false)}
      />
    </div>
  );
}
