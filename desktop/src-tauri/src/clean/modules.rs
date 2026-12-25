//! Sorts what the scan found into modules, one per kind of thing: cache and junk, containers and
//! virtual machines, developer files, AI models, videos, audio, images, documents, installers, app
//! data and other large files. Each path goes to the first module that claims it, so nothing is
//! listed twice; a folder that holds items listed elsewhere says how much of it that is.

use super::fsx::{self, SEP};
use super::scan::{MINIMUM, ScanResult};
use super::worktrees::Worktree;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Safety {
    /// Rebuilt or re-downloaded automatically when needed.
    Safe,
    /// Your own data or slow to get back; decide for yourself.
    Review,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub path: String,
    /// The module's id: junk, containers, developer, ai, videos, audio, images, documents,
    /// archives, appData or other.
    pub module: &'static str,
    pub title: String,
    pub dir: bool,
    pub size: u64,
    /// Seconds since 1970; 0 when unknown.
    pub modified: i64,
    /// Where it lives, in words: the app that owns it, or its folder.
    pub place: String,
    /// The owning app's bundle, whose icon stands for the item.
    pub app: Option<String>,
    pub note: String,
    pub safety: Safety,
    /// Not ticked with the rest of its module; the user ticks it by hand.
    pub careful: bool,
    /// A short label shown beside the title ("App not installed", "iCloud").
    pub tag: Option<String>,
}

const DAY: i64 = 86_400;

const VIDEOS: [&str; 14] = ["mp4", "m4v", "mov", "mkv", "avi", "wmv", "flv", "webm", "mpg", "mpeg", "ts", "m2ts", "vob", "3gp"];
const AUDIO: [&str; 16] = ["mp3", "m4a", "m4b", "m4p", "wav", "aif", "aiff", "flac", "aac", "ogg", "opus", "wma", "alac", "caf", "mid", "amr"];
const IMAGES: [&str; 25] = [
    "jpg", "jpeg", "png", "heic", "heif", "tif", "tiff", "gif", "webp", "bmp", "raw", "cr2", "cr3", "nef", "arw", "dng", "orf", "rw2", "raf", "psd", "psb", "ai", "exr", "hdr", "xcf",
];
const DOCUMENTS: [&str; 16] = ["pdf", "doc", "docx", "ppt", "pptx", "key", "pages", "numbers", "xls", "xlsx", "csv", "epub", "mobi", "odt", "ods", "odp"];
const ARCHIVES: [&str; 23] = [
    "dmg", "pkg", "mpkg", "iso", "img", "xip", "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "apk", "aab", "ipa", "exe", "msi", "deb", "rpm", "appimage",
];
const DISKS: [&str; 7] = ["qcow2", "vmdk", "vdi", "vhd", "vhdx", "hdd", "raw"];
/// Virtual machines kept as one bundle or folder.
const VM_BUNDLES: [&str; 4] = ["pvm", "utm", "vmwarevm", "vbox"];
/// Libraries that apps manage themselves: listed whole, never file by file.
const LIBRARIES: [(&str, &str, &str); 7] = [
    ("photoslibrary", "images", "Photos library"),
    ("photolibrary", "images", "Photo library"),
    ("musiclibrary", "audio", "Music library"),
    ("tvlibrary", "videos", "TV library"),
    ("imovielibrary", "videos", "iMovie library"),
    ("fcpbundle", "videos", "Final Cut Pro library"),
    ("logicx", "audio", "Logic Pro project"),
];
/// Folders that look like folders but are one document or program; never opened up.
const BUNDLES: [&str; 18] = [
    "app", "photoslibrary", "photolibrary", "fcpbundle", "imovielibrary", "tvlibrary", "musiclibrary", "screenstudio", "logicx", "band", "xcarchive", "bundle", "framework", "pkg",
    "pvm", "utm", "vmwarevm", "sparsebundle",
];
/// Program code: belongs to whatever installed it, not something to delete on its own.
const PROGRAMS: [&str; 9] = ["dylib", "so", "a", "o", "node", "jar", "dll", "pyd", "wasm"];
/// Folders a project tool recreates; nothing inside one is listed on its own.
const GENERATED: [&str; 15] = ["node_modules", ".next", ".turbo", ".nuxt", ".svelte-kit", ".parcel-cache", ".angular", ".output", ".dart_tool", "dist", "build", "target", "Pods", ".venv", "venv"];

struct Known {
    path: String,
    module: &'static str,
    title: &'static str,
    safety: Safety,
    careful: bool,
    note: &'static str,
}

