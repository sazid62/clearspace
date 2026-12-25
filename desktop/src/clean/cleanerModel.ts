import { api, isDocker, isInside, within, type DockerEngine, type DockerItem, type GitStatus, type ModuleId, type ModuleItem, type Mode, type Worktree } from "./api";
import { retryAsAdmin, runRemoval, Store, type Removal, type RemovalHost } from "./removal";

/** A worktree with what git and Docker said about it. `git` is undefined until git answers, null when it can't. */
export interface WorktreeGroup extends Worktree {
  git?: GitStatus | null;
  resources: DockerItem[];
}

const KINDS = ["container", "volume", "image"];

/** Everything removable in a worktree: its folder, then containers, volumes and images. */
export function worktreeParts(w: WorktreeGroup): { id: string; size: number; certain: boolean }[] {
  const docker = [...w.resources].sort((a, b) => KINDS.indexOf(a.kind) - KINDS.indexOf(b.kind) || b.size - a.size);
  return [...(w.deleted ? [] : [{ id: w.path, size: w.size, certain: true }]), ...docker];
}

export const worktreeSize = (w: WorktreeGroup) => worktreeParts(w).reduce((n, p) => n + p.size, 0);

/** Work that would be lost, or git hasn't answered yet: left out when the whole module is ticked. */
export const isCarefulWorktree = (w: WorktreeGroup) => !w.deleted && (!w.git || w.git.dirty > 0 || w.git.unpushed > 0 || w.resources.some((r) => r.running));

/** Containers stop before their volumes and images can go; folders come last. */
const removalOrder = (path: string) => (isDocker(path) ? KINDS.findIndex((k) => path.startsWith(`docker:${k}:`)) : KINDS.length);

/** A module as the page shows it: its items (or worktrees) biggest first, and their total. */
export interface ModuleView {
  id: ModuleId;
  items: ModuleItem[];
  worktrees: WorktreeGroup[];
  size: number;
  count: number;
}

const ORDER: ModuleId[] = ["junk", "worktrees", "containers", "developer", "ai", "videos", "audio", "images", "documents", "archives", "appData", "other"];

interface State {
  phase: "idle" | "scanning" | "ready";
  query: string;
  scannedFiles: number;
  scanningPath: string;
  summary?: { files: number; millis: number; total: number };
  items: ModuleItem[];
  worktrees: WorktreeGroup[];
  /** Git and Docker are still being asked about the worktrees. */
  worktreesPending: boolean;
  docker?: DockerEngine;
  /** The scanned folders themselves. */
  roots: string[];
  /** Path → when it was last opened (seconds since 1970). */
  opened: Map<string, number>;
  /** Modules opened to show their items. */
  expanded: Set<ModuleId>;
  /** Selected path → size. A selected folder covers everything inside it. */
  selection: Map<string, number>;
  removal?: Removal;
}

/** Disk Cleaner: scan, the modules it fills, selection, and removal. */
export class CleanerModel extends Store<State> implements RemovalHost {
  private scanToken = 0;
  /** Folders that are emptied rather than removed (the Trash). */
  private emptied: string[] = [];
  /** Called after files are removed (the storage numbers change). */
  onFilesRemoved?: () => void;

  constructor() {
    super({
      phase: "idle",
      query: "",
      scannedFiles: 0,
      scanningPath: "",
      items: [],
      worktrees: [],
      worktreesPending: false,
      roots: [],
      opened: new Map(),
      expanded: new Set(),
      selection: new Map(),
    });
  }

  get busy() {
    return this.state.phase === "scanning" || !!this.state.removal;
  }

  // ---------- Scanning ----------

  startScan() {
    if (this.busy) return;
    const token = ++this.scanToken;
    this.set({ phase: "scanning", scannedFiles: 0, scanningPath: "" });
    void api
      .scan((e) => {
        if (token !== this.scanToken) return;
        if (e.kind === "progress") this.set({ scannedFiles: e.files, scanningPath: e.folder });
        else if (e.kind === "done") {
          this.emptied = e.emptied;
          this.set({
            phase: "ready",
            items: e.items,
            roots: e.roots,
            worktrees: e.worktrees.map((w) => ({ ...w, resources: [] })),
            worktreesPending: true,
            docker: undefined,
            opened: new Map(),
            summary: { files: e.files, millis: e.millis, total: e.total },
            selection: new Map(),
            expanded: new Set(),
          });
          this.inspectWorktrees(token, e.worktrees);
          void this.readLastOpened(token, e.items);
        } else {
          this.set({ phase: this.state.summary ? "ready" : "idle" });
        }
      })
      .catch(() => this.set({ phase: this.state.summary ? "ready" : "idle" }));
  }

