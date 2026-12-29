//! The native messaging manifests: how a browser finds a broker.
//!
//! Each browser looks for a JSON file named after the host in a directory of
//! its own — or, on Windows, for a registry value naming such a file. The app
//! registers under two names. Its own, for the Rowel extension, is written
//! whenever the host is on. KeePassXC's is written too while the compatibility
//! setting is, so the stock KeePassXC-Browser extension, which asks for that
//! name and nothing else, connects to Rowel unchanged. The other side of that:
//! a KeePassXC install on the same machine has a manifest at the very same
//! place, and it is left alone — Rowel neither overwrites another host's
//! registration nor removes it, and reports the clash instead.
//!
//! `rowel serve --install-host` registers the Rowel extension's name too, on a
//! box without the app ([`SERVE`]), under a description of its own: the app's
//! manifest and the broker's are each other's "another host", so neither
//! replaces nor removes the other's, whichever was written first. The relay a
//! manifest names is [`crate::relay`], whichever binary runs it.

use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// A name a browser finds this host by, and the extensions it lets in.
pub struct NativeHost {
    pub name: &'static str,
    // What tells a manifest of ours from KeePassXC's own, whatever path either
    // names: the description is the one field the browser never reads.
    description: &'static str,
    chromium_origins: &'static [&'static str],
    // Firefox reads extension ids under a key of its own.
    firefox_extensions: &'static [&'static str],
}

/// The Rowel extension's host name, and the extensions it lets in: the id the
/// key pinned in the extension's manifest derives (unpacked builds), then the
/// Chrome Web Store's. Edge Add-ons assigns one of its own on listing; that
/// goes here too.
const ROWEL_NAME: &str = "app.rowel.browser";
const ROWEL_ORIGINS: &[&str] = &[
    "chrome-extension://dimghkhcdfaokfingegmgbnpnpcoeofj/",
    "chrome-extension://aajfpjaphnegnekpggjnocmgbhkabeke/",
];
const ROWEL_FIREFOX: &[&str] = &["browser@rowel.app"];

/// The app's registration of Rowel's own name, for the Rowel extension.
pub const ROWEL: NativeHost = NativeHost {
    name: ROWEL_NAME,
    description: "Rowel — fills logins through the Rowel extension",
    chromium_origins: ROWEL_ORIGINS,
    firefox_extensions: ROWEL_FIREFOX,
};

/// `rowel serve`'s registration of the same name, for the same extension, on
/// a box the app may not be on.
pub const SERVE: NativeHost = NativeHost {
    name: ROWEL_NAME,
    description: "Rowel serve — fills logins through the Rowel extension from a headless broker",
    chromium_origins: ROWEL_ORIGINS,
    firefox_extensions: ROWEL_FIREFOX,
};

/// KeePassXC's name, for the stock KeePassXC-Browser extension.
pub const KEEPASSXC: NativeHost = NativeHost {
    name: "org.keepassxc.keepassxc_browser",
    // Unchanged from when this was Rowel's only manifest, so one written then
    // is still recognised as ours, and replaced or removed.
    description: "Rowel — fills logins through the KeePassXC-Browser extension",
    // The Chrome Web Store id and the Edge Add-ons one, which every Chromium
    // accepts.
    chromium_origins: &[
        "chrome-extension://oboonakemofpalcgghocfoadofidjkkk/",
        "chrome-extension://pdffhmdngciaglkoonimfcmckehcpafo/",
    ],
    firefox_extensions: &["keepassxc-browser@keepassxc.org"],
};

/// The names the app registers under.
pub const HOSTS: &[NativeHost] = &[ROWEL, KEEPASSXC];