/// Folders every machine of this kind has, and what they are.
fn known() -> Vec<Known> {
    use Safety::{Review, Safe};
    let home = fsx::home();
    let h = |rel: &str| fsx::join(&home, rel);
    let k = |path: String, module, title, safety, careful, note| Known { path, module, title, safety, careful, note };
    let mut out = vec![
        k(h(".gradle/caches"), "junk", "Gradle cache", Safe, false, "Re-downloaded on the next Android or Gradle build."),
        k(h(".npm/_cacache"), "junk", "npm cache", Safe, false, "Re-downloaded when needed."),
        k(h(".bun/install/cache"), "junk", "Bun cache", Safe, false, "Re-downloaded when needed."),
        k(h("go/pkg/mod"), "junk", "Go module downloads", Safe, false, "Re-downloaded on the next go build."),
        k(h(".cargo/registry"), "junk", "Cargo downloads", Safe, false, "Re-downloaded on the next cargo build."),
        k(h(".m2/repository"), "junk", "Maven downloads", Safe, false, "Re-downloaded on the next Maven build."),
        k(h(".ollama/models"), "ai", "Ollama models", Review, false, "Downloaded models. Pull them again with ollama pull."),
        k(h(".cache/huggingface"), "ai", "Hugging Face models", Review, false, "Downloaded models and datasets; downloaded again when a tool needs them."),
        k(h(".lmstudio/models"), "ai", "LM Studio models", Review, false, "Downloaded models; download them again in LM Studio."),
        k(h(".cache/lm-studio/models"), "ai", "LM Studio models", Review, false, "Downloaded models; download them again in LM Studio."),
        k(h(".android/avd"), "containers", "Android emulators", Review, true, "Your emulated phones and everything installed on them."),
        k(h(".colima"), "containers", "Colima virtual machines", Review, true, "Every Colima container, image and volume. Prune them in Colima instead, or delete to start over."),
        k(h(".lima"), "containers", "Lima virtual machines", Review, true, "Every Lima machine and what's in it."),
        k(h(".local/share/containers"), "containers", "Podman storage", Review, true, "Every Podman container, image and volume. Prune them with podman system prune instead."),
        k(h("VirtualBox VMs"), "containers", "VirtualBox machines", Review, true, "Your VirtualBox machines."),
        k(h(".codeium"), "developer", "Codeium / Windsurf index", Review, false, "Rebuilt when you reopen the editor."),
    ];
    #[cfg(target_os = "macos")]
    {
        let tmp = super::temp::user_temp_root();
        out.extend([
            k(fsx::join(&tmp, "X/com.google.Chrome.code_sign_clone"), "junk", "Chrome leftover copies", Safe, false, "A Chrome bug leaves old copies of the app here. Quit Chrome first."),
            k(fsx::join(&tmp, "X/com.brave.Browser.code_sign_clone"), "junk", "Brave leftover copies", Safe, false, "Same bug as Chrome. Quit Brave first."),
            k(h(".Trash"), "junk", "Trash", Safe, false, "Things you already deleted. Selecting it empties the Trash."),
            k(h("Library/Caches/go-build"), "junk", "Go build cache", Safe, false, "Rebuilt on the next go build."),
            k(h("Library/Caches/pnpm"), "junk", "pnpm metadata cache", Safe, false, "Re-downloaded when needed."),
            k(h("Library/Caches/Homebrew"), "junk", "Homebrew downloads", Safe, false, "Old installer downloads."),
            k(h("Library/Caches/Yarn"), "junk", "Yarn cache", Safe, false, "Re-downloaded when needed."),
            k(h("Library/Caches/pip"), "junk", "pip cache", Safe, false, "Re-downloaded when needed."),
            k(h("Library/Caches/CocoaPods"), "junk", "CocoaPods cache", Safe, false, "Re-downloaded on the next pod install."),
            k(h("Library/Caches/com.microsoft.VSCode.ShipIt"), "junk", "VS Code old updates", Safe, false, "Leftovers from past updates."),
            k(h("Library/Application Support/Google/GoogleUpdater/crx_cache"), "junk", "Google updater cache", Safe, false, "Old update packages."),
            k(h("Library/Logs/DiagnosticReports"), "junk", "Crash reports", Safe, false, "Saved when apps crashed; only useful for debugging them."),
            k(h("Library/Application Support/com.apple.wallpaper/aerials/videos"), "junk", "Aerial wallpaper videos", Safe, false, "macOS downloads the one you use again."),
            k(h("Library/Developer/Xcode/DerivedData"), "developer", "Xcode build products", Safe, false, "Rebuilt the next time you build in Xcode."),
            k(h("Library/Developer/CoreSimulator/Caches"), "developer", "Simulator caches", Safe, false, "Recreated by the iOS Simulator."),
            k(h("Library/Developer/Xcode/iOS DeviceSupport"), "developer", "iOS device support files", Review, false, "Copied again from your device the next time you connect it to Xcode."),
            k(h("Library/Developer/Xcode/Archives"), "developer", "Xcode archives", Review, true, "Builds you archived for the App Store; needed to read their crash reports."),
            k(h("Library/Developer/CoreSimulator/Devices"), "developer", "iOS simulators", Review, true, "Every simulator and the apps and data on it. Xcode creates new ones when needed."),
            k(h("Library/Caches/ms-playwright"), "developer", "Playwright browsers", Review, false, "Download them again with npx playwright install."),
            k(h("Library/pnpm/store"), "developer", "pnpm package store", Review, false, "Projects download packages again on the next pnpm install."),
            k(h("Library/Android/sdk/system-images"), "developer", "Android system images", Review, false, "Needed to create and run emulators; downloaded again in Android Studio."),
            k(h("Library/Containers/com.docker.docker/Data/vms"), "containers", "Docker Desktop disk", Review, true, "Every Docker container, image and volume. Prune them in Docker instead, or delete to reset Docker."),
            k(h("Library/Containers/com.utmapp.UTM/Data/Documents"), "containers", "UTM virtual machines", Review, true, "Your UTM machines."),
            k(h("Library/Messages/Attachments"), "appData", "Messages attachments", Review, true, "Photos and files sent in Messages. Remove them in Messages instead, so conversations stay whole."),
            k(h("Library/Mail"), "appData", "Mail", Review, true, "Your downloaded mail. Manage it in Mail."),
        ]);
    }
    #[cfg(target_os = "linux")]
    {
        let cache = std::env::var("XDG_CACHE_HOME").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| h(".cache"));
        let c = |rel: &str| fsx::join(&cache, rel);
        out.extend([
            k(super::temp::trash().unwrap_or_default(), "junk", "Trash", Safe, false, "Things you already deleted. Selecting it empties the Trash."),
            k(c("ms-playwright"), "developer", "Playwright browsers", Review, false, "Download them again with npx playwright install."),
            k(h(".local/share/pnpm/store"), "developer", "pnpm package store", Review, false, "Projects download packages again on the next pnpm install."),
            k(h("Android/Sdk/system-images"), "developer", "Android system images", Review, false, "Needed to create and run emulators."),
        ]);
    }
    #[cfg(windows)]
    {
        use super::temp::env_dir;
        let local = env_dir("LOCALAPPDATA", "AppData/Local");
        let l = |rel: &str| fsx::join(&local, rel);
        out.extend([
            k(l("Temp"), "junk", "Temporary files", Safe, false, "Left by installers and apps. Files still in use are skipped."),
            k(l("Google/Chrome/User Data/Default/Cache"), "junk", "Chrome cache", Safe, false, "Quit Chrome first."),
            k(l("Google/Chrome/User Data/Default/Code Cache"), "junk", "Chrome code cache", Safe, false, "Quit Chrome first."),
            k(l("Microsoft/Edge/User Data/Default/Cache"), "junk", "Edge cache", Safe, false, "Quit Edge first."),
            k(l("Microsoft/Edge/User Data/Default/Code Cache"), "junk", "Edge code cache", Safe, false, "Quit Edge first."),
            k(l("BraveSoftware/Brave-Browser/User Data/Default/Cache"), "junk", "Brave cache", Safe, false, "Quit Brave first."),
            k(l("npm-cache"), "junk", "npm cache", Safe, false, "Re-downloaded when needed."),
            k(l("pip/Cache"), "junk", "pip cache", Safe, false, "Re-downloaded when needed."),
            k(l("Yarn/Cache"), "junk", "Yarn cache", Safe, false, "Re-downloaded when needed."),
            k(l("pnpm-cache"), "junk", "pnpm metadata cache", Safe, false, "Re-downloaded when needed."),
            k(l("go-build"), "junk", "Go build cache", Safe, false, "Rebuilt on the next go build."),
            k(l("NuGet/v3-cache"), "junk", "NuGet cache", Safe, false, "Re-downloaded when needed."),
            k(l("CrashDumps"), "junk", "Crash reports", Safe, false, "Saved when apps crashed; only useful for debugging them."),
            k(l("D3DSCache"), "junk", "DirectX shader cache", Safe, false, "Rebuilt by games and apps as needed."),
            k(l("NVIDIA/DXCache"), "junk", "NVIDIA shader cache", Safe, false, "Rebuilt by games as needed."),
            k(l("pnpm/store"), "developer", "pnpm package store", Review, false, "Projects download packages again on the next pnpm install."),
            k(h(".nuget/packages"), "developer", "NuGet packages", Review, false, "Downloaded again on the next restore."),
            k(l("ms-playwright"), "developer", "Playwright browsers", Review, false, "Download them again with npx playwright install."),
            k(l("Android/Sdk/system-images"), "developer", "Android system images", Review, false, "Needed to create and run emulators."),
        ]);
    }
    out.retain(|k| !k.path.is_empty());
    out
}

