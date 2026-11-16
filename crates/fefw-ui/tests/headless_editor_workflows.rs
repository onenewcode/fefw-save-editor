//! Cross-platform headless domain-editor interaction contracts.

mod support;

use std::time::Duration;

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
    headless.press("role:button >> text:/^#01$/")?;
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
fn convoy_quantity_drafts_survive_navigation_and_presets() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    let input = "label:Quantity (1–99) 1";

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Convoy Storage]")?;
    headless.wait_for("Convoy Storage Warehouse")?;
    headless.wait_for(input)?;
    headless.clear(input)?;
    headless.type_text(input, "42")?;
    headless.press_key("tab")?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("42"),
        "Tab must keep the convoy draft text"
    );
    assert!(
        headless.screen().matches("text:/Unsaved Changes/")?,
        "Tab must leave the convoy draft pending"
    );

    headless.press("role:button[Studio]")?;
    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Convoy Storage]")?;
    headless.wait_for(input)?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("42"),
        "convoy quantity draft must survive a tab switch"
    );

    headless.press("role:button >> text:/Next File/")?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button >> text:/Previous File/")?;
    headless.wait_for(r"text:/Auto \(1/4\)/")?;
    headless.press("role:button[Convoy Storage]")?;
    headless.wait_for(input)?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("42"),
        "convoy quantity draft must survive a file switch"
    );

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    headless.wait_for("text:/Slot #1 · [A-Za-z]/")?;
    let pending = headless.screen().texts().join("\n");
    assert!(
        pending.contains("Quantity (1–99)")
            && pending.contains("Slot #1 · ")
            && pending.contains("42"),
        "the convoy draft must be locatable in Changes: {pending}"
    );
    headless.press("role:button[Studio]")?;
    headless.press("role:button[Convoy Storage]")?;
    headless.wait_for(input)?;

    headless.press("role:button[Max All Quantities (99x)]")?;
    headless.wait_for("text:/All convoy quantities are now 99/")?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("99"),
        "Max All must reset the mounted convoy input"
    );

    headless.press("role:button[Studio]")?;
    headless.press("role:button[Convoy Storage]")?;
    headless.wait_for(input)?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("99"),
        "the cleared convoy draft must not come back after navigation"
    );
    Ok(())
}

#[test]
fn clearing_a_convoy_slot_removes_its_quantity_draft() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    let input = "label:Quantity (1–99) 1";

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Convoy Storage]")?;
    headless.wait_for("Convoy Storage Warehouse")?;
    headless.wait_for(input)?;
    headless.clear(input)?;
    headless.type_text(input, "42")?;

    headless.press("role:button[Clear] >> nth=0")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("text:/Unsettled inputs: 0/")?;
    assert!(
        !headless.screen().matches(r"text:/Quantity \(1–99\)/")?,
        "clearing the slot must remove its quantity draft row"
    );

    headless.press("role:button[/Save File/]")?;
    headless.wait_for("text:/Saved version #/")?;
    Ok(())
}

