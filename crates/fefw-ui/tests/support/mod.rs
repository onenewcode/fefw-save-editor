//! Shared deterministic fixtures for `fefw-ui` integration tests.

#![allow(dead_code, unused_imports)]

pub mod catalog;
pub mod layout_oracle;
pub use layout_oracle::*;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use fefw_assets::CatalogResolver;
use fefw_core::domain::{CONVOY_CAPACITY, CarriedItem, ConvoyAggregate, ConvoySlot, SaveFile};
use fefw_core::infra::endian::{write_u16_le, write_u32_le};
use fefw_core::infra::hash::fnv1_32;
use fefw_core::infra::pointer::encode_ptr;
use fefw_ui::config::AppConfig;
use nsh_core::Command;
use nsh_core::desktop::{DesktopCommand, WindowPlacement, WindowRequest};
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::{Headless, Screen};
use tempfile::TempDir;

/// Held while an engine starts and installs its startup workspace.
static ENVIRONMENT_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    /// The app directory the test running on this thread built with [`IsolatedApp::new`].
    static CURRENT_APP_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static CURRENT_CATALOG_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static CURRENT_AUTO_LOAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Starts `build`'s engine on this thread's isolated app directory.
///
/// `FEFW_APP_DIR` is process-wide, so setting it is serialized. Its app resolves the directory
/// during the first frame, then auto-loads the configured workspace on a background worker. Keep
/// the variable stable until that worker installs the workspace so parallel tests cannot redirect
/// startup to another test's fixture.
fn with_isolated_app_dir(build: impl FnOnce() -> Headless) -> Headless {
    let app_dir = CURRENT_APP_DIR
        .with(|dir| dir.borrow().clone())
        .expect("start_headless* must run after IsolatedApp::new: the app directory is per test");
    let guard = ENVIRONMENT_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // SAFETY: the lock serializes the write, and the first frame below is what reads it.
    unsafe {
        std::env::set_var("FEFW_APP_DIR", &app_dir);
    }
    let mut built = build();
    // The app root is built by the first frame, not by `Headless::start`.
    built
        .wait_for_within("id:app-root", std::time::Duration::from_secs(15))
        .expect("the app renders its shell before the startup lock is released");
    built.first_render().expect("the rendered app settles");
    if CURRENT_AUTO_LOAD.with(std::cell::Cell::get) {
        built
            .wait_for_within("id:workspace-canvas", std::time::Duration::from_secs(30))
            .expect("the isolated startup workspace installs before another test changes its app");
    }
    drop(guard);
    built
}

/// How the isolated app relates to its synthetic workspace at startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceMode {
    /// No save folder exists.
    None,
    /// A valid folder exists but is not loaded automatically.
    Available,
    /// A valid folder exists and the app opens it at startup.
    AutoLoad,
    /// The app opens a valid folder whose only save has zero character records.
    EmptySave,
}