// MARK: Who owns a path

/// An installed app: its name and bundle.
#[derive(Clone, Debug)]
pub struct AppRef {
    pub name: String,
    pub path: String,
}

/// Installed apps by bundle identifier and by name, to say which app a folder belongs to.
#[derive(Default)]
pub struct Apps {
    by_id: HashMap<String, AppRef>,
    by_name: HashMap<String, AppRef>,
}

impl Apps {
    #[cfg(target_os = "macos")]
    pub fn installed() -> Self {
        let home = fsx::home();
        let mut bundles = vec![];
        for (root, depth) in [
            ("/Applications".to_string(), 2),
            (fsx::join(&home, "Applications"), 2),
            ("/System/Applications".into(), 2),
            ("/System/Library/CoreServices".into(), 1),
            ("/System/Library/CoreServices/Applications".into(), 1),
            ("/Library/Application Support".into(), 2),
        ] {
            collect_apps(&root, depth, &mut bundles);
        }
        let mut apps = Apps::default();
        for path in bundles {
            let info = ["Contents/Info.plist", "WrappedBundle/Info.plist"].iter().find_map(|rel| plist::Value::from_file(fsx::join(&path, rel)).ok()).and_then(|v| v.into_dictionary());
            let name = fsx::name(&path).trim_end_matches(".app").to_string();
            let display = info.as_ref().and_then(|d| d.get("CFBundleDisplayName").or_else(|| d.get("CFBundleName"))).and_then(|v| v.as_string()).map(str::to_string);
            let app = AppRef { name: name.clone(), path: path.clone() };
            if let Some(id) = info.as_ref().and_then(|d| d.get("CFBundleIdentifier")).and_then(|v| v.as_string()) {
                apps.by_id.entry(id.to_lowercase()).or_insert_with(|| app.clone());
            }
            for n in [Some(name), display].into_iter().flatten() {
                apps.by_name.entry(squash(&n)).or_insert_with(|| app.clone());
            }
        }
        apps
    }

    #[cfg(not(target_os = "macos"))]
    pub fn installed() -> Self {
        Apps::default()
    }

    #[cfg(test)]
    pub fn with(list: &[(&str, &str)]) -> Self {
        let mut apps = Apps::default();
        for (id, name) in list {
            let app = AppRef { name: name.to_string(), path: format!("/Applications/{name}.app") };
            apps.by_id.insert(id.to_lowercase(), app.clone());
            apps.by_name.insert(squash(name), app);
        }
        apps
    }

    /// The app with this identifier, or whose identifier this one extends
    /// (com.tinyspeck.slackmacgap.ShipIt belongs to com.tinyspeck.slackmacgap).
    fn by_identifier(&self, id: &str) -> Option<&AppRef> {
        let mut id = id.to_lowercase();
        loop {
            if let Some(app) = self.by_id.get(&id) {
                return Some(app);
            }
            match id.rfind('.') {
                Some(i) if id[..i].contains('.') => id.truncate(i),
                _ => return None,
            }
        }
    }

    /// An app named like this folder ("Slack", "slack", "dev.orbstack" → OrbStack).
    fn by_folder(&self, folder: &str) -> Option<&AppRef> {
        if let Some(app) = self.by_name.get(&squash(folder)) {
            return Some(app);
        }
        // dev.orbstack, com.docker.docker: by identifier, then by its last part.
        if folder.contains('.') && folder.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) {
            return self.by_identifier(folder).or_else(|| folder.rsplit('.').find(|p| p.len() > 2).and_then(|last| self.by_name.get(&squash(last))));
        }
        None
    }
}

#[cfg(target_os = "macos")]
fn collect_apps(dir: &str, depth: u32, out: &mut Vec<String>) {
    for name in fsx::list_names(dir) {
        if name.starts_with('.') {
            continue;
        }
        let path = fsx::join(dir, &name);
        if name.to_lowercase().ends_with(".app") {
            out.push(path);
        } else if depth > 1 && fsx::is_dir(&path) {
            collect_apps(&path, depth - 1, out);
        }
    }
}

