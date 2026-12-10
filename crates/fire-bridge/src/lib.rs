//! cxx bridge for the Qt shell. Owns the [`Session`]; its lock is not held while a client launches, so the
//! window can still read settings while a worker waits on Tibia.

use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use fire_core::address::{self, ClientFamily, parse_server};
use fire_core::apply::{self, RunningClient};
use fire_core::client::{family_of, inspect};
use fire_core::servers;
use fire_core::session::Session;
use fire_core::settings::{ClientEntry, GraphicsEngine, Options};
use fire_core::status::{Status, StatusKind, main_status as core_status};
use fire_core::win32::registry::{self, Keys, OtservOwner};

#[cxx::bridge(namespace = "fire")]
mod ffi {
    struct ServerItem {
        address: String,
        favorite: bool,
    }

    /// `label` is what the path column shows; `problem` explains a missing executable (empty otherwise).
    struct ClientItem {
        version: String,
        path: String,
        label: String,
        problem: String,
        exists: bool,
        modern: bool,
    }

    /// `graphics_engine` follows the combo box order: 0 = DirectX 9, 1 = OpenGL, 2 = DirectX 5.
    #[derive(Default)]
    struct OptionsData {
        run_at_startup: bool,
        separate_settings_folder: bool,
        force_graphics_engine: bool,
        graphics_engine: u8,
    }

    /// `kind`: 0 = nothing to show, 1 = success, 2 = warning, 3 = information. `label` names the icon
    /// for screen readers.
    #[derive(Default)]
    struct StatusData {
        kind: u8,
        text: String,
        label: String,
    }

    struct RunningItem {
        pid: u32,
        label: String,
        is_default: bool,
    }

    struct ActionResult {
        ok: bool,
        text: String,
    }

    struct ClientInspection {
        ok: bool,
        modern: bool,
        version: String,
        hint: String,
    }

    /// `state`: 0 = no app opens otserv:// links, 1 = this app does, 2 = `other` does, 3 = could not tell.
    #[derive(Default)]
    struct OtservData {
        state: u8,
        other: String,
        /// Settings rows to show: the checkbox, and the "open in another app" caption with its button.
        show_checkbox: bool,
        show_other: bool,
    }

    extern "Rust" {
        fn app_version() -> String;

        /// Loads the settings; call once before anything else.
        fn session_open();
        /// A problem worth telling the user about (settings file trouble), or empty.
        fn take_notice() -> String;
        /// On a first run, takes over otserv:// links when no other app has them.
        fn first_run_setup();

        fn servers() -> Vec<ServerItem>;
        fn toggle_favorite(address: &str) -> bool;
        /// Whether the star can add `text`: a server for some client family.
        fn is_server_address(text: &str) -> bool;
        fn remove_server(address: &str);
        /// Tooltip and accessible name of the star for the current state.
        fn favorite_label(favorite: bool) -> String;

        fn clients() -> Vec<ClientItem>;
        fn selected_version() -> String;
        fn select_version(version: &str);
        fn is_modern(version: &str) -> bool;

        /// Empty when `text` is a usable server for `version`'s client; otherwise the message to show.
        fn server_error(text: &str, version: &str) -> String;
        fn main_status(version: &str) -> StatusData;
        fn notice_status(text: &str, ok: bool) -> StatusData;
        fn progress_text(launching: bool, version: &str) -> String;

        /// Running clients of `version`, the default target first.
        fn running(version: &str) -> Vec<RunningItem>;
        /// Blocking: starts a client. Call from a worker thread.
        fn launch(version: &str, server: &str) -> ActionResult;
        /// Blocking: points a running client (`pid` 0 = the default target). Call from a worker thread.
        fn apply(pid: u32, version: &str, server: &str) -> ActionResult;

        fn inspect_client(path: &str) -> ClientInspection;
        /// Empty on success, otherwise the message to show.
        fn add_client(version: &str, path: &str) -> String;
        fn update_client(version: &str, path: &str) -> String;
        fn remove_client(version: &str);

        fn options() -> OptionsData;
        fn set_options(options: &OptionsData);
        /// Empty on success, otherwise the message to show.
        fn set_run_at_startup(on: bool) -> String;

        fn otserv() -> OtservData;
        /// Registers (or removes) this app as the opener of otserv:// links. Empty on success.
        fn set_otserv(on: bool) -> String;

        /// Blocking: opens an otserv:// link.
        fn open_link(url: &str) -> ActionResult;

        /// Notification-area texts: 0 = tooltip and app name, 1 = Apply, 2 = Show, 3 = Exit.
        fn tray_text(item: u8) -> String;
    }
}

