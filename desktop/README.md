# Clearspace (desktop)

The cross-platform Clearspace app for macOS, Windows and Linux, built with Tauri 2: a Rust backend
(shells via `portable-pty`) and a React + xterm.js window.

Spaces work as in Arc: each space has its own sidebar, and a two-finger swipe on the sidebar moves
between them (on macOS the trackpad's real phases are read from AppKit, `src-tauri/src/swipe.rs`).

- **Clean** — Disk Cleaner (one page of groups, biggest first; tick a whole group or open it and
  pick items; Trash/Recycle Bin or permanent delete, administrator retry) and App Uninstaller (macOS .app bundles and their leftovers, Windows'
  installed programs via their own uninstaller, Linux packages via Flatpak/Snap/apt/dnf/pacman/zypper
  or AppImage). Platform rules live in `src-tauri/src/clean/`.
- **Terminal** — groups, colored tabs, pins and startup commands, restored after a quit or restart.
- **Clipboard** — the last 30 texts you copied in any app, newest first. Open them from the menu
  bar icon or a global shortcut (⌥⌘V by default, Ctrl+Alt+V elsewhere; change it in the space's
  sidebar), pick one with ↑/↓ and Return or a click, and it is pasted into the app you were in.

## Clipboard history

- Clearspace checks the clipboard's change counter twice a second; only text is kept, up to
  256 KB a copy. Copying a text already in the list moves it to the top.
- Copies that password managers mark as private (`org.nspasteboard.ConcealedType` and friends) are
  never recorded. *Record copies* off pauses it.
- Saved in `Clipboard/history.json` beside the Terminal folder, so it survives a restart.
- With the menu bar icon up, closing the window keeps Clearspace running; Quit (⌘Q or the icon's
  menu) ends it. *Open at login* starts it with only the icon showing.
- Pasting into another app types ⌘V for you, which needs **Accessibility** (System Settings ›
  Privacy & Security › Accessibility). Without it, choosing a copy only puts it on the clipboard.
  Like Full Disk Access, turn it off and on again after installing a new build. On Windows and
  Linux choosing a copy puts it on the clipboard and you press Ctrl+V.

## Build

Needs Node 20+ and Rust (`brew install rustup && rustup default stable` on a Mac). On Ubuntu also:
`sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`.

```sh
npm install
npx tauri build                 # installers for this OS in src-tauri/target/release/bundle/
npx tauri build --bundles app   # macOS: just Clearspace.app
```

CI (`.github/workflows/desktop.yml`) builds macOS (universal), Windows and Ubuntu, and runs the
self-test on each.

## Self-test

`node scripts/selftest.mjs <app binary>` opens the real app with a throwaway data folder, drives it
(shell output, groups, colors, startup command, swipe gestures), quits through the normal save path,
reopens it and checks that everything came back, then scans a small fixture with the Disk Cleaner
(a project, a big log and a linked git worktree), deletes one item and opens the App Uninstaller
without removing anything. Snapshots and logs land
in the printed folder.

## Disk Cleaner groups

After a scan everything over 20 MB is sorted into groups (`src-tauri/src/clean/modules.rs`). Each
path goes to the first group that claims it, in this order, so nothing is listed twice:

1. **Git Worktrees** (below).
2. **Cache & Junk**: known caches, the Trash, temporary folders (/tmp and the per-user temp folder),
   Library folders of apps no longer installed (macOS: an identifier Spotlight knows no app for),
   and every app's cache and logs folder.
3. **Containers & VMs**: Docker and OrbStack disks, Colima, Lima, Podman, VM bundles, emulators.
4. **Developer Files**: node_modules, build output, virtual environments, package stores, Xcode.
5. **AI Models**: Ollama, LM Studio, Hugging Face.
6. **Videos, Audio, Images & Photos, Documents, Installers & Archives**: single files by type,
   anywhere except inside apps, document bundles, `.git`, Mail, Messages and macOS's own folders.
   Photos, Music, TV, iMovie, Final Cut and Logic libraries are listed whole.
7. **App Data** (macOS): each app's Application Support, container and group container folder.
8. **Other Large Files**: any other single file, except program libraries.

Each item shows the app that owns it (with its icon) or its folder, when it was modified and, on
macOS, when it was last opened (Spotlight). Items marked *Check first* (whole container disks,
VMs, app data, temp folders changed today, worktrees with uncommitted or unpushed work) are left
out when the whole group is ticked.

## Worktrees

The Disk Cleaner's **Worktrees** view lists every linked git worktree in the scanned folders,
hidden ones (`.claude/worktrees`) included, with what belongs to each:

- its folder, and where its branch stands: *Merged* (nothing that isn't in the main branch),
  uncommitted files, commits on no remote, remote branch deleted;
- the Docker containers started from it (compose's working folder, a dev container's folder, or a
  mounted folder), and the volumes and images nothing outside it uses;
- volumes and images matched only by the compose project's name are marked *Name match* and are
  never ticked with the rest.

Folders already deleted whose containers remain are listed too. Deleting a worktree permanently
also drops its record from the repository, as `git worktree prune` would; moving it to the Trash
keeps the record so it can be put back. Docker items are always deleted for good. Git and Docker
are read through their command-line tools, and only a Docker running on this computer is used.

## Saved data

Same folder and format as the native macOS app, so tabs carry over between them:

| OS      | Folder                                         |
| ------- | ---------------------------------------------- |
| macOS   | `~/Library/Application Support/Clearspace/Terminal` |
| Windows | `%APPDATA%\Clearspace\Terminal`                |
| Linux   | `~/.local/share/Clearspace/Terminal`           |

Don't run the native and the Tauri app at the same time: both write `workspace.json`.

## Keys

| Action         | macOS        | Windows / Linux  |
| -------------- | ------------ | ---------------- |
| New tab        | ⌘T           | Ctrl+Shift+T     |
| Close tab      | ⌘W           | Ctrl+Shift+W     |
| Next / prev tab| ⌘⇧] / ⌘⇧[ , ⌃Tab | Ctrl+Tab / Ctrl+Shift+Tab |
| New group      | ⌘⇧N          | Ctrl+Shift+G     |
| Spaces         | ⌃1 / ⌃2      | Ctrl+Shift+1 / 2 |
| Copy / paste   | ⌘C / ⌘V      | Ctrl+Shift+C / V |