fn squash(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// Looks like a bundle identifier: com.vendor.app.
fn is_identifier(name: &str) -> bool {
    name.matches('.').count() >= 2 && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) && !name.starts_with('.')
}

/// Whose a path in the user's Library is: the folder named after an app, and that app if installed.
struct Owner<'a> {
    /// What the folder is named after, an identifier or a name.
    label: String,
    app: Option<&'a AppRef>,
}

const LIBRARY_AREAS: [&str; 9] = ["Containers", "Group Containers", "Application Support", "Caches", "Logs", "Saved Application State", "HTTPStorages", "WebKit", "Application Scripts"];

fn owner<'a>(path: &str, library: &str, apps: &'a Apps) -> Option<Owner<'a>> {
    if let Some(i) = path.find(".app/").or_else(|| path.ends_with(".app").then(|| path.len() - 4)) {
        let bundle = &path[..i + 4];
        let name = fsx::name(bundle).trim_end_matches(".app").to_string();
        return Some(Owner { app: apps.by_name.get(&squash(&name)), label: name });
    }
    let rest = path.strip_prefix(&format!("{library}{SEP}"))?;
    let mut parts = rest.split(SEP);
    let area = parts.next()?;
    if !LIBRARY_AREAS.contains(&area) {
        return None;
    }
    let raw = parts.next()?;
    let label = raw.trim_end_matches(".savedState").trim_end_matches(".binarycookies").to_string();
    let app = if area == "Group Containers" {
        // TEAMID.group.net.whatsapp.WhatsApp.shared, group.com.x, TEAMID.com.x
        let mut id = label.as_str();
        if let Some((team, tail)) = id.split_once('.') {
            if team.len() == 10 && team.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
                id = tail;
            }
        }
        let id = id.strip_prefix("group.").unwrap_or(id);
        apps.by_identifier(id).or_else(|| apps.by_folder(id))
    } else {
        apps.by_folder(&label)
    };
    Some(Owner { label, app })
}

// MARK: Sorting

/// `roots` are the scanned folders themselves, which are never offered.
pub fn sort(result: &ScanResult, worktrees: &[Worktree], roots: &[String], apps: &Apps) -> Vec<Item> {
    let mut sorter = Sorter::new(result, apps);
    for root in roots {
        sorter.roots.insert(fsx::key(root));
    }
    sorter.run(worktrees)
}

struct Sorter<'a> {
    result: &'a ScanResult,
    apps: &'a Apps,
    home: String,
    library: String,
    temp_root: Option<String>,
    shared_temp: Option<String>,
    icloud: Vec<String>,
    now: i64,
    /// Listed paths by key, with their sizes.
    claimed: HashMap<String, u64>,
    items: Vec<Item>,
    /// Spotlight answers bundle-identifier questions on this Mac.
    spotlight: Option<bool>,
    roots: HashSet<String>,
}

impl<'a> Sorter<'a> {
    fn new(result: &'a ScanResult, apps: &'a Apps) -> Self {
        let home = fsx::home();
        #[cfg(target_os = "macos")]
        let temp_root = Some(super::temp::user_temp_root());
        #[cfg(not(target_os = "macos"))]
        let temp_root: Option<String> = None;
        #[cfg(unix)]
        let shared_temp = Some(super::temp::shared_temp());
        #[cfg(not(unix))]
        let shared_temp = None;
        Sorter {
            result,
            apps,
            library: fsx::join(&home, "Library"),
            icloud: ["Library/Mobile Documents", "Library/CloudStorage", "OneDrive", "Dropbox", "Google Drive"].iter().map(|r| fsx::join(&home, r)).collect(),
            home,
            temp_root,
            shared_temp,
            now: fsx::now_secs(),
            claimed: HashMap::new(),
            items: vec![],
            spotlight: None,
            roots: HashSet::new(),
        }
    }

    fn run(mut self, worktrees: &[Worktree]) -> Vec<Item> {
        // Worktrees are their own module, drawn by the window with what git and Docker say.
        for w in worktrees {
            self.claimed.insert(fsx::key(&w.path), w.size);
        }
        self.known();
        self.temp();
        self.orphans();
        self.app_caches();
        self.machines();
        self.projects();
        self.libraries();
        self.files();
        self.app_data();
        self.leftover_files();
        self.items.sort_by(|a, b| b.size.cmp(&a.size));
        self.items
    }

    // ---------- Helpers ----------

    fn is_claimed(&self, path: &str) -> bool {
        let mut p = path.to_string();
        loop {
            if self.claimed.contains_key(&fsx::key(&p)) {
                return true;
            }
            let up = fsx::parent(&p);
            if up.is_empty() || up == p {
                return false;
            }
            p = up;
        }
    }

    /// What's already listed inside `folder`.
    fn claimed_inside(&self, folder: &str) -> u64 {
        self.claimed.iter().filter(|(k, _)| fsx::inside(k, folder)).map(|(_, s)| s).sum()
    }

    fn item(&self, path: &str) -> Option<&super::scan::Item> {
        if self.roots.contains(&fsx::key(path)) {
            return None;
        }
        self.result.items.get(&fsx::key(path)).filter(|i| i.size >= MINIMUM)
    }

    fn modified(&self, path: &str) -> i64 {
        fsx::info(path).map(|m| fsx::modified_secs(&m)).unwrap_or(0)
    }

    /// What the item is named after: its app's name, else its Library folder's ("com.x.y", "Google").
    fn label(&self, path: &str) -> String {
        match owner(path, &self.library, self.apps) {
            Some(Owner { app: Some(app), .. }) => app.name.clone(),
            Some(o) => o.label,
            None => fsx::name(path),
        }
    }