#[test]
fn toolbar_changes_count_updates_after_each_domain_commit() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "42")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_for(r"text:/Changes \(1\)/")?;

    // A draft added while already dirty must also increment the same projection.
    headless.press("role:button[Treasury & Rules]")?;
    headless.wait_for("Treasury & Game Currencies")?;
    headless.clear("label:Gold Treasury")?;
    headless.type_text("label:Gold Treasury", "123")?;
    headless.wait_for(r"text:/Changes \(2\)/")?;

    // The preset adds one domain change and removes the draft, so the count stays at 2
    // instead of keeping an inflated draft count.
    headless.press("role:button[+50,000]")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_for(r"text:/Changes \(2\)/")?;

    // A second draft while already dirty must increment the same projection.
    headless.clear("label:Renown EXP")?;
    headless.type_text("label:Renown EXP", "11")?;
    headless.wait_for(r"text:/Changes \(3\)/")?;

    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;

    // Both commits publish the same generic status text; the count must still refresh.
    headless.clear("label:EXP")?;
    headless.type_text("label:EXP", "20")?;
    headless.submit("label:EXP")?;
    headless.wait_for(r"text:/Changes \(4\)/")?;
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
fn economy_currency_presets_reset_mounted_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Treasury & Rules]")?;
    headless.wait_for("Treasury & Game Currencies")?;

    let initial_gold: u32 = headless
        .screen()
        .input_text("label:Gold Treasury")?
        .expect("gold field")
        .replace(',', "")
        .parse()
        .expect("numeric gold");
    headless.clear("label:Gold Treasury")?;
    headless.type_text("label:Gold Treasury", "123")?;

    headless.press("role:button[+50,000]")?;
    headless.wait_for("text:/The change was applied/")?;
    let expected_gold = initial_gold.saturating_add(50_000).min(9_999_999);
    let expected_gold_text = expected_gold.to_string();
    assert_eq!(
        headless.screen().input_text("label:Gold Treasury")?,
        Some(expected_gold_text.as_str()),
        "a currency preset must reset the mounted field, not leave the 123 draft"
    );

    headless.clear("label:Gold Treasury")?;
    headless.type_text("label:Gold Treasury", "123")?;
    headless.press("role:button[Set to 9,999,999 G]")?;
    headless.wait_for("text:/The change was applied/")?;
    assert_eq!(
        headless.screen().input_text("label:Gold Treasury")?,
        Some("9999999"),
        "Set Max must reset the mounted field, not leave the 123 draft"
    );

    headless.clear("label:Renown EXP")?;
    headless.type_text("label:Renown EXP", "11")?;
    headless.clear("label:Karma Shards")?;
    headless.type_text("label:Karma Shards", "12")?;
    headless.press("role:button[Max All Currencies]")?;
    headless.wait_for("text:/The change was applied/")?;
    assert_eq!(
        headless.screen().input_text("label:Gold Treasury")?,
        Some("9999999")
    );
    assert_eq!(
        headless.screen().input_text("label:Renown EXP")?,
        Some("999999")
    );
    assert_eq!(
        headless.screen().input_text("label:Karma Shards")?,
        Some("999999")
    );

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("text:/Unsettled inputs: 0/")?;
    assert!(
        !headless.screen().matches("Gold Treasury")?,
        "preset clears must remove the currency drafts entirely"
    );

    // A no-op preset at cap must remove the draft without leaving a fake unsaved state.
    headless.press("role:button[/Save File/]")?;
    headless.wait_for("text:/Saved version #/")?;
    headless.press("role:button[Studio]")?;
    headless.press("role:button[Treasury & Rules]")?;
    headless.wait_for("Treasury & Game Currencies")?;
    headless.clear("label:Gold Treasury")?;
    headless.type_text("label:Gold Treasury", "123")?;
    headless.wait_for("Unsaved Changes")?;
    headless.press("role:button[Max All Currencies]")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_for_gone("Unsaved Changes", Duration::from_secs(3))?;
    assert_eq!(
        headless.screen().input_text("label:Gold Treasury")?,
        Some("9999999"),
        "a no-op cap preset should still refresh the mounted field"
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
fn support_point_drafts_survive_navigation_and_presets() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    let input = "label:/Points/ >> nth=0";

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for("Social Relationship Matrix")?;
    headless.wait_for(input)?;
    headless.clear(input)?;
    headless.type_text(input, "1234")?;

    // Leaving the tab and returning must restore the uncommitted text.
    headless.press("role:button[Studio]")?;
    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for(input)?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("1234"),
        "support point draft must survive a tab switch"
    );

    // The draft must be identifiable in Changes, then survive a file switch.
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    let pending = headless.screen().texts().join("\n");
    assert!(
        pending.contains("Relationship Matrix Operations")
            && pending.contains("Jasmine & Jurah")
            && pending.contains("1234"),
        "the support draft must be locatable in Changes: {pending}"
    );
    headless.press("role:button[Studio]")?;
    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for(input)?;

    headless.press("role:button >> text:/Next File/")?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button >> text:/Previous File/")?;
    headless.wait_for(r"text:/Auto \(1/4\)/")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for(input)?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("1234"),
        "support point draft must survive a file switch"
    );

    // Row presets must clear only their own draft; the sibling draft must survive.
    let second = "label:/Talimun & Buccar/";
    headless.clear(second)?;
    headless.type_text(second, "2222")?;
    headless.press("role:button[Max Points] >> nth=0")?;
    headless.wait_for("text:/Support points applied to pending changes/")?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("3200"),
        "row Max must reset the target input"
    );
    assert_eq!(
        headless.screen().input_text(second)?,
        Some("2222"),
        "row Max must keep the sibling draft"
    );
    headless.press("role:button[Reset] >> nth=0")?;
    headless.wait_for("text:/Support points applied to pending changes/")?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("0"),
        "row Reset must reset the target input"
    );
    assert_eq!(
        headless.screen().input_text(second)?,
        Some("2222"),
        "row Reset must keep the sibling draft"
    );

    // Max All must replace stale drafts and the mounted widgets must show 3200.
    headless.press("role:button[Max All Affinity Points (3200)]")?;
    headless.wait_for("text:/Support points applied to pending changes/")?;
    headless.press("role:button >> text:/^Changes/")?;
    let after_preset = headless.screen().texts().join("\n");
    assert!(
        !after_preset.contains("1234"),
        "the preset must clear the support draft: {after_preset}"
    );
    headless.press("role:button[Studio]")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for(input)?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("3200"),
        "Max All must reset the mounted support input"
    );
    assert_eq!(
        headless.screen().input_text(second)?,
        Some("3200"),
        "Max All must reset the sibling mounted support input"
    );

    headless.press("role:button[Studio]")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for(input)?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("3200"),
        "a cleared support draft must not come back after navigation"
    );
    assert_eq!(
        headless.screen().input_text("label:/Talimun & Buccar/")?,
        Some("3200"),
        "the sibling support value must persist after navigation"
    );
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
        headless.screen().matches("text:/Unsaved Changes/")?,
        "Tab must leave the numeric draft pending rather than applying it"
    );
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("1234"),
        "Tab must not discard the support draft text"
    );
    // If Tab had committed, Changes would show a domain diff rather than an unsettled draft.
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    assert!(
        headless.screen().matches("text:/Modified fields: 0/")?,
        "Tab must leave the value as a draft, not a pending domain change"
    );
    headless.press("role:button[Studio]")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for(input)?;
    headless.submit(input)?;
    headless.wait_for("text:/Support points applied to pending changes/")?;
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
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Combat arts & skills")?;
    headless.press("role:button[Change…] >> nth=0")?;
    headless.wait_for("Search skill name or id")?;
    // The picker does not autofocus; clicking the search field enters the keyboard path.

    // Return does nothing until the user has explicitly moved the highlight.
    headless.press_key("return")?;
    assert!(
        !headless.screen().matches("text:/Skill entry updated/")?
            && !headless.screen().matches("text:/Unsaved Changes/")?,
        "Return without navigation must not select a skill"
    );

    headless.type_text("label:Search skill name or id", "Battle")?;
    headless.wait_for("role:button >> text:/Battle Blow/ >> nth=0")?;
    // Up starts at the last match, Down wraps to the first, Return applies that first match.
    headless.press_key("up")?;
    headless.press_key("down")?;
    headless.press_key("return")?;
    headless.wait_for("text:/Skill entry updated/")?;
    headless.wait_for("Unsaved Changes")?;
    headless.press("role:button[Save File]")?;
    headless.wait_for("text:/version #2/")?;
    let saved = fefw_core::domain::SaveFile::from_file(
        app.workspace().expect("synthetic workspace").join("Auto"),
    )
    .map_err(|error| error.to_string())?;
    let stored = saved
        .unit_at(0)
        .map_err(|error| error.to_string())?
        .skill_lists
        .first()
        .and_then(|list| list.first())
        .copied()
        .ok_or_else(|| "the saved record lost its first skill entry".to_string())?;
    let mut catalog = fefw_assets::CatalogResolver::new();
    catalog
        .load_active_language("en")
        .map_err(|error| error.to_string())?;
    assert_eq!(
        catalog.skill_name(stored).as_ref(),
        "Battle Blow",
        "keyboard Up then Down must wrap to the first match"
    );

    // Escape closes the picker while focus is inside it.
    headless.press("role:button[Change…] >> nth=0")?;
    headless.wait_for("Search skill name or id")?;
    headless.type_text("label:Search skill name or id", "Battle")?;
    headless.press_key("escape")?;
    assert!(
        !headless.screen().matches("label:Search skill name or id")?,
        "Escape must close the inline picker"
    );
    headless.press_key("down")?;
    headless.press_key("return")?;
    assert!(
        !headless.screen().matches("label:Search skill name or id")?,
        "picker key bindings must not leak after Escape"
    );
    headless.press("role:button[Change…] >> nth=0")?;
    headless.wait_for("Search skill name or id")?;
    assert_eq!(
        headless
            .screen()
            .input_text("label:Search skill name or id")?,
        Some(""),
        "reopening the picker must start with an empty query"
    );
    Ok(())
}

