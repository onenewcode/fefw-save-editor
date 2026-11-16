//! Cross-platform headless domain-editor interaction contracts.

mod support;

use support::{IsolatedApp, WorkspaceMode, start_headless};

#[test]
fn unit_lifecycle_numeric_stats_and_mastery_actions_publish() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    // The add flow only offers characters that exist in the game catalog: open the dialog,
    // narrow the playable cast, pick a real character and a real class, then confirm.
    headless.press("role:button[Add Character…]")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.type_text("Search character name…", "Leda")?;
    headless.press("role:button[Leda]")?;
    headless.type_text("Search class name…", "Hunter")?;
    headless.press("role:button[Hunter]")?;
    headless.press("role:dialog[Add Character] >> role:button[Add Character]")?;
    headless.wait_for("text:/Added Leda to the roster/")?;
    headless.wait_for("3 units")?;
    headless.wait_for("text:/Lv.1 Hunter/")?;
    // The fresh record must not inherit the template's arts, skills, masteries, or items.
    headless.wait_for("0 entries")?;
    headless.wait_for("text:/no combat arts or passive skills/")?;
    assert!(
        !headless.screen().matches("role:button[Max All (S+)]")?,
        "a fresh character has no mastery rows to maximize"
    );

    // A character identity is unique: once Leda exists, the picker no longer offers her.
    headless.press("role:button[Add Character…]")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.type_text("Search character name…", "Leda")?;
    assert!(
        !headless.screen().matches("role:button[Leda]")?,
        "an identity already present in the file must not be offered again"
    );
    headless.press("role:dialog[Add Character] >> role:button[Cancel]")?;
    headless.wait_for("3 units")?;

    headless.clear("label:Level")?;
    headless.type_text("label:Level", "17")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_for("Unsaved Changes")?;

    // The dense desktop layout keeps stats and masteries on screen together, so both
    // batches are reachable without switching views.
    headless.press("role:button[All Gained +50 (God Mode)]")?;
    headless.wait_for("text:/All gained stats were set to 50/")?;
    headless.press("role:button[Reset Gained to 0]")?;
    headless.wait_for("Reset Gained Stats Confirmation")?;
    headless.press(
        "role:dialog[Reset Gained Stats Confirmation] >> role:button[Reset Gained to 0] >> nth=0",
    )?;
    headless.wait_for("text:/All gained stats were reset/")?;

    // Master the loaded unit, not the fresh blank one: switch back to an existing record first.
    headless.press("role:button[/^#01 /]")?;
    headless.wait_for("role:button[Max All (S+)]")?;
    headless.press("role:button[Max All (S+)]")?;
    headless.wait_for("text:/All masteries were set to maximum/")?;

    headless.press("role:button[Delete Unit…]")?;
    headless.wait_for("Delete Unit Confirmation")?;
    headless.press("role:dialog[Delete Unit Confirmation] >> role:button[Cancel] >> nth=0")?;
    headless.wait_for("3 units")?;
    Ok(())
}

#[test]
fn convoy_search_filter_pagination_quantity_repair_and_clear_are_operational() -> Result<(), String>
{
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Convoy Storage]")?;
    headless.wait_for("Convoy Storage Warehouse")?;
    headless.wait_for("Page 1 of 27")?;
    headless.press("role:button[Next]")?;
    headless.wait_for("Page 2 of 27")?;
    headless.press("role:button[First]")?;
    headless.wait_for("Page 1 of 27")?;

    headless.type_text("Search item name, tag, or #slot…", "#1")?;
    headless.wait_for("text:/Showing/")?;
    headless.press("role:radio[Swords]")?;
    assert!(headless.screen().selected("role:radio[Swords]")?);
    headless.wait_for("No convoy slots match the current filter or search.")?;
    headless.press("role:radio[All] >> nth=0")?;

    headless.clear("label:Quantity (1–99) 1")?;
    headless.type_text("label:Quantity (1–99) 1", "42")?;
    headless.submit("label:Quantity (1–99) 1")?;
    headless.wait_for("text:/Slot #1 quantity updated/")?;
    headless.press("role:button[Max All Quantities (99x)]")?;
    headless.wait_for("text:/All convoy quantities are now 99/")?;
    headless.press("role:button[Auto-Repair & Defragment]")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.press("role:button[Clear] >> nth=0")?;
    headless.wait_for("text:/The change was applied/")?;
    Ok(())
}