    /// Where it lives, in words: the app that owns it, or its folder. With the app's bundle.
    fn place(&self, path: &str) -> (String, Option<String>) {
        if let Some(Owner { app: Some(app), .. }) = owner(path, &self.library, self.apps) {
            return (app.name.clone(), Some(app.path.clone()));
        }
        let parent = fsx::parent(path);
        if self.temp_root.as_ref().is_some_and(|t| fsx::within(&parent, t)) {
            return ("Temporary files".into(), None);
        }
        if self.icloud.iter().any(|c| fsx::within(path, c)) {
            return ("iCloud Drive".into(), None);
        }
        if fsx::within(&parent, &self.home) {
            let rest = &parent[self.home.trim_end_matches(SEP).len()..];
            return (format!("~{rest}"), None);
        }
        (parent, None)
    }

    fn add(&mut self, path: &str, module: &'static str, title: String, size: u64, dir: bool, note: String, safety: Safety, careful: bool, tag: Option<String>) {
        let (place, app) = self.place(path);
        self.claimed.insert(fsx::key(path), size);
        self.items.push(Item { path: path.into(), module, title, dir, size, modified: self.modified(path), place, app, note, safety, careful, tag });
    }

    fn age(&self, path: &str) -> String {
        fsx::relative(self.modified(path), self.now)
    }

    /// Your own files: under home (outside the apps' Library and hidden tool folders) or /tmp.
    fn is_user_area(&self, path: &str) -> bool {
        let base = if fsx::inside(path, &self.home) {
            &self.home
        } else if let Some(temp) = self.shared_temp.as_ref().filter(|t| fsx::inside(path, t)) {
            temp
        } else {
            return false;
        };
        if fsx::within(path, &self.library) || (cfg!(windows) && fsx::within(path, &fsx::join(&self.home, "AppData"))) {
            return false;
        }
        let rest = &path[base.trim_end_matches(SEP).len() + 1..];
        let parts: Vec<&str> = rest.split(SEP).collect();
        parts[..parts.len().saturating_sub(1)].iter().all(|p| !p.starts_with('.') && !GENERATED.contains(p) && !BUNDLES.contains(&fsx::extension(p).as_str()))
    }

    /// Inside a program or document bundle, a generated folder, or an app's own mail and messages.
    fn is_hidden_inside(&self, path: &str) -> bool {
        let parent = fsx::parent(path);
        if ["Library/Messages", "Library/Mail", "Library/Metadata", "Library/Biome"].iter().any(|r| fsx::within(&parent, &fsx::join(&self.home, r))) {
            return true;
        }
        if fsx::within(path, "/Applications") {
            return true;
        }
        // macOS's own downloads (wallpapers, voices, models) are managed by macOS.
        if owner(path, &self.library, self.apps).is_some_and(|o| o.app.is_none() && o.label.to_lowercase().replace("group.", "").starts_with("com.apple.")) {
            return true;
        }
        parent.split(SEP).any(|p| {
            let ext = fsx::extension(p);
            BUNDLES.contains(&ext.as_str()) || GENERATED.contains(&p) || p == ".git" || ext == "xcframework" || ext == "dsym"
        })
    }

    // ---------- Modules ----------

    fn known(&mut self) {
        for k in known() {
            if self.is_claimed(&k.path) {
                continue;
            }
            if let Some(item) = self.item(&k.path) {
                let (path, size) = (item.path.clone(), item.size);
                self.add(&path, k.module, k.title.into(), size, true, k.note.into(), k.safety, k.careful, None);
            }
        }
    }

    /// Temporary folders: what this user left in /tmp and in the per-user temp folder.
    fn temp(&mut self) {
        let mut found = vec![];
        if let Some(root) = &self.temp_root {
            let t = fsx::join(root, "T");
            for name in fsx::list_names(&t) {
                found.push((fsx::join(&t, &name), name, false));
            }
        }
        if let Some(shared) = &self.shared_temp {
            for name in fsx::list_names(shared) {
                let top = fsx::join(shared, &name);
                #[cfg(unix)]
                if fsx::owner(&top) != Some(fsx::my_uid()) {
                    continue;
                }
                if name.starts_with("claude-") {
                    // claude-<uid>/<project>/<session>: one item a session.
                    for project in fsx::list_names(&top) {
                        let p = fsx::join(&top, &project);
                        for session in fsx::list_names(&p) {
                            found.push((fsx::join(&p, &session), format!("{project}/{session}"), true));
                        }
                    }
                } else {
                    found.push((top, name, false));
                }
            }
        }
        let home_prefix = self.home.replace(SEP, "-") + "-";
        for (path, name, claude) in found {
            if self.is_claimed(&path) {
                continue;
            }
            let Some(item) = self.item(&path) else { continue };
            let (path, size, dir) = (item.path.clone(), item.size, item.dir);
            let age = self.now - self.modified(&path);
            let recent = age < DAY;
            let (title, note) = if claude {
                let (project, session) = name.split_once('/').unwrap_or((&name, ""));
                let project = project.strip_prefix(&home_prefix).unwrap_or(project);
                let session: String = session.chars().take(8).collect();
                (format!("Claude Code session · {project} · {session}"), format!("Scratch files from a Claude Code session, last changed {}.", self.age(&path)))
            } else {
                (format!("Temporary files · {name}"), format!("Left by an app or a test run, last changed {}.", self.age(&path)))
            };
            let note = if recent { format!("{note} Changed today, so it may still be in use.") } else { note };
            self.add(&path, "junk", title, size, dir, note, Safety::Review, recent, None);
        }
    }

    /// Library folders named after an app that is no longer installed anywhere on this Mac.
    fn orphans(&mut self) {
        if !cfg!(target_os = "macos") {
            return;
        }
        for area in ["Containers", "Application Support", "Caches", "Saved Application State", "HTTPStorages", "WebKit", "Logs", "Application Scripts"] {
            let dir = fsx::join(&self.library, area);
            for name in fsx::list_names(&dir) {
                let id = name.trim_end_matches(".savedState").trim_end_matches(".binarycookies");
                if !is_identifier(id) || id.to_lowercase().starts_with("com.apple.") || self.apps.by_folder(id).is_some() {
                    continue;
                }
                let path = fsx::join(&dir, &name);
                if self.is_claimed(&path) {
                    continue;
                }
                let Some(item) = self.item(&path) else { continue };
                let (path, size) = (item.path.clone(), item.size);
                if !self.uninstalled(id) {
                    continue;
                }
                let recent = self.now - self.modified(&path) < 7 * DAY;
                let mut note = format!("Left by {id}, which isn't installed any more. Last changed {}.", self.age(&path));
                if recent {
                    note += " Changed this week, so something may still use it.";
                }
                self.add(&path, "junk", format!("Leftover · {id}"), size, true, note, Safety::Review, recent, Some("App not installed".into()));
            }
        }
    }