/// Whether `arg` is the id of a Firefox extension any manifest here lets in,
/// which is what Firefox passes the host it launches.
pub fn is_firefox_extension(arg: &str) -> bool {
    [ROWEL, KEEPASSXC, SERVE]
        .iter()
        .any(|host| host.firefox_extensions.contains(&arg))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Family {
    #[default]
    Chromium,
    Firefox,
}

/// A user-configured browser profile or native messaging hosts directory.
///
/// `path` may be either a browser's user-data/profile directory (for example
/// `~/.local/share/ardia-uspro/Chromium` or `~/.config/google-chrome-main`) or
/// a direct `NativeMessagingHosts` / `native-messaging-hosts` directory.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomBrowser {
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default)]
    pub family: Family,
}

#[derive(Debug)]
pub struct Browser {
    pub id: &'static str,
    pub label: &'static str,
    pub family: Family,
    // Where the browser keeps its profile, under the platform's app-support
    // directory; the manifest goes in `NativeMessagingHosts` beneath it. On
    // Windows the same name is the browser's key under `HKCU\Software`.
    #[cfg_attr(all(windows, not(test)), allow(dead_code))]
    mac: &'static str,
    #[cfg_attr(all(windows, not(test)), allow(dead_code))]
    linux: &'static str,
    #[cfg_attr(not(windows), allow(dead_code))]
    windows: &'static str,
}

pub const BROWSERS: &[Browser] = &[
    Browser {
        id: "chrome",
        label: "Google Chrome",
        family: Family::Chromium,
        mac: "Google/Chrome",
        linux: "google-chrome",
        windows: "Google\\Chrome",
    },
    Browser {
        id: "chromium",
        label: "Chromium",
        family: Family::Chromium,
        mac: "Chromium",
        linux: "chromium",
        windows: "Chromium",
    },
    Browser {
        id: "edge",
        label: "Microsoft Edge",
        family: Family::Chromium,
        mac: "Microsoft Edge",
        linux: "microsoft-edge",
        windows: "Microsoft\\Edge",
    },
    Browser {
        id: "brave",
        label: "Brave",
        family: Family::Chromium,
        mac: "BraveSoftware/Brave-Browser",
        linux: "BraveSoftware/Brave-Browser",
        windows: "BraveSoftware\\Brave-Browser",
    },
    Browser {
        id: "vivaldi",
        label: "Vivaldi",
        family: Family::Chromium,
        mac: "Vivaldi",
        linux: "vivaldi",
        windows: "Vivaldi",
    },
    // Firefox reads manifests from Mozilla's directory, not its own profile
    // directory, which is what `detected` looks for instead.
    Browser {
        id: "firefox",
        label: "Firefox",
        family: Family::Firefox,
        mac: "Mozilla",
        linux: ".mozilla",
        windows: "Mozilla",
    },
];

/// One browser as Settings shows it: whether it seems to be on this machine,
/// whether Rowel's own manifest is in place, and — with compatibility on —
/// whether KeePassXC itself holds its name there instead.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub id: &'static str,
    pub label: &'static str,
    pub detected: bool,
    pub installed: bool,
    pub conflict: bool,
}

/// One user-configured browser path as Settings shows it.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomStatus {
    pub path: String,
    pub hosts_dir: String,
    pub label: String,
    pub family: Family,
    pub detected: bool,
    pub installed: bool,
    pub conflict: bool,
    /// Another host (such as `rowel serve`) holds Rowel's own host name here.
    pub host_conflict: bool,
}

/// The manifest registering `host` for one family, naming `exe` as the
/// executable.
pub fn manifest(host: &NativeHost, family: Family, exe: &Path) -> String {
    let mut manifest = json!({
        "name": host.name,
        "description": host.description,
        "path": exe,
        "type": "stdio",
    });
    match family {
        Family::Chromium => manifest["allowed_origins"] = json!(host.chromium_origins),
        Family::Firefox => manifest["allowed_extensions"] = json!(host.firefox_extensions),
    }
    serde_json::to_string_pretty(&manifest).unwrap_or_default()
}

/// What a manifest found in place is to this host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// Written by this host, for the executable at `exe`.
    Current,
    /// Written by this host, but for another path — an earlier install.
    Stale,
    /// Another host's: KeePassXC's, or one that does not parse.
    Foreign,
}