use ffi::{
    ActionResult, ClientInspection, ClientItem, OptionsData, OtservData, RunningItem, ServerItem, StatusData,
};

const INTERNAL_ERROR: &str = "internal error";

static SESSION: OnceLock<Mutex<Session>> = OnceLock::new();

fn session() -> MutexGuard<'static, Session> {
    let mutex = SESSION.get_or_init(|| Mutex::new(open_session()));
    // A panic while holding the lock is already reported by `guard`; the settings are still usable.
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn open_session() -> Session {
    let exe = exe_path();
    let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let env_dir = |name: &str| std::env::var_os(name).map(PathBuf::from).unwrap_or_default();
    Session::open(&exe_dir, &env_dir("LOCALAPPDATA"), env_dir("APPDATA"))
}

fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// Runs a bridge function body. A panic unwinding into C++ would abort the whole app, so it is caught
/// here and turned into an error the shell can show.
pub fn guard<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    panic::catch_unwind(AssertUnwindSafe(f)).map_err(|payload| {
        payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| INTERNAL_ERROR.to_owned())
    })
}

fn guarded<T: Default>(f: impl FnOnce() -> T) -> T {
    guard(f).unwrap_or_default()
}

fn guarded_result(f: impl FnOnce() -> Result<String, String>) -> ActionResult {
    match guard(f) {
        Ok(Ok(text)) => ActionResult { ok: true, text },
        Ok(Err(text)) | Err(text) => ActionResult { ok: false, text },
    }
}

fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

fn session_open() {
    guarded(|| drop(session()));
}

fn take_notice() -> String {
    guarded(|| session().take_notice().unwrap_or_default())
}

fn first_run_setup() {
    guarded(|| {
        let (first_run, portable) = {
            let session = session();
            (session.is_first_run(), session.is_portable())
        };
        if first_run && !portable {
            let (keys, exe) = (Keys::real(), exe_path());
            if registry::otserv_owner(&keys, &exe).is_ok_and(|owner| owner == OtservOwner::Nobody) {
                let _ = registry::register_otserv(&keys, &exe);
            }
        }
    });
}

fn servers() -> Vec<ServerItem> {
    guarded(|| {
        servers::ordered(&session().settings().servers)
            .into_iter()
            .map(|server| ServerItem {
                address: server.address.clone(),
                favorite: server.favorite,
            })
            .collect()
    })
}

fn toggle_favorite(address: &str) -> bool {
    guarded(|| session().toggle_favorite(address))
}

fn is_server_address(text: &str) -> bool {
    guard(|| address::is_server_address(text)).unwrap_or(false)
}

fn remove_server(address: &str) {
    guarded(|| session().remove_server(address));
}

fn favorite_label(favorite: bool) -> String {
    if favorite {
        "Remove from favorites"
    } else {
        "Add to favorites"
    }
    .to_owned()
}

fn clients() -> Vec<ClientItem> {
    guarded(|| {
        session()
            .settings()
            .clients
            .iter()
            .map(|client| {
                let path = client.path.display().to_string();
                let exists = client.path.is_file();
                let (label, problem) = client_label(&path, exists);
                ClientItem {
                    version: client.version.clone(),
                    path,
                    label,
                    problem,
                    exists,
                    modern: matches!(family_of(&client.path), Ok(ClientFamily::Modern)),
                }
            })
            .collect()
    })
}

