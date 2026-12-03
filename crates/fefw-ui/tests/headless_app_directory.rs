//! Editor surfaces load and persist their own startup directories without environment changes.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use fefw_ui::app::{FefwSaveEditorApp, FefwSaveEditorAppProps};
use fefw_ui::config::AppConfig;
use fefw_ui::state::{AppLifetimeGuard, JobOutcome};
use fefw_ui::ui::{ButtonSize, ButtonVariant, ui_button};
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;

#[derive(Clone, PartialEq, Props)]
struct HostProps {
    directory: Prop<SharedString>,
}

struct DirectoryOwner {
    directory: tempfile::TempDir,
    report: std::path::PathBuf,
}

impl Drop for DirectoryOwner {
    fn drop(&mut self) {
        let history = fs::read_dir(self.directory.path().join("app/history"))
            .ok()
            .and_then(|mut entries| entries.next())
            .and_then(Result::ok)
            .map(|entry| entry.path().join("history.redb"));
        // Reopening redb requires the old database handle to have closed, on Unix too.
        let closed = history.is_some_and(|path| redb::Database::open(path).is_ok());
        let temporary_report = self.report.with_extension("tmp");
        if fs::write(
            &temporary_report,
            if closed { "closed" } else { "still open" },
        )
        .is_ok()
        {
            let _ = fs::rename(temporary_report, &self.report);
        }
    }
}

#[component]
fn IsolatedHost(props: HostProps) -> impl IntoElement {
    let parent = std::path::PathBuf::from(props.directory.get().as_str());
    let directory = tempfile::tempdir_in(&parent).expect("owned editor directory");
    let app_dir = directory.path().join("app");
    let saves = directory.path().join("saves");
    fs::create_dir(&saves).expect("owned saves directory");
    fs::write(saves.join("Private_Slot"), b"isolated raw save").expect("owned save");
    write_config(&app_dir, Some(&saves), "dark");
    provide_context(AppLifetimeGuard::new(DirectoryOwner {
        directory,
        report: parent.join("drop-report"),
    }));
    fefw_ui::app::fefw_save_editor_app()
        .app_dir(app_dir.to_str().expect("UTF-8 owned directory").to_owned())
}

fn start_in(app_dir: &Path) -> Headless {
    let app_dir: SharedString = app_dir
        .to_str()
        .expect("UTF-8 test directory")
        .to_owned()
        .into();
    Headless::start(EngineConfig {
        viewport: Size::new(Points(1280.0), Points(840.0)),
        ..EngineConfig::new(Root::new::<FefwSaveEditorApp>(move || {
            FefwSaveEditorAppProps {
                app_dir: Some(app_dir.clone()).into(),
                catalog_dir: None.into(),
                ..Default::default()
            }
        }))
    })
    .expect("isolated editor starts")
}

#[component]
fn WorkerHost(props: HostProps) -> impl IntoElement {
    let parent = std::path::PathBuf::from(props.directory.get().as_str());
    let directory = tempfile::tempdir_in(&parent).expect("worker-owned directory");
    let history = directory.path().join("app/history/worker/history.redb");
    fs::create_dir_all(history.parent().expect("history parent"))
        .expect("worker history directory");
    let guard = AppLifetimeGuard::new(DirectoryOwner {
        directory,
        report: parent.join("drop-report"),
    });
    provide_context(guard.clone());
    fefw_ui::state::dispatch(
        Some(guard),
        move || {
            let database = redb::Database::create(history).expect("worker history database");
            fs::write(parent.join("worker-started"), b"ready").expect("worker start marker");
            let deadline = Instant::now() + Duration::from_secs(10);
            while !parent.join("release-worker").exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            database
        },
        |_| panic!("the disposed host must not receive worker completion"),
    );
    text("Worker running")
}

#[component]
fn WorkerCompletionHost() -> impl IntoElement {
    let results = signal(Vec::<JobOutcome<usize>>::new());
    let panic_result = signal(String::from("No panic dispatched"));
    view()
        .flex_col()
        .child(ui_button(
            "Run immediate workers",
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || {
                results.set(Vec::new());
                for expected in 0..64 {
                    fefw_ui::state::dispatch(
                        None,
                        move || expected,
                        move |outcome| {
                            results.update(|values| values.push(outcome));
                        },
                    );
                }
            },
        ))
        .child(text(move || {
            results.with(|results| {
                let completed = results
                    .iter()
                    .filter_map(|outcome| match outcome {
                        JobOutcome::Done(value) => Some(*value),
                        JobOutcome::WorkerFailed => None,
                    })
                    .collect::<std::collections::BTreeSet<_>>();
                if results.len() == 64 && completed.iter().copied().eq(0..64) {
                    "All 64 worker results arrived exactly once".to_owned()
                } else {
                    format!("Worker results received: {}", results.len())
                }
            })
        }))
        .child(ui_button(
            "Run panicking worker",
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || {
                panic_result.set("Worker in progress".to_owned());
                fefw_ui::state::dispatch(
                    None,
                    || {
                        panic!("intentional worker failure");
                    },
                    move |outcome| {
                        panic_result.set(match outcome {
                            JobOutcome::Done(()) => "Worker unexpectedly succeeded".to_owned(),
                            JobOutcome::WorkerFailed => "Worker failure delivered".to_owned(),
                        });
                    },
                );
            },
        ))
        .child(text(move || panic_result.get()))
}