/// Read `text`, found under `host`'s name, as a manifest and say whose it is.
pub fn classify(host: &NativeHost, text: &str, exe: &Path) -> Found {
    let Ok(Value::Object(manifest)) = serde_json::from_str::<Value>(text) else {
        return Found::Foreign;
    };
    let ours = manifest.get("description").and_then(Value::as_str) == Some(host.description);
    if !ours {
        return Found::Foreign;
    }
    let path = manifest.get("path").and_then(Value::as_str);
    if path == Some(exe.to_string_lossy().as_ref()) {
        Found::Current
    } else {
        Found::Stale
    }
}

/// The executable a browser should launch: this one — or, inside an AppImage,
/// the image itself, since the binary it mounts is gone once it exits.
pub fn host_path() -> Option<PathBuf> {
    if let Some(image) = std::env::var_os("APPIMAGE") {
        return Some(PathBuf::from(image));
    }
    std::env::current_exe().ok()
}

/// Where manifests are kept: this machine's places (`System`), or a
/// directory under test.
pub trait Places {
    fn detected(&self, browser: &Browser) -> bool;
    /// The manifest in place under `host`'s name for `browser`, whoever
    /// wrote it.
    fn existing(&self, host: &NativeHost, browser: &Browser) -> Option<String>;
    fn install(&self, host: &NativeHost, browser: &Browser, manifest: &str) -> io::Result<()>;
    fn remove(&self, host: &NativeHost, browser: &Browser) -> io::Result<()>;
}

/// This machine's places. The path is the app's data directory, where Windows
/// keeps the files its registry points at.
pub struct System<'a>(pub &'a Path);

impl Places for System<'_> {
    fn detected(&self, browser: &Browser) -> bool {
        platform::detected(browser)
    }

    fn existing(&self, host: &NativeHost, browser: &Browser) -> Option<String> {
        platform::existing(self.0, host, browser)
    }

    fn install(&self, host: &NativeHost, browser: &Browser, manifest: &str) -> io::Result<()> {
        platform::install(self.0, host, browser, manifest)
    }

    fn remove(&self, host: &NativeHost, browser: &Browser) -> io::Result<()> {
        platform::remove(self.0, host, browser)
    }
}

/// What the manifest in place under `host`'s name for `browser` is to `host`
/// with its executable at `exe`, if there is one.
pub fn found(
    places: &impl Places,
    host: &NativeHost,
    browser: &Browser,
    exe: Option<&Path>,
) -> Option<Found> {
    let exe = exe?;
    places
        .existing(host, browser)
        .map(|text| classify(host, &text, exe))
}

/// What registering or unregistering did at one place: what a command line
/// prints, and what the app logs when it failed.
#[derive(Debug)]
pub struct Outcome {
    pub browser: &'static Browser,
    pub host: &'static str,
    pub change: Change,
}

#[derive(Debug)]
pub enum Change {
    Written,
    Removed,
    /// Another host holds the place, and keeps it.
    LeftAlone,
    Failed(io::Error),
}

/// The app's registration: Rowel's manifest for every browser that seems to
/// be here, and KeePassXC's name as well while `compat` is on — or, while it
/// is off, take back one of ours under that name. A place another host holds
/// is left alone.
pub fn install(root: &Path, compat: bool) {
    let hosts = [(&ROWEL, true), (&KEEPASSXC, compat)];
    log_failures(&install_in(&System(root), host_path().as_deref(), &hosts));
}