  /** Fills in each worktree's git status and Docker items as they're found. */
  private inspectWorktrees(token: number, worktrees: Worktree[]) {
    void api
      .worktrees(worktrees, (e) => {
        if (token !== this.scanToken) return;
        if (e.kind === "git") this.set({ worktrees: this.state.worktrees.map((w) => (w.path === e.path ? { ...w, git: e.status } : w)) });
        else if (e.kind === "docker") {
          const all = [...this.state.worktrees, ...e.deleted.map((w) => ({ ...w, resources: [] }))];
          this.set({ docker: e.engine, worktrees: all.map((w) => ({ ...w, resources: e.resources.filter((r) => r.worktree === w.path) })) });
        } else this.set({ worktreesPending: false });
      })
      .catch(() => token === this.scanToken && this.set({ worktreesPending: false }));
  }

  /** When each file was last opened, a few hundred at a time so the page fills in as it goes. */
  private async readLastOpened(token: number, items: ModuleItem[]) {
    const paths = items.filter((i) => !i.dir || ["images", "videos", "audio", "containers"].includes(i.module)).map((i) => i.path);
    for (let i = 0; i < paths.length; i += 300) {
      const chunk = paths.slice(i, i + 300);
      const dates = await api.lastOpened(chunk).catch(() => [] as number[]);
      if (token !== this.scanToken) return;
      const opened = new Map(this.state.opened);
      chunk.forEach((p, j) => {
        if (dates[j]) opened.set(p, dates[j]);
      });
      this.set({ opened });
    }
  }

  cancelScan() {
    void api.cancelScan();
  }

  // ---------- Views ----------

  setQuery = (query: string) => this.set({ query });

  toggleExpanded = (id: ModuleId) => {
    const expanded = new Set(this.state.expanded);
    if (expanded.has(id)) expanded.delete(id);
    else expanded.add(id);
    this.set({ expanded });
  };

  /** Every module with something in it, biggest first, filtered by the search. */
  modules(query: string): ModuleView[] {
    const q = query.toLowerCase();
    const match = (...texts: string[]) => !q || texts.some((t) => t.toLowerCase().includes(q));
    const views = ORDER.map((id): ModuleView => {
      if (id === "worktrees") {
        const worktrees = this.state.worktrees.filter((w) => match(w.name, w.path, w.repoName, w.branch ?? "", ...w.resources.map((r) => r.name))).sort((a, b) => worktreeSize(b) - worktreeSize(a));
        return { id, items: [], worktrees, size: worktrees.reduce((n, w) => n + worktreeSize(w), 0), count: worktrees.length };
      }
      const items = this.state.items.filter((i) => i.module === id && match(i.title, i.path, i.place));
      return { id, items, worktrees: [], size: items.reduce((n, i) => n + i.size, 0), count: items.length };
    });
    return views.filter((v) => v.count > 0).sort((a, b) => b.size - a.size);
  }

  // ---------- Selection ----------

  isCovered(path: string) {
    for (const key of this.state.selection.keys()) if (isInside(path, key)) return true;
    return false;
  }

  isPicked(id: string) {
    return this.state.selection.has(id) || this.isCovered(id);
  }

  setSelected(path: string, size: number, on: boolean) {
    const selection = new Map(this.state.selection);
    if (on) {
      for (const key of [...selection.keys()]) if (isInside(key, path)) selection.delete(key);
      selection.set(path, size);
    } else {
      selection.delete(path);
    }
    this.set({ selection });
  }

  clearSelection = () => this.set({ selection: new Map() });

  /** What ticking a whole module ticks: everything but the items marked careful. */
  private moduleParts(m: ModuleView): { id: string; size: number }[] {
    if (m.id === "worktrees") return m.worktrees.filter((w) => !isCarefulWorktree(w)).flatMap((w) => worktreeParts(w).filter((p) => p.certain));
    return m.items.filter((i) => !i.careful).map((i) => ({ id: i.path, size: i.size }));
  }

  private allParts(m: ModuleView): string[] {
    return m.id === "worktrees" ? m.worktrees.flatMap((w) => worktreeParts(w).map((p) => p.id)) : m.items.map((i) => i.path);
  }

  /** Ticking the module does something: it has items not marked careful. */
  canTickModule(m: ModuleView) {
    return this.moduleParts(m).length > 0;
  }

  /** How many of the module's items are left out of its tick. */
  carefulCount(m: ModuleView) {
    return m.id === "worktrees" ? m.worktrees.filter(isCarefulWorktree).length : m.items.filter((i) => i.careful).length;
  }

  moduleSelection(m: ModuleView): "all" | "some" | "none" {
    const parts = this.moduleParts(m);
    if (parts.length > 0 && parts.every((p) => this.isPicked(p.id))) return "all";
    return this.allParts(m).some((p) => this.isPicked(p)) ? "some" : "none";
  }