/// Builds a valid synthetic save container with two units and enough convoy items
/// to exercise pagination.
pub fn synthetic_save_bytes() -> Vec<u8> {
    let mut catalog = CatalogResolver::new();
    catalog.load_active_language("en").expect("test catalog");
    let mut support_hashes: Vec<u32> = catalog.support_point_hashes().iter().copied().collect();
    support_hashes.sort_unstable();
    let support_hashes: Vec<u32> = support_hashes.into_iter().take(40).collect();
    // Each unit record reserves space for the section chain: the items section, the two
    // equipped lists, and four learned-list slots (indices 2..5) like a real record.
    let unit_size = 164;
    let pool_end = 12 + 2 * unit_size;
    let convoy_start = pool_end;
    let mut convoy_slots = vec![ConvoySlot::empty(); CONVOY_CAPACITY];
    convoy_slots[0] = ConvoySlot::new(5, CarriedItem::normal(0x5001));
    convoy_slots[1] = ConvoySlot::new(10, CarriedItem::normal(0x5002));
    for (offset, slot) in convoy_slots.iter_mut().skip(2).take(58).enumerate() {
        *slot = ConvoySlot::new(1, CarriedItem::normal(0x6000 + offset as u32));
    }
    let mut convoy_body = ConvoyAggregate::serialize_slots(&convoy_slots);
    while !convoy_body.len().is_multiple_of(4) {
        convoy_body.push(0);
    }
    let convoy_end = convoy_start + 4 + convoy_body.len();
    let user_start = convoy_end;
    let support_start = user_start + 32;
    let support_end = support_start + support_hashes.len() * 12;
    let flag_map_start = support_end;
    let header_start = flag_map_start + 12;
    let table = header_start + 32;
    let mut payload = vec![0; table + 32];
    write_u32_le(&mut payload[0..4], encode_ptr(table, 4));
    write_u32_le(&mut payload[4..8], encode_ptr(pool_end, 0));
    write_u16_le(&mut payload[10..12], 2);
    for index in 0..2 {
        let start = 12 + index * unit_size;
        let end = start + unit_size;
        write_u32_le(&mut payload[start..start + 4], encode_ptr(end, 0));
        write_u16_le(&mut payload[start + 4..start + 6], 36);
        write_u32_le(&mut payload[start + 10..start + 14], 0x1111_2222);
        write_u32_le(&mut payload[start + 14..start + 18], 0x3333_4444);
        payload[start + 59] = 1;
        write_u16_le(&mut payload[start + 64..start + 66], 20);
        write_u16_le(&mut payload[start + 66..start + 68], 20);
        payload[start + 76] = 2;
        payload[start + 77] = 0;
        write_u16_le(&mut payload[start + 78..start + 80], 400);
        payload[start + 80] = 1;
        write_u16_le(&mut payload[start + 81..start + 83], 800);
        let section = start + 84;
        write_u32_le(&mut payload[start + 72..start + 76], encode_ptr(section, 0));
        write_u32_le(&mut payload[section..section + 4], u32::MAX);

        // Section chain: each entry stores its successor's offset, then its payload.
        // Section 0 (items) is empty; sections 1 and 2 are the equipped lists; sections 3..6
        // are empty learned-list slots so add/remove flows have a real target.
        let arts_start = section + 12;
        write_u32_le(
            &mut payload[section + 8..section + 12],
            encode_ptr(arts_start, 0),
        );
        // List bodies match the record format: [0x00, count: u16, 0x00, (tag, id) * count]
        // padded to a 4-byte boundary.
        let arts_body = arts_start + 4;
        let skills_start = arts_body + 8;
        write_u32_le(
            &mut payload[arts_start..arts_start + 4],
            encode_ptr(skills_start, 0),
        );
        write_u16_le(&mut payload[arts_body + 1..arts_body + 3], 1);
        payload[arts_body + 3] = 0x43;
        write_u32_le(&mut payload[arts_body + 4..arts_body + 8], 0xCD7E_6704);
        let skills_body = skills_start + 4;
        let mut next_start = skills_body + 20;
        write_u32_le(
            &mut payload[skills_start..skills_start + 4],
            encode_ptr(next_start, 0),
        );
        write_u16_le(&mut payload[skills_body + 1..skills_body + 3], 3);
        for (offset, skill_id) in [0x1C38_6B31u32, 0x30B2_CCB8, 0x2564_4F52]
            .into_iter()
            .enumerate()
        {
            let at = skills_body + 3 + offset * 5;
            payload[at] = 0x43;
            write_u32_le(&mut payload[at + 1..at + 5], skill_id);
        }
        // Four empty lists (indices 2..5), each a 4-byte next pointer plus a zeroed body.
        for index in 0..4 {
            let body_start = next_start + 4;
            let after = body_start + 4;
            let pointer = if index == 3 { end } else { after };
            write_u32_le(
                &mut payload[next_start..next_start + 4],
                encode_ptr(pointer, 0),
            );
            next_start = after;
        }
    }
    write_u32_le(
        &mut payload[convoy_start..convoy_start + 4],
        encode_ptr(convoy_end, 0),
    );
    payload[convoy_start + 4..convoy_end].copy_from_slice(&convoy_body);
    write_u32_le(
        &mut payload[user_start..user_start + 4],
        encode_ptr(header_start, 0),
    );
    payload[user_start + 4] = 23;
    write_u32_le(&mut payload[user_start + 10..user_start + 14], 100);
    write_u32_le(&mut payload[user_start + 14..user_start + 18], 200);
    write_u32_le(&mut payload[user_start + 19..user_start + 23], 300);
    for (index, hash) in support_hashes.iter().copied().enumerate() {
        let offset = support_start + index * 12;
        write_u32_le(&mut payload[offset..offset + 4], hash);
        write_u32_le(&mut payload[offset + 4..offset + 8], 0);
        write_u32_le(&mut payload[offset + 8..offset + 12], 0);
    }
    write_u32_le(
        &mut payload[flag_map_start..flag_map_start + 4],
        encode_ptr(header_start, 0),
    );
    write_u16_le(&mut payload[flag_map_start + 5..flag_map_start + 7], 1);
    write_u32_le(
        &mut payload[flag_map_start + 7..flag_map_start + 11],
        0xABCD_0101,
    );
    payload[flag_map_start + 11] = 7;
    write_u32_le(
        &mut payload[header_start..header_start + 4],
        encode_ptr(table, 0),
    );
    payload[header_start + 12] = 15;
    payload[header_start + 13] = 1;
    for (index, (name, start)) in [
        ("UnitPool", 4),
        ("Transporter", convoy_start),
        ("GameUserData", user_start),
        ("Header", header_start),
    ]
    .into_iter()
    .enumerate()
    {
        let offset = table + index * 8;
        write_u32_le(&mut payload[offset..offset + 4], fnv1_32(name.as_bytes()));
        write_u32_le(&mut payload[offset + 4..offset + 8], encode_ptr(start, 0));
    }
    SaveFile::from_payload(payload)
        .expect("synthetic payload")
        .to_bytes(3)
        .expect("synthetic container")
}