/// Register each of `hosts` that is wanted, for every browser that seems to
/// be here, naming `exe`, and take back one of ours that is not wanted. A
/// place another host holds is left alone, and said to be when it was wanted.
pub fn install_in(
    places: &impl Places,
    exe: Option<&Path>,
    hosts: &[(&'static NativeHost, bool)],
) -> Vec<Outcome> {
    let Some(exe) = exe else {
        return Vec::new();
    };
    let mut outcomes = Vec::new();
    for browser in BROWSERS {
        let detected = places.detected(browser);
        for &(host, wanted) in hosts {
            let (change, result) = match found(places, host, browser, Some(exe)) {
                Some(Found::Foreign) if wanted && detected => (Change::LeftAlone, Ok(())),
                Some(Found::Foreign) => continue,
                _ if wanted && detected => (
                    Change::Written,
                    places.install(host, browser, &manifest(host, browser.family, exe)),
                ),
                Some(_) if !wanted => (Change::Removed, places.remove(host, browser)),
                _ => continue,
            };
            outcomes.push(Outcome {
                browser,
                host: host.name,
                change: result.map_or_else(Change::Failed, |()| change),
            });
        }
    }
    outcomes
}

/// The app's unregistering: every manifest of the app's, under either name,
/// whether or not its browser is still here. Another host's stays.
pub fn remove(root: &Path) {
    let hosts = [&ROWEL, &KEEPASSXC];
    log_failures(&remove_in(&System(root), host_path().as_deref(), &hosts));
}

/// Take back every manifest of `hosts`' from every browser, whether or not it
/// is still here. Another host's stays.
pub fn remove_in(
    places: &impl Places,
    exe: Option<&Path>,
    hosts: &[&'static NativeHost],
) -> Vec<Outcome> {
    let mut outcomes = Vec::new();
    for browser in BROWSERS {
        for &host in hosts {
            let change = match found(places, host, browser, exe) {
                Some(Found::Foreign) => continue,
                None => match places.remove(host, browser) {
                    Ok(()) => continue,
                    Err(e) => Change::Failed(e),
                },
                Some(_) => places
                    .remove(host, browser)
                    .map_or_else(Change::Failed, |()| Change::Removed),
            };
            outcomes.push(Outcome {
                browser,
                host: host.name,
                change,
            });
        }
    }
    outcomes
}

fn log_failures(outcomes: &[Outcome]) {
    for outcome in outcomes {
        if let Change::Failed(e) = &outcome.change {
            log::warn!(
                "browser host: could not update {} for {}: {e}",
                outcome.host,
                outcome.browser.label
            );
        }
    }
}

pub fn status(root: &Path, compat: bool) -> Vec<Status> {
    status_in(&System(root), host_path().as_deref(), compat)
}

pub fn status_in(places: &impl Places, exe: Option<&Path>, compat: bool) -> Vec<Status> {
    BROWSERS
        .iter()
        .map(|browser| Status {
            id: browser.id,
            label: browser.label,
            detected: places.detected(browser),
            installed: found(places, &ROWEL, browser, exe) == Some(Found::Current),
            // KeePassXC holding its own name only matters while Rowel would
            // register under it too.
            conflict: compat && found(places, &KEEPASSXC, browser, exe) == Some(Found::Foreign),
        })
        .collect()
}

/// What registering or unregistering did at one custom path.
#[derive(Debug)]
pub struct CustomOutcome {
    pub path: String,
    pub label: String,
    pub host: &'static str,
    pub change: Change,
}

/// Normalize a user-supplied custom browser path: trim whitespace, expand a
/// leading `~` against `home`, require an absolute path, and strip redundant
/// separators or `.` segments.
pub fn normalize_custom_path(raw: &str, home: Option<&Path>) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a folder path.".into());
    }
    let expanded = if trimmed == "~" {
        home.ok_or_else(|| "Could not resolve home directory for ~.".to_string())?
            .to_path_buf()
    } else if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        home.ok_or_else(|| "Could not resolve home directory for ~.".to_string())?
            .join(rest)
    } else {
        PathBuf::from(trimmed)
    };
    if !expanded.is_absolute() {
        return Err("Enter an absolute folder path (or start with ~/).".into());
    }
    let mut normalized = PathBuf::new();
    for component in expanded.components() {
        if component != Component::CurDir {
            normalized.push(component);
        }
    }
    Ok(normalized)
}

/// Whether `path` already names a `NativeMessagingHosts` /
/// `native-messaging-hosts` directory directly rather than a parent profile
/// directory.
pub fn is_hosts_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name.eq_ignore_ascii_case("NativeMessagingHosts")
                || name.eq_ignore_ascii_case("native-messaging-hosts")
        })
}