fn client_label(path: &str, exists: bool) -> (String, String) {
    if exists {
        (path.to_owned(), String::new())
    } else {
        (
            format!("Not found: {path}"),
            "The executable was moved or deleted. Edit this client to locate it again.".to_owned(),
        )
    }
}

fn selected_version() -> String {
    guarded(|| session().settings().selected_version.clone().unwrap_or_default())
}

fn select_version(version: &str) {
    guarded(|| session().select_version(version));
}

fn is_modern(version: &str) -> bool {
    guarded(|| family_for(version) == ClientFamily::Modern)
}

fn family_for(version: &str) -> ClientFamily {
    let path = session().client(version).map(|client| client.path.clone());
    path.and_then(|path| family_of(&path).ok())
        .unwrap_or(ClientFamily::Classic)
}

fn server_error(text: &str, version: &str) -> String {
    guard(|| match parse_server(text, family_for(version)) {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    })
    .unwrap_or_else(|_| INTERNAL_ERROR.to_owned())
}

fn main_status(version: &str) -> StatusData {
    guarded(|| {
        let running = running_clients(version).len();
        let version = (!version.is_empty()).then_some(version);
        status_data(core_status(&session(), version, running))
    })
}

fn notice_status(text: &str, ok: bool) -> StatusData {
    status_data(if ok {
        Status::success(text)
    } else {
        Status::warning(text)
    })
}

fn progress_text(launching: bool, version: &str) -> String {
    if launching {
        format!("Launching Tibia {version}…")
    } else {
        "Applying…".to_owned()
    }
}

fn status_data(status: Status) -> StatusData {
    let (kind, label) = match status.kind {
        StatusKind::None => (0, ""),
        StatusKind::Success => (1, "Success"),
        StatusKind::Warning => (2, "Warning"),
        StatusKind::Info => (3, "Information"),
    };
    StatusData {
        kind,
        text: status.text,
        label: label.to_owned(),
    }
}

fn running_clients(version: &str) -> Vec<RunningClient> {
    let registered = session().settings().clients.clone();
    apply::running_clients(&registered)
        .into_iter()
        .filter(|c| c.version.as_deref() == Some(version))
        .collect()
}

fn running(version: &str) -> Vec<RunningItem> {
    guarded(|| {
        running_clients(version)
            .iter()
            .enumerate()
            .map(|(index, client)| RunningItem {
                pid: client.pid,
                label: running_label(client.pid, client.server.as_deref()),
                is_default: index == 0,
            })
            .collect()
    })
}

fn running_label(pid: u32, server: Option<&str>) -> String {
    format!("Apply to PID {pid} ({})", server.unwrap_or("server unknown"))
}

fn launch(version: &str, server: &str) -> ActionResult {
    guarded_result(|| {
        let (client, options, appdata) = {
            let session = session();
            let client = session
                .client(version)
                .cloned()
                .ok_or_else(|| not_listed(version))?;
            (
                client,
                session.settings().options.clone(),
                session.appdata().to_path_buf(),
            )
        };
        let outcome = apply::launch(&client, server, &options, &appdata).map_err(|e| e.to_string())?;
        session().record_server_use(server);
        Ok(outcome.message)
    })
}

fn apply(pid: u32, version: &str, server: &str) -> ActionResult {
    guarded_result(|| {
        let client: ClientEntry = session()
            .client(version)
            .cloned()
            .ok_or_else(|| not_listed(version))?;
        let pid = match pid {
            0 => running_clients(version)
                .first()
                .map(|client| client.pid)
                .ok_or_else(|| format!("No Tibia {version} open. Press Enter to launch one."))?,
            pid => pid,
        };
        let outcome = apply::apply_to(pid, &client, server).map_err(|e| e.to_string())?;
        session().record_server_use(server);
        Ok(outcome.message)
    })
}

fn not_listed(version: &str) -> String {
    format!("Tibia {version} is not in your client list. Add it in Settings.")
}