/// A valid synthetic save with its character records removed: the real "zero units" shape.
pub fn synthetic_empty_save_bytes() -> Vec<u8> {
    let mut save = SaveFile::from_bytes(synthetic_save_bytes(), None).expect("synthetic save");
    while save.unit_count() > 0 {
        save.remove_unit(0).expect("remove synthetic unit");
    }
    save.to_bytes(3).expect("empty synthetic container")
}

/// Creates an isolated app directory and optional synthetic save folder.
pub struct IsolatedApp {
    _directory: TempDir,
    app_dir: PathBuf,
    workspace: Option<PathBuf>,
}

impl IsolatedApp {
    /// Creates isolated application state with deterministic save files.
    pub fn new(language: &str, theme: &str, mode: WorkspaceMode) -> Self {
        let directory = tempfile::tempdir().expect("temporary test directory");
        let app_dir = directory.path().join("app");
        fs::create_dir_all(&app_dir).expect("application directory");
        let workspace = (mode != WorkspaceMode::None).then(|| directory.path().join("saves"));
        if let Some(root) = workspace.as_ref() {
            fs::create_dir_all(root).expect("workspace directory");
            let save = if mode == WorkspaceMode::EmptySave {
                synthetic_empty_save_bytes()
            } else {
                synthetic_save_bytes()
            };
            for name in ["Auto", "Chapter_One", "Chapter_Two"] {
                fs::write(root.join(name), &save).expect("synthetic save");
            }
            fs::create_dir_all(root.join("nested")).expect("nested workspace directory");
            fs::write(root.join("nested/Route_Ism"), &save).expect("nested synthetic save");
            fs::write(root.join("Global"), b"excluded root catalog").expect("excluded Global");
        }
        let config = AppConfig {
            last_game_folder: matches!(mode, WorkspaceMode::AutoLoad | WorkspaceMode::EmptySave)
                .then(|| workspace.clone())
                .flatten(),
            recent_folders: Vec::new(),
            current_language: Some(language.to_owned()),
            theme_mode: Some(theme.to_owned()),
            window_placement: None,
            roster_width: None,
        };
        fs::write(
            app_dir.join("config.json"),
            serde_json::to_vec(&config).expect("configuration JSON"),
        )
        .expect("isolated configuration");

        CURRENT_APP_DIR.with(|current| *current.borrow_mut() = Some(app_dir.clone()));
        CURRENT_CATALOG_DIR.with(|current| *current.borrow_mut() = None);
        CURRENT_AUTO_LOAD.with(|current| {
            current.set(matches!(
                mode,
                WorkspaceMode::AutoLoad | WorkspaceMode::EmptySave
            ));
        });
        Self {
            _directory: directory,
            app_dir,
            workspace,
        }
    }