    /// Spotlight knows no app with this identifier (or the one it extends) anywhere on the Mac.
    fn uninstalled(&mut self, id: &str) -> bool {
        #[cfg(target_os = "macos")]
        {
            let ask = |id: &str| {
                std::process::Command::new("/usr/bin/mdfind")
                    .arg(format!("kMDItemCFBundleIdentifier == '{}'", id.replace('\'', "")))
                    .output()
                    .map(|o| !o.stdout.trim_ascii().is_empty())
                    .unwrap_or(true)
            };
            // Without Spotlight every app looks gone; then nothing is called a leftover.
            if *self.spotlight.get_or_insert_with(|| ask("com.apple.finder")) {
                let mut candidate = id.to_string();
                loop {
                    if ask(&candidate) {
                        return false;
                    }
                    match candidate.rfind('.') {
                        Some(i) if candidate[..i].matches('.').count() >= 1 => candidate.truncate(i),
                        _ => return true,
                    }
                }
            }
            false
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = id;
            false
        }
    }

    /// Every app's own cache and logs folder.
    fn app_caches(&mut self) {
        let mut found: Vec<(String, &'static str)> = vec![];
        #[cfg(target_os = "macos")]
        {
            for area in ["Caches", "Logs"] {
                let dir = fsx::join(&self.library, area);
                for name in fsx::list_names(&dir) {
                    found.push((fsx::join(&dir, &name), if area == "Logs" { "logs" } else { "cache" }));
                }
            }
            let containers = fsx::join(&self.library, "Containers");
            for name in fsx::list_names(&containers) {
                found.push((fsx::join(&containers, &format!("{name}/Data/Library/Caches")), "cache"));
            }
        }
        #[cfg(target_os = "linux")]
        {
            let cache = std::env::var("XDG_CACHE_HOME").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| fsx::join(&self.home, ".cache"));
            for name in fsx::list_names(&cache) {
                found.push((fsx::join(&cache, &name), "cache"));
            }
        }
        for (path, what) in found {
            if self.is_claimed(&path) {
                continue;
            }
            let Some(item) = self.item(&path) else { continue };
            let (path, size) = (item.path.clone(), item.size);
            let label = self.label(&path);
            let installed = owner(&path, &self.library, self.apps).is_some_and(|o| o.app.is_some());
            let apple = label.to_lowercase().starts_with("com.apple.");
            let quit = if installed { format!("Quit {label} first.") } else { "Quit the app that made it first.".to_string() };
            let note = if what == "logs" { "Logs an app wrote; only useful for troubleshooting it.".to_string() } else { format!("Rebuilt when needed. {quit}") };
            let safety = if apple { Safety::Review } else { Safety::Safe };
            self.add(&path, "junk", format!("{label} {what}"), size, true, note, safety, false, None);
        }
    }

    /// Container engines' disks and virtual machines.
    fn machines(&mut self) {
        let mut found: Vec<(String, bool)> = vec![];
        for item in self.result.items.values() {
            let ext = fsx::extension(&item.name);
            if item.dir && VM_BUNDLES.contains(&ext.as_str()) {
                found.push((item.path.clone(), true));
            } else if !item.dir && (DISKS.contains(&ext.as_str()) || item.name == "Docker.raw") && (owner(&item.path, &self.library, self.apps).is_some() || ext != "raw") {
                found.push((item.path.clone(), false));
            }
        }
        found.sort();
        for (path, dir) in found {
            if self.is_claimed(&path) || self.item(&path).is_none() {
                continue;
            }
            let size = self.item(&path).map(|i| i.size).unwrap_or(0);
            let place = self.label(&path);
            let (title, note) = if dir {
                (fsx::name(&path), "A whole virtual machine and everything installed on it.".to_string())
            } else if owner(&path, &self.library, self.apps).is_none() {
                (fsx::name(&path), "A virtual machine's disk.".to_string())
            } else {
                (
                    format!("{place} disk image"),
                    format!("Every container, image and volume {place} holds lives in this file. Remove what you don't need in {place} (or with docker system prune) instead; deleting it resets {place}."),
                )
            };
            self.add(&path, "containers", title, size, dir, note, Safety::Review, true, None);
        }
        // Android emulators one by one, when the whole folder wasn't listed.
        let avd = fsx::join(&self.home, ".android/avd");
        for name in fsx::list_names(&avd) {
            let path = fsx::join(&avd, &name);
            if name.ends_with(".avd") && !self.is_claimed(&path) {
                if let Some(item) = self.item(&path) {
                    let size = item.size;
                    self.add(&path, "containers", format!("Android emulator · {}", name.trim_end_matches(".avd")), size, true, "An emulated phone and everything installed on it.".into(), Safety::Review, true, None);
                }
            }
        }
    }

    /// Folders a project's tools recreate: node_modules, build output, virtual environments.
    fn projects(&mut self) {
        let mut found = vec![];
        for item in self.result.items.values() {
            if item.dir && item.size >= MINIMUM && GENERATED.contains(&item.name.as_str()) && self.is_user_area(&item.path) {
                found.push((item.path.clone(), item.name.clone(), item.size));
            }
        }
        found.sort();
        for (path, name, size) in found {
            if self.is_claimed(&path) {
                continue;
            }
            if let Some((title, safety, note)) = self.generated(&path, &name) {
                self.add(&path, "developer", title, size, true, note.into(), safety, false, None);
            }
        }
    }

    fn markers(&self, path: &str) -> Option<&HashSet<String>> {
        self.result.markers.get(&fsx::key(path))
    }