#[test]
fn skill_picker_keys_do_not_hijack_other_fields() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Combat arts & skills")?;
    headless.press("role:button[Change…] >> nth=0")?;
    headless.wait_for("Search skill name or id")?;

    // Leaving the picker open must not intercept Return meant for another field.
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "42")?;
    headless.press_key("return")?;
    assert_eq!(headless.screen().input_text("label:Level")?, Some("42"));
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_for("Unsaved Changes")?;
    assert!(
        !headless.screen().matches("text:/Skill entry updated/")?,
        "Return in the Level field must not apply a skill"
    );
    headless.wait_for("Search skill name or id")?;
    Ok(())
}

#[test]
fn escape_cancels_the_focused_numeric_draft() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    let initial = headless
        .screen()
        .input_text("label:Level")?
        .unwrap_or_default()
        .to_string();
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.wait_for("Unsaved Changes")?;

    headless.press_key("escape")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some(initial.as_str()),
        "Escape must restore the last committed value"
    );
    headless.wait_for_gone("Unsaved Changes", Duration::from_secs(2))?;
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("No Pending Changes in This File")?;
    Ok(())
}

#[test]
fn escape_does_not_cancel_a_draft_after_its_field_unmounts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.wait_for("Unsaved Changes")?;

    // Switching domains unmounts the focused field; a retained cancel closure must not fire.
    headless.press("role:button[Convoy Storage]")?;
    headless.wait_for("Convoy Storage")?;
    headless.press_key("escape")?;

    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "Escape after unmount must not cancel the persisted draft"
    );
    assert!(
        headless.screen().matches("Unsaved Changes")?,
        "the unmounted field's draft must keep the workspace dirty"
    );
    Ok(())
}

