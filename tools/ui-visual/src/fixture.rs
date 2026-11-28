//! Disposable workspaces for native visual inspection of the real editor.

use std::error::Error;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use fefw_assets::CatalogResolver;
use fefw_core::domain::SaveFile;
use fefw_core::domain::convoy::{CONVOY_CAPACITY, ConvoyAggregate, ConvoySlot};
use fefw_core::domain::flag_registry::FlagMap;
use fefw_core::domain::unit::CarriedItem;
use fefw_core::infra::endian::{write_u16_le, write_u32_le};
use fefw_core::infra::hash::{fnv1_32, id_hash};
use fefw_core::infra::pointer::encode_ptr;
use fefw_ui::application::workspace::NumericField;
use fefw_ui::config::AppConfig;
use fefw_ui::state::AppState;
use tempfile::TempDir;

#[path = "fixture_catalog.rs"]
mod fixture_catalog;

/// Owns every mutable file used by one mounted visual editor.
#[derive(Debug)]
pub(crate) struct Fixture {
    directory: TempDir,
    app_dir: PathBuf,
    catalog_dir: Option<PathBuf>,
}

/// A fixture setup failure, with the original cause preserved when available.
#[derive(Debug)]
pub(crate) struct FixtureError {
    message: String,
    source: Option<Box<dyn Error + Send + Sync>>,
}

impl FixtureError {
    fn message(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: None,
        }
    }

    fn caused_by(message: impl Into<String>, source: impl Error + Send + Sync + 'static) -> Self {
        Self {
            message: message.into(),
            source: Some(Box::new(source)),
        }
    }
}

impl fmt::Display for FixtureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(source) = &self.source {
            write!(f, ": {source}")?;
        }
        Ok(())
    }
}

impl Error for FixtureError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source.as_deref().map(|source| source as &dyn Error)
    }
}

impl Fixture {
    /// Creates a private fixture without changing process environment or user preferences.
    ///
    /// `copy:<path>` and `copy` with `save_dir` copy a source directory before opening it.
    /// The returned owner must outlive the editor so its temporary files remain available.
    ///
    /// # Errors
    ///
    /// Rejects unknown options, unavailable catalogs, invalid saves, links/special files in
    /// copied folders, and any filesystem or workspace-history failure.
    pub(crate) fn prepare(
        kind: &str,
        language: &str,
        theme: &str,
        save_dir: Option<&Path>,
    ) -> Result<Self, FixtureError> {
        if !matches!(language, "en-US" | "zh-CN" | "ja-JP") {
            return Err(FixtureError::message(format!(
                "unsupported visual locale {language:?}"
            )));
        }
        if !matches!(theme, "light" | "dark" | "system") {
            return Err(FixtureError::message(format!(
                "unsupported visual theme {theme:?}"
            )));
        }
        let source = if let Some(path) = kind.strip_prefix("copy:") {
            if path.is_empty() || save_dir.is_some() {
                return Err(FixtureError::message(
                    "copy:<path> needs one nonempty source path, without saveDir",
                ));
            }
            Some(Path::new(path))
        } else if kind == "copy" {
            Some(save_dir.ok_or_else(|| FixtureError::message("copy needs saveDir"))?)
        } else {
            if !matches!(kind, "welcome" | "studio" | "rich" | "catalog") || save_dir.is_some() {
                return Err(FixtureError::message(format!(
                    "unknown fixture {kind:?}, or saveDir supplied without copy"
                )));
            }
            None
        };

        let directory = tempfile::Builder::new()
            .prefix("fefw-visual-")
            .tempdir()
            .map_err(|error| FixtureError::caused_by("create visual workspace", error))?;
        let app_dir = directory.path().join("app");
        create_dir(&app_dir)?;
        let saves = directory.path().join("saves");
        let catalog_dir = (kind == "catalog").then(|| directory.path().join("catalog"));
        if let Some(source) = source {
            reject_recursive_source(source, directory.path())?;
            copy_directory(source, &saves)?;
        } else if let Some(catalog_dir) = &catalog_dir {
            fixture_catalog::build(catalog_dir, &saves)?;
        } else if kind != "welcome" {
            create_dir(&saves)?;
            build_studio(&saves)?;
        }

        // Configuration contains only paths in this owner's directory. In particular, no
        // recent-folder list from a copied real workspace can escape this private tree.
        let config = AppConfig {
            last_game_folder: (kind != "welcome").then(|| saves.clone()),
            recent_folders: Vec::new(),
            current_language: Some(language.to_owned()),
            theme_mode: Some(theme.to_owned()),
            window_placement: None,
            roster_width: None,
        };
        let config_bytes = serde_json::to_vec_pretty(&config)
            .map_err(|error| FixtureError::caused_by("encode fixture configuration", error))?;
        write_file(&app_dir.join("config.json"), &config_bytes)?;

        if kind != "welcome" {
            let mut state = AppState::new_in_with_catalog(app_dir.clone(), catalog_dir.clone());
            state.load_folder(saves).map_err(|message| {
                FixtureError::message(format!("open fixture workspace: {message}"))
            })?;
            if kind == "rich" {
                seed_history(&mut state)?;
            }
        }

        Ok(Self {
            directory,
            app_dir,
            catalog_dir,
        })
    }

