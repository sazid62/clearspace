import { useState, useSyncExternalStore } from "react";
import { AppWindow, Archive, Box, Brain, ChevronRight, CircleDashed, CheckCircle2, Clock, CodeXml, Container, Database, File, FileText, Film, Folder, GitBranch, Home, Image, LayoutGrid, Layers, Music, RotateCw, Search, ShieldAlert, Sparkles, Trash2, XCircle, type LucideIcon } from "lucide-react";
import { abbreviate, api, bytes, isDocker, plural, relative, words, type ModuleId, type ModuleItem, type Storage } from "./api";
import { worktreeParts, worktreeSize, type CleanerModel, type ModuleView, type WorktreeGroup } from "./cleanerModel";
import { Checkbox, ConfirmDialog, FileIcon, Hero, LazyList, Pill, RemovalPanel, SearchField, SizeColumn, Spinner, UsageBar, showFileMenu } from "./ui";
import type { Mode } from "./api";
import { isMac, os } from "../platform";

export function DiskCleaner({ model, storage }: { model: CleanerModel; storage?: Storage }) {
  const s = useSyncExternalStore(model.subscribe, model.getSnapshot);
  const subtitle =
    s.phase === "idle"
      ? "Find what's using your disk"
      : s.phase === "scanning"
        ? "Scanning…"
        : s.summary
          ? `${bytes(s.summary.total)} in ${plural(s.summary.files, "file")} · scanned in ${duration(s.summary.millis)}`
          : "";
  return (
    <div className="detail-content clean-detail">
      <header className="detail-header" data-tauri-drag-region>
        <div className="detail-titles" data-tauri-drag-region>
          <div className="detail-title">Disk Cleaner</div>
          <div className="detail-subtitle">{subtitle}</div>
        </div>
        {s.phase === "ready" && (
          <div className="toolbar">
            <SearchField value={s.query} onChange={model.setQuery} placeholder="Search every group" />
            <button className="icon-button" title="Scan again" disabled={!!s.removal} onClick={() => model.startScan()}>
              <RotateCw size={15} />
            </button>
          </div>
        )}
      </header>
      {s.phase === "idle" && <Welcome model={model} storage={storage} />}
      {s.phase === "scanning" && <Scanning files={s.scannedFiles} folder={s.scanningPath} onCancel={() => model.cancelScan()} />}
      {s.phase === "ready" && <Results model={model} storage={storage} />}
      <RemovalPanel removal={s.removal} host={model} />
    </div>
  );
}

function duration(ms: number) {
  const secs = Math.max(1, Math.round(ms / 1000));
  return secs < 60 ? `${secs}s` : `${Math.floor(secs / 60)}m ${secs % 60}s`;
}

function Welcome({ model, storage }: { model: CleanerModel; storage?: Storage }) {
  const scopes = os === "windows" ? [{ icon: Home, title: "Your user folder" }, { icon: Clock, title: "Temporary files" }] : [
    { icon: Home, title: "Home folder" },
    ...(isMac ? [{ icon: LayoutGrid, title: "Applications" }] : []),
    { icon: Clock, title: "Temporary files" },
  ];
  return (
    <div className="scroll center">
      <div className="welcome">
        <Hero icon={Sparkles} tint="linear-gradient(135deg, #40c8e0, #1a7fd6)" />
        <h1>See what's filling your disk</h1>
        <p>
          Clearspace measures {os === "windows" ? "your user folder, including app data and temporary files" : isMac ? "your Home folder, Applications and temporary files" : "your home folder and temporary files"}, then lists everything biggest first.
          Nothing is removed until you pick it.
        </p>
        {storage && <StorageCard storage={storage} />}
        <div className="chips">
          {scopes.map(({ icon: Icon, title }) => (
            <span key={title} className="chip">
              <Icon size={13} /> {title}
            </span>
          ))}
        </div>
        <button className="primary-button large" autoFocus onClick={() => model.startScan()}>
          <Search size={14} /> Start Scan
        </button>
        {storage?.fullDiskAccess === false && <FullDiskAccessCallout />}
      </div>
    </div>
  );
}

