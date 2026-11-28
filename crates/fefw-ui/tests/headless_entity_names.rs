//! Player-facing names exclude internal entity identities, including unknown catalog records.

mod support;

use nsh_testing::Headless;
use support::{IsolatedApp, WorkspaceMode};

fn assert_no_entity_identity(app: &Headless) {
    for text in app.screen().texts() {
        assert!(
            !["PID_", "JID_", "IID_", "SID_", "MJID_", "MID_", "SUPPORT_"]
                .iter()
                .any(|prefix| text.contains(prefix)),
            "canonical identity displayed: {text}"
        );
        for fragment in text.split("0x").skip(1) {
            assert!(
                fragment.chars().take_while(char::is_ascii_hexdigit).count() < 8,
                "entity hash displayed: {text}"
            );
        }
    }
}

#[test]
fn unknown_entities_and_detail_popovers_do_not_display_raw_identity() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_desktop();
    app.wait_for("Character Roster")?;
    for tab in ["Profile & Stats", "Inventory", "Skills"] {
        app.press(&format!("role:tab[{tab}]"))?;
        assert_no_entity_identity(&app);
    }
    app.press("role:button[Convoy]")?;
    app.wait_for("Storage Warehouse Operations")?;
    assert_no_entity_identity(&app);
    app.press("role:button[/^#1 /]")?;
    assert_no_entity_identity(&app);
    app.press("role:button[Flags]")?;
    app.wait_for("Flag Registry Explorer")?;
    assert_no_entity_identity(&app);
    app.press("role:button[Details] >> nth=0")?;
    app.wait_for("Flag Technical Details")?;
    assert_no_entity_identity(&app);
    app.press("role:button[Copy Details]")?;
    assert!(!app.screen().clipboard().unwrap_or_default().contains("0x"));
    Ok(())
}

#[test]
fn pending_values_hide_identity_but_preserve_item_class_and_convoy_changes() -> Result<(), String> {
    use fefw_core::domain::{CarriedItem, SaveFile};
    use fefw_ui::application::workspace::{FieldId, PendingDiff};
    use fefw_ui::state::AppState;
    use fefw_ui::views::pending_changes::pending_value_label;

    let private = tempfile::tempdir().map_err(|error| error.to_string())?;
    let mut before = SaveFile::from_bytes(support::synthetic_save_bytes(), None)
        .map_err(|error| error.to_string())?;
    let unit = before.unit_at(0).map_err(|error| error.to_string())?;
    let mut section = vec![0, 1];
    section.extend_from_slice(&u32::MAX.to_le_bytes());
    section.extend_from_slice(&[7, 1]);
    let section_end =
        fefw_core::infra::pointer::decode_ptr_usize(fefw_core::infra::endian::read_u32_le(
            &before.container().payload[unit.start + 72..unit.start + 76],
        ))
        .expect("class section pointer");
    assert_eq!(section_end - unit.start - 76, section.len());
    let mut payload = before.container().payload.clone();
    payload[unit.start + 76..section_end].copy_from_slice(&section);
    before = SaveFile::from_payload(payload).map_err(|error| error.to_string())?;
    before
        .write_carried_items(0, &[CarriedItem::forged(u32::MAX, [3; 8])])
        .map_err(|error| error.to_string())?;
    before
        .write_skill_list(0, 5, &[u32::MAX])
        .map_err(|error| error.to_string())?;
    let mut slots = before
        .convoy()
        .map_err(|error| error.to_string())?
        .expect("convoy")
        .slots;
    slots[0].item = Some(CarriedItem::forged(u32::MAX, [4; 8]));
    slots[0].qty = 2;
    before
        .replace_convoy(&slots)
        .map_err(|error| error.to_string())?;
    let mut after = before.clone();
    let unit = after.unit_at(0).map_err(|error| error.to_string())?;
    let class_value = unit.start + 76 + 1 + unit.masteries.len() * 3 + 1 + 4;
    let mut payload = after.container().payload.clone();
    payload[class_value] = 9;
    payload[class_value + 1] = 2;
    after = SaveFile::from_payload(payload).map_err(|error| error.to_string())?;
    after
        .write_carried_items(0, &[CarriedItem::forged(u32::MAX, [8; 8])])
        .map_err(|error| error.to_string())?;
    after
        .write_skill_list(0, 5, &[u32::MAX, u32::MAX - 1])
        .map_err(|error| error.to_string())?;
    slots[0].qty = 5;
    slots[0].item = Some(CarriedItem::forged(u32::MAX, [6; 8]));
    after
        .replace_convoy(&slots)
        .map_err(|error| error.to_string())?;
    // Arrange file contents before handing either session to the application owner.
    let fields = [
        "unit.items",
        "unit.classes",
        "unit.skills",
        "convoy.slot.0.item",
    ];
    let mut values = Vec::new();
    for (name, save, baseline) in [("before", before, true), ("after", after, false)] {
        let root = private.path().join(name);
        std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        std::fs::write(
            root.join("Chapter0"),
            save.to_bytes(3).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        let mut state = AppState::new_in(private.path().join(format!("{name}-app")));
        state.load_folder(root).expect("load workspace");
        let file = state.current_file_id.expect("active file");
        let record = state.unit_record_id(0).expect("first record");
        let path = state
            .workspace()
            .expect("session")
            .document(file)
            .expect("document")
            .entry()
            .path_key
            .clone();
        values.push(fields.map(|field| {
            let diff = PendingDiff {
                file_id: file,
                path_key: path.clone(),
                field_id: FieldId::new(field),
                record_id: Some(record),
                category: "unit".into(),
                entity_name: "raw identity".into(),
                field_name: field.into(),
                baseline_display: "4294967295".into(),
                current_display: "4294967294".into(),
            };
            pending_value_label(&state, &diff, baseline)
        }));
    }
    for (index, (old_fragment, new_fragment)) in [
        ("3, 3, 3", "8, 8, 8"),
        ("7", "9"),
        ("Unknown skill", "Unknown skill, Unknown skill"),
        ("× 2", "× 5"),
    ]
    .into_iter()
    .enumerate()
    {
        let field = fields[index];
        let (before, after) = (&values[0][index], &values[1][index]);
        assert!(before.contains(old_fragment), "{field}: {before}");
        assert!(after.contains(new_fragment), "{field}: {after}");
        assert_ne!(before, after, "{field} changes must remain distinguishable");
        assert!(!before.contains("4294967295") && !after.contains("4294967294"));
        assert!(!before.contains("0x") && !after.contains("0x"));
    }
    Ok(())
}