    /// Returns the directory to inject into `FefwSaveEditorApp` before it initializes.
    pub(crate) fn app_dir(&self) -> &Path {
        debug_assert!(self.app_dir.starts_with(self.directory.path()));
        &self.app_dir
    }

    pub(crate) fn catalog_dir(&self) -> Option<&Path> {
        self.catalog_dir.as_deref()
    }
}

fn create_dir(path: &Path) -> Result<(), FixtureError> {
    fs::create_dir_all(path).map_err(|error| {
        FixtureError::caused_by(format!("create directory {}", path.display()), error)
    })
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), FixtureError> {
    fs::write(path, bytes)
        .map_err(|error| FixtureError::caused_by(format!("write {}", path.display()), error))
}

fn reject_recursive_source(source: &Path, target: &Path) -> Result<(), FixtureError> {
    let source = source.canonicalize().map_err(|error| {
        FixtureError::caused_by(format!("resolve copy source {}", source.display()), error)
    })?;
    let target = target.canonicalize().map_err(|error| {
        FixtureError::caused_by(
            format!("resolve temporary directory {}", target.display()),
            error,
        )
    })?;
    for ancestor in target.ancestors() {
        // Canonical spelling can retain a case alias on macOS. Compare directory
        // identity so enumeration cannot discover and recursively copy our own tree.
        if same_file::is_same_file(&source, ancestor).map_err(|error| {
            FixtureError::caused_by(
                format!(
                    "compare copy source {} with {}",
                    source.display(),
                    ancestor.display()
                ),
                error,
            )
        })? {
            return Err(FixtureError::message(
                "copy source contains the temporary destination; choose the save folder itself",
            ));
        }
    }
    Ok(())
}