export function StorageCard({ storage }: { storage: Storage }) {
  const used = Math.max(0, storage.total - storage.available);
  return (
    <div className="storage-card">
      <div className="storage-row">
        <span className="storage-name">{storage.name}</span>
        <span className="numeric muted">{bytes(storage.available)} available</span>
      </div>
      <UsageBar fraction={storage.total ? used / storage.total : 0} />
      <div className="storage-row small muted">
        <span className="numeric">{bytes(used)} used</span>
        <span className="numeric">{bytes(storage.total)} total</span>
      </div>
    </div>
  );
}

export function FullDiskAccessCallout() {
  return (
    <div className="callout">
      <ShieldAlert size={18} className="callout-icon" />
      <div>
        <b>Give Clearspace Full Disk Access</b>
        <div className="muted">Without it, macOS asks for permission folder by folder and hides some caches from the scan.</div>
      </div>
      <button className="plain-button" onClick={() => void api.openSettings("fullDiskAccess")}>
        Open Settings
      </button>
    </div>
  );
}

function Scanning({ files, folder, onCancel }: { files: number; folder: string; onCancel: () => void }) {
  return (
    <div className="scroll center">
      <div className="welcome">
        <Spinner size={30} />
        <h2>Scanning your disk…</h2>
        <div className="muted numeric">{files.toLocaleString()} files checked</div>
        <div className="scan-path ellipsis">{abbreviate(folder)}</div>
        <button className="plain-button large" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}

/** What each module is, how it looks, and what it holds. */
const MODULES: Record<ModuleId, { title: string; blurb: () => string; icon: LucideIcon; tint: string }> = {
  junk: { title: "Cache & Junk", blurb: () => "App caches, temporary files, logs, the Trash and leftovers of removed apps", icon: Sparkles, tint: "linear-gradient(135deg, #ffb340, #ff6b3d)" },
  worktrees: { title: "Git Worktrees", blurb: () => "Extra checkouts, with the Docker containers started from each", icon: GitBranch, tint: "linear-gradient(135deg, #c77dff, #7b3fe4)" },
  containers: { title: "Containers & VMs", blurb: () => "Docker and OrbStack disks, virtual machines and emulators", icon: Container, tint: "linear-gradient(135deg, #4facfe, #1a6dd6)" },
  developer: { title: "Developer Files", blurb: () => "node_modules, build output, package stores, Xcode and simulator data", icon: CodeXml, tint: "linear-gradient(135deg, #34d1bf, #0e8f86)" },
  ai: { title: "AI Models", blurb: () => "Models downloaded by Ollama, LM Studio and Hugging Face", icon: Brain, tint: "linear-gradient(135deg, #8e9bff, #4b4fd6)" },
  videos: { title: "Videos", blurb: () => `Every video over 20 MB on this ${words().computer}, wherever it is`, icon: Film, tint: "linear-gradient(135deg, #ff6b81, #e0234e)" },
  audio: { title: "Audio", blurb: () => "Music, recordings and audio projects", icon: Music, tint: "linear-gradient(135deg, #ff8ad8, #d63aa8)" },
  images: { title: "Images & Photos", blurb: () => "Photos, RAW files, PSDs and photo libraries", icon: Image, tint: "linear-gradient(135deg, #5fd36b, #23a047)" },
  documents: { title: "Documents", blurb: () => "PDFs, slides, spreadsheets and e-books", icon: FileText, tint: "linear-gradient(135deg, #6ec3ff, #2f8ccf)" },
  archives: { title: "Installers & Archives", blurb: () => "Disk images, installers and zip files", icon: Archive, tint: "linear-gradient(135deg, #d7a86e, #9c6a35)" },
  appData: { title: "App Data", blurb: () => "What each app keeps for itself; best cleared from inside the app", icon: AppWindow, tint: "linear-gradient(135deg, #9aa3b2, #5d6676)" },
  other: { title: "Other Large Files", blurb: () => "Single files over 20 MB that fit no other group", icon: File, tint: "linear-gradient(135deg, #b8b8c0, #77777f)" },
};

function Results({ model, storage }: { model: CleanerModel; storage?: Storage }) {
  const s = useSyncExternalStore(model.subscribe, model.getSnapshot);
  const modules = model.modules(s.query);
  const total = modules.reduce((n, m) => n + m.size, 0);
  const largest = Math.max(modules[0]?.size ?? 1, 1);
  const safe = model.safeSize();
  return (
    <>
      <div className="results-bar">
        <div className="results-summary">
          <b className="numeric">{s.query ? `${bytes(total)} matches` : `${bytes(total)} found in ${plural(modules.length, "group")}`}</b>
          <span className="muted">Tick a group to clean all of it, or open it to pick items.</span>
        </div>
        {safe > 0 && !s.query && (
          <button className="pill-button" title="Ticks every cache and build folder that comes back on its own" onClick={() => model.selectAllSafe()}>
            <Sparkles size={12} /> Select Safe Junk ({bytes(safe)})
          </button>
        )}
        {storage && (
          <div className="compact-storage">
            <span className="numeric">
              {bytes(storage.available)} available of {bytes(storage.total)}
            </span>
            <UsageBar fraction={storage.total ? (storage.total - storage.available) / storage.total : 0} />
          </div>
        )}
      </div>
      <div className="clean-list modules">
        {modules.map((m) => (
          <ModuleCard key={m.id} model={model} module={m} largest={largest} open={s.expanded.has(m.id) || !!s.query} />
        ))}
        {modules.length === 0 && (s.query ? <EmptyList title="No matches" text={`Nothing matches “${s.query}”.`} /> : <EmptyList title="Nothing to clean" text="Nothing over 20 MB worth cleaning was found." />)}
      </div>
      <ActionBar model={model} />
    </>
  );
}

function EmptyList({ title, text }: { title: string; text: string }) {
  return (
    <div className="list-empty">
      <CheckCircle2 size={28} strokeWidth={1.6} />
      <b>{title}</b>
      <span>{text}</span>
    </div>
  );
}

/** One group: its logo, what it is, its total; open it to see every item, biggest first. */
function ModuleCard({ model, module: m, largest, open }: { model: CleanerModel; module: ModuleView; largest: number; open: boolean }) {
  const s = useSyncExternalStore(model.subscribe, model.getSnapshot);
  const meta = MODULES[m.id];
  const Icon = meta.icon;
  const state = model.moduleSelection(m);
  const tickable = model.canTickModule(m);
  const careful = model.carefulCount(m);
  const picked = model.moduleSelectedSize(m);
  const itemLargest = Math.max(m.items[0]?.size ?? 1, 1);
  const counts = [plural(m.count, m.id === "worktrees" ? "worktree" : "item"), careful > 0 ? `${careful.toLocaleString()} to check yourself` : ""].filter(Boolean).join(" · ");
  return (
    <section className={"module" + (open ? " open" : "")}>
      <div className={"module-head" + (state === "all" ? " selected" : "")} onClick={() => model.toggleExpanded(m.id)}>
        <Checkbox
          checked={state === "all"}
          mixed={state === "some"}
          disabled={!tickable && state === "none"}
          title={tickable ? (careful > 0 ? `Select everything except the ${plural(careful, "item")} marked Check first` : "Select everything in this group") : "Everything here needs a look first. Open the group and tick items one by one."}
          onChange={(on) => model.setModuleSelected(m, on && tickable)}
        />
        <span className="module-logo" style={{ background: meta.tint }}>
          <Icon size={19} strokeWidth={1.9} />
        </span>
        <div className="module-text">
          <div className="module-title">{meta.title}</div>
          <div className="module-blurb ellipsis">{meta.blurb()}</div>
          <div className="module-counts">
            {counts}
            {picked > 0 && <span className="accent"> · {bytes(picked)} selected</span>}
          </div>
        </div>
        <SizeColumn size={m.size} fraction={m.size / largest} />
        <ChevronRight size={15} strokeWidth={2.4} className={"chevron module-chevron" + (open ? " open" : "")} />
      </div>
      {open && (
        <div className="module-items">
          {m.id === "worktrees" ? (
            <WorktreeList model={model} worktrees={m.worktrees} />
          ) : (
            <LazyList items={m.items} step={60} resetKey={s.query} render={(item) => <ItemRow key={item.path} model={model} item={item} fraction={item.size / itemLargest} opened={s.opened.get(item.path)} />} />
          )}
        </div>
      )}
    </section>
  );
}

/** Modules whose items are files of one kind show the file's own icon; the rest show their app's. */
const BY_FILE_TYPE = new Set<ModuleId>(["videos", "audio", "images", "documents", "archives", "other"]);

function ItemRow({ model, item, fraction, opened }: { model: CleanerModel; item: ModuleItem; fraction: number; opened?: number }) {
  const s = useSyncExternalStore(model.subscribe, model.getSnapshot);
  const covered = model.isCovered(item.path);
  const selected = covered || s.selection.has(item.path);
  const iconPath = item.app && !BY_FILE_TYPE.has(item.module) ? item.app : item.path;
  const when = [item.modified ? `${item.dir ? "changed" : "modified"} ${relative(item.modified)}` : "", opened ? `opened ${relative(opened)}` : ""].filter(Boolean).join(" · ");
  return (
    <div
      className={"clean-row tall item-row" + (selected ? " selected" : "")}
      onClick={() => !covered && model.setSelected(item.path, item.size, !selected)}
      onContextMenu={(e) => {
        e.preventDefault();
        void showFileMenu(item.path);
      }}
    >
      <Checkbox checked={selected} disabled={covered} title={covered ? "Included because a folder around it is selected" : "Select to remove"} onChange={(on) => model.setSelected(item.path, item.size, on)} />
      <FileIcon path={iconPath} size={30} dir={item.dir && iconPath === item.path} />
      <div className="clean-text">
        <div className="clean-title">
          <span className="ellipsis" title={item.path}>
            {item.title}
          </span>
          {item.safety === "safe" && <Pill text="Safe" tone="green" title="Comes back on its own when needed." />}
          {item.tag && <Pill text={item.tag} tone="orange" />}
          {item.careful && <Pill text="Check first" tone="gray" title="Not ticked with the rest of the group. Tick it yourself if you're sure." />}
        </div>
        <div className="clean-subtitle item-facts" title={abbreviate(item.path)}>
          {item.app && BY_FILE_TYPE.has(item.module) && <FileIcon path={item.app} size={13} />}
          <span className="ellipsis">{[item.place, when].filter(Boolean).join(" · ")}</span>
        </div>
        {item.note && <div className="clean-note">{item.note}</div>}
      </div>
      <SizeColumn size={item.size} fraction={fraction} />
    </div>
  );
}

function WorktreeList({ model, worktrees }: { model: CleanerModel; worktrees: WorktreeGroup[] }) {
  const s = useSyncExternalStore(model.subscribe, model.getSnapshot);
  const largest = Math.max(worktrees[0] ? worktreeSize(worktrees[0]) : 1, 1);
  const note = s.worktreesPending ? "Asking git and Docker…" : DOCKER_NOTE[s.docker ?? "missing"].trim();
  return (
    <>
      {note && <div className="hint inline">{note}</div>}
      <LazyList items={worktrees} step={60} resetKey={s.query} render={(w) => <WorktreeRows key={w.path} model={model} worktree={w} largest={largest} />} />
    </>
  );
}

const DOCKER_NOTE = {
  ready: "",
  missing: "",
  stopped: " Docker isn't running, so containers, volumes and images aren't listed.",
  remote: " Docker is set to another computer, so its containers, volumes and images aren't listed.",
};

type Badge = { text: string; tone: "green" | "orange" | "gray"; title: string };

/** Where a worktree stands, as the pills beside its name. */
function badges(w: WorktreeGroup): Badge[] {
  const out: Badge[] = [];
  if (w.deleted) out.push({ text: "Folder deleted", tone: "gray", title: "The folder is gone; only what Docker kept for it is left." });
  if (w.lost) out.push({ text: "Unlinked", tone: "orange", title: "Its repository is gone or no longer lists this checkout." });
  const g = w.git;
  if (g) {
    if (g.dirty > 0) out.push({ text: `${g.dirty.toLocaleString()} uncommitted`, tone: "orange", title: "Files changed or added here that were never committed. They are lost with the folder." });
    if (g.ahead === 0 && g.dirty === 0) out.push({ text: "Merged", tone: "green", title: `Every commit here is already in ${g.base}.` });
    else if (g.unpushed > 0) out.push({ text: `${g.unpushed.toLocaleString()} unpushed`, tone: "orange", title: "Commits that aren't on any remote. They stay in the repository on this computer when the folder goes." });
    else if (g.ahead) out.push({ text: "Not merged", tone: "gray", title: `${plural(g.ahead, "commit")} not in ${g.base} yet.` });
    if (g.upstreamGone) out.push({ text: "Remote branch deleted", tone: "gray", title: "Its branch was pushed and has since been deleted on the remote, as happens after a merged pull request." });
  }
  if (w.resources.some((r) => r.running)) out.push({ text: "Running", tone: "orange", title: "A container started from this folder is running now." });
  return out;
}

const PART_ICONS: Record<string, LucideIcon> = { container: Box, volume: Database, image: Layers };

/** One worktree, and under it each thing it holds when Docker has some. */
function WorktreeRows({ model, worktree: w, largest }: { model: CleanerModel; worktree: WorktreeGroup; largest: number }) {
  const s = useSyncExternalStore(model.subscribe, model.getSnapshot);
  const total = worktreeSize(w);
  const state = model.worktreeSelection(w);
  const covered = !w.deleted && model.isCovered(w.path);
  const facts = [w.repoName, w.deleted ? "" : (w.branch ?? "detached HEAD"), w.modified ? `changed ${relative(w.modified)}` : ""].filter(Boolean).join(" · ");
  const counts = ["container", "volume", "image"].map((kind) => [kind, w.resources.filter((r) => r.kind === kind).length] as const).filter(([, n]) => n > 0);
  return (
    <div className="worktree">
      <div
        className={"clean-row tall" + (state === "all" || covered ? " selected" : "")}
        onClick={() => !covered && model.setWorktreeSelected(w, state !== "all")}
        onContextMenu={(e) => {
          e.preventDefault();
          if (!w.deleted) void showFileMenu(w.path);
        }}
      >
        <Checkbox checked={state === "all" || covered} mixed={!covered && state === "some"} disabled={covered} title={covered ? "Included because its folder is selected" : "Select the folder and what Docker holds for it"} onChange={(on) => model.setWorktreeSelected(w, on)} />
        {w.deleted ? (
          <span className="file-icon glyph" style={{ width: 26, height: 26 }}>
            <GitBranch size={16} strokeWidth={1.6} />
          </span>
        ) : (
          <FileIcon path={w.path} size={26} dir fallback={GitBranch} />
        )}
        <div className="clean-text">
          <div className="clean-title">
            <span className="ellipsis">{w.name}</span>
            {badges(w).map((b) => (
              <Pill key={b.text} text={b.text} tone={b.tone} title={b.title} />
            ))}
          </div>
          {facts && <div className="clean-subtitle ellipsis">{facts}</div>}
          <div className="clean-subtitle ellipsis">{abbreviate(w.path)}</div>
          {counts.length > 0 && <div className="clean-note">Docker: {counts.map(([kind, n]) => plural(n, kind)).join(", ")}</div>}
        </div>
        <SizeColumn size={total} fraction={total / largest} />
      </div>
      {w.resources.length > 0 &&
        worktreeParts(w).map((part) => {
          const item = w.resources.find((r) => r.id === part.id);
          const picked = s.selection.has(part.id) || model.isCovered(part.id);
          const Icon = item ? PART_ICONS[item.kind] : Folder;
          return (
            <div key={part.id} className={"clean-row part" + (picked ? " selected" : "")} onClick={() => !model.isCovered(part.id) && model.setSelected(part.id, part.size, !picked)}>
              <Checkbox checked={picked} disabled={model.isCovered(part.id)} title="Select to remove" onChange={(on) => model.setSelected(part.id, part.size, on)} />
              <span className="file-icon glyph" style={{ width: 22, height: 22 }}>
                <Icon size={15} strokeWidth={1.6} />
              </span>
              <div className="clean-text">
                <div className="clean-title">
                  <span className="row-title ellipsis">{item ? item.name : "Files"}</span>
                  {item?.running && <Pill text="Running" tone="orange" title="Removing it stops it first." />}
                  {item && !item.certain && <Pill text="Name match" tone="orange" title="Matched only by the compose project's name. Check it's this folder's before removing." />}
                </div>
                <div className="clean-subtitle ellipsis">{item ? `${item.kind[0].toUpperCase()}${item.kind.slice(1)} · ${item.detail}` : "The checkout folder and everything in it"}</div>
              </div>
              <SizeColumn size={part.size} fraction={total > 0 ? part.size / total : 0} />
            </div>
          );
        })}
    </div>
  );
}

function ActionBar({ model }: { model: CleanerModel }) {
  const s = useSyncExternalStore(model.subscribe, model.getSnapshot);
  const [pending, setPending] = useState<Mode>();
  const summary = model.selectionSummary();
  const count = summary.paths.length;
  const w = words();
  const what = `${plural(count, "item")} (${bytes(summary.size)})`;
  const lines = summary.paths.slice(0, 8).map(abbreviate);
  if (count > 8) lines.push(`…and ${count - 8} more`);
  const emptiesTrash = summary.paths.some((p) => s.items.some((x) => x.path === p && x.title === "Trash"));
  const uncommitted = model.uncommittedSelected();
  const notes = [
    emptiesTrash ? `The ${w.trash} will be emptied permanently.` : "",
    uncommitted.length > 0 ? `Changes never committed in ${uncommitted.slice(0, 3).join(", ")}${uncommitted.length > 3 ? ` and ${uncommitted.length - 3} more` : ""} go with ${uncommitted.length === 1 ? "it" : "them"}.` : "",
    summary.paths.some(isDocker) ? `Docker containers are stopped, and Docker items are deleted for good${pending === "trash" ? `, not moved to the ${w.trash}` : ""}.` : "",
    pending === "trash" ? `Space is freed once you empty the ${w.trash}.` : "This can't be undone.",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <>
      <div className="action-bar">
        {count === 0 ? <CircleDashed size={20} className="muted" /> : <CheckCircle2 size={20} className="accent" />}
        <div className="action-text">
          <b>{count === 0 ? "Nothing selected" : `${plural(count, "item")} selected`}</b>
          <span className="muted numeric">{count === 0 ? "Tick items to remove them" : bytes(summary.size)}</span>
        </div>
        <div className="spacer" />
        {count > 0 && (
          <button className="link-button" onClick={model.clearSelection}>
            Clear
          </button>
        )}
        <button className="plain-button" disabled={count === 0} title={`Moves to the ${w.trash}. Space is freed once you empty it.`} onClick={() => setPending("trash")}>
          <Trash2 size={14} /> {w.moveToTrash}
        </button>
        <button className="danger-button" disabled={count === 0} onClick={() => setPending("permanent")}>
          <XCircle size={14} /> Delete Permanently
        </button>
      </div>
      <ConfirmDialog
        open={!!pending}
        title={pending === "permanent" ? `Permanently delete ${what}?` : `Move ${what} to the ${w.trash}?`}
        lines={lines}
        note={notes}
        confirm={pending === "permanent" ? "Delete Permanently" : w.moveToTrash}
        destructive
        onConfirm={() => pending && model.remove(pending)}
        onClose={() => setPending(undefined)}
      />
    </>
  );
}