    /// Uses a synthetic catalog with explicit source definitions for picker interaction tests.
    pub fn with_verified_catalog(self) -> Self {
        let directory = self._directory.path().join("catalog");
        catalog::write(&directory);
        CURRENT_CATALOG_DIR.with(|current| *current.borrow_mut() = Some(directory));
        self
    }

    /// Uses a minimal headerless legacy catalog (without verified entity definitions).
    #[allow(dead_code)]
    pub fn with_legacy_catalog(self) -> Self {
        use fefw_assets::catalog::{
            COMMON_CATALOG_FORMAT_VERSION, CommonCatalogArchive, ItemDisplayInfo,
            LanguageCatalogArchive, SkillDisplayInfo,
        };
        let directory = self._directory.path().join("legacy_catalog");
        fs::create_dir_all(directory.join("common")).expect("create legacy common dir");
        fs::create_dir_all(directory.join("en")).expect("create legacy en dir");
        let common = CommonCatalogArchive {
            format_version: COMMON_CATALOG_FORMAT_VERSION,
            support_pairs: vec![],
            support_point_characters: vec![],
            support_char_pids: vec![],
        };
        let common_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&common).expect("encode common");
        fs::write(directory.join("common/common.rkyv"), common_bytes).expect("write common");
        let mut en = LanguageCatalogArchive {
            lang: "en".to_owned(),
            units: vec![],
            jobs: vec![],
            items: vec![ItemDisplayInfo {
                hash: 0xC001_ECD5,
                name: "Cooking Tools Description".to_owned(),
                kind: "Item".to_owned(),
            }],
            skills: vec![SkillDisplayInfo {
                hash: 0x0657_2A0C,
                sid: "MSID_H_Mars3".to_owned(),
                name: "Mars3 Help".to_owned(),
            }],
            flags: vec![],
            support_chars: vec![],
        };
        en.sort_indices();
        let en_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&en).expect("encode legacy en");
        fs::write(directory.join("en/catalog.rkyv"), en_bytes).expect("write legacy en");
        CURRENT_CATALOG_DIR.with(|current| *current.borrow_mut() = Some(directory));
        self
    }

    /// Isolated application state whose Auto save is a copy of a real save file.
    ///
    /// Used by the opt-in real-save smoke test; the source is only read, never written.
    pub fn new_with_real_auto(language: &str, theme: &str, source: &Path) -> Self {
        let app = Self::new(language, theme, WorkspaceMode::AutoLoad);
        let auto = app
            .workspace
            .as_ref()
            .expect("real-save workspace")
            .join("Auto");
        fs::copy(source, &auto).expect("copy real Auto save");
        app
    }

    /// Root of the disposable test run.
    #[allow(dead_code)]
    pub fn path(&self) -> &Path {
        self._directory.path()
    }

    /// Synthetic managed workspace, when requested.
    pub fn workspace(&self) -> Option<&Path> {
        self.workspace.as_deref()
    }

    /// The isolated application directory this test's engine resolves at startup.
    pub fn app_dir(&self) -> &Path {
        &self.app_dir
    }
}

impl Drop for IsolatedApp {
    /// Clears this test's directory so the next test on this thread cannot inherit it: starting
    /// an engine without a fresh [`IsolatedApp`] then fails loudly instead of sharing state.
    fn drop(&mut self) {
        CURRENT_CATALOG_DIR.with(|current| *current.borrow_mut() = None);
        CURRENT_APP_DIR.with(|current| {
            let mut current = current.borrow_mut();
            if current.as_deref() == Some(self.app_dir.as_path()) {
                *current = None;
            }
        });
    }
}

/// Opens the inline skill picker and lets its search field take focus.
///
/// The picker focuses the field during the layout after it mounts, and its key handlers drop
/// keys until that focus lands. Waiting for the field's label alone can return one frame early,
/// so settle before the test starts typing or pressing arrow keys.
pub fn open_skill_picker(headless: &mut Headless) -> Result<(), String> {
    headless.wait_for("Search skill name")?;
    let _ = headless.settle();
    Ok(())
}