#[test]
fn escape_cancels_only_the_currently_focused_numeric_field() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    let exp = headless
        .screen()
        .input_text("label:EXP")?
        .unwrap_or_default()
        .to_string();

    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.clear("label:EXP")?;
    headless.type_text("label:EXP", "20")?;
    headless.press_key("escape")?;

    assert_eq!(
        headless.screen().input_text("label:EXP")?,
        Some(exp.as_str()),
        "Escape must cancel the field that currently has focus"
    );
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "Escape must not cancel a sibling field's draft"
    );
    assert!(
        headless.screen().matches("Unsaved Changes")?,
        "the unfocused Level draft must keep the workspace dirty"
    );
    Ok(())
}

#[test]
fn unit_numeric_drafts_survive_record_switches() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.clear("label:Strength")?;
    headless.type_text("label:Strength", "99")?;
    headless.wait_for(r"text:/Changes \(2\)/")?;

    // Switching page keeps the uncommitted text; it is not silently committed or dropped.
    headless.press("role:button[Convoy Storage]")?;
    headless.wait_for("Convoy Storage Warehouse")?;
    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "a page switch must restore the Level draft"
    );
    assert_eq!(
        headless.screen().input_text("label:Strength")?,
        Some("99"),
        "a page switch must restore the stat draft"
    );

    // Switching file must not apply the draft to a lookalike record in another document.
    headless.press("role:button >> text:/Next File/")?;
    headless.wait_for("text:/Chapter_One/")?;
    assert!(
        !headless.screen().matches(r"text:/Changes \(2\)/")?,
        "another file's drafts must not count in the current file"
    );
    assert_ne!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "a draft must not leak into another file"
    );
    headless.press("role:button >> text:/Previous File/")?;
    headless.wait_for(r"text:/Auto \(1/4\)/")?;
    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "returning to the original file must restore its draft"
    );
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    assert!(
        headless.screen().matches("text:/Invalid draft/")?,
        "the restored out-of-range draft must still be labelled invalid"
    );
    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;

    // The drafts belong to record #01; the sibling record keeps its committed values.
    headless.press("role:button >> text:/^#02$/")?;
    assert_ne!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "a draft must not leak into another record"
    );
    headless.press("role:button >> text:/^#01$/")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "an invalid Level draft must survive the record switch"
    );
    assert_eq!(
        headless.screen().input_text("label:Strength")?,
        Some("99"),
        "an invalid stat draft must survive the record switch"
    );
    assert!(
        !headless.screen().matches("text:/The change was applied/")?,
        "switching records must not commit a draft"
    );

    // Correcting a restored draft commits through the normal Enter path and clears its draft.
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "42")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.press("role:button >> text:/^#02$/")?;
    headless.press("role:button >> text:/^#01$/")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("42"),
        "a committed value must replace its draft after switching back"
    );

    // Leave the stat draft clean for the rest of the shared fixture state.
    headless.clear("label:Strength")?;
    headless.type_text("label:Strength", "5")?;
    headless.submit("label:Strength")?;
    Ok(())
}