fn inspect_client(path: &str) -> ClientInspection {
    guarded(|| match inspect(Path::new(path.trim())) {
        Ok(info) => ClientInspection {
            ok: true,
            modern: info.family == ClientFamily::Modern,
            version: info.version.clone().unwrap_or_default(),
            hint: info.hint(),
        },
        Err(_) => ClientInspection {
            ok: false,
            modern: false,
            version: String::new(),
            hint: "That file is not a Tibia client.".to_owned(),
        },
    })
}

fn add_client(version: &str, path: &str) -> String {
    guarded(|| {
        session()
            .add_client(version, Path::new(path.trim()))
            .err()
            .unwrap_or_default()
    })
}

fn update_client(version: &str, path: &str) -> String {
    guarded(|| {
        session()
            .update_client(version, Path::new(path.trim()))
            .err()
            .unwrap_or_default()
    })
}

fn remove_client(version: &str) {
    guarded(|| session().remove_client(version));
}

fn options() -> OptionsData {
    guarded(|| {
        let options = session().settings().options.clone();
        OptionsData {
            run_at_startup: registry::run_at_startup(&run_keys(), &exe_path()).unwrap_or(false),
            separate_settings_folder: options.separate_settings_folder,
            force_graphics_engine: options.force_graphics_engine,
            graphics_engine: engine_index(options.graphics_engine),
        }
    })
}

fn set_options(data: &OptionsData) {
    guarded(|| {
        let options = Options {
            run_at_startup: data.run_at_startup,
            separate_settings_folder: data.separate_settings_folder,
            force_graphics_engine: data.force_graphics_engine,
            graphics_engine: engine_from_index(data.graphics_engine),
        };
        session().set_options(options);
    });
}

/// The installed and the portable copy have separate startup entries.
fn run_keys() -> Keys {
    let portable = session().is_portable();
    if portable {
        Keys::real().portable()
    } else {
        Keys::real()
    }
}

fn set_run_at_startup(on: bool) -> String {
    guarded(
        || match registry::set_run_at_startup(&run_keys(), &exe_path(), on) {
            Ok(()) => String::new(),
            Err(error) => format!("Could not change the startup setting: {error}"),
        },
    )
}

fn otserv() -> OtservData {
    guarded(|| {
        let (state, other) = match registry::otserv_owner(&Keys::real(), &exe_path()) {
            Ok(OtservOwner::Nobody) => (0, String::new()),
            Ok(OtservOwner::Us) => (1, String::new()),
            Ok(OtservOwner::Other(path)) => (2, other_label(&path, &exe_path())),
            Err(_) => (3, String::new()),
        };
        let (show_checkbox, show_other) = otserv_rows(state);
        OtservData {
            state,
            other,
            show_checkbox,
            show_other,
        }
    })
}

/// Which Settings rows a state shows: (checkbox, "open in another app" caption with its button). Not knowing
/// who owns the links shows neither, because looking like "nobody" would offer to overwrite them.
fn otserv_rows(state: u8) -> (bool, bool) {
    match state {
        0 | 1 => (true, false),
        2 => (false, true),
        _ => (false, false),
    }
}

/// How Settings names the app that owns otserv:// links: its file name, or its full path when it is another
/// copy of this app (a portable copy that moved, say), so the user can tell it apart from this one.
fn other_label(other: &Path, ours: &Path) -> String {
    let name = |path: &Path| path.file_name().map(|name| name.to_string_lossy().into_owned());
    match (name(other), name(ours)) {
        (Some(theirs), Some(mine)) if theirs.eq_ignore_ascii_case(&mine) => other.display().to_string(),
        (theirs, _) => theirs.unwrap_or_default(),
    }
}

fn set_otserv(on: bool) -> String {
    guarded(|| {
        let (keys, exe) = (Keys::real(), exe_path());
        let result = if on {
            registry::register_otserv(&keys, &exe)
        } else {
            registry::unregister_otserv(&keys, &exe)
        };
        result
            .err()
            .map(|error| format!("Could not change how otserv:// links open: {error}"))
            .unwrap_or_default()
    })
}