fn hosts_subdir(mac: bool, family: Family) -> &'static str {
    match family {
        Family::Chromium => "NativeMessagingHosts",
        Family::Firefox if mac => "NativeMessagingHosts",
        Family::Firefox => "native-messaging-hosts",
    }
}

/// Resolve the directory where native messaging manifests live for a custom
/// browser `path` and `family` on macOS (`mac`) or Linux/other platforms.
pub fn resolve_hosts_dir_for(mac: bool, path: &Path, family: Family) -> PathBuf {
    if is_hosts_dir(path) {
        path.to_path_buf()
    } else {
        path.join(hosts_subdir(mac, family))
    }
}

/// Resolve the directory where native messaging manifests live on this
/// platform.
pub fn resolve_hosts_dir(path: &Path, family: Family) -> PathBuf {
    resolve_hosts_dir_for(cfg!(target_os = "macos"), path, family)
}

/// Whether a custom browser path seems to be present on disk: for a direct
/// `NativeMessagingHosts` path, either the folder itself or its immediate
/// profile parent exists; for a profile/user-data directory, the folder itself
/// exists.
pub fn custom_detected(path: &Path) -> bool {
    if is_hosts_dir(path) {
        path.is_dir() || path.parent().is_some_and(Path::is_dir)
    } else {
        path.is_dir()
    }
}

/// Derive a human-friendly label from a custom browser path when the user did
/// not provide one. Generic leaf directories (such as `Chromium` under
/// `ardia-uspro/Chromium`) include their non-generic parent so sibling
/// profiles stay distinguishable.
pub fn default_custom_label(path: &Path) -> String {
    const GENERIC_LEAVES: &[&str] = &[
        "chromium", "chrome", "default", "firefox", "mozilla", "browser", "profile",
    ];
    const GENERIC_PARENTS: &[&str] = &[
        ".config",
        ".local",
        "share",
        "application support",
        "home",
        "users",
        "appdata",
        "roaming",
        "local",
        "var",
        "opt",
        "etc",
    ];

    let base = if is_hosts_dir(path) {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    let Some(leaf) = base.file_name().and_then(|name| name.to_str()) else {
        return path.display().to_string();
    };
    let leaf_generic = GENERIC_LEAVES
        .iter()
        .any(|generic| leaf.eq_ignore_ascii_case(generic));
    if leaf_generic {
        if let Some(parent) = base
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|name| name.to_str())
        {
            let parent_generic = GENERIC_PARENTS
                .iter()
                .any(|generic| parent.eq_ignore_ascii_case(generic));
            if !parent_generic {
                return format!("{parent} · {leaf}");
            }
        }
    }
    leaf.to_string()
}

/// The label Settings shows for a custom browser entry: the user's own when
/// non-blank, otherwise derived from its path.
pub fn display_label(custom: &CustomBrowser) -> String {
    let trimmed = custom.label.trim();
    if !trimmed.is_empty() {
        trimmed.to_string()
    } else {
        default_custom_label(Path::new(&custom.path))
    }
}

fn resolve_custom_entry(custom: &CustomBrowser, home: Option<&Path>) -> Option<(PathBuf, PathBuf)> {
    let normalized = normalize_custom_path(&custom.path, home).ok()?;
    let hosts_dir = resolve_hosts_dir(&normalized, custom.family);
    Some((normalized, hosts_dir))
}

fn custom_manifest_file(hosts_dir: &Path, host: &NativeHost) -> PathBuf {
    hosts_dir.join(format!("{}.json", host.name))
}

fn write_manifest_file(path: &Path, manifest: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Never write through an existing symlink (for example a temporary link to
    // another browser's manifest): replace it with a regular file owned here.
    if path
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_symlink())
    {
        remove_file(path)?;
    }
    std::fs::write(path, manifest)
}