#[test]
fn pending_changes_shows_and_discards_unit_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.wait_for(r"text:/Changes \(1\)/")?;

    headless.press("role:button[Save File]")?;
    headless.wait_for("text:/Apply or discard the unsettled field inputs/")?;

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    headless.wait_for("text:/150/")?;
    assert!(
        headless.screen().matches("text:/Invalid draft/")?,
        "an out-of-range draft must be labelled invalid"
    );

    headless.press("role:button[Discard Draft]")?;
    headless.wait_for("No Pending Changes in This File")?;
    assert!(
        !headless.screen().matches("text:/150/")?,
        "discarding the draft must remove its text"
    );

    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("1"),
        "the field must return to its committed value after discard"
    );

    // Discard All must also clear draft rows, not only domain diffs.
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    headless.press("role:button[Discard All]")?;
    headless.wait_for("No Pending Changes in This File")?;
    assert!(
        !headless.screen().matches("role:button[Discard Draft]")?,
        "Discard All must remove unsettled drafts"
    );
    Ok(())
}

#[test]
fn stat_presets_clear_stale_restored_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Strength")?;
    headless.clear("label:Strength")?;
    headless.type_text("label:Strength", "30")?;
    headless.press("role:button[All Gained +50 (God Mode)]")?;
    headless.wait_for("text:/All gained stats were set to 50/")?;
    assert_eq!(
        headless.screen().input_text("label:Strength")?,
        Some("50"),
        "a preset must reset the live stat widget, not just the draft table"
    );

    headless.press("role:button >> text:/^#02$/")?;
    headless.press("role:button >> text:/^#01$/")?;
    assert_eq!(
        headless.screen().input_text("label:Strength")?,
        Some("50"),
        "a preset must invalidate the older stat draft instead of restoring it: {:?}",
        headless.screen().input_text("label:Strength")?
    );

    // A direct commit publishes first and only then updates the row signal.
    headless.clear("label:Strength")?;
    headless.type_text("label:Strength", "31")?;
    headless.submit("label:Strength")?;
    headless.wait_for("text:/The gained stat was updated/")?;
    assert_eq!(
        headless.screen().input_text("label:Strength")?,
        Some("31"),
        "the live stat row must show the domain-confirmed value after commit"
    );
    headless.press("role:button >> text:/^#02$/")?;
    headless.press("role:button >> text:/^#01$/")?;
    assert_eq!(
        headless.screen().input_text("label:Strength")?,
        Some("31"),
        "the committed stat value must survive a record round trip"
    );
    Ok(())
}

#[test]
fn deleting_a_unit_removes_its_unsettled_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.wait_for(r"text:/Changes \(1\)/")?;

    headless.press("role:button[Delete Unit…]")?;
    headless
        .press("role:dialog[Delete Unit Confirmation] >> role:button[Delete Unit…] >> nth=0")?;
    headless.wait_for("1 units")?;

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Pending Changes")?;
    assert!(
        !headless.screen().matches("role:button[Discard Draft]")?,
        "deleting the record must remove its drafts instead of orphaning them"
    );
    assert!(
        !headless.screen().matches("text:/150/")?,
        "the deleted record's draft text must not survive"
    );
    Ok(())
}