/// Chooses an option in a native preference Select.
pub fn select_setting(headless: &mut Headless, field: &str, option: &str) -> Result<(), String> {
    if field == "appearance" {
        headless.press(&format!("id:settings-appearance >> role:radio[{option}]"))?;
        return headless.wait_for(&format!("id:settings-appearance >> text:{option}"));
    }
    headless.press(&format!("id:settings-{field} >> role:combobox"))?;
    headless.wait_for("role:listbox")?;
    headless.press(&format!("role:option[{option}]"))?;
    headless.wait_for_gone("role:listbox", std::time::Duration::from_secs(2))?;
    headless.wait_for(&format!("id:settings-{field} >> text:{option}"))
}

/// Activates the sidebar destination or its compact archive-menu equivalent.
pub fn press_recovery_action(headless: &mut Headless, label: &str) -> Result<(), String> {
    if matches!(label, "Settings" | "设置" | "設定") {
        return headless.press("id:open-settings >> role:button");
    }
    if matches!(
        label,
        "File details"
            | "Save info (read-only)"
            | "存档信息（只读）"
            | "セーブ情報（読み取り専用）"
    ) {
        return press_file_details(headless);
    }
    if headless.screen().matches("id:nav-history")? {
        return headless.press("id:nav-history >> role:button");
    }
    headless.press("role:button[/Archive|档案|アーカイブ/]")?;
    headless.wait_for("role:menu")?;
    let escaped = label
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
        .replace('[', "\\[")
        .replace(']', "\\]")
        .replace('.', "\\.")
        .replace('*', "\\*")
        .replace('+', "\\+")
        .replace('?', "\\?")
        .replace('{', "\\{")
        .replace('}', "\\}")
        .replace('|', "\\|")
        .replace('^', "\\^")
        .replace('$', "\\$");
    headless.press(&format!("role:menuitem[/{escaped}/]"))?;
    Ok(())
}

/// Opens the selected file's details from its row in the Files destination.
pub fn press_file_details(headless: &mut Headless) -> Result<(), String> {
    headless.press("id:nav-files >> role:button")?;
    headless.wait_for("id:file-details-action")?;
    headless.press("id:file-details-action >> role:button")
}

/// Selects a file through the one document dropdown, never a row index or arrow shortcut.
pub fn select_file(headless: &mut Headless, label: &str) -> Result<(), String> {
    headless.press("role:combobox[Choose save slot]")?;
    headless.wait_for("role:listbox")?;
    headless.press(&format!("role:option[/^{label}/] >> nth=0"))?;
    Ok(())
}

/// Moves to the next catalog file through the document dropdown.
pub fn select_next_file(headless: &mut Headless) -> Result<(), String> {
    select_file(headless, "Chapter_One")
}

/// Returns to the Auto save through the document dropdown.
pub fn select_auto_file(headless: &mut Headless) -> Result<(), String> {
    select_file(headless, "Auto")
}

/// Confirms a platform alert after checking its title, without assuming button order.
pub fn answer_confirmation(
    headless: &mut Headless,
    title: &str,
    action: &str,
) -> Result<(), String> {
    headless.wait_until(
        "native confirmation is shown",
        std::time::Duration::from_secs(3),
        |screen| {
            screen
                .dialogs()
                .last()
                .is_some_and(|dialog| dialog.title.as_deref() == Some(title))
        },
    )?;
    headless.answer_dialog(nsh_testing::DialogAnswer::Press(action.to_owned()))
}

/// Waits for the selected document identity in the persistent slot selector.
pub fn wait_slot(headless: &mut Headless, name: &str) -> Result<(), String> {
    headless.wait_for(&format!("role:combobox[Choose save slot] >> text:{name}"))?;
    Ok(())
}

/// How long an assertion that observes a reactive state waits for it to land.
///
/// A starved engine can apply the update behind an input after the input call returned, so
/// reading the screen once raced it. Tests therefore poll for the expected state.
const WAIT_FOR_STATE: std::time::Duration = std::time::Duration::from_secs(10);

/// Waits until the view the selector names reports the selected accessibility state.
pub fn wait_selected(headless: &mut Headless, selector: &str, what: &str) -> Result<(), String> {
    headless.wait_until(what, WAIT_FOR_STATE, |screen| {
        screen.selected(selector) == Ok(true)
    })
}

/// Waits until the view the selector names stops reporting the selected state.
pub fn wait_deselected(headless: &mut Headless, selector: &str, what: &str) -> Result<(), String> {
    headless.wait_until(what, WAIT_FOR_STATE, |screen| {
        screen.selected(selector) == Ok(false)
    })
}

