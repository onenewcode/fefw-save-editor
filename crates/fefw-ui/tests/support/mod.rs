//! Shared deterministic fixtures for `fefw-ui` integration tests.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use fefw_assets::CatalogResolver;
use fefw_core::domain::{CONVOY_CAPACITY, CarriedItem, ConvoyAggregate, ConvoySlot, SaveFile};
use fefw_core::infra::endian::{write_u16_le, write_u32_le};
use fefw_core::infra::hash::fnv1_32;
use fefw_core::infra::pointer::encode_ptr;
use fefw_ui::config::AppConfig;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless as RawHeadless;
use tempfile::TempDir;

static ENVIRONMENT_LOCK: Mutex<()> = Mutex::new(());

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
    _lock: std::sync::MutexGuard<'static, ()>,
    _directory: TempDir,
    workspace: Option<PathBuf>,
}

impl IsolatedApp {
    /// Creates isolated application state with deterministic save files.
    pub fn new(language: &str, theme: &str, mode: WorkspaceMode) -> Self {
        let lock = ENVIRONMENT_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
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
            current_language: Some(language.to_owned()),
            theme_mode: Some(theme.to_owned()),
        };
        fs::write(
            app_dir.join("config.json"),
            serde_json::to_vec(&config).expect("configuration JSON"),
        )
        .expect("isolated configuration");

        // SAFETY: integration-test binaries serialize environment mutation.
        unsafe {
            std::env::set_var("FEFW_APP_DIR", &app_dir);
            std::env::set_var("FEFW_BACKUP_DIR", app_dir.join("backups"));
        }
        Self {
            _lock: lock,
            _directory: directory,
            workspace,
        }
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
}

/// A headless app handle whose inputs wait for the engine to fall quiet.
///
/// `Headless::press` and its siblings return once the event is dispatched, while the state an
/// input causes can land in a later batch: a test that reads `screen()` straight afterwards was
/// racing the engine, and only passed when the runner happened to be fast enough. The wrapper
/// settles after every input — the same quiet wait `Headless::wait_for` performs — so assertions
/// observe the state the input produced instead of the state before it.
pub struct Headless(RawHeadless);

impl std::ops::Deref for Headless {
    type Target = RawHeadless;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Headless {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Headless {
    /// Wraps the raw engine handle so inputs settle.
    fn new(raw: RawHeadless) -> Self {
        Self(raw)
    }

    /// Presses a view, then waits for the engine to fall quiet.
    pub fn press(&mut self, selector: &str) -> Result<(), String> {
        self.0.press(selector)?;
        self.0.settle();
        Ok(())
    }

    /// Presses keys, then waits for the engine to fall quiet.
    pub fn press_key(&mut self, keys: &str) -> Result<(), String> {
        self.0.press_key(keys)?;
        self.0.settle();
        Ok(())
    }

    /// Types into a field, then waits for the engine to fall quiet.
    pub fn type_text(&mut self, selector: &str, text: &str) -> Result<(), String> {
        self.0.type_text(selector, text)?;
        self.0.settle();
        Ok(())
    }

    /// Clears a field, then waits for the engine to fall quiet.
    pub fn clear(&mut self, selector: &str) -> Result<(), String> {
        self.0.clear(selector)?;
        self.0.settle();
        Ok(())
    }

    /// Scrolls a view, then waits for the engine to fall quiet.
    pub fn scroll(
        &mut self,
        selector: &str,
        distance: nsh_core::geometry::Points,
    ) -> Result<(), String> {
        self.0.scroll(selector, distance)?;
        self.0.settle();
        Ok(())
    }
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

/// Starts the production app root at a desktop default window size.
pub fn start_headless() -> Headless {
    start_headless_at(1280.0, 840.0)
}

/// Starts the app with a desktop environment so Tab moves view focus in headless tests.
pub fn start_headless_desktop() -> Headless {
    let environment = nsh_core::platform::Environment {
        os: nsh_core::platform::Os::MacOs,
        idiom: nsh_core::platform::Idiom::Desktop,
        ..nsh_core::platform::Environment::default()
    };
    Headless::new(
        RawHeadless::start(EngineConfig {
            viewport: Size::new(Points(1280.0), Points(840.0)),
            environment,
            ..EngineConfig::new(Root::of::<fefw_ui::app::FefwSaveEditorApp>())
        })
        .expect("headless desktop UI should start"),
    )
}

/// Starts the production app root at an explicit logical window size.
pub fn start_headless_at(width: f32, height: f32) -> Headless {
    Headless::new(
        RawHeadless::start(EngineConfig {
            viewport: Size::new(Points(width), Points(height)),
            ..EngineConfig::new(Root::of::<fefw_ui::app::FefwSaveEditorApp>())
        })
        .expect("headless UI should start"),
    )
}