#[test]
fn pending_changes_identifies_the_record_owning_a_draft() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.press("role:button >> text:/^#02$/")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "140")?;

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    let pending = headless.screen().texts().join("\n");
    assert!(
        pending.contains("#01") && pending.contains("#02"),
        "draft rows must identify the owning record: {pending}"
    );
    assert!(
        pending.contains("150") && pending.contains("140"),
        "both record-scoped drafts must be listed: {pending}"
    );
    Ok(())
}

#[test]
fn discard_all_keeps_drafts_owned_by_other_files() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.press("role:button >> text:/Next File/")?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Pending Changes")?;
    headless.press("role:button[Discard All]")?;
    headless.wait_for("text:/No active-file changes to discard/")?;

    headless.press("role:button >> text:/Previous File/")?;
    headless.wait_for(r"text:/Auto \(1/4\)/")?;
    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "Discard All must not silently clear another file's draft"
    );
    Ok(())
}

#[test]
fn leaving_the_folder_protects_inactive_file_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.press("role:button >> text:/Next File/")?;
    headless.wait_for("text:/Chapter_One/")?;

    headless.press("role:button[Close Save]")?;
    headless.wait_for("Discard Unsaved Changes?")?;
    headless.press("role:dialog[Discard Unsaved Changes?] >> role:button[Cancel] >> nth=0")?;
    headless.wait_for_gone("Discard Unsaved Changes?", Duration::from_secs(5))?;

    headless.press("role:button[Open Folder…]")?;
    headless.wait_for("Discard Unsaved Changes?")?;
    headless.press("role:dialog[Discard Unsaved Changes?] >> role:button[Cancel] >> nth=0")?;
    headless.wait_for_gone("Discard Unsaved Changes?", Duration::from_secs(5))?;

    headless.press("role:button >> text:/Previous File/")?;
    headless.wait_for(r"text:/Auto \(1/4\)/")?;
    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "cancelling the leave decision must keep the inactive file's draft"
    );

    // Confirming "switch folder" must continue into the folder picker, not stop at close.
    headless.press("role:button[Open Folder…]")?;
    headless.wait_for("Discard Unsaved Changes?")?;
    headless.press("role:button[Discard & Close]")?;
    headless.wait_for("Open Save Folder")?;
    headless.press("role:dialog[Open Save Folder] >> role:button[Cancel] >> nth=0")?;
    Ok(())
}

#[test]
fn refresh_and_changes_state_respect_inactive_file_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.press("role:button >> text:/Next File/")?;
    headless.wait_for("text:/Chapter_One/")?;

    // A refused refresh must keep the workspace visible instead of showing the welcome screen.
    headless.press("role:button[Refresh Files]")?;
    headless.wait_for("text:/Save or discard pending changes before refreshing files/")?;
    assert!(
        !headless.screen().matches("text:/No Save File Loaded/")?,
        "a refused refresh must not unload the workspace"
    );

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("No Pending Changes in This File")?;
    headless.wait_for("text:/unsettled input/")?;
    // Switching the active file while Changes is visible must re-scope the pane.
    headless.press("role:button >> text:/Previous File/")?;
    headless.wait_for("text:/Auto/")?;
    headless.wait_for("text:/150/")?;
    headless.press("role:button >> text:/Next File/")?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button[Discard All]")?;
    headless.wait_for("text:/other files still have unsettled inputs/")?;
    assert!(
        headless.screen().matches("text:/Unsaved Changes/")?,
        "other-file drafts must keep the workspace marked unsaved"
    );

    // A local diff must not hide the other-file notice.
    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "20")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("text:/Modified fields: 1/")?;
    headless.wait_for("text:/unsettled input/")?;

    headless.press("role:button >> text:/Previous File/")?;
    headless.wait_for(r"text:/Auto \(1/4\)/")?;
    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "the Auto draft must survive a refused refresh and inactive Discard All"
    );
    Ok(())
}