#[test]
fn immediate_workers_deliver_every_value_once() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig::new(Root::of::<WorkerCompletionHost>()))
        .expect("worker completion host starts");
    app.wait_for("role:button[Run immediate workers]")?;
    app.press("role:button[Run immediate workers]")?;
    app.wait_for("All 64 worker results arrived exactly once")?;
    Ok(())
}

#[test]
fn a_panicking_worker_reports_failure_and_later_workers_still_complete() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig::new(Root::of::<WorkerCompletionHost>()))
        .expect("worker completion host starts");
    app.wait_for("role:button[Run panicking worker]")?;
    app.press("role:button[Run panicking worker]")?;
    app.wait_for("Worker failure delivered")?;
    app.press("role:button[Run immediate workers]")?;
    app.wait_for("All 64 worker results arrived exactly once")?;
    Ok(())
}

fn write_config(app_dir: &Path, folder: Option<&Path>, theme: &str) {
    fs::create_dir_all(app_dir).expect("test app directory");
    let config = AppConfig {
        last_game_folder: folder.map(Path::to_path_buf),
        current_language: Some("en-US".into()),
        theme_mode: Some(theme.into()),
        ..AppConfig::default()
    };
    fs::write(
        app_dir.join("config.json"),
        serde_json::to_vec(&config).expect("serializable test config"),
    )
    .expect("test config");
}