/// Waits for a mounted input to show the expected text after a reactive update.
pub fn wait_input_text(headless: &mut Headless, selector: &str, text: &str) -> Result<(), String> {
    headless.wait_until(
        &format!("{selector} to display {text:?}"),
        WAIT_FOR_STATE,
        |screen| screen.input_text(selector).ok().flatten() == Some(text),
    )
}

/// Starts the production app root at a desktop default window size.
pub fn start_headless() -> Headless {
    start_headless_at(1280.0, 840.0)
}

/// Starts the app with a desktop environment so Tab moves view focus in headless tests.
pub fn start_headless_desktop() -> Headless {
    with_isolated_app_dir(|| {
        let environment = nsh_core::platform::Environment {
            os: nsh_core::platform::Os::MacOs,
            idiom: nsh_core::platform::Idiom::Desktop,
            ..nsh_core::platform::Environment::default()
        };
        let mut headless = Headless::start(EngineConfig {
            viewport: Size::new(Points(1280.0), Points(840.0)),
            environment,
            ..EngineConfig::new(isolated_root())
        })
        .expect("headless desktop UI should start");
        headless
            .wait_for("id:app-root")
            .expect("desktop application window");
        headless
            .wait_until(
                "the main window applies its initial placement",
                WAIT_FOR_STATE,
                |screen| initial_main_placement(screen).is_some(),
            )
            .expect("desktop placement request follows its first native state");
        let initial_placement = initial_main_placement(headless.screen())
            .expect("the main window requested its initial placement");
        let main = headless
            .window_state("main")
            .expect("desktop window state is available")
            .expect("the app's main window is open");
        assert_eq!(main.placement, initial_placement);
        headless
            .wait_until(
                "the main window lays out its restored content",
                WAIT_FOR_STATE,
                |screen| app_root_has_size(screen, main.content_bounds.size),
            )
            .expect("desktop initial placement has reached the app layout");
        let requested_size = Size::new(Points(1280.0), Points(840.0));
        headless
            .set_viewport(requested_size)
            .expect("desktop fixture viewport");
        headless
            .wait_until(
                "the desktop fixture owns its requested viewport",
                WAIT_FOR_STATE,
                |screen| app_root_has_size(screen, requested_size),
            )
            .expect("desktop fixture window dimensions");
        let _ = headless.settle();
        headless
    })
}

fn initial_main_placement(screen: &Screen) -> Option<WindowPlacement> {
    let main_root = screen.commands().iter().find_map(|(root, command)| {
        let Command::Desktop(command) = command else {
            return None;
        };
        match command.as_ref() {
            DesktopCommand::OpenWindow(open) if open.options.id == "main" => Some(*root),
            _ => None,
        }
    })?;
    screen.commands().iter().find_map(|(root, command)| {
        let Command::Desktop(command) = command else {
            return None;
        };
        match command.as_ref() {
            DesktopCommand::Request(WindowRequest::SetPlacement(placement))
                if *root == main_root =>
            {
                Some(*placement)
            }
            _ => None,
        }
    })
}

fn app_root_has_size(screen: &Screen, size: Size<Points>) -> bool {
    screen.layout_nodes().iter().any(|node| {
        node.test_id.as_deref() == Some("app-root")
            && (node.bounds.size.width.0 - size.width.0).abs() < 0.5
            && (node.bounds.size.height.0 - size.height.0).abs() < 0.5
    })
}

/// Starts the production app root at an explicit logical window size.
pub fn start_headless_at(width: f32, height: f32) -> Headless {
    with_isolated_app_dir(|| {
        Headless::start(EngineConfig {
            viewport: Size::new(Points(width), Points(height)),
            ..EngineConfig::new(isolated_root())
        })
        .expect("headless UI should start")
    })
}

fn isolated_root() -> Root {
    let directory = CURRENT_CATALOG_DIR.with(|current| current.borrow().clone());
    Root::new::<fefw_ui::app::FefwSaveEditorApp>(move || fefw_ui::app::FefwSaveEditorAppProps {
        app_dir: None.into(),
        catalog_dir: directory
            .as_ref()
            .map(|directory| {
                nsh_core::prelude::SharedString::from(directory.to_string_lossy().into_owned())
            })
            .into(),
        log_error: None.into(),
    })
}