#[test]
fn mastery_drafts_survive_record_switches_and_presets() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Swords")?;
    headless.clear("label:Swords")?;
    headless.type_text("label:Swords", "3000")?;
    headless.clear("label:Lances")?;
    headless.type_text("label:Lances", "3000")?;

    headless.press("role:button >> text:/^#02$/")?;
    headless.press("role:button >> text:/^#01$/")?;
    assert_eq!(
        headless.screen().input_text("label:Swords")?,
        Some("3000"),
        "an out-of-range mastery draft must survive the record switch"
    );
    assert_eq!(
        headless.screen().input_text("label:Lances")?,
        Some("3000"),
        "a sibling mastery draft must survive the record switch"
    );
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    let pending = headless.screen().texts().join("\n");
    assert!(
        pending.contains("Swords") && pending.contains("3000"),
        "the mastery draft must be locatable in Changes: {pending}"
    );
    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Swords")?;

    headless.press("role:button[MAX] >> nth=0")?;
    headless.wait_for("text:/Mastery was set to maximum/")?;
    assert_eq!(
        headless.screen().input_text("label:Swords")?,
        Some("2560"),
        "a row MAX must reset the live mastery widget"
    );
    assert_eq!(
        headless.screen().input_text("label:Lances")?,
        Some("3000"),
        "a row MAX must keep the sibling draft"
    );

    headless.press("role:button[Max All (S+)]")?;
    headless.wait_for("text:/All masteries were set to maximum/")?;
    assert_eq!(
        headless.screen().input_text("label:Swords")?,
        Some("2560"),
        "Max All must reset the live mastery widget and discard its stale draft"
    );
    assert_eq!(
        headless.screen().input_text("label:Lances")?,
        Some("2560"),
        "Max All must also reset the sibling mastery"
    );

    headless.press("role:button >> text:/^#02$/")?;
    headless.press("role:button >> text:/^#01$/")?;
    assert_eq!(
        headless.screen().input_text("label:Swords")?,
        Some("2560"),
        "a cleared mastery draft must not come back after switching"
    );
    assert_eq!(
        headless.screen().input_text("label:Lances")?,
        Some("2560"),
        "the sibling mastery must stay at its new value after switching"
    );
    Ok(())
}

#[test]
fn noop_stat_preset_clears_draft_and_dirty_state() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Strength")?;
    headless.press("role:button[All Gained +50 (God Mode)]")?;
    headless.wait_for("text:/All gained stats were set to 50/")?;
    headless.press("role:button[/Save File/]")?;
    headless.wait_for("text:/Saved version #/")?;

    headless.clear("label:Strength")?;
    headless.type_text("label:Strength", "60")?;
    headless.wait_for("text:/Unsaved Changes/")?;
    headless.press("role:button[All Gained +50 (God Mode)]")?;
    headless.wait_for("text:/All gained stats were set to 50/")?;
    assert!(
        !headless.screen().matches("text:/Unsaved Changes/")?,
        "a no-op preset must clear the only dirty source"
    );
    assert!(
        !headless.screen().matches(r"text:/Changes \(1\)/")?,
        "the toolbar count must drop after the preset clears the draft"
    );
    Ok(())
}

#[test]
fn discard_all_clears_legacy_economy_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Treasury & Rules]")?;
    headless.wait_for("label:Campaign Playthrough")?;
    headless.clear("label:Campaign Playthrough")?;
    headless.type_text("label:Campaign Playthrough", "150")?;
    headless.wait_for("text:/Unsaved Changes/")?;

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    headless.wait_for("text:/Campaign Playthrough/")?;
    headless.wait_for("text:/150/")?;
    headless.press("role:button[Discard All]")?;
    headless.wait_for("No Pending Changes in This File")?;
    assert!(
        !headless.screen().matches("text:/Unsaved Changes/")?,
        "discarding the only legacy draft must clear the dirty state"
    );
    assert!(
        !headless.screen().matches("text:/150/")?,
        "the discarded legacy draft must disappear from Changes"
    );
    Ok(())
}