fn tray_text(item: u8) -> String {
    match item {
        1 => "Apply",
        2 => "Show",
        3 => "Exit",
        _ => "Fire IP Changer",
    }
    .to_owned()
}

fn open_link(url: &str) -> ActionResult {
    guarded_result(|| {
        let session = session();
        fire_core::link::open_link(&session, url).map(|outcome| outcome.message)
    })
}

/// The combo box lists DirectX 9 first; the settings keep the engine itself.
fn engine_index(engine: GraphicsEngine) -> u8 {
    match engine {
        GraphicsEngine::DirectX9 => 0,
        GraphicsEngine::OpenGl => 1,
        GraphicsEngine::DirectX5 => 2,
    }
}

fn engine_from_index(index: u8) -> GraphicsEngine {
    match index {
        1 => GraphicsEngine::OpenGl,
        2 => GraphicsEngine::DirectX5,
        _ => GraphicsEngine::DirectX9,
    }
}

impl Default for ActionResult {
    fn default() -> Self {
        Self {
            ok: false,
            text: INTERNAL_ERROR.to_owned(),
        }
    }
}

impl Default for ClientInspection {
    fn default() -> Self {
        Self {
            ok: false,
            modern: false,
            version: String::new(),
            hint: INTERNAL_ERROR.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_turns_panics_into_errors() {
        let result: Result<(), String> = guard(|| panic!("boom"));
        assert_eq!(result, Err("boom".to_string()));
    }

    #[test]
    fn running_labels_name_the_server() {
        assert_eq!(
            running_label(4812, Some("192.0.2.10:7171")),
            "Apply to PID 4812 (192.0.2.10:7171)"
        );
        assert_eq!(running_label(5120, None), "Apply to PID 5120 (server unknown)");
    }

    #[test]
    fn engine_indexes_follow_the_combo_box() {
        for engine in [
            GraphicsEngine::DirectX9,
            GraphicsEngine::OpenGl,
            GraphicsEngine::DirectX5,
        ] {
            assert_eq!(engine_from_index(engine_index(engine)), engine);
        }
        assert_eq!(engine_index(GraphicsEngine::DirectX9), 0);
        assert_eq!(engine_from_index(9), GraphicsEngine::DirectX9);
    }

    #[test]
    fn status_kinds_map_to_icons() {
        let data = status_data(Status::warning("x"));
        assert_eq!((data.kind, data.label.as_str()), (2, "Warning"));
        assert_eq!(status_data(Status::none()).kind, 0);
    }

    #[test]
    fn missing_clients_are_labelled() {
        assert_eq!(
            client_label(r"D:\T\Tibia.exe", true),
            (r"D:\T\Tibia.exe".to_string(), String::new())
        );
        let (label, problem) = client_label(r"D:\T\Tibia.exe", false);
        assert_eq!(label, r"Not found: D:\T\Tibia.exe");
        assert!(problem.starts_with("The executable was moved or deleted."));
    }

    #[test]
    fn other_otserv_owner_labels() {
        let ours = Path::new(r"E:\Fire\fire-ip-changer.exe");
        assert_eq!(
            other_label(Path::new(r"D:\Tools\ipchanger.exe"), ours),
            "ipchanger.exe"
        );
        // Another copy of this app (e.g. a portable copy that moved) is named by its full path.
        assert_eq!(
            other_label(Path::new(r"F:\Fire\Fire-IP-Changer.exe"), ours),
            r"F:\Fire\Fire-IP-Changer.exe"
        );
    }

    #[test]
    fn otserv_rows_follow_the_owner() {
        // (checkbox, "open in another app" caption with its button)
        assert_eq!(otserv_rows(0), (true, false));
        assert_eq!(otserv_rows(1), (true, false));
        assert_eq!(otserv_rows(2), (false, true));
        // Unknown ownership shows nothing rather than offer to take the links.
        assert_eq!(otserv_rows(3), (false, false));
    }
}