#[test]
fn economy_currency_presets_and_campaign_controls_are_operational() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Treasury & Rules]")?;
    headless.wait_for("Treasury & Game Currencies")?;

    headless.press("role:button[Max All Currencies]")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.press("role:button[+10,000]")?;
    headless.wait_for("text:/The change was applied/")?;

    headless.press("role:radio[Hard]")?;
    assert!(headless.screen().selected("role:radio[Hard]")?);
    headless.press("role:radio[Classic (Permadeath on Defeat)]")?;
    assert!(
        headless
            .screen()
            .selected("role:radio[Classic (Permadeath on Defeat)]")?
    );
    headless.clear("label:Campaign Playthrough")?;
    headless.type_text("label:Campaign Playthrough", "7")?;
    headless.submit("label:Campaign Playthrough")?;
    headless.wait_for("text:/The change was applied/")?;
    assert_eq!(
        headless.screen().input_text("label:Campaign Playthrough")?,
        Some("7")
    );
    Ok(())
}

#[test]
fn supports_and_flags_expose_working_search_filters_and_actions() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for("Social Relationship Matrix")?;
    headless.type_text("Search character names (e.g., Dimitri, Byleth)…", "Dimitri")?;
    headless.press("role:radio[S Rank] >> nth=0")?;
    assert!(headless.screen().selected("role:radio[S Rank] >> nth=0")?);
    headless.press("role:button[Max All Affinity Points (3200)]")?;
    headless.press("role:button[Unlock All C/B/A/S Conversations]")?;

    headless.press("role:button[Flag Registry]")?;
    headless.wait_for("Game Flag Registry")?;
    headless.type_text("Search flag name or 0xHash…", "ABCD")?;
    headless.press("role:radio[Met] >> nth=0")?;
    assert!(headless.screen().selected("role:radio[Met] >> nth=0")?);
    headless.press("role:radio[All] >> nth=0")?;
    headless.press("role:button[Toggle] >> nth=0")?;
    headless.wait_for("text:/The change was applied/")?;
    Ok(())
}

#[test]
fn support_points_edit_uses_stable_pair_and_persists_after_save() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut catalog = fefw_assets::CatalogResolver::new();
    catalog
        .load_active_language("en")
        .map_err(|error| error.to_string())?;
    let hashes: std::collections::HashSet<u32> =
        catalog.support_point_hashes().iter().copied().collect();
    let mut sorted_hashes: Vec<u32> = hashes.iter().copied().collect();
    sorted_hashes.sort_unstable();
    let target_hash = sorted_hashes[0];
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for("Social Relationship Matrix")?;
    let label = "label:/Points/ >> nth=0";
    headless.wait_for(label)?;
    headless.clear(label)?;
    headless.type_text(label, "1234")?;
    headless.submit(label)?;
    headless.wait_for("text:/Support points applied to pending changes/")?;
    headless.wait_for("Unsaved Changes")?;
    headless.press("role:button[Save File]")?;
    headless.wait_for("text:/version #2/")?;

    let saved = fefw_core::domain::SaveFile::from_file(
        app.workspace().expect("synthetic workspace").join("Auto"),
    )
    .map_err(|error| error.to_string())?;
    let matrix = saved
        .supports(&hashes)
        .ok_or_else(|| "saved support matrix is missing".to_string())?;
    assert_eq!(matrix.entries[&target_hash].points, 1234);
    Ok(())
}

#[test]
fn support_numeric_draft_commits_on_enter_only_not_tab() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for("Social Relationship Matrix")?;
    let input = "label:/Points/ >> nth=0";
    headless.wait_for(input)?;
    headless.clear(input)?;
    headless.type_text(input, "1234")?;
    headless.press_key("tab")?;
    assert!(
        !headless.screen().shows("Unsaved Changes"),
        "Tab must leave the numeric draft uncommitted"
    );
    headless.submit(input)?;
    headless.wait_for("Unsaved Changes")?;
    Ok(())
}