/// Register the app's manifests at every configured custom browser path.
pub fn install_custom(customs: &[CustomBrowser], compat: bool) {
    let hosts = [(&ROWEL, true), (&KEEPASSXC, compat)];
    let home = dirs::home_dir();
    log_custom_failures(&install_custom_in(
        customs,
        home.as_deref(),
        host_path().as_deref(),
        &hosts,
    ));
}

/// Register each of `hosts` that is wanted at every custom browser path whose
/// directory exists, naming `exe`, and take back one of ours that is not
/// wanted. A place another host holds is left alone.
pub fn install_custom_in(
    customs: &[CustomBrowser],
    home: Option<&Path>,
    exe: Option<&Path>,
    hosts: &[(&'static NativeHost, bool)],
) -> Vec<CustomOutcome> {
    let Some(exe) = exe else {
        return Vec::new();
    };
    let mut outcomes = Vec::new();
    for custom in customs {
        let Some((path, hosts_dir)) = resolve_custom_entry(custom, home) else {
            continue;
        };
        let detected = custom_detected(&path);
        let label = display_label(custom);
        for &(host, wanted) in hosts {
            let file = custom_manifest_file(&hosts_dir, host);
            let existing = std::fs::read_to_string(&file)
                .ok()
                .map(|text| classify(host, &text, exe));
            let (change, result) = match existing {
                Some(Found::Foreign) if wanted && detected => (Change::LeftAlone, Ok(())),
                Some(Found::Foreign) => continue,
                _ if wanted && detected => (
                    Change::Written,
                    write_manifest_file(&file, &manifest(host, custom.family, exe)),
                ),
                Some(_) if !wanted => (Change::Removed, remove_file(&file)),
                _ => continue,
            };
            outcomes.push(CustomOutcome {
                path: custom.path.clone(),
                label: label.clone(),
                host: host.name,
                change: result.map_or_else(Change::Failed, |()| change),
            });
        }
    }
    outcomes
}

/// Take back the app's manifests from every custom browser path in `customs`.
/// Another host's manifest stays.
pub fn remove_custom(customs: &[CustomBrowser]) {
    let hosts = [&ROWEL, &KEEPASSXC];
    let home = dirs::home_dir();
    log_custom_failures(&remove_custom_in(
        customs,
        home.as_deref(),
        host_path().as_deref(),
        &hosts,
    ));
}

/// Take back every manifest of `hosts`' from every custom browser path in
/// `customs`, whether or not its directory is still there. Another host's
/// stays.
pub fn remove_custom_in(
    customs: &[CustomBrowser],
    home: Option<&Path>,
    exe: Option<&Path>,
    hosts: &[&'static NativeHost],
) -> Vec<CustomOutcome> {
    let Some(exe) = exe else {
        return Vec::new();
    };
    let mut outcomes = Vec::new();
    for custom in customs {
        let Some((_path, hosts_dir)) = resolve_custom_entry(custom, home) else {
            continue;
        };
        let label = display_label(custom);
        for &host in hosts {
            let file = custom_manifest_file(&hosts_dir, host);
            let existing = std::fs::read_to_string(&file)
                .ok()
                .map(|text| classify(host, &text, exe));
            let change = match existing {
                Some(Found::Foreign) | None => continue,
                Some(_) => remove_file(&file).map_or_else(Change::Failed, |()| Change::Removed),
            };
            outcomes.push(CustomOutcome {
                path: custom.path.clone(),
                label: label.clone(),
                host: host.name,
                change,
            });
        }
    }
    outcomes
}

fn log_custom_failures(outcomes: &[CustomOutcome]) {
    for outcome in outcomes {
        if let Change::Failed(e) = &outcome.change {
            log::warn!(
                "browser host: could not update {} for custom browser {} ({}): {e}",
                outcome.host,
                outcome.label,
                outcome.path
            );
        }
    }
}

pub fn custom_status(customs: &[CustomBrowser], compat: bool) -> Vec<CustomStatus> {
    let home = dirs::home_dir();
    custom_status_in(customs, home.as_deref(), host_path().as_deref(), compat)
}

pub fn custom_status_in(
    customs: &[CustomBrowser],
    home: Option<&Path>,
    exe: Option<&Path>,
    compat: bool,
) -> Vec<CustomStatus> {
    customs
        .iter()
        .map(|custom| {
            let label = display_label(custom);
            let Some((path, hosts_dir)) = resolve_custom_entry(custom, home) else {
                return CustomStatus {
                    path: custom.path.clone(),
                    hosts_dir: custom.path.clone(),
                    label,
                    family: custom.family,
                    detected: false,
                    installed: false,
                    conflict: false,
                    host_conflict: false,
                };
            };
            let detected = custom_detected(&path);
            let rowel_found = exe.and_then(|exe| {
                std::fs::read_to_string(custom_manifest_file(&hosts_dir, &ROWEL))
                    .ok()
                    .map(|text| classify(&ROWEL, &text, exe))
            });
            let keepassxc_found = exe.and_then(|exe| {
                std::fs::read_to_string(custom_manifest_file(&hosts_dir, &KEEPASSXC))
                    .ok()
                    .map(|text| classify(&KEEPASSXC, &text, exe))
            });
            CustomStatus {
                path: custom.path.clone(),
                hosts_dir: hosts_dir.to_string_lossy().into_owned(),
                label,
                family: custom.family,
                detected,
                installed: rowel_found == Some(Found::Current),
                conflict: compat && keepassxc_found == Some(Found::Foreign),
                host_conflict: rowel_found == Some(Found::Foreign),
            }
        })
        .collect()
}

fn remove_file(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

// Whether a registry value names `path`. Windows paths ignore case and take
// either slash, and a value written by another tool may differ in both, or end
// in a separator; reading such a value as another file would delete a
// manifest KeePassXC-Browser still launches through.
#[cfg(any(windows, test))]
fn names(value: &str, path: &Path) -> bool {
    let normal = |s: &str| {
        s.trim_end_matches(['\\', '/'])
            .replace('/', "\\")
            .to_lowercase()
    };
    normal(value) == normal(&path.to_string_lossy())
}

/// Delete Windows' one manifest per browser from before Rowel had a name of
/// its own, unless `named` — the value of KeePassXC's registry key — still
/// points at it.
#[cfg(any(windows, test))]
pub fn remove_unless_named(legacy: &Path, named: Option<&str>) -> io::Result<()> {
    if named.is_some_and(|value| names(value, legacy)) {
        return Ok(());
    }
    remove_file(legacy)
}

/// Where `browser` reads `host`'s manifest on macOS (`mac`) or Linux, under
/// the user's `home` and config directory (`$XDG_CONFIG_HOME`): Chrome and
/// its kin under their own profile directory, Firefox under Mozilla's.
#[cfg(any(not(windows), test))]
pub fn unix_manifest_path(
    mac: bool,
    home: &Path,
    config: &Path,
    host: &NativeHost,
    browser: &Browser,
) -> PathBuf {
    let dir = if mac {
        home.join("Library/Application Support")
            .join(browser.mac)
            .join("NativeMessagingHosts")
    } else {
        match browser.family {
            Family::Firefox => home.join(browser.linux).join("native-messaging-hosts"),
            Family::Chromium => config.join(browser.linux).join("NativeMessagingHosts"),
        }
    };
    dir.join(format!("{}.json", host.name))
}

#[cfg(not(windows))]
mod platform {
    use super::{remove_file, Browser, Family, NativeHost};
    use std::fs;
    use std::path::{Path, PathBuf};

    // The browser's own directory: its profile lives there, so its being
    // there is the sign the browser has run on this machine.
    fn profile_dir(browser: &Browser) -> Option<PathBuf> {
        let home = dirs::home_dir()?;
        if cfg!(target_os = "macos") {
            let support = home.join("Library/Application Support");
            Some(match browser.family {
                Family::Firefox => support.join("Firefox"),
                Family::Chromium => support.join(browser.mac),
            })
        } else {
            Some(match browser.family {
                Family::Firefox => home.join(browser.linux),
                Family::Chromium => dirs::config_dir()?.join(browser.linux),
            })
        }
    }

    fn manifest_path(host: &NativeHost, browser: &Browser) -> Option<PathBuf> {
        let home = dirs::home_dir()?;
        let config = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
        Some(super::unix_manifest_path(
            cfg!(target_os = "macos"),
            &home,
            &config,
            host,
            browser,
        ))
    }

    pub fn detected(browser: &Browser) -> bool {
        profile_dir(browser).is_some_and(|dir| dir.is_dir())
    }

    pub fn existing(_root: &Path, host: &NativeHost, browser: &Browser) -> Option<String> {
        fs::read_to_string(manifest_path(host, browser)?).ok()
    }

    pub fn install(
        _root: &Path,
        host: &NativeHost,
        browser: &Browser,
        manifest: &str,
    ) -> std::io::Result<()> {
        let Some(path) = manifest_path(host, browser) else {
            return Ok(());
        };
        super::write_manifest_file(&path, manifest)
    }

    pub fn remove(_root: &Path, host: &NativeHost, browser: &Browser) -> std::io::Result<()> {
        let Some(path) = manifest_path(host, browser) else {
            return Ok(());
        };
        remove_file(&path)
    }
}

// On Windows a browser reads `HKCU\Software\<Browser>\NativeMessagingHosts\
// <host>`, whose default value is the path of the manifest file. Ours live in
// the app's own data directory; another host's value names its own file,
// which is what `existing` reads.
#[cfg(windows)]
mod platform {
    use super::{remove_file, Browser, NativeHost, KEEPASSXC};
    use std::fs;
    use std::path::{Path, PathBuf};
    use windows_registry::CURRENT_USER;

    fn key(host: &NativeHost, browser: &Browser) -> String {
        format!(
            "Software\\{}\\NativeMessagingHosts\\{}",
            browser.windows, host.name
        )
    }

    fn manifest_path(root: &Path, host: &NativeHost, browser: &Browser) -> PathBuf {
        root.join("browser")
            .join(browser.id)
            .join(format!("{}.json", host.name))
    }

    // The one manifest per browser from before Rowel had a name of its own,
    // registered under KeePassXC's. It goes once that key no longer points at
    // it: rewritten, removed, or taken by KeePassXC since.
    fn remove_legacy(root: &Path, browser: &Browser) -> std::io::Result<()> {
        let legacy = root.join("browser").join(format!("{}.json", browser.id));
        let named = CURRENT_USER
            .open(key(&KEEPASSXC, browser))
            .and_then(|key| key.get_string(""))
            .ok();
        super::remove_unless_named(&legacy, named.as_deref())
    }

    pub fn detected(browser: &Browser) -> bool {
        CURRENT_USER
            .open(format!("Software\\{}", browser.windows))
            .is_ok()
    }

    pub fn existing(_root: &Path, host: &NativeHost, browser: &Browser) -> Option<String> {
        let path = CURRENT_USER
            .open(key(host, browser))
            .and_then(|key| key.get_string(""))
            .ok()?;
        fs::read_to_string(path).ok()
    }

    pub fn install(
        root: &Path,
        host: &NativeHost,
        browser: &Browser,
        manifest: &str,
    ) -> std::io::Result<()> {
        let path = manifest_path(root, host, browser);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&path, manifest)?;
        CURRENT_USER
            .create(key(host, browser))
            .and_then(|key| key.set_string("", path.to_string_lossy()))
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        remove_legacy(root, browser)
    }

    pub fn remove(root: &Path, host: &NativeHost, browser: &Browser) -> std::io::Result<()> {
        if CURRENT_USER.open(key(host, browser)).is_ok() {
            CURRENT_USER
                .remove_tree(key(host, browser))
                .map_err(|e| std::io::Error::other(e.to_string()))?;
        }
        remove_file(&manifest_path(root, host, browser))?;
        remove_legacy(root, browser)
    }
}

#[cfg(test)]
mod tests;