#[test]
fn discarding_one_file_keeps_visible_legacy_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[Treasury & Rules]")?;
    headless.wait_for("label:Campaign Playthrough")?;
    headless.clear("label:Campaign Playthrough")?;
    headless.type_text("label:Campaign Playthrough", "150")?;

    headless.press("role:button >> text:/Next File/")?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "20")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    // Return to Auto so the document being discarded is inactive.
    headless.press("role:button >> text:/Previous File/")?;
    headless.wait_for(r"text:/Auto \(1/4\)/")?;

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("role:button[/Discard Changes in Chapter_One/]")?;
    assert!(
        headless.screen().matches("text:/Campaign Playthrough/")?,
        "the legacy draft must use its localized label, not a raw key"
    );
    headless.press("role:button[/Discard Changes in Chapter_One/]")?;
    headless.wait_for("Unsettled inputs")?;
    assert!(
        headless.screen().matches("text:/150/")?,
        "discarding one file must not delete the active legacy economy draft"
    );
    assert!(
        headless.screen().matches("text:/Unsaved Changes/")?,
        "the surviving legacy draft must keep the workspace dirty"
    );
    Ok(())
}

#[test]
fn pending_save_all_refreshes_the_toolbar_count_with_inactive_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "20")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;

    headless.press("role:button >> text:/Next File/")?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.press("role:button >> text:/Previous File/")?;
    headless.wait_for(r"text:/Auto \(1/4\)/")?;

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("role:button[/Save All and Create Version/]")?;
    headless.press("role:button[/Save All and Create Version/]")?;
    headless.wait_for("text:/Saved version #/")?;
    assert!(
        !headless.screen().matches(r"text:/Changes \(1\)/")?,
        "saving the active file must drop its diff from the count"
    );
    assert!(
        headless.screen().matches("text:/Unsaved Changes/")?,
        "the inactive draft must keep the workspace unsaved after saving"
    );
    Ok(())
}

#[test]
fn empty_character_file_shows_an_empty_roster_instead_of_placeholders() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::EmptySave);
    let mut headless = start_headless();

    headless.wait_for("Characters & Unit Studio")?;
    headless.wait_for("0 units")?;
    headless.wait_for("No character records in this file")?;
    headless.wait_for("text:/contains zero character records/")?;

    // A zero-unit file must not be presented as an editable placeholder character.
    assert!(
        !headless.screen().matches("label:Level")?,
        "an empty roster must not render the unit editor"
    );
    assert!(
        !headless.screen().matches("text:/Unknown Unit/")?,
        "an empty roster must not invent a placeholder unit"
    );
    assert!(
        !headless.screen().matches("label:Filter name or class…")?,
        "an empty roster has nothing to filter"
    );
    for panel in [
        "label:EXP",
        "text:/Skill & Weapon Proficiencies/",
        "text:/Carried Equipment & Items/",
    ] {
        assert!(
            !headless.screen().matches(panel)?,
            "an empty roster must not render the {panel} editor panel"
        );
    }

    // Both lifecycle actions explain why they cannot run instead of failing generically later.
    headless.press("role:button[Add Character…]")?;
    headless.wait_for("text:/no character records to base/")?;
    assert!(
        !headless.screen().matches("label:Search character name…")?,
        "the add dialog must not open for a file with no template record"
    );
    headless.press("role:button[Delete Unit…]")?;
    headless.wait_for("text:/no character records to delete/")?;
    Ok(())
}

#[test]
fn deleting_the_last_unit_enters_the_empty_roster_state() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("2 units")?;
    for remaining in ["1 units", "0 units"] {
        headless.press("role:button[Delete Unit…]")?;
        headless.wait_for("Delete Unit Confirmation")?;
        headless
            .press("role:dialog[Delete Unit Confirmation] >> role:button[Delete Unit…] >> nth=0")?;
        headless.wait_for(remaining)?;
    }
    headless.wait_for("No character records in this file")?;
    assert!(
        !headless.screen().matches("label:Level")?,
        "deleting the last unit must replace the editor with the empty state"
    );
    assert!(
        !headless.screen().matches("text:/Unknown Unit/")?,
        "deleting the last unit must not leave a placeholder unit behind"
    );
    assert!(
        !headless.screen().matches("label:Filter name or class…")?,
        "the filter must hide as soon as the roster becomes empty"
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