#[test]
fn support_bond_titles_use_the_active_interface_language() -> Result<(), String> {
    let _app = IsolatedApp::new("zh-CN", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("角色与属性工坊")?;
    headless.press("role:button[羁绊支援矩阵]")?;
    headless.wait_for("羁绊关系矩阵操作")?;

    // Support ids are language-free canonical English identifiers; the bond titles must be
    // composed from the active language's character names instead.
    let rows: Vec<String> = headless
        .screen()
        .texts()
        .into_iter()
        .filter(|text| text.contains(" & "))
        .map(str::to_owned)
        .collect();
    assert!(
        !rows.is_empty(),
        "the support matrix shows no bond rows to check"
    );
    for row in &rows {
        // The rendered cell prefixes the row with its index, as in "#01  嘉丝敏 & 茱拉".
        let pair = row
            .rsplit_once(" & ")
            .map_or(row.as_str(), |(left, right)| {
                let left = left.rsplit(' ').next().unwrap_or(left);
                let right = right.trim();
                Box::leak(format!("{left} & {right}").into_boxed_str())
            });
        for side in pair.split(" & ") {
            let side = side.trim();
            assert!(
                !side.is_empty(),
                "bond row {row:?} has an empty participant"
            );
            assert!(
                !side.is_ascii(),
                "zh-CN bond row {row:?} still shows the canonical English id {side:?}"
            );
        }
    }
    // A translated name must be the actual catalog value, not merely a non-ASCII string.
    assert!(
        rows.iter()
            .any(|row| row.contains("嘉丝敏") && row.contains("茱拉")),
        "no bond row shows the Chinese names 嘉丝敏 & 茱拉: {rows:?}"
    );
    Ok(())
}

#[test]
fn skill_entry_edit_replaces_one_stored_id_and_persists() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.wait_for("Combat arts & skills")?;
    // The fixture's first unit carries one equipped art and three equipped skills.
    headless.wait_for("Equipped arts")?;
    headless.press("role:button[Change…] >> nth=0")?;
    headless.wait_for("Search skill name or id")?;
    // A blank picker lists named skills only; raw "Skill 0x…" placeholder rows are hidden.
    assert!(
        !headless
            .screen()
            .matches("role:button >> text:/Skill 0x/")?,
        "the blank picker must not be flooded with id placeholders"
    );
    assert!(
        !headless.screen().matches("role:button >> text:/^ · 0x/")?,
        "nameless catalog rows must not render as a bare id suffix"
    );
    assert!(
        !headless.screen().matches("role:button >> text:/^\\[/")?,
        "tooltip/description fragments must not appear as skill names"
    );

    // Hex search accepts the same 0x/uppercase spelling the rows display.
    headless.type_text("label:Search skill name or id", "0x0046307E")?;
    headless.wait_for("role:button >> text:/0x0046307E/")?;
    assert_eq!(
        headless
            .screen()
            .input_text("label:Search skill name or id")?,
        Some("0x0046307E"),
        "hex search keeps the text the user typed"
    );
    headless.clear("label:Search skill name or id")?;

    // Typing must filter the inline results without replacing the search field (the field used to
    // be rebuilt on every keystroke, which lost focus and made the picker unusable).
    headless.type_text("label:Search skill name or id", "Battle")?;
    headless.wait_for("role:button >> text:/Battle Blow/ >> nth=0")?;
    assert!(
        !headless
            .screen()
            .matches("role:button >> text:/Draw Back/")?,
        "a non-matching skill must disappear while the query is active"
    );
    assert_eq!(
        headless
            .screen()
            .input_text("label:Search skill name or id")?,
        Some("Battle"),
        "the search field keeps the text the user typed"
    );

    headless.press("role:button >> text:/Battle Blow/ >> nth=0")?;
    headless.wait_for("text:/Skill entry updated/")?;
    headless.wait_for("Unsaved Changes")?;
    headless.press("role:button[Save File]")?;
    headless.wait_for("text:/version #2/")?;

    // The edit must land in the stored record, not only in the on-screen projection.
    let saved = fefw_core::domain::SaveFile::from_file(
        app.workspace().expect("synthetic workspace").join("Auto"),
    )
    .map_err(|error| error.to_string())?;
    let unit = saved.unit_at(0).map_err(|error| error.to_string())?;
    let stored = unit
        .skill_lists
        .first()
        .and_then(|list| list.first())
        .copied();
    assert_ne!(
        stored,
        Some(0xCD7E_6704),
        "the saved record still holds the previous skill id"
    );
    // The replacement must be the id the picker offered for that name, not an arbitrary value.
    let mut catalog = fefw_assets::CatalogResolver::new();
    catalog
        .load_active_language("en")
        .map_err(|error| error.to_string())?;
    let stored = stored.ok_or_else(|| "the saved record lost its first skill entry".to_string())?;
    assert_eq!(
        catalog.skill_name(stored).as_ref(),
        "Battle Blow",
        "the stored id is not the skill the picker chose"
    );
    // The other entries of the record are untouched.
    assert_eq!(
        unit.skill_lists.get(1),
        Some(&vec![0x1C38_6B31u32, 0x30B2_CCB8, 0x2564_4F52]),
        "editing one entry changed a neighbouring list"
    );
    Ok(())
}