    fn generated(&self, path: &str, name: &str) -> Option<(String, Safety, &'static str)> {
        use Safety::{Review, Safe};
        let parent = fsx::parent(path);
        let empty = HashSet::new();
        let siblings = self.markers(&parent).unwrap_or(&empty);
        let inside = self.markers(path).unwrap_or(&empty);
        let project = fsx::name(&parent);
        let t = |what: &str| format!("{what} · {project}");
        let js = siblings.contains("package.json");
        let gradle_or_flutter = ["build.gradle", "build.gradle.kts", "pubspec.yaml"].iter().any(|m| siblings.contains(*m));
        Some(match name {
            "node_modules" if js => (t("node_modules"), Review, "Installed packages. Come back with npm, pnpm or yarn install."),
            ".next" | ".turbo" | ".nuxt" | ".svelte-kit" | ".parcel-cache" | ".angular" | ".output" if js => (t(&format!("{name} build cache")), Safe, "Rebuilt on the next build or dev run. Stop the project's dev server first."),
            "dist" | "build" if js => (t(&format!("{name} output")), Review, "Build output. Rebuilt by the project's build command."),
            "build" if gradle_or_flutter => (t("build output"), Review, "Rebuilt on the next Gradle or Flutter build."),
            ".dart_tool" if siblings.contains("pubspec.yaml") => (t(".dart_tool"), Safe, "Recreated by flutter pub get."),
            "target" if siblings.contains("Cargo.toml") => (t("Rust target"), Review, "Rust build output. Rebuilt by cargo build (can take a while)."),
            "Pods" if siblings.contains("Podfile") => (t("CocoaPods"), Review, "Reinstalled by pod install."),
            ".venv" | "venv" if inside.contains("pyvenv.cfg") => (t("Python venv"), Review, "Recreate it and reinstall the project's packages."),
            _ => return None,
        })
    }

    /// Libraries apps manage themselves (Photos, Music, Final Cut), listed whole.
    fn libraries(&mut self) {
        let mut found = vec![];
        for item in self.result.items.values() {
            if !item.dir {
                continue;
            }
            let ext = fsx::extension(&item.name);
            if let Some((_, module, kind)) = LIBRARIES.iter().find(|(e, _, _)| *e == ext) {
                found.push((item.path.clone(), *module, *kind, item.size));
            }
        }
        found.sort();
        for (path, module, kind, size) in found {
            if self.is_claimed(&path) || self.is_hidden_inside(&path) {
                continue;
            }
            let name = fsx::name(&path);
            let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&name).to_string();
            self.add(&path, module, format!("{stem} ({kind})"), size, true, format!("A whole {kind}. Remove things inside it from its app instead."), Safety::Review, true, None);
        }
    }

    /// Single big files by what they are, wherever they are.
    fn files(&mut self) {
        let files: Vec<(String, u64)> = self.result.large_files.iter().map(|f| (f.path.clone(), f.size)).collect();
        for (path, size) in files {
            if self.is_claimed(&path) || self.is_hidden_inside(&path) {
                continue;
            }
            let ext = fsx::extension(&path);
            let module = if VIDEOS.contains(&ext.as_str()) {
                "videos"
            } else if AUDIO.contains(&ext.as_str()) {
                "audio"
            } else if IMAGES.contains(&ext.as_str()) {
                "images"
            } else if DOCUMENTS.contains(&ext.as_str()) {
                "documents"
            } else if ARCHIVES.contains(&ext.as_str()) {
                "archives"
            } else {
                continue;
            };
            let (note, careful, tag) = self.file_note(&path, module);
            self.add(&path, module, fsx::name(&path), size, false, note, Safety::Review, careful, tag);
        }
    }

    fn file_note(&self, path: &str, module: &str) -> (String, bool, Option<String>) {
        if self.icloud.iter().any(|c| fsx::within(path, c)) {
            return ("Synced: deleting it removes it from every device.".into(), true, Some("Cloud".into()));
        }
        let downloads = fsx::within(path, &fsx::join(&self.home, "Downloads"));
        let note = match module {
            "archives" if downloads => "Not needed once the app is installed or the archive is unpacked.",
            _ => "",
        };
        (note.into(), false, None)
    }

    /// What each app keeps in the Library: its support files, container and shared group folder.
    fn app_data(&mut self) {
        if !cfg!(target_os = "macos") {
            return;
        }
        // iPhone and iPad backups, one by one.
        let backups = fsx::join(&self.library, "Application Support/MobileSync/Backup");
        for name in fsx::list_names(&backups) {
            let path = fsx::join(&backups, &name);
            if self.is_claimed(&path) {
                continue;
            }
            if let Some(item) = self.item(&path) {
                let size = item.size;
                let note = format!("A backup of an iPhone or iPad, made {}. Manage backups in Finder when the device is connected.", self.age(&path));
                self.add(&path, "appData", "iPhone or iPad backup".into(), size, true, note, Safety::Review, true, None);
            }
        }
        for area in ["Application Support", "Containers", "Group Containers"] {
            let dir = fsx::join(&self.library, area);
            for name in fsx::list_names(&dir) {
                let path = fsx::join(&dir, &name);
                if self.is_claimed(&path) {
                    continue;
                }
                let Some(item) = self.item(&path) else { continue };
                let size = item.size;
                let shown = self.claimed_inside(&path);
                if size.saturating_sub(shown) < MINIMUM {
                    continue;
                }
                let place = self.label(&path);
                let mut note = "The app's own data: settings, downloads, databases. Clear it from inside the app, or delete it to reset the app.".to_string();
                if shown > 0 {
                    note += &format!(" Includes {} listed in other groups.", human(shown));
                }
                let installed = owner(&path, &self.library, self.apps).is_some_and(|o| o.app.is_some());
                let tag = (!installed && is_identifier(&name) && !name.to_lowercase().starts_with("com.apple.")).then(|| "No matching app".to_string());
                self.add(&path, "appData", format!("{place} data"), size, true, note, Safety::Review, true, tag);
            }
        }
    }

    /// Every other single file over the size limit, except programs and their libraries.
    fn leftover_files(&mut self) {
        let files: Vec<(String, u64)> = self.result.large_files.iter().map(|f| (f.path.clone(), f.size)).collect();
        for (path, size) in files {
            if self.is_claimed(&path) || self.is_hidden_inside(&path) || PROGRAMS.contains(&fsx::extension(&path).as_str()) {
                continue;
            }
            let (note, careful, tag) = self.file_note(&path, "other");
            self.add(&path, "other", fsx::name(&path), size, false, note, Safety::Review, careful, tag);
        }
    }
}