  setModuleSelected(m: ModuleView, on: boolean) {
    const selection = new Map(this.state.selection);
    if (!on) {
      for (const id of this.allParts(m)) selection.delete(id);
    } else {
      for (const part of this.moduleParts(m)) {
        if ([...selection.keys()].some((k) => isInside(part.id, k))) continue;
        for (const key of [...selection.keys()]) if (isInside(key, part.id)) selection.delete(key);
        selection.set(part.id, part.size);
      }
    }
    this.set({ selection });
  }

  /** Size of what's ticked in the module now. */
  moduleSelectedSize(m: ModuleView) {
    return this.allParts(m).reduce((n, id) => n + (this.state.selection.get(id) ?? 0), 0);
  }

  /** How much of a worktree is ticked. Name-only Docker matches don't count toward "all". */
  worktreeSelection(w: WorktreeGroup): "all" | "some" | "none" {
    const parts = worktreeParts(w);
    const sure = parts.filter((p) => p.certain);
    if (sure.length > 0 && sure.every((p) => this.isPicked(p.id))) return "all";
    return parts.some((p) => this.isPicked(p.id)) ? "some" : "none";
  }

  /** Ticks a worktree's folder and the Docker items that are surely its own, or unticks everything. */
  setWorktreeSelected(w: WorktreeGroup, on: boolean) {
    const selection = new Map(this.state.selection);
    for (const part of worktreeParts(w)) {
      if (!on) selection.delete(part.id);
      else if (part.certain && !this.isCovered(part.id)) {
        for (const key of [...selection.keys()]) if (isInside(key, part.id)) selection.delete(key);
        selection.set(part.id, part.size);
      }
    }
    this.set({ selection });
  }

  /** Selected worktree folders that hold changes never committed. */
  uncommittedSelected(): string[] {
    return this.state.worktrees.filter((w) => !w.deleted && (w.git?.dirty ?? 0) > 0 && this.isPicked(w.path)).map((w) => w.name);
  }

  /** Items that come back on their own, in every module. */
  private safeItems() {
    return this.state.items.filter((i) => i.safety === "safe" && !i.careful);
  }

  safeSize() {
    return this.safeItems().reduce((n, i) => n + i.size, 0);
  }

  selectAllSafe() {
    for (const i of this.safeItems()) if (!this.isCovered(i.path)) this.setSelected(i.path, i.size, true);
  }

  /** The selection without items already inside another selected folder, biggest first. */
  selectionSummary() {
    const sel = this.state.selection;
    const kept: string[] = [];
    for (const path of [...sel.keys()].sort((a, b) => a.length - b.length)) if (!kept.some((k) => isInside(path, k))) kept.push(path);
    kept.sort((a, b) => (sel.get(b) ?? 0) - (sel.get(a) ?? 0));
    return { paths: kept, size: kept.reduce((n, p) => n + (sel.get(p) ?? 0), 0) };
  }

  // ---------- Removal ----------

  remove(mode: Mode) {
    if (this.state.removal) return;
    const { paths } = this.selectionSummary();
    if (!paths.length) return;
    const items = paths.map((path) => ({ path, size: this.state.selection.get(path) ?? 0 })).sort((a, b) => removalOrder(a.path) - removalOrder(b.path));
    runRemoval(
      items,
      mode,
      "cleaner",
      (removal) => this.set({ removal }),
      (path) => this.drop(path),
      () => this.onFilesRemoved?.(),
    );
  }

  retryAsAdmin() {
    const removal = this.state.removal;
    if (!removal) return;
    void retryAsAdmin(removal, (r) => this.set({ removal: r }), (path) => this.drop(path)).then(() => this.onFilesRemoved?.());
  }

  finishRemoval() {
    const removal = this.state.removal;
    if (!removal || removal.running || removal.elevating) return;
    this.set({ removal: undefined });
  }

  /** Takes a removed path out of every module and shrinks the folders that held it. */
  private drop(path: string) {
    const freed = this.state.selection.get(path) ?? 0;
    const emptied = this.emptied.some((e) => within(path, e) && within(e, path));
    const selection = new Map([...this.state.selection].filter(([k]) => !within(k, path)));
    // The Trash is emptied, not removed; either way it leaves the list.
    const items = emptied ? this.state.items.filter((i) => i.path !== path) : this.state.items.filter((i) => !within(i.path, path)).map((i) => (isInside(path, i.path) ? { ...i, size: Math.max(0, i.size - freed) } : i));
    this.set({
      selection,
      items,
      // A worktree whose folder went stays listed while Docker still holds something for it.
      worktrees: this.state.worktrees
        .map((w) => ({ ...w, resources: w.resources.filter((r) => r.id !== path), ...(!w.deleted && !isDocker(path) && within(w.path, path) ? { deleted: true, size: 0, git: null } : {}) }))
        .filter((w) => !w.deleted || w.resources.length > 0),
      summary: this.state.summary && !isDocker(path) ? { ...this.state.summary, total: Math.max(0, this.state.summary.total - freed) } : this.state.summary,
    });
  }
}