#[test]
fn skill_picker_supports_keyboard_selection_and_escape() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Combat arts & skills")?;
    headless.press("role:button[Change…] >> nth=0")?;
    headless.wait_for("Search skill name or id")?;
    headless.type_text("label:Search skill name or id", "Battle")?;
    headless.wait_for("role:button >> text:/Battle Blow/ >> nth=0")?;

    // Down moves the highlight, Return applies it without moving focus out of the search field.
    headless.press_key("down")?;
    headless.press_key("return")?;
    headless.wait_for("text:/Skill entry updated/")?;
    headless.wait_for("Unsaved Changes")?;

    // Escape closes the picker without changing another entry.
    headless.press("role:button[Change…] >> nth=0")?;
    headless.wait_for("Search skill name or id")?;
    headless.press_key("escape")?;
    assert!(
        !headless.screen().matches("label:Search skill name or id")?,
        "Escape must close the inline picker"
    );
    Ok(())
}

#[test]
fn numeric_fields_state_their_range_and_keep_invalid_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    // The field itself states what it accepts instead of hiding the range in its label.
    headless.wait_for("1–99")?;
    headless.wait_for("0–999")?;

    // A draft outside the range keeps its text and does not commit on Enter.
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.submit("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "an out-of-range draft must stay visible for correction"
    );

    // A stepper never silently replaces an invalid draft: it disables until the text is
    // corrected, so the user keeps seeing exactly what they typed.
    assert!(
        headless.press("role:button[Increase value Level]").is_err(),
        "the stepper must be disabled while the draft is invalid"
    );
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "the increase stepper must not clamp or replace an invalid draft"
    );

    // Enter commits a valid draft; then the stepper applies its own explicit increment.
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "42")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    assert_eq!(headless.screen().input_text("label:Level")?, Some("42"));
    headless.press("role:button[Increase value Level]")?;
    headless.wait_for("text:/The change was applied/")?;
    assert_eq!(headless.screen().input_text("label:Level")?, Some("43"));
    Ok(())
}

#[test]
fn new_unit_dialog_offers_only_real_catalog_characters() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Add Character…]")?;
    headless.wait_for("role:dialog[Add Character]")?;

    // The playable cast comes from the catalog: real characters, not invented sample ids and
    // not catalog rows for generic enemies.
    headless.wait_for("role:button[Leda]")?;
    headless.wait_for("role:button[Sofia]")?;
    assert!(
        !headless.screen().matches("role:button[Bandit]")?,
        "the picker must not offer an enemy as a playable character"
    );

    // The search narrows the cast by name.
    headless.type_text("Search character name…", "Mikaela")?;
    headless.wait_for("role:button[Mikaela]")?;
    assert!(
        !headless.screen().matches("role:button[Leda]")?,
        "a filtered picker only keeps matching rows"
    );

    // Confirming without a selection explains what is missing and changes nothing.
    headless.press("role:dialog[Add Character] >> role:button[Add Character]")?;
    headless.wait_for("Select a character to continue.")?;
    headless.press("role:dialog[Add Character] >> role:button[Cancel]")?;
    headless.wait_for("2 units")?;
    Ok(())
}