#[test]
fn app_directory_is_applied_before_last_session_and_kept_for_preferences() -> Result<(), String> {
    let root = tempfile::tempdir().expect("temporary test directory");
    let first_dir = root.path().join("first-app");
    let second_dir = root.path().join("second-app");
    let saves = root.path().join("isolated-saves");
    fs::create_dir_all(&saves).expect("test save directory");
    // A raw managed file is enough to exercise startup discovery and history creation.
    fs::write(saves.join("Private_Slot"), b"isolated raw save").expect("test save");
    write_config(&first_dir, Some(&saves), "dark");
    write_config(&second_dir, None, "light");
    let untouched_config = fs::read(second_dir.join("config.json")).expect("second config");

    let mut first = start_in(&first_dir);
    first.wait_for("id:app-root")?;
    first.wait_for("role:combobox[Choose save slot]")?;
    assert!(
        first
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("Private_Slot"))
    );
    assert!(
        first_dir.join("history").is_dir(),
        "startup creates history under the explicit app directory"
    );

    let mut second = start_in(&second_dir);
    second.wait_for("No Save File Loaded")?;
    assert!(!second.screen().matches("role:combobox[Choose save slot]")?);

    first.press("id:open-settings >> role:button")?;
    first.wait_for("role:dialog[Settings]")?;
    first.wait_for("id:settings-appearance >> text:Dark")?;
    assert!(
        first
            .screen()
            .selected("id:settings-appearance >> role:radio[Dark]")?
    );
    first.press("id:settings-appearance >> role:radio[Light]")?;
    first.wait_for("id:settings-appearance >> text:Light")?;

    let persisted: AppConfig = serde_json::from_slice(
        &fs::read(first_dir.join("config.json")).expect("first persisted config"),
    )
    .expect("valid first persisted config");
    assert_eq!(persisted.theme_mode.as_deref(), Some("light"));
    assert_eq!(persisted.last_game_folder.as_deref(), Some(saves.as_path()));
    assert_eq!(
        fs::read(second_dir.join("config.json")).expect("second retained config"),
        untouched_config,
        "editing the first surface must not persist into the second app directory"
    );
    assert!(!second_dir.join("history").exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn standalone_paths_reach_the_surface_without_lossy_text_conversion() -> Result<(), String> {
    #[cfg(not(target_os = "macos"))]
    use std::os::unix::ffi::OsStringExt;
    use std::process::Command;

    const CHILD_DIRECTORY: &str = "FEFW_TEST_NATIVE_PATH_DIRECTORY";
    if let Some(app_dir) = std::env::var_os(CHILD_DIRECTORY) {
        let app_dir = std::path::PathBuf::from(app_dir);
        let mut app = Headless::start(EngineConfig::new(Root::of::<FefwSaveEditorApp>()))
            .expect("standalone editor starts");
        app.wait_for("role:combobox[Choose save slot]")?;
        assert!(
            app_dir.join("history").is_dir(),
            "startup history uses the original native path"
        );
        let persisted = AppConfig::load_from(&app_dir.join("config.json"));
        assert_eq!(persisted.recent_folders.len(), 1);
        assert_eq!(
            persisted.recent_folders.first(),
            persisted.last_game_folder.as_ref()
        );
        app.press("id:open-settings >> role:button")?;
        app.wait_for("id:settings-appearance >> text:Dark")?;
        return Ok(());
    }

    let root = tempfile::tempdir().expect("temporary test directory");
    #[cfg(not(target_os = "macos"))]
    let app_dir = root
        .path()
        .join(std::ffi::OsString::from_vec(vec![b'a', b'p', b'p', 0xff]));
    // macOS filesystems reject invalid UTF-8 names. Keep the full startup/persistence
    // flow there using a native Unicode name; other Unix targets exercise raw bytes.
    #[cfg(target_os = "macos")]
    let app_dir = root.path().join("应用数据-é");
    let saves = root.path().join("saves");
    fs::create_dir(&saves).expect("test save directory");
    fs::write(saves.join("Private_Slot"), b"isolated raw save").expect("test save");
    write_config(&app_dir, Some(&saves), "dark");
    // Only the child receives the override; other tests and live engines keep their environment.
    let output = Command::new(std::env::current_exe().expect("test executable"))
        .args([
            "--exact",
            "standalone_paths_reach_the_surface_without_lossy_text_conversion",
            "--nocapture",
        ])
        .env(CHILD_DIRECTORY, &app_dir)
        .env("FEFW_APP_DIR", &app_dir)
        .output()
        .expect("isolated native-path test process");
    assert!(
        output.status.success(),
        "native-path subprocess failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    Ok(())
}

#[test]
fn embedded_directory_is_released_after_the_child_history_database() -> Result<(), String> {
    let root = tempfile::tempdir().expect("host directory");
    let path = root
        .path()
        .to_str()
        .expect("UTF-8 host directory")
        .to_owned();
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(1280.0), Points(840.0)),
        ..EngineConfig::new(Root::new::<IsolatedHost>(move || HostProps {
            directory: path.clone().into(),
        }))
    })
    .expect("embedded editor starts");
    app.wait_for("role:combobox[Choose save slot]")?;
    assert!(!root.path().join("drop-report").exists());
    drop(app);
    assert_eq!(
        fs::read_to_string(root.path().join("drop-report")).expect("host cleanup report"),
        "closed",
        "the host resource must outlive the child's redb handle"
    );
    assert_eq!(
        fs::read_dir(root.path())
            .expect("remaining host files")
            .count(),
        1,
        "the temporary editor directory must be removed after unmount"
    );
    Ok(())
}

#[test]
fn embedded_directory_survives_a_worker_and_its_result_after_host_teardown() -> Result<(), String> {
    let root = tempfile::tempdir().expect("worker host directory");
    let path = root
        .path()
        .to_str()
        .expect("UTF-8 host directory")
        .to_owned();
    let mut app = Headless::start(EngineConfig::new(Root::new::<WorkerHost>(move || {
        HostProps {
            directory: path.clone().into(),
        }
    })))
    .expect("worker host starts");
    app.wait_for("Worker running")?;
    // This marker has no UI batch to wake Headless::wait_until; poll the worker directly.
    let deadline = Instant::now() + Duration::from_secs(3);
    while !root.path().join("worker-started").exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        root.path().join("worker-started").exists(),
        "worker opened redb before host teardown"
    );
    drop(app);
    assert!(
        !root.path().join("drop-report").exists(),
        "the still-running worker retains the directory after its host closes"
    );
    fs::write(root.path().join("release-worker"), b"finish").expect("release worker");
    let deadline = Instant::now() + Duration::from_secs(3);
    while !root.path().join("drop-report").exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        fs::read_to_string(root.path().join("drop-report")).expect("worker cleanup report"),
        "closed",
        "the unconsumed result closes its database before host storage is released"
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while fs::read_dir(root.path())
        .expect("worker host entries")
        .any(|entry| entry.expect("worker host entry").path().is_dir())
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        fs::read_dir(root.path())
            .expect("worker host entries")
            .all(|entry| entry.expect("worker host entry").path().is_file()),
        "worker-owned temporary directory was removed"
    );
    Ok(())
}