fn human(n: u64) -> String {
    let units = ["bytes", "KB", "MB", "GB", "TB"];
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < units.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 { format!("{n} bytes") } else { format!("{value:.1} {}", units[unit]) }
}

// MARK: Last opened

/// When each file was last opened, in seconds since 1970 (0 when unknown): Spotlight's "last
/// opened" date on macOS, the access time elsewhere.
pub fn last_opened(paths: &[String]) -> Vec<i64> {
    #[cfg(target_os = "macos")]
    {
        let mut out = Vec::with_capacity(paths.len());
        for chunk in paths.chunks(100) {
            let answer = std::process::Command::new("/usr/bin/mdls").args(["-raw", "-name", "kMDItemLastUsedDate", "-nullMarker", "-"]).args(chunk).output();
            let text = answer.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
            let mut dates: Vec<i64> = text.split('\0').map(parse_date).collect();
            dates.resize(chunk.len(), 0);
            out.extend(dates);
        }
        out
    }
    #[cfg(not(target_os = "macos"))]
    {
        paths
            .iter()
            .map(|p| {
                fsx::info(p).and_then(|m| m.accessed().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
            })
            .collect()
    }
}

/// "2026-12-08 06:11:30 +0000" → seconds since 1970; 0 for anything else.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_date(text: &str) -> i64 {
    let text = text.trim();
    let num = |range: std::ops::Range<usize>| text.get(range).and_then(|s| s.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d), Some(hh), Some(mm), Some(ss)) = (num(0..4), num(5..7), num(8..10), num(11..13), num(14..16), num(17..19)) else { return 0 };
    let offset = text.get(20..25).and_then(|o| {
        let sign = if o.starts_with('-') { -1 } else { 1 };
        Some(sign * (o.get(1..3)?.parse::<i64>().ok()? * 3600 + o.get(3..5)?.parse::<i64>().ok()? * 60))
    });
    // Days from 1970-01-01 to the civil date (Howard Hinnant's algorithm).
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    days * DAY + hh * 3600 + mm * 60 + ss - offset.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spotlight_dates() {
        assert_eq!(parse_date("1970-01-01 00:00:00 +0000"), 0);
        assert_eq!(parse_date("2026-12-08 06:11:30 +0000"), 1_796_710_290);
        assert_eq!(parse_date("2026-12-08 08:11:30 +0200"), 1_796_710_290);
        assert_eq!(parse_date("-"), 0);
    }

    #[test]
    fn finds_the_app_a_folder_belongs_to() {
        let apps = Apps::with(&[("net.whatsapp.WhatsApp", "WhatsApp"), ("com.tinyspeck.slackmacgap", "Slack"), ("dev.kdrag0n.MacVirt", "OrbStack")]);
        // The scanner hands over paths with this system's separator.
        let native = |p: &str| p.replace('/', &SEP.to_string());
        let lib = &native("/Users/x/Library");
        let name = |p: &str| owner(&native(p), lib, &apps).and_then(|o| o.app.map(|a| a.name.clone()));
        assert_eq!(name("/Users/x/Library/Group Containers/group.net.whatsapp.WhatsApp.shared/Message/Media/a.mp4").as_deref(), Some("WhatsApp"));
        assert_eq!(name("/Users/x/Library/Group Containers/HUAQ24HBR6.dev.orbstack/data/data.img.raw").as_deref(), Some("OrbStack"));
        assert_eq!(name("/Users/x/Library/Caches/com.tinyspeck.slackmacgap.ShipIt").as_deref(), Some("Slack"));
        assert_eq!(name("/Users/x/Library/Application Support/Slack").as_deref(), Some("Slack"));
        assert_eq!(name("/Users/x/Library/Containers/com.gone.app/Data").as_deref(), None);
        assert!(owner(&native("/Users/x/Documents/a.mp4"), lib, &apps).is_none());
    }

    #[test]
    fn identifiers() {
        assert!(is_identifier("com.vendor.app"));
        assert!(!is_identifier("Slack"));
        assert!(!is_identifier("com.vendor"));
        assert!(!is_identifier("My App.v2.backup"));
    }
}

/// Sorts this machine's real disk and prints each module: `cargo test --lib real_disk -- --ignored --nocapture`.
#[cfg(test)]
mod real {
    #[test]
    #[ignore]
    fn real_disk() {
        use std::sync::atomic::AtomicBool;
        let cancel = AtomicBool::new(false);
        let mut progress = |_: u64, _: &str| {};
        let result = super::super::scan::Scanner::new(&cancel, &mut progress).run(&super::super::scan::roots()).unwrap();
        let worktrees = super::super::worktrees::find(&result);
        let roots: Vec<String> = result.root.children.iter().map(|n| n.path.clone()).collect();
        let items = super::sort(&result, &worktrees, &roots, &super::Apps::installed());
        let mut modules: Vec<&str> = items.iter().map(|i| i.module).collect();
        modules.sort();
        modules.dedup();
        println!("worktrees: {} ({} GB)", worktrees.len(), worktrees.iter().map(|w| w.size).sum::<u64>() / 1_000_000_000);
        for m in modules {
            let list: Vec<_> = items.iter().filter(|i| i.module == m).collect();
            println!("\n== {m}: {} items, {:.1} GB", list.len(), list.iter().map(|i| i.size).sum::<u64>() as f64 / 1e9);
            for i in list.iter().take(8) {
                println!("  {:>8.2} GB  {}  [{}]{}{}  {}", i.size as f64 / 1e9, i.title, i.place, if i.careful { " careful" } else { "" }, i.tag.as_deref().map(|t| format!(" <{t}>")).unwrap_or_default(), i.note);
            }
        }
    }
}