fn copy_directory(source: &Path, destination: &Path) -> Result<(), FixtureError> {
    let metadata = fs::symlink_metadata(source).map_err(|error| {
        FixtureError::caused_by(format!("inspect copy source {}", source.display()), error)
    })?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(FixtureError::message(format!(
            "copy source must be a directory, not a link: {}",
            source.display()
        )));
    }
    create_dir(destination)?;
    let mut entries = fs::read_dir(source)
        .map_err(|error| {
            FixtureError::caused_by(format!("read copy source {}", source.display()), error)
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| {
            FixtureError::caused_by(format!("enumerate copy source {}", source.display()), error)
        })?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let target = destination.join(entry.file_name());
        let kind = entry.file_type().map_err(|error| {
            FixtureError::caused_by(format!("inspect {}", path.display()), error)
        })?;
        if kind.is_dir() {
            copy_directory(&path, &target)?;
        } else if kind.is_file() {
            // Copy bytes, not links or permissions: a read-only source can still be edited
            // in the temporary workspace, and no hard link can write back to the source.
            let bytes = fs::read(&path).map_err(|error| {
                FixtureError::caused_by(format!("read {}", path.display()), error)
            })?;
            write_file(&target, &bytes)?;
        } else {
            return Err(FixtureError::message(format!(
                "copy refuses symbolic links and special files: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn seed_history(state: &mut AppState) -> Result<(), FixtureError> {
    for gold in [46_000, 58_500, 72_000] {
        state
            .apply_numeric_edits(&[(NumericField::Gold, gold)])
            .map_err(|error| FixtureError::message(format!("seed history edit: {error}")))?;
        state
            .save_all()
            .map_err(|error| FixtureError::caused_by("save fixture", error))?;
        if state.is_dirty() {
            return Err(FixtureError::message("seed history save left dirty state"));
        }
    }
    let history = state
        .history_repo
        .as_ref()
        .ok_or_else(|| FixtureError::message("fixture has no history repository"))?;
    let versions = history
        .list_versions()
        .map_err(|error| FixtureError::caused_by("read seeded history", error))?;
    if versions.len() != 4 {
        return Err(FixtureError::message(format!(
            "expected baseline and three history versions, found {}",
            versions.len()
        )));
    }
    Ok(())
}

/// A compact builder for the documented binary format, independent of test exporters.
#[derive(Default)]
struct Payload {
    bytes: Vec<u8>,
    blocks: Vec<(&'static str, usize)>,
}

impl Payload {
    fn node(&mut self, body: &[u8]) -> usize {
        let start = self.bytes.len();
        self.bytes.extend_from_slice(&[0; 4]);
        self.bytes.extend_from_slice(body);
        self.finish_node(start);
        start
    }

    fn finish_node(&mut self, start: usize) {
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        let end = self.bytes.len();
        write_u32_le(&mut self.bytes[start..start + 4], encode_ptr(end, 0));
    }

    fn finish(mut self) -> Result<SaveFile, FixtureError> {
        let table = self.bytes.len();
        let count = u8::try_from(self.blocks.len())
            .map_err(|error| FixtureError::caused_by("too many fixture blocks", error))?;
        for (name, start) in self.blocks {
            self.bytes
                .extend_from_slice(&fnv1_32(name.as_bytes()).to_le_bytes());
            self.bytes
                .extend_from_slice(&encode_ptr(start, 0).to_le_bytes());
        }
        write_u32_le(&mut self.bytes[..4], encode_ptr(table, count));
        SaveFile::from_payload(self.bytes)
            .map_err(|error| FixtureError::caused_by("parse synthetic save", error))
    }
}

fn build_studio(directory: &Path) -> Result<(), FixtureError> {
    // Identity order is deliberately independent of the requested UI locale.
    let mut catalog = CatalogResolver::new();
    catalog
        .load_active_language("en")
        .map_err(|error| FixtureError::caused_by("load fixture catalog", error))?;
    let save = synthetic_save(&catalog)?;
    let bytes = save
        .to_bytes(3)
        .map_err(|error| FixtureError::caused_by("serialize synthetic save", error))?;
    create_dir(&directory.join("nested"))?;
    for path in [
        "Auto",
        "Chapter_One",
        "Chapter_Two",
        "nested/Route_Ism",
        "Global",
    ] {
        write_file(&directory.join(path), &bytes)?;
    }
    write_file(
        &directory.join("Read_Only"),
        b"Visual fixture: preserved auxiliary file with no editable save fields.\n",
    )?;
    Ok(())
}

fn synthetic_save(catalog: &CatalogResolver) -> Result<SaveFile, FixtureError> {
    let mut units = catalog.character_choices();
    units.sort_by_key(|unit| unit.hash);
    let mut classes = catalog.class_choices();
    classes.sort_by_key(|class| class.hash);
    let mut named_items: Vec<_> = catalog
        .known_item_ids()
        .iter()
        .copied()
        .filter(|id| {
            catalog
                .item_info(*id)
                .is_some_and(|item| !item.name.is_empty() && !item.name.contains('\n'))
        })
        .collect();
    named_items.sort_unstable();
    let mut regular_items: Vec<_> = named_items
        .iter()
        .copied()
        .filter(|id| {
            catalog
                .item_capability(*id)
                .is_some_and(|item| item.kind.is_equipment())
        })
        .take(72)
        .collect();
    // Older catalog releases carry only display names and report every kind as
    // Other. Keep those identities useful for visual inspection without inventing
    // equipment rules: the real UI shows their regular slots as unknown/read-only.
    if regular_items.len() < 8 {
        regular_items = named_items.iter().copied().take(72).collect();
    }
    let stacks: Vec<_> = named_items
        .into_iter()
        .filter(|id| !regular_items.contains(id))
        .filter(|id| {
            catalog
                .item_capability(*id)
                .is_some_and(|item| !item.kind.is_equipment())
        })
        .take(12)
        .collect();
    let mut skills: Vec<_> = catalog
        .known_skill_ids()
        .iter()
        .copied()
        .filter(|id| {
            catalog.skill_info(*id).is_some_and(|skill| {
                skill.sid.starts_with("SID_")
                    && !skill.sid.is_ascii()
                    && !skill.name.is_empty()
                    && !skill.name.contains('\n')
                    && skill.name != skill.sid
            })
        })
        .collect();
    skills.sort_unstable();
    let mut supports: Vec<_> = catalog.support_point_hashes().iter().copied().collect();
    supports.sort_unstable();
    if units.len() < 36
        || classes.is_empty()
        || regular_items.len() < 8
        || stacks.len() < 12
        || skills.len() < 16
        || supports.len() < 96
    {
        return Err(FixtureError::message(format!(
            "fixture catalog needs 36 playable characters, classes, 8 regular-slot items, 12 stack items, 16 native skills and 96 supports; found {}/{}/{}/{}/{}/{}",
            units.len(),
            classes.len(),
            regular_items.len(),
            stacks.len(),
            skills.len(),
            supports.len()
        )));
    }

    let mut payload = Payload {
        bytes: vec![0; 4],
        ..Payload::default()
    };
    let header = payload.node(&[0; 28]);
    payload.bytes[header + 12..header + 16].copy_from_slice(&[15, 2, 1, 1]);
    payload.blocks.push(("Header", header));

    let pool = payload.bytes.len();
    payload.bytes.extend_from_slice(&[0; 8]);
    write_u16_le(&mut payload.bytes[pool + 6..pool + 8], 36);
    for (index, unit) in (0_u8..36).zip(&units) {
        append_unit(
            &mut payload,
            index,
            unit.hash,
            classes[usize::from(index) % classes.len()].hash,
            &regular_items,
            &skills,
        );
    }
    payload.finish_node(pool);
    payload.blocks.push(("UnitPool", pool));

    let mut slots = vec![ConvoySlot::empty(); CONVOY_CAPACITY];
    for (index, slot) in slots.iter_mut().take(72).enumerate() {
        *slot = ConvoySlot::new(
            1,
            CarriedItem::normal(regular_items[index % regular_items.len()]),
        );
    }
    for (index, id) in (0_u16..12).zip(&stacks) {
        slots[999 + usize::from(index)] = ConvoySlot::new(12 + index, CarriedItem::normal(*id));
    }
    let transporter = payload.node(&ConvoyAggregate::serialize_slots(&slots));
    payload.blocks.push(("Transporter", transporter));

    let user_data = payload.bytes.len();
    payload.bytes.extend_from_slice(&[0; 32]);
    payload.bytes[user_data + 4] = 23;
    payload.bytes[user_data + 7..user_data + 10].copy_from_slice(&[1, 2, 8]);
    write_u32_le(&mut payload.bytes[user_data + 10..user_data + 14], 32_500);
    write_u32_le(&mut payload.bytes[user_data + 14..user_data + 18], 1_200);
    write_u32_le(&mut payload.bytes[user_data + 19..user_data + 23], 360);
    for (index, hash) in (0_u32..96).zip(supports) {
        payload.bytes.extend_from_slice(&hash.to_le_bytes());
        let points = index % 9 * 400;
        payload.bytes.extend_from_slice(&points.to_le_bytes());
        payload.bytes.extend_from_slice(&0_u32.to_le_bytes());
    }
    let mut flags = FlagMap {
        map_index: 0,
        start: 0,
        flags: Vec::new(),
    };
    let mut known_flags: Vec<_> = catalog
        .support_pairs()
        .iter()
        .flat_map(|pair| pair.flags.values().copied())
        .collect();
    known_flags.sort_unstable();
    known_flags.dedup();
    for (index, hash) in known_flags.into_iter().take(72).enumerate() {
        flags.add_flag(hash, i32::from(index % 3 == 0));
    }
    flags.add_flag(id_hash("機能開放_鍛冶屋"), 1);
    flags.add_flag(id_hash("状況_VisualFixture"), 12);
    let body = flags
        .serialize_body()
        .map_err(|error| FixtureError::caused_by("serialize fixture flags", error))?;
    payload.node(&body);
    payload.finish_node(user_data);
    payload.blocks.push(("GameUserData", user_data));
    payload.finish()
}

fn append_unit(
    payload: &mut Payload,
    index: u8,
    pid: u32,
    jid: u32,
    regular_items: &[u32],
    skills: &[u32],
) {
    let start = payload.bytes.len();
    payload.bytes.resize(start + 76, 0);
    write_u16_le(&mut payload.bytes[start + 4..start + 6], 36);
    write_u16_le(&mut payload.bytes[start + 8..start + 10], 3);
    write_u32_le(&mut payload.bytes[start + 10..start + 14], pid);
    write_u32_le(&mut payload.bytes[start + 14..start + 18], jid);
    let level = 12 + index % 24;
    payload.bytes[start + 59] = level;
    write_u16_le(
        &mut payload.bytes[start + 60..start + 62],
        (u16::from(level) - 1) * 100 + 40,
    );
    payload.bytes[start + 64] = 28 + level;
    payload.bytes[start + 66] = 2;
    payload.bytes[start + 67] = 3;
    for stat in 0_u8..9 {
        let value = 4 + u16::from((index + stat) % 18);
        write_u16_le(
            &mut payload.bytes[start + 37 + usize::from(stat) * 2..],
            value,
        );
    }
    payload.bytes.push(13);
    for discipline in 0_u8..13 {
        payload.bytes.push(discipline);
        payload
            .bytes
            .extend_from_slice(&(220 + u16::from(discipline) * 60).to_le_bytes());
    }
    payload.bytes.push(1);
    payload.bytes.extend_from_slice(&jid.to_le_bytes());
    payload.bytes.extend_from_slice(&[1, 0]);
    payload
        .bytes
        .resize(payload.bytes.len().next_multiple_of(4), 0);
    let section = payload.bytes.len();
    write_u32_le(
        &mut payload.bytes[start + 72..start + 76],
        encode_ptr(section, 0),
    );
    payload
        .bytes
        .extend_from_slice(&[255, 255, 255, 255, 0, 0, 0, 0]);
    let mut inventory = Vec::new();
    for offset in 0..3 {
        CarriedItem::normal(regular_items[(usize::from(index) + offset) % regular_items.len()])
            .write_to(&mut inventory);
    }
    payload.node(&inventory);
    for (count, ids) in [
        (2, &skills[..2]),
        (2, &skills[2..4]),
        (1, &skills[4..5]),
        (1, &skills[5..6]),
        (1, &skills[6..7]),
        (16, &skills[..16]),
    ] {
        let mut body = vec![0, count, 0, 0];
        for id in ids {
            body.push(0x43);
            body.extend_from_slice(&id.to_le_bytes());
        }
        payload.node(&body);
    }
    payload.finish_node(start);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_instances_keep_configuration_and_lifetimes_separate() {
        let a = Fixture::prepare("welcome", "en-US", "light", None).expect("first fixture");
        let b = Fixture::prepare("welcome", "ja-JP", "dark", None).expect("second fixture");
        assert_ne!(a.app_dir(), b.app_dir());
        let a_path = a.app_dir().to_path_buf();
        let config: serde_json::Value =
            serde_json::from_slice(&fs::read(b.app_dir().join("config.json")).expect("config"))
                .expect("JSON");
        assert_eq!(config["current_language"], "ja-JP");
        assert!(config.get("last_game_folder").is_none());
        drop(a);
        assert!(!a_path.exists());
        assert!(b.app_dir().join("config.json").is_file());
    }

    #[test]
    fn rich_fixture_round_trips_and_publishes_real_history() {
        let fixture = Fixture::prepare("rich", "en-US", "system", None).expect("rich fixture");
        let mut state = AppState::new_in(fixture.app_dir().to_path_buf());
        state.load_folder(fixture.directory.path().join("saves")).expect("load rich fixture");
        assert_eq!(state.workspace().expect("workspace").documents().len(), 5);
        assert!(
            state
                .workspace()
                .expect("workspace")
                .documents()
                .iter()
                .any(|document| document.entry().display_path == "Read_Only"
                    && !document.entry().capability.is_domain_editable())
        );
        let save = state.active_save().expect("active save");
        assert!(save.container().verify().is_empty(), "checksums");
        assert_eq!(save.units().expect("units").len(), 36);
        assert_eq!(
            save.convoy().expect("convoy").expect("present").slots.len(),
            1329
        );
        assert!(
            save.flags()
                .maps
                .iter()
                .map(|map| map.flags.len())
                .sum::<usize>()
                >= 72
        );
        let catalog = &state.catalog;
        assert_eq!(
            save.supports(catalog.support_point_hashes())
                .expect("supports")
                .entries
                .len(),
            96
        );
        assert_eq!(state.current_gold(), 72_000);
        let history = state.history_repo.as_ref().expect("history");
        assert!(history.history_dir().starts_with(fixture.app_dir()));
        assert!(history.history_dir().join("history.redb").is_file());
        assert_eq!(history.list_versions().expect("versions").len(), 4);
        assert!(!state.is_dirty());

        // Picker edits resize sections; proving fixed-width fields parse would not
        // establish that this synthesized pointer graph supports those interactions.
        let mut edited = save.clone();
        edited
            .write_carried_items(0, &[])
            .expect("resize inventory");
        edited
            .write_skill_list(0, 5, &[])
            .expect("resize learned skills");
        edited
            .new_unit(
                0,
                id_hash("PID_VisualFixture_Extra"),
                save.unit_at(0).expect("first unit").active_class,
            )
            .expect("add unit through splice");
        edited
            .replace_convoy(&[])
            .expect("clear convoy through splice");
        let reparsed = SaveFile::from_bytes(edited.to_bytes(3).expect("serialize edits"), None)
            .expect("read edited fixture");
        assert_eq!(reparsed.unit_count(), 37);
        assert!(reparsed.unit_at(0).expect("edited unit").items.is_empty());
        assert!(
            reparsed
                .convoy()
                .expect("edited convoy")
                .expect("present")
                .slots
                .iter()
                .all(ConvoySlot::is_empty)
        );

        let snapshot = state.active_file_snapshot().expect("real UI read model");
        let convoy = snapshot.convoy.expect("projected convoy");
        assert!(
            convoy.slots[999..1011]
                .iter()
                .all(|slot| slot.write_capability.allows_write()),
            "unique fixed-home observations must supply writable stack controls"
        );
        for slot in &convoy.slots[..72] {
            if slot.stackability.is_unknown() {
                assert!(!slot.write_capability.allows_write());
            }
        }
        let target = convoy.slots[999]
            .existing_target
            .clone()
            .expect("clear target");
        state
            .submit_editor_intent(
                fefw_ui::application::workspace::EditorIntent::remove_inventory(
                    target,
                ),
            )
            .expect("the real clear command accepts a fixed stack");
        assert_eq!(
            state
                .active_file_snapshot()
                .expect("updated snapshot")
                .convoy
                .expect("updated convoy")
                .slots[999]
                .quantity,
            0,
        );
    }

    #[test]
    fn copied_workspace_edits_and_backups_never_change_source_bytes() {
        let original = Fixture::prepare("studio", "en-US", "light", None).expect("source");
        let source = original.directory.path().join("saves");
        fs::write(source.join("Auto.bak"), b"original backup").expect("source backup");
        let original_auto = fs::read(source.join("Auto")).expect("original Auto");
        let copy = Fixture::prepare("copy", "en-US", "light", Some(&source)).expect("copy");
        let mut state = AppState::new_in(copy.app_dir().to_path_buf());
        state.load_folder(copy.directory.path().join("saves")).expect("load copied fixture");
        state
            .apply_numeric_edits(&[(NumericField::Gold, 900)])
            .expect("edit copy");
        state.save_all().expect("save copy");
        assert!(!state.is_dirty());
        assert_eq!(state.current_gold(), 900);
        assert_eq!(
            fs::read(source.join("Auto")).expect("source unchanged"),
            original_auto
        );
        assert_eq!(
            fs::read(source.join("Auto.bak")).expect("backup unchanged"),
            b"original backup"
        );
        assert_eq!(
            fs::read(copy.directory.path().join("saves/Auto.bak")).expect("backup copied"),
            b"original backup"
        );
        assert!(
            copy.directory
                .path()
                .join("saves/nested/Route_Ism")
                .is_file()
        );
        assert!(copy.directory.path().join("saves/Global").is_file());
    }

    #[test]
    fn invalid_options_fail_before_opening_a_workspace() {
        for (kind, lang, theme) in [
            ("missing", "en-US", "light"),
            ("welcome", "fr-FR", "light"),
            ("welcome", "en-US", "invalid"),
            ("copy:", "en-US", "light"),
            ("copy", "en-US", "light"),
        ] {
            assert!(
                Fixture::prepare(kind, lang, theme, None).is_err(),
                "{kind}/{lang}/{theme}"
            );
        }
    }

    #[test]
    fn copy_refuses_a_source_that_contains_the_temporary_destination() {
        let temp_root = std::env::temp_dir();
        let error = Fixture::prepare("copy", "en-US", "light", Some(&temp_root))
            .expect_err("copying the temporary root must not recurse into itself");
        assert!(
            error
                .to_string()
                .contains("contains the temporary destination")
        );
    }

    #[test]
    fn recursive_copy_guard_checks_directory_identity_before_traversal() {
        let root = tempfile::tempdir().expect("guard test root");
        let source = root.path().join("Original");
        let target = source.join("child");
        fs::create_dir_all(&target).expect("nested temporary destination");
        fs::write(source.join("Auto"), b"original save").expect("original save");
        let assert_rejected = |alias: &Path| {
            let error = reject_recursive_source(alias, &target).expect_err("recursive source");
            assert!(
                error
                    .to_string()
                    .contains("contains the temporary destination")
            );
            assert!(
                fs::read_dir(&target)
                    .expect("untouched target")
                    .next()
                    .is_none()
            );
            assert_eq!(
                fs::read(source.join("Auto")).expect("untouched source"),
                b"original save"
            );
        };
        assert_rejected(&source);
        let case_alias = root.path().join("original");
        if case_alias.exists() {
            assert_rejected(&case_alias);
        }
        #[cfg(unix)]
        {
            let link = root.path().join("source-link");
            std::os::unix::fs::symlink(&source, &link).expect("source directory alias");
            assert_rejected(&link);
        }
        let separate = root.path().join("separate");
        fs::create_dir(&separate).expect("separate source");
        reject_recursive_source(&separate, &target).expect("disjoint source is allowed");
        let missing = root.path().join("missing");
        assert!(reject_recursive_source(&missing, &target).is_err());
        assert!(reject_recursive_source(&source, &missing).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn copy_rejects_symlinks_and_special_files() {
        use std::os::unix::fs::symlink;
        use std::os::unix::net::UnixListener;
        let root = tempfile::tempdir().expect("root");
        let source = root.path().join("source");
        fs::create_dir(&source).expect("source");
        symlink(root.path(), source.join("escape")).expect("symlink");
        assert!(copy_directory(&source, &root.path().join("copy1")).is_err());
        fs::remove_file(source.join("escape")).expect("remove link");
        let _socket = UnixListener::bind(source.join("socket")).expect("socket");
        assert!(copy_directory(&source, &root.path().join("copy2")).is_err());
    }
}
