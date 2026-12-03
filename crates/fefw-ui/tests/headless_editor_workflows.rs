//! Cross-platform headless domain-editor interaction contracts.

mod support;

use std::path::PathBuf;
use std::time::Duration;

use support::{IsolatedApp, WorkspaceMode, start_headless};

/// The vertical bounds of the row with `test_id` and of its nearest scrolling ancestor.
fn bounds_by_test_id(
    screen: &nsh_testing::Screen,
    test_id: &str,
) -> Result<(f32, f32, f32, f32), String> {
    let nodes = screen.layout_nodes();
    let row = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some(test_id))
        .ok_or_else(|| format!("no layout node has test id {test_id}"))?;
    let by_id = |id: nsh_core::NodeId| nodes.iter().find(|node| node.id == id);
    let mut parent = row.parent;
    let scroll = loop {
        let node = by_id(parent).ok_or_else(|| "the row has no ancestor".to_string())?;
        if node.scroll.is_some() {
            break node;
        }
        if parent == nsh_core::ROOT_ID {
            return Err("the row is not inside a scroll view".to_string());
        }
        parent = node.parent;
    };
    let top = scroll.bounds.origin.y.0;
    let bottom = top + scroll.bounds.size.height.0;
    let row_top = row.bounds.origin.y.0;
    Ok((row_top, row_top + row.bounds.size.height.0, top, bottom))
}

fn wait_for_roster_row_in_view(
    headless: &mut nsh_testing::Headless,
    test_id: &str,
) -> Result<(), String> {
    headless.wait_until(
        &format!("{test_id} to be revealed inside the roster viewport"),
        Duration::from_secs(10),
        |screen| {
            bounds_by_test_id(screen, test_id).is_ok_and(|(top, bottom, view_top, view_bottom)| {
                top >= view_top - 0.5 && bottom <= view_bottom + 0.5
            })
        },
    )
}

fn wait_current(
    headless: &mut nsh_testing::Headless,
    selector: &str,
    message: &str,
) -> Result<(), String> {
    headless.wait_until(message, Duration::from_secs(3), |screen| {
        screen
            .accessibility_state(selector)
            .is_ok_and(|state| state.current.is_some() && !state.selected)
    })
}

/// Waits until a Focus command for `selector` is sent after command index `from`.
fn wait_for_focus_after(
    headless: &mut nsh_testing::Headless,
    selector: &str,
    from: usize,
) -> Result<(), String> {
    let target = headless
        .screen()
        .press_target(selector)?
        .ok_or_else(|| format!("{selector} has no press target"))?;
    headless.wait_until("focus restoration", Duration::from_secs(3), move |screen| {
        screen
            .commands()
            .iter()
            .skip(from)
            .any(|(id, command)| *id == target && matches!(command, nsh_core::Command::Focus))
    })
}

#[test]
fn unit_lifecycle_numeric_stats_and_mastery_actions_publish() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.answer_dialogs_myself();

    headless.wait_for("Character Roster")?;
    // The add flow only offers characters that exist in the game catalog: open the dialog,
    // narrow the playable cast, pick a real character and a real class, then confirm.
    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Leda",
    )?;
    headless.press("role:option[/^Leda /]")?;
    headless.type_text("Search class name", "Hunter")?;
    headless.press("role:option[/^Hunter /]")?;
    headless.press("role:dialog[Add Character] >> role:button[Add Character]")?;
    headless.wait_for("text:/Added Leda to the roster/")?;
    headless.wait_for("3 units")?;
    headless.wait_for("text:/Lv.1 · Hunter/")?;

    // Arts and Traits are separate local sections, both bound to the new record.
    headless.press("role:tab[Skills]")?;
    headless.wait_for("0 entries")?;
    headless.wait_for("text:/no combat arts or passive skills/")?;
    headless.press("role:tab[Skills]")?;
    headless.wait_for("0 entries")?;

    // A character identity is unique: once Leda exists, the picker no longer offers her.
    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Leda",
    )?;
    assert!(
        !headless.screen().matches("role:option[/^Leda /]")?,
        "an identity already present in the file must not be offered again"
    );
    headless.press("role:dialog[Add Character] >> role:button[Cancel]")?;
    headless.wait_for("3 units")?;

    headless.press("role:tab[Profile & Stats]")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "17")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_for("id:commit-dock")?;
    assert!(headless.screen().enabled("role:button[Save All]")?);

    // Growth and masteries expose format-safe writers for this unit record.
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("9 Gained Combat Attributes")?;
    assert!(
        headless.screen().enabled("role:button[Max gained stats]")?,
        "format-safe gained-stat presets must stay reachable"
    );
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("Skill & Weapon Proficiencies")?;
    // A record with no mastery entries must not offer a preset that has nothing to raise.
    assert!(
        !headless.screen().enabled("role:button[Max masteries]")?,
        "a mastery preset must stay disabled for a record without masteries"
    );

    // The original record does have masteries, so its format-safe preset stays reachable.
    headless.press("id:roster-row-0 >> role:button")?;
    headless.wait_for("Skill & Weapon Proficiencies")?;
    assert!(
        headless.screen().enabled("role:button[Max masteries]")?,
        "format-safe mastery presets must stay reachable"
    );

    // Returning to an existing record keeps the selection stable across section switches.
    headless.press("id:roster-row-0 >> role:button")?;
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("Skill & Weapon Proficiencies")?;
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("9 Gained Combat Attributes")?;
    headless.wait_for("label:Level")?;

    headless.press("id:roster-delete >> role:button")?;
    support::answer_confirmation(&mut headless, "Delete Unit Confirmation", "Cancel")?;
    headless.wait_for("3 units")?;
    Ok(())
}

#[test]
fn convoy_partitions_held_rows_search_and_read_only_plan_are_operational() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    headless.wait_for("text:/60 \\/ 999 · 939 free/")?;
    headless.wait_for("Page 1 of 2")?;
    headless.wait_for("text:/Showing 1-50 of 60 entries/")?;
    headless.wait_for("role:radio[Equipment & Items]")?;
    headless.wait_for("role:radio[Materials & Supplies]")?;
    assert!(
        !headless.screen().matches("text:/Page 1 of 27/")?,
        "the held-items table must not paint 1329 placeholder slots"
    );

    headless.press("role:radio[Materials & Supplies]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Materials & Supplies]",
        "the stack partition must report the selected state",
    )?;
    headless.wait_for("text:/0 \\/ 330 held · fixed homes/")?;
    headless.wait_for("No convoy slots match the current filter or search.")?;
    headless.press("role:radio[Equipment & Items]")?;
    headless.wait_for("Page 1 of 2")?;

    headless.type_text("Search item name, category or slot", "#1")?;
    headless.wait_for("Page 1 of 1")?;
    headless.wait_for("text:/Showing 1-1 of 1 entries/")?;
    headless.press("role:radio[Swords]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Swords]",
        "the view `role:radio[Swords]` must report the selected state",
    )?;
    headless.wait_for("No convoy slots match the current filter or search.")?;
    headless.press("role:radio[All] >> nth=0")?;
    headless.wait_for("Page 1 of 1")?;
    // The synthetic fixture has no stack rule for its held item and its quantity is 5, so the
    // row states the quantity anomaly first; the detail panel then states the unknown rule
    // instead of guessing a partition.
    headless.wait_for("text:/Qty 5 ≠ 1 · preserved read-only/")?;
    assert!(
        !headless
            .screen()
            .matches("text:/Rule unknown|规则未知|規則不明/")?,
        "the row must not claim a stack rule the catalog cannot supply"
    );
    headless.press("role:button[/^#1 /]")?;
    headless.wait_for("Slot details")?;
    headless.wait_for("text:/no stackability rule metadata/")?;
    headless.wait_for("text:/Plan preview/")?;
    for selector in [
        "role:button[Max All Quantities (99x)]",
        "role:button[Auto-Repair & Defragment]",
        "role:button[Repair]",
    ] {
        assert!(
            !headless.screen().matches(selector)?,
            "legacy convoy writer `{selector}` must not be mounted"
        );
    }

    headless.wait_for("Copies to add")?;
    assert!(
        headless.screen().enabled("role:button[Preview]")?,
        "the preview action stays reachable so the rejection is observable"
    );
    headless.press("role:button[Preview]")?;
    headless.wait_for("text:/no stackability rule metadata/")?;
    headless.wait_for("text:/no slot was changed/")?;
    assert!(
        !headless.screen().enabled("role:button[Apply]")?,
        "a rejected preview must not enable Apply"
    );
    assert!(
        !headless.screen().matches("id:commit-dock")?,
        "a preview must not publish a pending change"
    );
    Ok(())
}

#[test]
fn convoy_pager_disables_boundaries_and_keeps_the_shell_stable() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Page 1 of 2")?;

    // First page: back-navigation is genuinely disabled, forward is not.
    assert!(
        !headless.screen().enabled("role:button[First]")?,
        "First must be disabled on the first page"
    );
    assert!(
        !headless.screen().enabled("role:button[Previous]")?,
        "Previous must be disabled on the first page"
    );
    assert!(
        headless.screen().enabled("role:button[Next]")?,
        "Next must stay enabled while pages remain"
    );

    // The held-items table has two pages of 50, so the boundary state is directly observable.
    headless.press("role:button[Next]")?;
    headless.wait_for("Page 2 of 2")?;
    headless.wait_for("text:/Showing 51-60 of 60 entries/")?;
    assert!(
        headless.screen().enabled("role:button[Previous]")?,
        "Previous must be enabled on page 2"
    );
    assert!(
        !headless.screen().enabled("role:button[Next]")?,
        "Next must be disabled on the last page"
    );
    assert!(
        !headless.screen().enabled("role:button[Last]")?,
        "Last must be disabled on the last page"
    );
    headless.press("role:button[First]")?;
    headless.wait_for("Page 1 of 2")?;
    Ok(())
}

#[test]
fn convoy_table_state_survives_tab_switch_and_is_kept_per_file() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Page 1 of 2")?;

    // Page position survives leaving the tab and returning.
    headless.press("role:button[Next]")?;
    headless.wait_for("Page 2 of 2")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Page 2 of 2")?;

    // The page itself is per file: Chapter_One starts at page 1, Auto's page 2 returns.
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Page 1 of 2")?;
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    headless.wait_for("Page 2 of 2")?;

    // Changing the category returns the table to its first page.
    headless.press("role:radio[Swords]")?;
    headless.wait_for("text:/Page 1 of/")?;
    headless.press("role:radio[All] >> nth=0")?;
    headless.wait_for("Page 1 of 2")?;

    // Search and category survive the same round trip.
    headless.type_text("Search item name, category or slot", "#1")?;
    headless.wait_for("text:/Page 1 of/")?;
    headless.wait_for("text:/Showing/")?;
    headless.press("role:radio[Swords]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Swords]",
        "the view `role:radio[Swords]` must report the selected state",
    )?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    assert_eq!(
        headless
            .screen()
            .input_text("Search item name, category or slot")?,
        Some("#1"),
        "the convoy query must survive tab switches"
    );
    support::wait_selected(
        &mut headless,
        "role:radio[Swords]",
        "the convoy category must survive tab switches",
    )?;

    // Another file starts clean and must not inherit this file's table state.
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.wait_for("Page 1 of 2")?;
    assert_eq!(
        headless
            .screen()
            .input_text("Search item name, category or slot")?,
        Some(""),
        "a file switch must start the convoy table with an empty query"
    );
    support::wait_selected(
        &mut headless,
        "role:radio[All] >> nth=0",
        "a file switch must reset the convoy category",
    )?;

    // Returning restores this file's table state.
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    assert_eq!(
        headless
            .screen()
            .input_text("Search item name, category or slot")?,
        Some("#1"),
        "returning to a file must restore its convoy query"
    );
    support::wait_selected(
        &mut headless,
        "role:radio[Swords]",
        "returning to a file must restore its convoy category",
    )?;

    // The rows-per-page choice is table state too; it must survive tabs and files.
    headless.press("role:radio[100]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[100]",
        "choosing 100 rows must select that page size",
    )?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[100]",
        "the rows-per-page choice must survive tab switches",
    )?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    support::wait_selected(
        &mut headless,
        "role:radio[50]",
        "another file must start with the default page size",
    )?;
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    support::wait_selected(
        &mut headless,
        "role:radio[100]",
        "returning to a file must restore its rows-per-page choice",
    )?;

    // Restore two pages before selecting a row, so the detail panel cannot cover the pager.
    headless.press("role:radio[50]")?;
    headless.wait_for("Page 1 of 1")?;

    // The selected physical slot is in the root per-file state as well. The detail panel is the
    // observable proof: it disappears on a different file and returns on this one without a click.
    headless.press("role:radio[All] >> nth=0")?;
    headless.clear("Search item name, category or slot")?;
    headless.wait_for("Page 1 of 2")?;
    headless.press("role:button[/^#1 /]")?;
    headless.wait_for("Slot details")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Slot details")?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    assert!(
        !headless.screen().matches("id:convoy-docked-inspector")?,
        "another file has no selected inspector target"
    );
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    headless.wait_for("Slot details")?;

    // The partition is retained through the injected root port as well.
    headless.press("role:radio[Materials & Supplies]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Materials & Supplies]",
        "the stack partition must be selected before the round trip",
    )?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Materials & Supplies]",
        "the partition must survive a tab switch",
    )?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Equipment & Items]",
        "another file must start in the regular partition",
    )?;
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Materials & Supplies]",
        "returning to a file must restore its partition",
    )?;
    Ok(())
}

#[test]
fn convoy_plan_preview_publishes_no_writer_and_is_not_a_draft() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let auto = app.workspace().expect("synthetic workspace").join("Auto");
    let before = std::fs::read(&auto).map_err(|error| error.to_string())?;
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    headless.wait_for("Page 1 of 2")?;
    headless.press("role:button[/^#1 /]")?;
    headless.wait_for("Slot details")?;
    headless.wait_for("Plan preview")?;
    headless.wait_for("Copies to add")?;
    assert!(
        !headless.screen().matches("label:Quantity (1–99) 1")?,
        "the new convoy view must not mount a legacy quantity draft"
    );
    assert!(
        !headless.screen().enabled("role:button[Apply]")?,
        "Apply must stay disabled without the typed ConvoyPlan command"
    );
    headless.press("role:button[Preview]")?;
    headless.wait_for("text:/no stackability rule metadata/")?;
    headless.wait_for("text:/no slot was changed/")?;
    assert!(
        !headless.screen().matches("id:commit-dock")?,
        "a rejected preview must not dirty the workspace"
    );

    // The selected slot, not a draft, is what survives navigation.
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Slot details")?;
    let after = std::fs::read(&auto).map_err(|error| error.to_string())?;
    assert_eq!(
        before, after,
        "a plan preview must never write the save file"
    );
    Ok(())
}

#[test]
fn convoy_quantity_anomaly_is_read_only_and_has_no_clear_writer() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let auto = app.workspace().expect("synthetic workspace").join("Auto");
    let before = std::fs::read(&auto).map_err(|error| error.to_string())?;
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    headless.wait_for("Page 1 of 2")?;
    headless.press("role:button[/^#1 /]")?;
    headless.wait_for("Slot details")?;
    headless.wait_for("text:/Qty 5 ≠ 1 · preserved read-only/")?;
    headless.wait_for("text:/preserved read-only/")?;
    headless.press("role:button[Actions] >> nth=0")?;
    assert!(
        !headless.screen().enabled("role:menuitem[Clear]")?,
        "an anomalous quantity must not expose a clear writer"
    );
    assert!(
        !headless.screen().enabled("role:menuitem[Replace]")?,
        "an anomalous quantity must not expose a replace writer"
    );
    headless.press_key("escape")?;
    assert!(
        !headless.screen().matches("label:Quantity (1–99) 1")?,
        "an anomalous regular slot must not expose an editable quantity"
    );
    assert!(
        !headless.screen().enabled("role:button[Apply]")?,
        "an anomalous regular slot must stay read-only"
    );
    let after = std::fs::read(&auto).map_err(|error| error.to_string())?;
    assert_eq!(
        before, after,
        "viewing an anomaly must preserve the original bytes"
    );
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
    headless.press("role:button[Resources]")?;
    headless.wait_for("Treasury & Game Currencies")?;
    headless.clear("label:Gold Treasury")?;
    headless.type_text("label:Gold Treasury", "123")?;
    headless.wait_for(r"text:/Changes \(2\)/")?;

    // Committing the draft converts it to one pending change, so the count stays at 2 instead
    // of keeping an inflated draft count.
    headless.submit("label:Gold Treasury")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_for(r"text:/Changes \(2\)/")?;

    // A second draft while already dirty must increment the same projection.
    headless.clear("label:Renown EXP")?;
    headless.type_text("label:Renown EXP", "11")?;
    headless.wait_for(r"text:/Changes \(3\)/")?;

    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;

    // Both commits publish the same generic status text; the count must still refresh.
    headless.clear("label:EXP")?;
    headless.type_text("label:EXP", "20")?;
    headless.submit("label:EXP")?;
    headless.wait_for(r"text:/Changes \(4\)/")?;
    Ok(())
}

#[test]
fn economy_campaign_controls_are_operational() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.answer_dialogs_myself();

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Resources]")?;
    headless.wait_for("Treasury & Game Currencies")?;

    headless.press("role:button[Max All Currencies]")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Max All Currencies")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press("Confirm".to_owned()))?;
    headless.wait_for("text:/The change was applied/")?;

    headless.press("role:radio[Hard]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Hard]",
        "the view `role:radio[Hard]` must report the selected state",
    )?;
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
fn economy_max_all_resets_mounted_currency_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.answer_dialogs_myself();

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Resources]")?;
    headless.wait_for("Treasury & Game Currencies")?;

    headless.clear("label:Gold Treasury")?;
    headless.type_text("label:Gold Treasury", "123")?;
    headless.clear("label:Renown EXP")?;
    headless.type_text("label:Renown EXP", "11")?;
    headless.clear("label:Karma Shards")?;
    headless.type_text("label:Karma Shards", "12")?;
    headless.press("role:button[Max All Currencies]")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Max All Currencies")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press("Confirm".to_owned()))?;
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
        "the preset clears the currency drafts entirely"
    );

    // A no-op preset at cap must remove the draft without leaving a fake unsaved state.
    headless.press("role:button[Save All]")?;
    headless.wait_for("text:/Saved version #/")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Resources]")?;
    headless.wait_for("Treasury & Game Currencies")?;
    headless.clear("label:Gold Treasury")?;
    headless.type_text("label:Gold Treasury", "123")?;
    headless.wait_for(r"text:/^Changes \(1\)$/")?;
    assert!(!headless.screen().enabled("role:button[Save All]")?);
    headless.press("role:button[Max All Currencies]")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Max All Currencies")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press("Confirm".to_owned()))?;
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_for_gone("id:commit-dock", Duration::from_secs(3))?;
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

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for("Relationship Matrix Operations")?;
    headless.type_text("Search character names", "Leda")?;
    headless.press("role:combobox[Rank]")?;
    headless.press("role:option[S Rank]")?;
    headless.wait_for("role:combobox[Rank] >> text:Rank: S Rank")?;
    headless.wait_for("text:/No support pairs match the current filter or search./")?;
    assert_eq!(
        headless.screen().input_text("Search character names")?,
        Some("Leda"),
        "the S filter must keep the query and return no achieved conversations"
    );
    headless.answer_dialogs_myself();
    headless.press("role:button[Max All Affinity Points (3200)]")?;
    support::answer_confirmation(&mut headless, "Max All Affinity Points (3200)", "Confirm")?;
    headless.wait_for("text:/Support points applied to pending changes/")?;
    assert!(
        headless
            .screen()
            .enabled("role:button[Unlock All C/B/A/S Conversations]")?,
        "a verified support fixture exposes both conversation directions"
    );

    headless.press("role:button[Flags]")?;
    headless.wait_for("Flag Registry Explorer")?;
    headless.type_text("Search flag name", "ABCD")?;
    headless.press("role:radio[Met] >> nth=0")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Met] >> nth=0",
        "the view `role:radio[Met] >> nth=0` must report the selected state",
    )?;
    headless.press("role:radio[All] >> nth=0")?;
    assert!(
        !headless.screen().texts().contains(&"Toggle"),
        "an unverified flag must not expose an executable Toggle"
    );
    headless.wait_for("text:Read-only")?;
    Ok(())
}

#[test]
fn numeric_flags_stay_read_only_while_narrow_booleans_toggle() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("synthetic workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    save.set_flag(0x0000_0010, 1)
        .map_err(|error| error.to_string())?;
    // The synthetic 0xABCD0101 flag carries an exact numeric value; this added flag is a
    // narrow 0/1 entry, which is the only shape that admits a boolean write.
    save.save_atomic(&path, 3)
        .map_err(|error| error.to_string())?;
    let _guard = app;
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Flags]")?;
    headless.wait_for("Flag Registry Explorer")?;
    headless.wait_for("text:Read-only")?;
    // The fixture also carries the narrow 0x00000010 flag, so the numeric check is scoped to
    // that flag's own row instead of the whole screen.
    headless.type_text("Search flag name", "ABCD")?;
    headless.wait_for("text:Unknown flag")?;
    assert!(
        !headless.screen().texts().contains(&"Set on")
            && !headless.screen().texts().contains(&"Set off"),
        "a numeric flag must not expose a directional boolean writer"
    );

    headless.clear("Search flag name")?;
    headless.type_text("Search flag name", "0x00000010")?;
    headless.wait_for("text:Unknown flag")?;
    headless.wait_for("role:button[Set off]")?;
    assert!(
        headless.screen().enabled("role:button[Set off]")?,
        "a narrow 0/1 flag must expose its verified set-off direction"
    );

    headless.press("role:button[Set off]")?;
    headless.wait_for("text:/Flag state updated./")?;
    headless.wait_for("role:button[Set on]")?;
    headless.wait_for("text:/Inactive/")?;
    Ok(())
}

#[test]
fn flag_table_state_survives_tab_switch_and_is_kept_per_file() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Flags]")?;
    headless.wait_for("Flag Registry Explorer")?;
    // The synthetic save has a single flag entry, so this fixture can prove query/category
    // retention but not page retention (there is no second page).
    headless.type_text("Search flag name", "ABCD")?;
    headless.wait_for("text:/Showing 1-1 of 1/")?;
    headless.press("role:radio[Met] >> nth=0")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Met] >> nth=0",
        "the view `role:radio[Met] >> nth=0` must report the selected state",
    )?;

    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Flags]")?;
    assert_eq!(
        headless.screen().input_text("Search flag name")?,
        Some("ABCD"),
        "the flag query must survive tab switches"
    );
    support::wait_selected(
        &mut headless,
        "role:radio[Met] >> nth=0",
        "the flag category must survive tab switches",
    )?;

    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button[Flags]")?;
    assert_eq!(
        headless.screen().input_text("Search flag name")?,
        Some(""),
        "a file switch must start the flag table with an empty query"
    );
    support::wait_selected(
        &mut headless,
        "role:radio[All] >> nth=0",
        "a file switch must reset the flag category",
    )?;

    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    assert_eq!(
        headless.screen().input_text("Search flag name")?,
        Some("ABCD"),
        "returning to a file must restore its flag query"
    );
    support::wait_selected(
        &mut headless,
        "role:radio[Met] >> nth=0",
        "returning to a file must restore its flag category",
    )?;
    Ok(())
}

#[test]
fn flag_table_page_and_rows_restore_per_file() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..60u32 {
        save.set_flag(0x9000_0000 + offset, 1)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;
    // Give the next file its own two pages so a carried-over page 2 would be visible.
    let second = app.workspace().expect("workspace").join("Chapter_One");
    let mut second_save =
        fefw_core::domain::SaveFile::from_file(&second).map_err(|e| e.to_string())?;
    for offset in 0..60u32 {
        second_save
            .set_flag(0xA000_0000 + offset, 1)
            .map_err(|e| e.to_string())?;
    }
    second_save
        .save_atomic(&second, 3)
        .map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Flags]")?;
    headless.wait_for("Flag Registry Explorer")?;
    headless.wait_for("text:/Page 1 of 2/")?;
    headless.press("role:button[Next]")?;
    headless.wait_for("Page 2 of 2")?;

    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Flags]")?;
    headless.wait_for("text:/Page 2 of 2/")?;

    // Chapter_One also has two pages but starts on page 1: a carried-over page 2 would show
    // "Page 2 of 2" here, so "Page 1 of 2" proves the per-file page restore.
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button[Flags]")?;
    headless.wait_for("text:/Page 1 of 2/")?;
    support::wait_selected(
        &mut headless,
        "role:radio[50]",
        "another file must start with the default flag page size",
    )?;
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    headless.wait_for("text:/Page 2 of 2/")?;

    headless.press("role:radio[100]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[100]",
        "choosing 100 rows must select the flag page size",
    )?;
    headless.wait_for("text:/Page 1 of 1/")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Flags]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[100]",
        "the flag rows-per-page choice must survive a tab switch",
    )?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    support::wait_selected(
        &mut headless,
        "role:radio[50]",
        "another file must start with the default flag page size",
    )?;
    headless.wait_for("text:/Page 1 of 2/")?;
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    support::wait_selected(
        &mut headless,
        "role:radio[100]",
        "returning to a file must restore its flag page size",
    )?;
    Ok(())
}

#[test]
fn support_table_state_survives_tab_switch_and_is_kept_per_file() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for("Relationship Matrix Operations")?;

    // The synthetic save has fewer than 50 support pairs, so this fixture proves query/rank
    // retention but cannot exercise a second page.
    headless.type_text("Search character names", "Leda")?;
    headless.press("role:combobox[Rank]")?;
    headless.press("role:option[S Rank]")?;
    headless.wait_for("role:combobox[Rank] >> text:Rank: S Rank")?;

    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
    assert_eq!(
        headless.screen().input_text("Search character names")?,
        Some("Leda"),
        "the support query must survive tab switches"
    );
    headless.wait_for("role:combobox[Rank] >> text:Rank: S Rank")?;

    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button[Supports]")?;
    assert_eq!(
        headless.screen().input_text("Search character names")?,
        Some(""),
        "a file switch must start the support matrix with an empty query"
    );
    headless.wait_for("role:combobox[Rank] >> text:Rank: All")?;

    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    assert_eq!(
        headless.screen().input_text("Search character names")?,
        Some("Leda"),
        "returning to a file must restore its support query"
    );
    headless.wait_for("role:combobox[Rank] >> text:Rank: S Rank")?;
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
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for("Relationship Matrix Operations")?;
    let label = "label:/Points/ >> nth=0";
    headless.wait_for(label)?;
    headless.clear(label)?;
    headless.type_text(label, "1234")?;
    headless.submit(label)?;
    headless.wait_for("text:/Support points applied to pending changes/")?;
    headless.wait_for(r"text:/^Changes \(1\)$/")?;
    headless.press("role:button[Save All]")?;
    headless.wait_for("text:/version #2/")?;

    let saved = fefw_core::domain::SaveFile::from_file(
        app.workspace().expect("synthetic workspace").join("Auto"),
    )
    .map_err(|error| error.to_string())?;
    let matrix = saved
        .supports(&hashes)
        .ok_or_else(|| "saved support matrix is missing".to_string())?;
    assert!(
        matrix.entries.values().any(|entry| entry.points == 1234),
        "the edited partner row must persist its 1234 points"
    );
    Ok(())
}

#[test]
fn support_point_drafts_survive_navigation_and_presets() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    let input = "label:/Points/ >> nth=0";

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for("Relationship Matrix Operations")?;
    headless.wait_for(input)?;
    headless.clear(input)?;
    headless.type_text(input, "1234")?;

    // Leaving the tab and returning must restore the uncommitted text.
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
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
            && pending.contains(" & ")
            && pending.contains("1234"),
        "the support draft must be locatable in Changes: {pending}"
    );
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for(input)?;

    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    support::select_auto_file(&mut headless)?;
    support::wait_slot(&mut headless, "Auto")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for(input)?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("1234"),
        "support point draft must survive a file switch"
    );

    // Row presets must clear only their own draft; the sibling draft must survive.
    let second = "label:/Sirocco/";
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
    headless.answer_dialogs_myself();
    headless.press("role:button[Max All Affinity Points (3200)]")?;
    support::answer_confirmation(&mut headless, "Max All Affinity Points (3200)", "Confirm")?;
    headless.wait_for("text:/Support points applied to pending changes/")?;
    headless.press("role:button >> text:/^Changes/")?;
    let after_preset = headless.screen().texts().join("\n");
    assert!(
        !after_preset.contains("1234"),
        "the preset must clear the support draft: {after_preset}"
    );
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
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

    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for(input)?;
    assert_eq!(
        headless.screen().input_text(input)?,
        Some("3200"),
        "a cleared support draft must not come back after navigation"
    );
    assert_eq!(
        headless.screen().input_text("label:/Sirocco/")?,
        Some("3200"),
        "the sibling support value must persist after navigation"
    );
    Ok(())
}

#[test]
fn support_numeric_draft_commits_on_enter_only_not_tab() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for("Relationship Matrix Operations")?;
    let input = "label:/Points/ >> nth=0";
    headless.wait_for(input)?;
    headless.clear(input)?;
    headless.type_text(input, "1234")?;
    headless.press_key("tab")?;
    assert!(
        headless.screen().matches(r"text:/^Changes \(1\)$/")?
            && !headless.screen().enabled("role:button[Save All]")?,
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
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for(input)?;
    headless.submit(input)?;
    headless.wait_for("text:/Support points applied to pending changes/")?;
    Ok(())
}

#[test]
fn support_bond_titles_use_the_active_interface_language() -> Result<(), String> {
    let _app = IsolatedApp::new("zh-CN", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("角色阵容")?;
    headless.press("role:button[支援]")?;
    headless.wait_for("羁绊关系矩阵操作")?;

    // Support ids are language-free canonical English identifiers; the character list and the
    // partner rows must use the active language's character names.
    for expected in ["嘉丝敏", "茱拉"] {
        headless.clear("按角色名检索")?;
        headless.type_text("按角色名检索", expected)?;
        let character = format!("role:button[{expected}]");
        headless.wait_for(&character)?;
        headless.press(&character)?;
        headless.wait_for(&format!("label:/^点数 .*{expected}/"))?;
        let texts = headless.screen().texts();
        assert!(
            texts.iter().any(|text| text.contains(expected)),
            "the support view does not show the Chinese name {expected}: {texts:?}"
        );
        assert!(
            !texts
                .iter()
                .any(|text| *text == "Jasmine" || *text == "Jurah"),
            "the support view still shows canonical English names: {texts:?}"
        );
    }
    Ok(())
}

#[test]
fn carried_items_preview_only_and_forged_entries_are_blocked() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let auto = app.workspace().expect("synthetic workspace").join("Auto");
    let forged = fefw_core::domain::CarriedItem::forged(0x5001, [0xAB; 8]);
    let normal = fefw_core::domain::CarriedItem::normal(0x5002);
    let mut save =
        fefw_core::domain::SaveFile::from_file(&auto).map_err(|error| error.to_string())?;
    save.write_carried_items(0, &[forged.clone(), normal.clone()])
        .map_err(|error| error.to_string())?;
    std::fs::write(&auto, save.to_bytes(3).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;

    let mut headless = start_headless();
    headless.press("role:tab[Inventory]")?;
    headless.wait_for("Carried Equipment & Items")?;
    headless.wait_for("role:button[Swap] >> nth=0")?;

    assert!(
        !headless.screen().enabled("role:button[Swap] >> nth=0")?,
        "an extended 0x61 entry must not expose Swap"
    );
    assert!(
        headless
            .screen()
            .enabled("role:button[/^Remove/] >> nth=0")?,
        "an extended entry can still be removed with its explicit loss preview"
    );
    headless.wait_for("text:/Extra state/")?;

    headless.press("id:unit-inventory-slot-2 >> role:button[Add]")?;
    headless.wait_for("Search item name")?;
    headless.type_text("label:Search item name", "Sword")?;
    support::wait_input_text(&mut headless, "label:Search item name", "Sword")?;
    let _ = headless.settle();
    headless.wait_for("id:item-option-0")?;
    headless.press("id:item-option-0")?;
    headless.wait_for("role:button[/^Apply/]")?;
    assert!(
        headless.screen().enabled("role:button[/^Apply/]")?,
        "a carried-item add is a format-safe write and must be applicable"
    );
    headless.press("role:button[Cancel] >> nth=0")?;
    headless.wait_for_gone("Search item name", Duration::from_secs(3))?;

    assert!(!headless.screen().matches("id:commit-dock")?);

    let saved = fefw_core::domain::SaveFile::from_file(&auto).map_err(|error| error.to_string())?;
    assert_eq!(
        saved.unit_at(0).map_err(|error| error.to_string())?.items,
        vec![forged, normal],
        "preview-only carried-item interaction changed the stored working copy"
    );
    Ok(())
}

#[test]
fn learned_skill_add_is_preview_only_and_unknown_categories_cannot_confirm() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let mut headless = start_headless();

    headless.press("role:tab[Skills]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.wait_for("Equipped arts")?;
    headless.press("id:unit-skills-arts >> role:button[Add]")?;
    support::open_skill_picker(&mut headless)?;

    headless.type_text("label:Search skill name", "Battle Blow")?;
    headless.wait_for("role:option >> text:/Battle Blow/ >> nth=0")?;
    headless.wait_for("role:option[/Metadata is unavailable/] >> nth=0")?;
    assert!(
        headless.screen().enabled("id:skill-option-0")?,
        "an unknown skill candidate remains available for read-only inspection"
    );
    headless.press_key("down")?;
    headless.wait_until(
        "read-only candidates remain inspectable through keyboard highlighting",
        Duration::from_secs(3),
        |screen| {
            screen
                .accessibility_state("id:skill-option-0")
                .is_ok_and(|state| state.current.is_some() && !state.selected)
        },
    )?;
    headless.press_key("return")?;
    let _ = headless.settle();
    assert!(
        !headless.screen().enabled("role:button[/^Apply/]")?,
        "an unknown-category preview must not permit application"
    );

    headless.clear("label:Search skill name")?;
    headless.type_text("label:Search skill name", "0xCD7E6704")?;
    headless.wait_for("id:skill-option-0")?;
    assert!(
        headless.screen().enabled("id:skill-option-0")?,
        "an available candidate must still accept pointer selection"
    );
    assert!(
        !headless
            .screen()
            .accessibility_state("id:skill-option-0")?
            .disabled
    );
    headless.press("id:skill-option-0")?;
    headless.wait_for("role:button[/^Apply/]")?;
    assert!(
        headless.screen().enabled("role:button[/^Apply/]")?,
        "a learned-list add is a format-safe write and must be applicable"
    );
    headless.press("role:button[Cancel] >> nth=0")?;
    headless.wait_for_gone("Search skill name", Duration::from_secs(3))?;

    // Cancelling the picker must not publish the selection.
    assert!(!headless.screen().matches("id:commit-dock")?);
    let saved = fefw_core::domain::SaveFile::from_file(
        app.workspace().expect("synthetic workspace").join("Auto"),
    )
    .map_err(|error| error.to_string())?;
    let unit = saved.unit_at(0).map_err(|error| error.to_string())?;
    assert_eq!(
        unit.skill_lists.first().and_then(|list| list.first()),
        Some(&0xCD7E_6704),
        "preview-only learned-skill interaction changed the stored equipped list"
    );
    assert!(
        unit.skill_lists.get(5).is_none_or(Vec::is_empty),
        "preview-only learned-skill interaction added a learned entry"
    );
    Ok(())
}

#[test]
fn skill_entry_edit_previews_without_persisting() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let mut headless = start_headless();

    headless.press("role:tab[Skills]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.wait_for("Equipped arts")?;
    headless.press("role:button[Edit] >> nth=0")?;
    support::open_skill_picker(&mut headless)?;

    // A blank picker lists named skills only; raw "Skill 0x" placeholder rows are hidden.
    assert!(
        !headless
            .screen()
            .matches("role:option >> text:/Skill 0x/")?,
        "the blank picker must not be flooded with id placeholders"
    );
    assert!(
        !headless.screen().matches("role:option >> text:/^ · 0x/")?,
        "nameless catalog rows must not render as a bare id suffix"
    );
    assert!(
        !headless.screen().matches("role:option >> text:/^\\[/")?,
        "tooltip/description fragments must not appear as skill names"
    );

    headless.type_text("label:Search skill name", "0x0046307E")?;
    headless.wait_for("id:skill-option-0")?;
    assert_eq!(
        headless.screen().input_text("label:Search skill name")?,
        Some("0x0046307E"),
        "hex search keeps the text the user typed"
    );
    headless.clear("label:Search skill name")?;

    headless.type_text("label:Search skill name", "Battle")?;
    headless.wait_for("role:option >> text:/Battle Blow/ >> nth=0")?;
    assert!(
        !headless
            .screen()
            .matches("role:option >> text:/Draw Back/")?,
        "a non-matching skill must disappear while the query is active"
    );
    assert_eq!(
        headless.screen().input_text("label:Search skill name")?,
        Some("Battle"),
        "the search field keeps the text the user typed"
    );
    headless.press_key("down")?;
    headless.press_key("return")?;
    let _ = headless.settle();
    assert!(
        !headless.screen().enabled("role:button[/^Apply/]")?,
        "unclassified Battle Blow must never become an editable replacement"
    );
    headless.press("role:button[Cancel] >> nth=0")?;
    headless.wait_for_gone("Search skill name", Duration::from_secs(3))?;

    // The Traits destination has its own leaf call and can produce a replacement preview.
    headless.press("role:tab[Skills]")?;
    headless.wait_for("Equipped skills")?;
    headless.press("role:button[Edit] >> nth=1")?;
    support::open_skill_picker(&mut headless)?;
    headless.type_text("label:Search skill name", "0x30B2CCB8")?;
    headless.wait_for("id:skill-option-0")?;
    headless.press("id:skill-option-0")?;
    headless.wait_for("role:button[/^Apply/]")?;
    assert!(
        headless.screen().enabled("role:button[/^Apply/]")?,
        "an equipped-skill replacement is a format-safe write and must be applicable"
    );
    headless.press("role:button[Cancel] >> nth=0")?;
    headless.wait_for_gone("Search skill name", Duration::from_secs(3))?;

    assert!(!headless.screen().matches("id:commit-dock")?);
    let saved = fefw_core::domain::SaveFile::from_file(
        app.workspace().expect("synthetic workspace").join("Auto"),
    )
    .map_err(|error| error.to_string())?;
    let unit = saved.unit_at(0).map_err(|error| error.to_string())?;
    assert_eq!(
        unit.skill_lists.first().and_then(|list| list.first()),
        Some(&0xCD7E_6704),
        "the arts preview changed the stored equipped list"
    );
    assert_eq!(
        unit.skill_lists.get(1),
        Some(&vec![0x1C38_6B31u32, 0x30B2_CCB8, 0x2564_4F52]),
        "the traits preview changed the stored equipped list"
    );
    Ok(())
}

#[test]
fn skill_picker_highlight_is_exposed_as_current() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let mut headless = support::start_headless_desktop();
    headless.press("role:tab[Skills]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.press("role:button[Edit] >> nth=0")?;
    support::open_skill_picker(&mut headless)?;
    headless.type_text("label:Search skill name", "Battle")?;
    headless.wait_for("role:option >> text:/Battle Blow/ >> nth=0")?;
    headless.wait_for("role:option >> text:/Battle Blow/ >> nth=1")?;

    support::wait_deselected(
        &mut headless,
        "id:skill-option-0",
        "no result is active before arrow navigation",
    )?;
    headless.press_key("down")?;
    headless.wait_until(
        "first candidate is current",
        Duration::from_secs(3),
        |screen| {
            screen
                .accessibility_state("id:skill-option-0")
                .is_ok_and(|state| state.current.is_some() && !state.selected)
        },
    )?;
    headless.press_key("down")?;
    support::wait_deselected(
        &mut headless,
        "id:skill-option-0",
        "moving Down must move the exposed selection to the next result",
    )?;
    headless.wait_until(
        "second candidate is current",
        Duration::from_secs(3),
        |screen| {
            screen
                .accessibility_state("id:skill-option-1")
                .is_ok_and(|state| state.current.is_some() && !state.selected)
                && screen
                    .accessibility_state("id:skill-option-0")
                    .is_ok_and(|state| state.current.is_none())
        },
    )?;
    headless.press_key("return")?;
    let _ = headless.settle();
    assert!(
        !headless.screen().enabled("role:button[/^Apply/]")?,
        "highlighting an unclassified result must not confirm it"
    );
    Ok(())
}

#[test]
fn skill_picker_result_rows_are_not_tab_stops() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let mut headless = support::start_headless_desktop();
    headless.press("role:tab[Skills]")?;
    headless.wait_for("Combat arts & skills")?;

    headless.press("id:unit-skills-arts >> role:button[Add]")?;
    support::open_skill_picker(&mut headless)?;
    headless.type_text("label:Search skill name", "0xCD7E6704")?;
    headless.wait_for("id:skill-option-0")?;
    assert!(headless.screen().enabled("id:skill-option-0")?);

    let row = headless
        .screen()
        .press_target("id:skill-option-0")?
        .ok_or_else(|| "skill result row has no press target".to_owned())?;
    let before = headless.screen().commands().len();
    headless.press_key("tab")?;
    assert!(
        !headless.screen().commands()[before..]
            .iter()
            .any(|(id, command)| *id == row && matches!(command, nsh_core::Command::Focus)),
        "Tab must not land on a skill result row"
    );
    // With genuinely unfocusable rows, Return after Tab cannot preview the first row either.
    headless.press_key("return")?;
    let _ = headless.settle();
    assert!(
        !headless.screen().matches("role:button[/^Apply/]")?,
        "Return after Tab must not preview a result row that never received focus"
    );
    Ok(())
}

#[test]
fn skill_picker_supports_keyboard_selection_and_escape() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let mut headless = start_headless();

    headless.press("role:tab[Skills]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.press("id:unit-skills-arts >> role:button[Add]")?;
    support::open_skill_picker(&mut headless)?;
    // The search field autofocuses; the keyboard path is live before any click.

    // Return does nothing until the user has explicitly moved the highlight.
    headless.press_key("return")?;
    assert!(
        !headless.screen().matches("role:button[/^Apply/]")?
            && !headless.screen().matches("id:commit-dock")?,
        "Return without navigation must not select a skill"
    );

    headless.type_text("label:Search skill name", "0xCD7E6704")?;
    headless.wait_for("id:skill-option-0")?;
    // Up starts at the last match, Down wraps to the first, Return previews that first match.
    headless.press_key("up")?;
    headless.press_key("down")?;
    headless.press_key("return")?;
    headless.wait_for("role:button[/^Apply/]")?;
    assert!(
        headless.screen().enabled("role:button[/^Apply/]")?,
        "keyboard selection must reach the same format-safe Apply action"
    );
    assert!(
        !headless.screen().matches("id:commit-dock")?,
        "selecting a candidate must not publish a skill change before Apply"
    );

    // Escape closes the picker while focus is inside it.
    headless.press_key("escape")?;
    headless.wait_for_gone("label:Search skill name", Duration::from_secs(10))?;
    headless.press_key("down")?;
    headless.press_key("return")?;
    let _ = headless.settle();
    assert!(
        !headless.screen().matches("label:Search skill name")?,
        "picker key bindings must not leak after Escape"
    );
    headless.press("id:unit-skills-arts >> role:button[Add]")?;
    support::open_skill_picker(&mut headless)?;
    assert_eq!(
        headless.screen().input_text("label:Search skill name")?,
        Some(""),
        "reopening the picker must start with an empty query"
    );
    headless.press_key("escape")?;
    headless.wait_for_gone("label:Search skill name", Duration::from_secs(10))?;

    assert!(!headless.screen().matches("id:commit-dock")?);
    let saved = fefw_core::domain::SaveFile::from_file(
        app.workspace().expect("synthetic workspace").join("Auto"),
    )
    .map_err(|error| error.to_string())?;
    assert_eq!(
        saved
            .unit_at(0)
            .map_err(|error| error.to_string())?
            .skill_lists
            .get(5),
        Some(&Vec::new()),
        "the keyboard preview wrote a learned entry"
    );
    Ok(())
}

#[test]
fn skill_picker_cancel_keeps_its_trigger_reachable() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let mut headless = support::start_headless_desktop();

    headless.press("role:tab[Skills]")?;
    headless.wait_for("Equipped arts")?;
    headless.press("id:unit-skills-arts >> role:button[Add]")?;
    support::open_skill_picker(&mut headless)?;
    headless.type_text("label:Search skill name", "0xCD7E6704")?;
    headless.wait_for("id:skill-option-0")?;
    headless.press_key("down")?;
    headless.press_key("return")?;
    headless.wait_for("role:button[/^Apply/]")?;
    assert!(headless.screen().enabled("role:button[/^Apply/]")?);

    // The in-row Cancel button closes the picker and keeps focus for Return to reopen it.
    headless.press("role:button[Cancel] >> nth=0")?;
    headless.wait_for_gone("Search skill name", Duration::from_secs(3))?;
    headless.press("id:unit-skills-arts >> role:button[Add]")?;
    support::open_skill_picker(&mut headless)?;
    assert_eq!(
        headless.screen().input_text("label:Search skill name")?,
        Some(""),
        "reopening the picker must start with an empty query"
    );

    // Escape closes the reopened picker; the trigger remains reachable.
    headless.press_key("escape")?;
    headless.wait_for_gone("Search skill name", Duration::from_secs(3))?;
    headless.press("id:unit-skills-arts >> role:button[Add]")?;
    support::open_skill_picker(&mut headless)?;
    headless.press_key("escape")?;
    headless.wait_for_gone("Search skill name", Duration::from_secs(3))?;
    Ok(())
}

#[test]
fn skill_picker_autofocuses_its_search_field() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let mut headless = start_headless();

    headless.press("role:tab[Skills]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.press("id:unit-skills-arts >> role:button[Add]")?;
    support::open_skill_picker(&mut headless)?;

    // No click: the picker's search field takes focus when it opens, so typing filters,
    // Down moves the highlight and Return previews without an explicit focus action.
    headless.type_text("label:Search skill name", "0xCD7E6704")?;
    headless.wait_for("id:skill-option-0")?;
    headless.press_key("down")?;
    headless.press_key("return")?;
    headless.wait_for("role:button[/^Apply/]")?;
    assert!(
        headless.screen().enabled("role:button[/^Apply/]")?,
        "the autofocused keyboard path must reach the format-safe Apply action"
    );
    headless.press_key("escape")?;
    headless.wait_for_gone("Search skill name", Duration::from_secs(3))?;
    assert!(!headless.screen().matches("id:commit-dock")?);
    Ok(())
}

#[test]
fn skill_picker_keys_do_not_hijack_other_fields() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.press("role:tab[Skills]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.press("role:button[Edit] >> nth=0")?;
    support::open_skill_picker(&mut headless)?;

    // Closing the picker must retire its key handlers. A later Return in a field from another
    // section belongs to that field and must not preview or apply the hidden skill picker.
    headless.press_key("escape")?;
    headless.wait_for_gone("Search skill name", Duration::from_secs(10))?;
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "42")?;
    headless.press_key("return")?;
    assert_eq!(headless.screen().input_text("label:Level")?, Some("42"));
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_for("id:commit-dock")?;
    assert!(headless.screen().enabled("role:button[Save All]")?);
    assert!(
        !headless.screen().matches("role:button[/^Apply/]")?,
        "Return in the Level field must not preview a skill replacement"
    );
    headless.press("role:tab[Skills]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.press("role:button[Edit] >> nth=0")?;
    support::open_skill_picker(&mut headless)?;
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
    headless.wait_for(r"text:/^Changes \(1\)$/")?;
    assert!(!headless.screen().enabled("role:button[Save All]")?);

    headless.press_key("escape")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some(initial.as_str()),
        "Escape must restore the last committed value"
    );
    headless.wait_for_gone("id:commit-dock", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn escape_does_not_cancel_a_draft_after_its_field_unmounts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.wait_for(r"text:/^Changes \(1\)$/")?;
    assert!(!headless.screen().enabled("role:button[Save All]")?);

    // Switching domains unmounts the focused field; a retained cancel closure must not fire.
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    headless.press_key("escape")?;

    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "Escape after unmount must not cancel the persisted draft"
    );
    assert!(
        headless.screen().matches(r"text:/^Changes \(1\)$/")?
            && !headless.screen().enabled("role:button[Save All]")?,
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
        headless.screen().matches(r"text:/^Changes \(1\)$/")?
            && !headless.screen().enabled("role:button[Save All]")?,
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
    headless.clear("label:EXP")?;
    headless.type_text("label:EXP", "9999")?;
    headless.wait_for(r"text:/Changes \(2\)/")?;

    // Gained stats are format-safe writers, so their fields stay editable next to the drafts.
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("9 Gained Combat Attributes")?;
    assert!(
        headless.screen().matches("label:Strength")?,
        "a format-safe gained stat must expose its own numeric writer"
    );
    headless.press("role:tab[Profile & Stats]")?;

    // Switching page keeps the uncommitted text; it is not silently committed or dropped.
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "a page switch must restore the Level draft"
    );
    assert_eq!(
        headless.screen().input_text("label:EXP")?,
        Some("9999"),
        "a page switch must restore the EXP draft"
    );

    // Switching file must not apply the draft to a lookalike record in another document.
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    assert!(
        headless.screen().matches(r"text:/Changes \(2\)/")?,
        "directory-wide review must include drafts on the departing file"
    );
    assert_ne!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "a draft must not leak into another file"
    );
    support::select_auto_file(&mut headless)?;
    support::wait_slot(&mut headless, "Auto")?;
    headless.press("role:button[Units]")?;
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
    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;

    // The drafts belong to record #01; the sibling record keeps its committed values. The
    // roster selection and the inspector land on later frames, so poll them.
    headless.press("id:roster-row-1 >> role:button")?;
    headless.wait_until(
        "a draft must not leak into another record",
        Duration::from_secs(10),
        |screen| matches!(screen.input_text("label:Level"), Ok(Some(level)) if level != "150"),
    )?;
    headless.press("id:roster-row-0 >> role:button")?;
    headless.wait_until(
        "an invalid Level draft must survive the record switch",
        Duration::from_secs(10),
        |screen| matches!(screen.input_text("label:Level"), Ok(Some("150"))),
    )?;
    assert_eq!(
        headless.screen().input_text("label:EXP")?,
        Some("9999"),
        "an invalid EXP draft must survive the record switch"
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
    headless.press("id:roster-row-1 >> role:button")?;
    headless.wait_until(
        "the sibling record shows its own committed Level before switching back",
        Duration::from_secs(10),
        |screen| matches!(screen.input_text("label:Level"), Ok(Some(level)) if level != "150"),
    )?;
    headless.press("id:roster-row-0 >> role:button")?;
    headless.wait_until(
        "a committed value must replace its draft after switching back",
        Duration::from_secs(10),
        |screen| matches!(screen.input_text("label:Level"), Ok(Some("42"))),
    )?;

    // Leave the numeric drafts clean for the rest of the shared fixture state.
    headless.clear("label:EXP")?;
    headless.type_text("label:EXP", "50")?;
    headless.submit("label:EXP")?;
    Ok(())
}

#[test]
fn pending_changes_shows_and_discards_unit_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.answer_dialogs_myself();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.wait_for(r"text:/Changes \(1\)/")?;

    assert!(!headless.screen().enabled("role:button[Save All]")?);
    headless.wait_for(r"text:/^Changes \(1\)$/")?;
    assert!(!headless.screen().enabled("role:button[Save All]")?);

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    headless.wait_for("text:/150/")?;
    assert!(
        headless.screen().matches("text:/Invalid draft/")?,
        "an out-of-range draft must be labelled invalid"
    );

    headless.press("role:button[Discard Draft]")?;
    headless.wait_for("No Pending Changes")?;
    assert!(
        !headless.screen().matches("text:/150/")?,
        "discarding the draft must remove its text"
    );

    headless.press("role:button[Units]")?;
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
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Discard Every Pending Change?")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press(
        "Discard All Changes".to_owned(),
    ))?;
    headless.wait_for("No Pending Changes")?;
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

    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("9 Gained Combat Attributes")?;
    assert!(
        headless.screen().enabled("role:button[Max gained stats]")?,
        "the format-safe stat preset must be reachable"
    );
    headless.press("role:tab[Profile & Stats]")?;

    headless.clear("label:EXP")?;
    headless.type_text("label:EXP", "140")?;
    headless.press("id:roster-row-1 >> role:button")?;
    headless.press("id:roster-row-0 >> role:button")?;
    headless.wait_until(
        "an EXP draft must survive a record round trip",
        Duration::from_secs(10),
        |screen| matches!(screen.input_text("label:EXP"), Ok(Some("140"))),
    )?;
    headless.clear("label:EXP")?;
    headless.type_text("label:EXP", "31")?;
    headless.submit("label:EXP")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_until(
        "a committed EXP value must replace its draft",
        Duration::from_secs(10),
        |screen| matches!(screen.input_text("label:EXP"), Ok(Some("31"))),
    )?;
    Ok(())
}

#[test]
fn deleting_a_unit_removes_its_unsettled_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.answer_dialogs_myself();

    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.wait_for(r"text:/Changes \(1\)/")?;
    let _ = headless.settle();

    headless.press("id:roster-delete >> role:button")?;
    support::answer_confirmation(&mut headless, "Delete Unit Confirmation", "Delete")?;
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
    headless.press("id:roster-row-1 >> role:button")?;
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
fn discard_all_clears_drafts_across_the_directory() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.answer_dialogs_myself();
    headless.wait_for("label:Level")?;
    let initial = headless
        .screen()
        .input_text("label:Level")?
        .map(str::to_owned);
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("text:/Auto.*Level/")?;
    headless.wait_for("text:/150/")?;
    headless.press("role:button[Discard All]")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Discard Every Pending Change?")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press(
        "Discard All Changes".to_owned(),
    ))?;
    headless.wait_for("No Pending Changes")?;
    support::select_auto_file(&mut headless)?;
    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        initial.as_deref(),
        "directory discard must also clear the inactive slot's draft"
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
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;

    headless.answer_dialogs_myself();
    headless.press("id:workspace-open-folder >> role:button")?;
    support::answer_confirmation(&mut headless, "Change Save Folder?", "Cancel")?;

    support::select_auto_file(&mut headless)?;
    support::wait_slot(&mut headless, "Auto")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("150"),
        "cancelling the leave decision must keep the inactive file's draft"
    );

    // Confirming "switch folder" must continue into the folder picker, not stop at close.
    headless.press("id:workspace-open-folder >> role:button")?;
    support::answer_confirmation(&mut headless, "Change Save Folder?", "Choose Folder")?;
    headless.wait_for("Open Save Folder")?;
    headless.press("role:dialog[Open Save Folder] >> role:button[Cancel] >> nth=0")?;
    Ok(())
}

#[test]
fn opening_another_folder_clears_roster_and_convoy_table_state() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let workspace = app.workspace().expect("synthetic workspace").to_path_buf();
    let second: PathBuf = workspace
        .parent()
        .expect("workspace parent")
        .join("saves-second");
    std::fs::create_dir_all(&second).map_err(|error| error.to_string())?;
    let save = support::synthetic_save_bytes();
    std::fs::write(second.join("Auto"), &save).map_err(|error| error.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.type_text("label:Search character name", "Leda")?;
    headless.wait_for("Current character is not in the filtered results.")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Page 1 of 2")?;
    headless.press("role:button[Next]")?;
    headless.wait_for("Page 2 of 2")?;
    headless.type_text("Search item name, category or slot", "Item")?;
    headless.wait_for("text:/Page 1 of 2/")?;
    headless.press("role:button[Next]")?;
    headless.wait_for("Page 2 of 2")?;
    headless.press("role:radio[Materials & Supplies]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Materials & Supplies]",
        "the partition must be remembered before another folder opens",
    )?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;

    headless.press("id:workspace-open-folder >> role:button")?;
    headless.wait_for("Open Save Folder")?;
    headless.clear("label:Folder path")?;
    headless.type_text("label:Folder path", &second.display().to_string())?;
    headless.press("role:dialog[Open Save Folder] >> role:button[Open Folder]")?;
    headless.wait_for_gone("role:dialog[Open Save Folder]", Duration::from_secs(5))?;
    // The roster query reset lands on a later frame, so poll the state instead of sleeping:
    // only pumping the engine can apply it.
    headless.wait_until(
        "a new folder must not inherit the previous folder's roster query",
        Duration::from_secs(10),
        |screen| {
            matches!(
                screen.input_text("label:Search character name"),
                Ok(Some(""))
            )
        },
    )?;
    assert!(
        !headless
            .screen()
            .matches("text:/Current character is not in the filtered results./")?,
        "a new folder must not inherit the previous folder's hidden-selection notice"
    );

    headless.press("role:button[Convoy]")?;
    // The pane mounts on the next frame; wait for its table before reading the search field, or
    // the read races the mount and sees no input at all.
    headless.wait_for("Page 1 of 2")?;
    assert_eq!(
        headless
            .screen()
            .input_text("Search item name, category or slot")?,
        Some(""),
        "a new folder must not inherit the previous folder's convoy query"
    );
    support::wait_selected(
        &mut headless,
        "role:radio[Equipment & Items]",
        "a successful folder open must clear the previous convoy partition",
    )?;
    Ok(())
}

#[test]
fn changes_review_lists_drafts_from_every_slot() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    if !headless.screen().matches("label:Level")? {
        support::press_recovery_action(&mut headless, "File details")?;
        headless.press("id:file-details-content >> role:button[Close]")?;
        headless.wait_for("label:Level")?;
    }
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "140")?;
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Pending Changes")?;
    headless.wait_for("Unsettled inputs")?;
    headless.wait_for("text:/Auto.*Level/")?;
    headless.wait_for("text:/Chapter_One.*Level/")?;
    headless.wait_for(r"text:/Changes \(2\)/")?;
    support::select_auto_file(&mut headless)?;
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Pending Changes")?;
    headless.wait_for("text:/Auto.*Level/")?;
    headless.wait_for("text:/150/")?;
    headless.wait_for("text:/140/")?;
    Ok(())
}

#[test]
fn mastery_drafts_survive_record_switches_and_presets() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("Skill & Weapon Proficiencies")?;
    assert!(
        headless.screen().matches("label:Sword")?,
        "existing mastery rows must expose their own numeric writer"
    );
    assert!(
        headless.screen().enabled("role:button[Max masteries]")?,
        "existing mastery rows must expose the format-safe batch preset"
    );

    headless.press("id:roster-row-1 >> role:button")?;
    headless.press("id:roster-row-0 >> role:button")?;
    headless.wait_for("Skill & Weapon Proficiencies")?;
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("9 Gained Combat Attributes")?;
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("Skill & Weapon Proficiencies")?;
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("label:Level")?;
    Ok(())
}

#[test]
fn noop_stat_preset_clears_draft_and_dirty_state() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("9 Gained Combat Attributes")?;
    assert!(
        headless.screen().enabled("role:button[Max gained stats]")?,
        "the format-safe stat preset must be reachable"
    );
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("label:Level")?;
    let current = headless
        .screen()
        .input_text("label:Level")?
        .unwrap_or_default()
        .to_string();
    headless.clear("label:Level")?;
    headless.type_text("label:Level", &current)?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    assert!(
        !headless.screen().matches("id:commit-dock")?,
        "a committed no-op Level value must leave the workspace clean"
    );
    Ok(())
}

#[test]
fn discard_all_clears_legacy_economy_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.answer_dialogs_myself();

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Resources]")?;
    headless.wait_for("label:Campaign Playthrough")?;
    headless.clear("label:Campaign Playthrough")?;
    headless.type_text("label:Campaign Playthrough", "150")?;
    headless.wait_for(r"text:/^Changes \(1\)$/")?;
    assert!(!headless.screen().enabled("role:button[Save All]")?);

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("Unsettled inputs")?;
    headless.wait_for("text:/Campaign Playthrough/")?;
    headless.wait_for("text:/150/")?;
    headless.press("role:button[Discard All]")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Discard Every Pending Change?")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press(
        "Discard All Changes".to_owned(),
    ))?;
    headless.wait_for("No Pending Changes")?;
    assert!(
        !headless.screen().matches("id:commit-dock")?,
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
    headless.answer_dialogs_myself();

    headless.wait_for("Character Roster")?;
    headless.press("role:button[Resources]")?;
    headless.wait_for("label:Campaign Playthrough")?;
    headless.clear("label:Campaign Playthrough")?;
    headless.type_text("label:Campaign Playthrough", "150")?;

    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "20")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    // Return to Auto so the document being discarded is inactive.
    support::select_auto_file(&mut headless)?;
    headless.wait_for("role:combobox[Choose save slot] >> text:Auto")?;

    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("role:button[/Discard Changes in Chapter_One/]")?;
    assert!(
        headless.screen().matches("text:/Campaign Playthrough/")?,
        "the legacy draft must use its localized label, not a raw key"
    );
    headless.press("role:button[/Discard Changes in Chapter_One/]")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Discard Changes in This File?")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press(
        "Discard File Changes".to_owned(),
    ))?;
    headless.wait_for("Unsettled inputs")?;
    assert!(
        headless.screen().matches("text:/150/")?,
        "discarding one file must not delete the active legacy economy draft"
    );
    assert!(
        headless.screen().matches(r"text:/^Changes \(1\)$/")?
            && !headless.screen().enabled("role:button[Save All]")?,
        "the surviving legacy draft must keep the workspace dirty"
    );
    Ok(())
}

#[test]
fn inactive_drafts_block_directory_save_until_resolved() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let original = std::fs::read(app.workspace().expect("workspace").join("Auto"))
        .map_err(|error| error.to_string())?;
    let mut headless = start_headless();
    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "20")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    support::select_auto_file(&mut headless)?;
    support::wait_slot(&mut headless, "Auto")?;
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for(r"text:/Changes \(2\)/")?;
    assert!(!headless.screen().enabled("role:button[Save All]")?);
    headless.press_key("mod+s")?;
    assert!(!headless.screen().enabled("role:button[Save All]")?);
    assert_eq!(
        std::fs::read(app.workspace().expect("workspace").join("Auto"))
            .map_err(|error| error.to_string())?,
        original,
        "a refused directory save must not write the committed diff either"
    );
    headless.press("role:button[Discard Draft]")?;
    headless.press("role:button[Save All]")?;
    headless.wait_for("text:/Saved version #/")?;
    headless.wait_for_gone("id:commit-dock", Duration::from_secs(3))?;
    Ok(())
}

#[test]
fn empty_character_file_shows_an_empty_roster_instead_of_placeholders() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::EmptySave);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;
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
        !headless.screen().matches("label:Search character name")?,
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
    assert!(!headless.screen().enabled("id:roster-add >> role:button")?);
    assert!(
        !headless.screen().matches("label:Search character name")?,
        "the add dialog must not open for a file with no template record"
    );
    assert!(
        !headless
            .screen()
            .enabled("id:roster-delete >> role:button")?
    );
    Ok(())
}

#[test]
fn deleting_the_last_unit_enters_the_empty_roster_state() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.answer_dialogs_myself();

    headless.wait_for("2 units")?;
    for remaining in ["1 units", "0 units"] {
        headless.press("id:roster-delete >> role:button")?;
        support::answer_confirmation(&mut headless, "Delete Unit Confirmation", "Delete")?;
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
        !headless.screen().matches("label:Search character name")?,
        "the filter must hide as soon as the roster becomes empty"
    );
    Ok(())
}

#[test]
fn numeric_fields_state_their_range_and_keep_invalid_drafts() -> Result<(), String> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    let styles = Arc::new(Mutex::new(HashMap::new()));
    let observed = Arc::clone(&styles);
    headless.observe(move |_, batch| {
        for item in &batch.items {
            if let nsh_core::MountItem::ViewStyle { id, style } = item {
                observed
                    .lock()
                    .expect("observed styles")
                    .insert(*id, (**style).clone());
            }
        }
    });

    headless.wait_for("Character Roster")?;
    // The writable field itself states what it accepts instead of hiding the range in its label.
    headless.wait_for("1–99")?;
    assert_eq!(
        headless
            .screen()
            .texts()
            .iter()
            .filter(|text| **text == "1–99")
            .count(),
        1,
        "Level must state its accepted range exactly once",
    );
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("9 Gained Combat Attributes")?;
    assert!(
        headless
            .screen()
            .matches("text:/Level-up gains \\(0–50\\), added to each base stat./")?,
        "a format-safe gained stat must advertise its numeric writer range"
    );
    headless.press("role:tab[Profile & Stats]")?;

    // A draft outside the range keeps its text and does not commit on Enter.
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "999")?;
    headless.submit("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("999"),
        "an out-of-range draft must stay visible for correction"
    );
    assert_eq!(
        headless
            .screen()
            .texts()
            .iter()
            .filter(|text| **text == "1–99")
            .count(),
        1,
        "an invalid Level draft must not duplicate its range as a suffix and warning",
    );
    let input = headless
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|node| {
            node.kind == nsh_core::ViewKind::Input
                && headless
                    .screen()
                    .input_text(&format!("view:{}", node.id))
                    .is_ok_and(|value| value == Some("999"))
        })
        .expect("retained invalid Level input");
    assert_eq!(
        styles.lock().expect("observed styles")[&input.id]
            .borders
            .colors,
        [nsh_core::Color::from(fefw_ui::theme::colors::STATUS_WARNING.dark); 4],
        "the invalid draft retains its warning border",
    );

    // A stepper never silently replaces an invalid draft: it disables until the text is
    // corrected, so the user keeps seeing exactly what they typed.
    assert!(
        headless.press("role:button[Increase value Level]").is_err(),
        "the stepper must be disabled while the draft is invalid"
    );
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("999"),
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
    assert_eq!(
        headless
            .screen()
            .texts()
            .iter()
            .filter(|text| **text == "1–99")
            .count(),
        1,
        "the corrected Level keeps one range hint",
    );
    assert!(!headless.screen().matches("text:0–99")?);
    headless.clear("label:EXP")?;
    headless.type_text("label:EXP", "100")?;
    headless.submit("label:EXP")?;
    assert_eq!(headless.screen().input_text("label:EXP")?, Some("100"));
    assert_eq!(
        headless
            .screen()
            .texts()
            .iter()
            .filter(|text| **text == "0–99")
            .count(),
        1,
        "a compact hidden range must appear once for an invalid draft",
    );
    assert!(headless.screen().matches("text:/99")?);
    headless.clear("label:EXP")?;
    headless.type_text("label:EXP", "42")?;
    headless.submit("label:EXP")?;
    assert!(!headless.screen().matches("text:0–99")?);
    assert!(headless.screen().matches("text:/99")?);
    Ok(())
}

#[test]
fn new_unit_dialog_supports_keyboard_choice_navigation() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = support::start_headless_desktop();

    headless.wait_for("Character Roster")?;
    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Leda",
    )?;

    // Return without moving the highlight must not choose anything.
    headless.press_key("return")?;
    assert!(
        !headless.screen().matches("text:/Character · Leda/")?,
        "Return must not select before the user moves the highlight"
    );

    // Down highlights the first match, Return selects it and advances to the class search.
    headless.press_key("down")?;
    headless.press_key("return")?;
    headless.wait_for("text:/Character · Leda/")?;

    headless.type_text("Search class name", "Hunter")?;
    headless.press_key("down")?;
    headless.press_key("return")?;
    headless.wait_for("text:/Class · Hunter/")?;

    headless.press_key("return")?;
    assert!(
        !headless
            .screen()
            .matches("text:/Added Leda to the roster/")?
    );
    headless.press_key("tab")?;
    headless.press_key("tab")?;
    headless.press_key("return")?;
    headless.wait_for("text:/Added Leda to the roster/")?;
    headless.wait_for("3 units")?;
    Ok(())
}

#[test]
fn batch_sheet_native_scope_and_keyboard_actions_preserve_the_background() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = support::start_headless_desktop();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Select]")?;
    headless.press("id:roster-row-1 >> role:button")?;
    headless.wait_for("text:/1 selected/")?;
    headless.press("role:button[Batch Edit]")?;
    headless.wait_for("role:dialog[Batch Edit Levels]")?;

    let nodes = headless.screen().layout_nodes();
    let inspector = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("inspector-sheet"))
        .ok_or_else(|| "the batch inspector is not mounted".to_owned())?;
    let mut parent = inspector.parent;
    let native_scope = loop {
        let Some(node) = nodes.iter().find(|node| node.id == parent) else {
            break false;
        };
        if node.kind == nsh_core::ViewKind::Modal {
            break true;
        }
        if parent == nsh_core::ROOT_ID {
            break false;
        }
        parent = node.parent;
    };
    assert!(
        native_scope,
        "the inspector must be inside a native modal focus scope"
    );
    for (direction, character, expected) in [("tab", "4", "14"), ("shift+tab", "2", "142")] {
        for _ in 0..4 {
            headless.press_key(direction)?;
        }
        headless.press_key(character)?;
        assert_eq!(
            headless
                .screen()
                .input_text("role:dialog[Batch Edit Levels] >> label:Level")?,
            Some(expected),
            "native focus traversal must wrap among Dismiss, Level, Cancel and Apply"
        );
    }
    headless.clear("role:dialog[Batch Edit Levels] >> label:Level")?;
    headless.type_text("role:dialog[Batch Edit Levels] >> label:Level", "1")?;
    headless.press_key("tab")?;
    headless.press_key("tab")?;
    headless.press_key("shift+tab")?;

    // Cancel closes; reopening resets the cycle to the Level input.
    headless.press_key("return")?;
    headless.wait_for_gone("role:dialog[Batch Edit Levels]", Duration::from_secs(3))?;
    assert_eq!(headless.screen().input_text("label:Level")?, Some("1"));
    assert!(!headless.screen().matches("id:commit-dock")?);
    let before_reopen = headless.screen().commands().len();
    headless.press("role:button[Batch Edit]")?;
    headless.wait_for("role:dialog[Batch Edit Levels]")?;
    let reopened = &headless.screen().commands()[before_reopen..];
    let reopened_level = reopened
        .iter()
        .rev()
        .find_map(|(id, command)| {
            matches!(
                command,
                nsh_core::Command::SetSelection { start: 0, end: 1 }
            )
            .then_some(*id)
        })
        .ok_or_else(|| format!("reopened dialog must select Level: {reopened:?}"))?;
    assert!(
        reopened
            .iter()
            .any(|(id, command)| *id == reopened_level
                && matches!(command, nsh_core::Command::Focus)),
        "reopening the dialog must focus the Level input again"
    );

    // The pointer-only steppers keep working with the mouse even though Tab skips them.
    headless.press("role:dialog[Batch Edit Levels] >> text:/^\\+$/")?;
    assert_eq!(
        headless
            .screen()
            .input_text("role:dialog[Batch Edit Levels] >> label:Level")?,
        Some("2"),
        "pointer-only stepper must still nudge the value"
    );

    // An invalid draft disables both steppers; without the pointer guard a nudge would commit
    // a fresh value and rewrite the text, so the retained "150" is a discriminating check.
    headless.clear("role:dialog[Batch Edit Levels] >> label:Level")?;
    headless.type_text("role:dialog[Batch Edit Levels] >> label:Level", "150")?;
    assert_eq!(
        headless
            .screen()
            .input_text("role:dialog[Batch Edit Levels] >> label:Level")?,
        Some("150")
    );
    headless.press("role:dialog[Batch Edit Levels] >> text:/^\\+$/")?;
    assert_eq!(
        headless
            .screen()
            .input_text("role:dialog[Batch Edit Levels] >> label:Level")?,
        Some("150"),
        "the disabled stepper must ignore pointer presses instead of committing"
    );
    assert!(
        !headless
            .screen()
            .enabled("role:dialog[Batch Edit Levels] >> role:button[Apply]")?
    );
    headless.press_key("escape")?;
    headless.wait_for_gone("role:dialog[Batch Edit Levels]", Duration::from_secs(3))?;
    Ok(())
}

#[test]
fn batch_dialog_refocus_selects_the_whole_draft() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = support::start_headless_desktop();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Select]")?;
    headless.press("id:roster-row-1 >> role:button")?;
    headless.wait_for("text:/1 selected/")?;
    headless.press("role:button[Batch Edit]")?;
    headless.wait_for("role:dialog[Batch Edit Levels]")?;
    let initial_target = headless
        .screen()
        .commands()
        .iter()
        .rev()
        .find_map(|(id, command)| {
            matches!(
                command,
                nsh_core::Command::SetSelection { start: 0, end: 1 }
            )
            .then_some(*id)
        })
        .ok_or_else(|| "opening the dialog must select the prefilled value".to_owned())?;

    let before_draft = headless.screen().commands().len();
    headless.press_key("4")?;
    headless.press_key("2")?;
    assert_eq!(
        headless
            .screen()
            .input_text("role:dialog[Batch Edit Levels] >> label:Level")?,
        Some("142")
    );

    headless.press_key("tab")?;
    headless.press_key("shift+tab")?;
    let after_refocus = &headless.screen().commands()[before_draft..];
    let draft_target = after_refocus
        .iter()
        .find_map(|(id, command)| {
            matches!(
                command,
                nsh_core::Command::SetSelection { start: 0, end: 3 }
            )
            .then_some(*id)
        })
        .ok_or_else(|| format!("no full-draft selection after refocus: {after_refocus:?}"))?;
    assert_eq!(
        draft_target, initial_target,
        "refocus must select the whole displayed draft on the same Level input"
    );
    headless.press_key("escape")?;
    headless.wait_for_gone("role:dialog[Batch Edit Levels]", Duration::from_secs(3))?;
    Ok(())
}

#[test]
fn roster_multi_select_clears_when_the_active_file_changes() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;

    headless.press("role:button[Select]")?;
    headless.press("id:roster-row-1 >> role:button")?;
    headless.wait_for("text:/1 selected/")?;

    // Chapter_One is copied from the same synthetic save, so its count matches Auto; the
    // selection must still not survive into a different document.
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.wait_for("role:button[Select]")?;
    headless.press("role:button[Select]")?;
    headless.wait_for("text:/0 selected/")?;
    assert!(
        !headless.screen().matches("text:/1 selected/")?,
        "a file switch must clear the batch selection"
    );
    Ok(())
}

#[test]
fn roster_search_is_kept_per_file() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;

    headless.type_text("label:Search character name", "Leda")?;
    headless.wait_for("Current character is not in the filtered results.")?;

    // A different document must not inherit Auto's query or its hidden-selection notice.
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    assert_eq!(
        headless
            .screen()
            .input_text("label:Search character name")?,
        Some(""),
        "a file switch must start the roster with an empty query"
    );
    assert!(
        !headless
            .screen()
            .matches("text:/Current character is not in the filtered results./")?,
        "another file must not inherit the previous file's hidden-selection notice"
    );
    headless.wait_for("2 units")?;

    // Returning to Auto restores exactly that file's query.
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    assert_eq!(
        headless
            .screen()
            .input_text("label:Search character name")?,
        Some("Leda"),
        "returning to a file must restore its roster query"
    );
    headless.wait_for("Current character is not in the filtered results.")?;
    Ok(())
}

#[test]
fn roster_multi_select_clears_when_the_roster_changes() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.answer_dialogs_myself();
    headless.wait_for("Character Roster")?;

    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Leda",
    )?;
    headless.press("role:option[/^Leda /]")?;
    headless.type_text("Search class name", "Hunter")?;
    headless.press("role:option[/^Hunter /]")?;
    headless.press("role:dialog[Add Character] >> role:button[Add Character]")?;
    headless.wait_for("3 units")?;

    // Inspect Leda (#03) and batch-select a different record (#01). The delete action names the
    // inspected row, so the after-state proves it deleted #03 rather than the selected #01.
    headless.press("id:roster-row-2 >> role:button")?;
    headless.press("role:button[Select]")?;
    headless.press("id:roster-row-0 >> role:button")?;
    headless.wait_for("text:/1 selected/")?;
    headless.wait_for("role:button[Delete #03]")?;
    let delete_target = headless
        .screen()
        .press_target("role:button[Delete #03]")?
        .ok_or_else(|| "batch delete trigger has no press target".to_owned())?;

    headless.press("role:button[Delete #03]")?;
    headless.wait_until(
        "delete inspected native confirmation",
        Duration::from_secs(3),
        |screen| {
            screen
                .dialogs()
                .last()
                .is_some_and(|dialog| dialog.title.as_deref() == Some("Delete Unit Confirmation"))
        },
    )?;
    let before_confirm = headless.screen().commands().len();
    support::answer_confirmation(&mut headless, "Delete Unit Confirmation", "Delete")?;
    headless.wait_for("text:/0 selected/")?;
    assert!(
        headless.screen().commands()[before_confirm..]
            .iter()
            .any(
                |(id, command)| *id == delete_target && matches!(command, nsh_core::Command::Focus)
            ),
        "closing the delete confirmation must return focus to the batch delete trigger"
    );
    assert!(
        !headless.screen().matches("role:button[Leda]")?,
        "the inspected Leda row must be the one deleted, not the selected #01"
    );
    headless.wait_for("id:roster-row-0")?;

    // The stale selection must not let a batch open; the user has to select again.
    assert!(!headless.screen().enabled("role:button[Batch Edit]")?);
    assert!(
        !headless
            .screen()
            .matches("role:dialog[Batch Edit Levels]")?,
        "a stale selection must not open the batch dialog"
    );

    // Leaving select mode brings back the unit count, which the header shows in its place.
    headless.press("role:button[Done]")?;
    headless.wait_for("2 units")?;
    Ok(())
}

#[test]
fn roster_multi_select_applies_level_to_every_selected_record() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;

    // Leave an uncommitted Level draft on the inspected record; the batch must replace it.
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "7")?;

    headless.press("role:button[Select]")?;
    headless.wait_for("text:/0 selected/")?;
    headless.press("id:roster-row-1 >> role:button")?;
    headless.wait_for("text:/1 selected/")?;
    headless.press("id:roster-row-0 >> role:button")?;
    headless.wait_for("text:/2 selected/")?;

    // Clear empties the selection without leaving the mode; re-select for the batch.
    headless.press("role:button[Clear]")?;
    headless.wait_for("text:/0 selected/")?;
    headless.press("id:roster-row-1 >> role:button")?;
    headless.press("id:roster-row-0 >> role:button")?;
    headless.wait_for("text:/2 selected/")?;

    let before_open = headless.screen().commands().len();
    headless.press("role:button[Batch Edit]")?;
    headless.wait_for("role:dialog[Batch Edit Levels]")?;
    let after_open = &headless.screen().commands()[before_open..];
    let selection_target = after_open
        .iter()
        .find_map(|(id, command)| {
            matches!(
                command,
                nsh_core::Command::SetSelection { start: 0, end: 1 }
            )
            .then_some(*id)
        })
        .ok_or_else(|| format!("no Level selection command: {after_open:?}"))?;
    assert!(
        after_open
            .iter()
            .any(|(id, command)| *id == selection_target
                && matches!(command, nsh_core::Command::Focus)),
        "focus must land on the selected Level input, not another control"
    );
    // The headless driver emits the focus/selection commands but does not honor the selection
    // for character edits, so clear explicitly before typing the target value.
    headless.clear("role:dialog[Batch Edit Levels] >> label:Level")?;
    headless.type_text("role:dialog[Batch Edit Levels] >> label:Level", "42")?;
    headless.press_key("return")?;
    headless.press("role:dialog[Batch Edit Levels] >> role:button[Apply]")?;
    headless.wait_for_gone("role:dialog[Batch Edit Levels]", Duration::from_secs(3))?;
    headless.wait_for("text:/2 characters updated/")?;
    headless.wait_for("text:/0 selected/")?;
    headless.wait_for("text:/Lv.42/")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("42"),
        "the committed batch level must replace the stale Level draft"
    );
    headless.press("role:button[Done]")?;
    headless.wait_for("role:button[Select]")?;

    headless.press("role:button[Save All]")?;
    headless.wait_for("text:/version #2/")?;
    let saved = fefw_core::domain::SaveFile::from_file(
        app.workspace().expect("synthetic workspace").join("Auto"),
    )
    .map_err(|error| error.to_string())?;
    for index in 0..2 {
        let level = saved
            .unit_at(index)
            .map_err(|error| error.to_string())?
            .level;
        assert_eq!(level, 42, "record #{index} must receive the batch level");
    }
    Ok(())
}

#[test]
fn roster_search_arrows_move_the_selected_record() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..2u32 {
        save.new_unit(0, 0x9000_0000 + offset, 0x3333_4444)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("4 units")?;

    // Focus the roster search without changing its query; Down moves from #01 to #02 and Up
    // returns, while the query stays intact.
    headless.clear("label:Search character name")?;
    headless.press_key("end")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-0",
        "End before arrow navigation must keep its text-caret meaning",
    )?;
    headless.press_key("down")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-1",
        "Down in the roster search must select #02",
    )?;
    headless.press_key("down")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-2",
        "Down must continue to #03",
    )?;
    headless.press_key("up")?;
    support::wait_selected(&mut headless, "id:roster-row-1", "Up must return to #02")?;
    headless.press_key("end")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-3",
        "End must select the last visible row",
    )?;
    headless.press_key("home")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-0",
        "Home must select the first visible row",
    )?;
    assert_eq!(
        headless
            .screen()
            .input_text("label:Search character name")?,
        Some(""),
        "navigation keys must not edit the search query"
    );

    // A filter that hides the current record enters at its first visible result and wraps
    // within the one remaining match.
    headless.type_text("label:Search character name", "0x90000001")?;
    headless.press_key("down")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-3",
        "Down from a hidden selection must select the first visible row",
    )?;
    headless.press_key("down")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-3",
        "Down must wrap within the single filtered row",
    )?;
    headless.press_key("up")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-3",
        "Up must stay on the single filtered row",
    )?;
    assert_eq!(
        headless
            .screen()
            .input_text("label:Search character name")?,
        Some("0x90000001"),
        "the filtered query must survive arrow navigation"
    );

    // Focus a numeric field; the roster binding must be gone, so Down edits that field's draft
    // instead of moving the roster selection.
    headless.clear("label:Level")?;
    headless.press_key("down")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-3",
        "Down outside the search must not move the roster selection",
    )?;
    Ok(())
}

#[test]
fn roster_arrows_keep_the_active_row_in_view() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..12u32 {
        save.new_unit(0, 0x9000_0000 + offset, 0x3333_4444)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("14 units")?;
    headless.clear("label:Search character name")?;
    for _ in 0..10 {
        headless.press_key("down")?;
    }
    support::wait_selected(
        &mut headless,
        "id:roster-row-10",
        "ten Downs from #01 must select #11",
    )?;
    wait_for_roster_row_in_view(&mut headless, "roster-row-10")?;
    let (row_top, row_bottom, top, bottom) = bounds_by_test_id(headless.screen(), "roster-row-10")?;
    assert!(
        row_top >= top - 0.5 && row_bottom <= bottom + 0.5,
        "arrow navigation must keep the active row in view: row {row_top}..{row_bottom}, viewport {top}..{bottom}"
    );
    Ok(())
}

#[test]
fn roster_reports_when_the_selected_unit_is_filtered_out() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..12u32 {
        save.new_unit(0, 0x9000_0000 + offset, 0x3333_4444)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("14 units")?;

    // Move the inspected record to the end of the roster so clearing the filter must scroll.
    headless.clear("label:Search character name")?;
    headless.press_key("down")?;
    headless.press_key("end")?;
    headless.wait_for("id:roster-row-13")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-13",
        "End must inspect the last record",
    )?;

    headless.type_text("label:Search character name", "Leda")?;
    headless.wait_for("Current character is not in the filtered results.")?;
    headless.wait_for("role:button[Clear filter]")?;

    headless.press("role:button[Clear filter]")?;
    headless.wait_for_gone(
        "text:/Current character is not in the filtered results./",
        Duration::from_secs(3),
    )?;
    assert_eq!(
        headless
            .screen()
            .input_text("label:Search character name")?,
        Some(""),
        "Clear filter must empty the roster search"
    );
    headless.wait_for("id:roster-row-13")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-13",
        "Clear filter must keep the inspected record selected",
    )?;
    wait_for_roster_row_in_view(&mut headless, "roster-row-13")?;
    let (top, bottom, viewport_top, viewport_bottom) =
        bounds_by_test_id(headless.screen(), "roster-row-13")?;
    assert!(
        top >= viewport_top - 0.5 && bottom <= viewport_bottom + 0.5,
        "Clear filter must reveal the inspected row: row {top}..{bottom}, viewport {viewport_top}..{viewport_bottom}"
    );

    // A non-empty query that still matches the inspected record must not show the notice.
    headless.type_text("label:Search character name", "Unit #")?;
    assert_eq!(
        headless
            .screen()
            .input_text("label:Search character name")?,
        Some("Unit #")
    );
    support::wait_selected(
        &mut headless,
        "id:roster-row-13",
        "the matching query must keep #14 inspected",
    )?;
    assert!(
        !headless
            .screen()
            .matches("text:/Current character is not in the filtered results./")?,
        "the notice must only appear when the selected record is actually hidden"
    );
    Ok(())
}

#[test]
fn roster_search_and_anchor_survive_tab_switch() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..12u32 {
        save.new_unit(0, 0x9000_0000 + offset, 0x3333_4444)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("14 units")?;

    // Inspect the last record so returning to the tab must restore a scrolled anchor.
    headless.clear("label:Search character name")?;
    headless.press_key("down")?;
    headless.press_key("end")?;
    headless.wait_for("id:roster-row-13")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-13",
        "End must inspect the last record before switching tabs",
    )?;
    wait_for_roster_row_in_view(&mut headless, "roster-row-13")?;

    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    // Keys can arrive while the roster pane's owner is gone; its stale handlers must be inert.
    headless.press_key("end")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.wait_for("id:roster-row-13")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-13",
        "returning to the tab must keep the inspected record",
    )?;
    wait_for_roster_row_in_view(&mut headless, "roster-row-13")?;
    let (top, bottom, viewport_top, viewport_bottom) =
        bounds_by_test_id(headless.screen(), "roster-row-13")?;
    assert!(
        top >= viewport_top - 0.5 && bottom <= viewport_bottom + 0.5,
        "returning to the tab must restore the roster anchor: row {top}..{bottom}, viewport {viewport_top}..{viewport_bottom}"
    );

    // A non-empty query must survive the tab switch with its filtered state and notice.
    headless.type_text("label:Search character name", "Leda")?;
    headless.wait_for("Current character is not in the filtered results.")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    assert_eq!(
        headless
            .screen()
            .input_text("label:Search character name")?,
        Some("Leda"),
        "the roster search must survive tab switches"
    );
    headless.wait_for("Current character is not in the filtered results.")?;

    headless.press("role:button[Clear filter]")?;
    headless.wait_for_gone(
        "text:/Current character is not in the filtered results./",
        Duration::from_secs(3),
    )?;
    headless.wait_for("id:roster-row-13")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-13",
        "clearing the restored filter must keep the inspected record",
    )?;
    Ok(())
}

#[test]
fn roster_page_keys_move_by_one_viewport() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..12u32 {
        save.new_unit(0, 0x9000_0000 + offset, 0x3333_4444)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("14 units")?;
    headless.clear("label:Search character name")?;

    // Derive the page size from the laid-out row and viewport, using the same 6px gap.
    wait_for_roster_row_in_view(&mut headless, "roster-row-0")?;
    let (row_top, row_bottom, viewport_top, viewport_bottom) =
        bounds_by_test_id(headless.screen(), "roster-row-0")?;
    let row_height = row_bottom - row_top;
    let viewport_height = viewport_bottom - viewport_top;
    let page = (viewport_height / row_height).floor() as usize;
    assert!(page >= 2, "a page must cover several rows, got {page}");

    headless.press_key("pagedown")?;
    support::wait_selected(
        &mut headless,
        &format!("id:roster-row-{page}"),
        "PageDown from #01 must land one viewport later",
    )?;
    wait_for_roster_row_in_view(&mut headless, &format!("roster-row-{page}"))?;
    let (top, bottom, viewport_top, viewport_bottom) =
        bounds_by_test_id(headless.screen(), &format!("roster-row-{page}"))?;
    assert!(
        top >= viewport_top - 0.5 && bottom <= viewport_bottom + 0.5,
        "PageDown must keep the new active row visible: row {top}..{bottom}, viewport {viewport_top}..{viewport_bottom}"
    );

    headless.press_key("pageup")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-0",
        "PageUp must return one viewport earlier",
    )?;

    for _ in 0..4 {
        headless.press_key("pagedown")?;
    }
    support::wait_selected(
        &mut headless,
        "id:roster-row-13",
        "repeated PageDown must clamp on the last visible record",
    )?;
    wait_for_roster_row_in_view(&mut headless, "roster-row-13")?;
    let (top, bottom, viewport_top, viewport_bottom) =
        bounds_by_test_id(headless.screen(), "roster-row-13")?;
    assert!(
        top >= viewport_top - 0.5 && bottom <= viewport_bottom + 0.5,
        "clamped PageDown must reveal the last record: row {top}..{bottom}, viewport {viewport_top}..{viewport_bottom}"
    );
    Ok(())
}

#[test]
fn new_unit_reveals_the_created_row() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..12u32 {
        save.new_unit(0, 0x9000_0000 + offset, 0x3333_4444)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("14 units")?;
    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Leda",
    )?;
    headless.press("role:option[/^Leda /]")?;
    headless.wait_for("Character · Leda")?;
    headless.type_text("Search class name", "Hunter")?;
    headless.press("role:option[/^Hunter /]")?;
    headless.wait_for("Class · Hunter")?;
    headless.press("role:dialog[Add Character] >> role:button[Add Character]")?;
    headless.wait_for("text:/Added Leda to the roster/")?;
    headless.wait_for("15 units")?;

    wait_for_roster_row_in_view(&mut headless, "roster-row-14")?;
    let (row_top, row_bottom, top, bottom) = bounds_by_test_id(headless.screen(), "roster-row-14")?;
    assert!(
        row_top >= top - 0.5 && row_bottom <= bottom + 0.5,
        "created row must be scrolled into the roster: row {row_top}..{row_bottom}, viewport {top}..{bottom}"
    );
    Ok(())
}

#[test]
fn filtered_creation_reveals_when_its_filter_clears() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..12u32 {
        save.new_unit(0, 0x9000_0000 + offset, 0x3333_4444)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("14 units")?;
    headless.type_text("label:Search character name", "Unit #")?;
    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Leda",
    )?;
    headless.press("role:option[/^Leda /]")?;
    headless.wait_for("Character · Leda")?;
    headless.type_text("Search class name", "Hunter")?;
    headless.press("role:option[/^Hunter /]")?;
    headless.wait_for("Class · Hunter")?;
    headless.press("role:dialog[Add Character] >> role:button[Add Character]")?;
    headless.wait_for("15 units")?;

    // The filter hid the new row and the request stayed pending. Clearing the filter without
    // selecting anything else must reveal the created row, not discard the request.
    headless.clear("label:Search character name")?;
    wait_for_roster_row_in_view(&mut headless, "roster-row-14")?;
    let (row_top, row_bottom, top, bottom) = bounds_by_test_id(headless.screen(), "roster-row-14")?;
    assert!(
        row_top >= top - 0.5 && row_bottom <= bottom + 0.5,
        "clearing the filter must reveal the created row: row {row_top}..{row_bottom}, viewport {top}..{bottom}"
    );
    Ok(())
}

#[test]
fn stale_reveal_request_does_not_scroll_a_later_selected_row() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..12u32 {
        save.new_unit(0, 0x9000_0000 + offset, 0x3333_4444)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("14 units")?;
    // Hide the record that is about to be created, so its row never lays out and cannot
    // consume the reveal request.
    headless.type_text("label:Search character name", "Unit #")?;
    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Leda",
    )?;
    headless.press("role:option[/^Leda /]")?;
    headless.wait_for("Character · Leda")?;
    headless.type_text("Search class name", "Hunter")?;
    headless.press("role:option[/^Hunter /]")?;
    headless.wait_for("Class · Hunter")?;
    headless.press("role:dialog[Add Character] >> role:button[Add Character]")?;
    headless.wait_for("15 units")?;

    // Selecting another row invalidates the creation request. Check that before touching the
    // filter, so this isolates the selected-index effect.
    headless.press("id:roster-row-0 >> role:button")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-0",
        "manual selection supersedes creation",
    )?;

    // Clearing the filter must not late-scroll back to the abandoned creation target.
    headless.clear("label:Search character name")?;
    let _ = headless.settle();
    let new_row = bounds_by_test_id(headless.screen(), "roster-row-14");
    assert!(
        new_row.is_err()
            || new_row.is_ok_and(|(row_top, row_bottom, top, bottom)| row_top < top - 0.5
                || row_bottom > bottom + 0.5),
        "a stale creation request must not scroll to the created row after manual selection"
    );
    Ok(())
}

/// Opt-in production-save check. Set `FEFW_REAL_SAVE_DIR` to a directory with an `Auto` file
/// (defaults to `~/Downloads/000`); the test is skipped when the file is absent.
#[test]
#[ignore = "requires a real save: FEFW_REAL_SAVE_DIR or ~/Downloads/000/Auto"]
fn real_save_roster_flow_smoke() -> Result<(), String> {
    let root = std::env::var_os("FEFW_REAL_SAVE_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| std::path::PathBuf::from(home).join("Downloads/000"))
        })
        .ok_or_else(|| "no real-save directory".to_owned())?;
    let source = root.join("Auto");
    if !source.is_file() {
        eprintln!("skipping real-save check: {} is absent", source.display());
        return Ok(());
    }

    let source_bytes = std::fs::read(&source).map_err(|error| error.to_string())?;
    let _app = IsolatedApp::new_with_real_auto("en-US", "dark", &source);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("id:roster-row-0")?;

    let unit_count = headless
        .screen()
        .texts()
        .into_iter()
        .find_map(|text| {
            text.strip_suffix(" units")
                .and_then(|count| count.parse::<usize>().ok())
        })
        .ok_or_else(|| "roster unit count is missing".to_owned())?;
    assert!(unit_count > 0, "real save must expose at least one unit");
    eprintln!("real save roster: {unit_count} units");

    // Filtering and keyboard selection work on real catalog names.
    headless.clear("label:Search character name")?;
    headless.press_key("down")?;
    assert!(
        unit_count < 2 || headless.screen().selected("id:roster-row-1")?,
        "Down must select the second real record"
    );
    headless.press_key("pageup")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-0",
        "PageUp must return to the first real record",
    )?;
    headless.press_key("pagedown")?;
    assert!(
        unit_count < 2 || !headless.screen().selected("id:roster-row-0")?,
        "PageDown must leave the first real record"
    );

    assert!(!headless.screen().matches("role:tab[Growth]")?);
    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("label:Level")?;

    // Opening and cancelling the creation dialog exercises real catalog names without writing.
    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.press("role:dialog[Add Character] >> role:button[Cancel]")?;
    headless.wait_for_gone("role:dialog[Add Character]", Duration::from_secs(3))?;

    // Edit, save, and re-read the copied real record; the source file stays byte-identical.
    headless.clear("label:Search character name")?;
    headless.press_key("down")?;
    headless.press_key("home")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-0",
        "Home must return to the first real record before editing",
    )?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "42")?;
    headless.press_key("return")?;
    headless.wait_for("id:commit-dock")?;
    assert!(headless.screen().enabled("role:button[Save All]")?);
    headless.press("role:button[Save All]")?;
    headless.wait_for("text:/version #2/")?;
    let edited_path = _app.workspace().expect("real-save workspace").join("Auto");
    let edited =
        fefw_core::domain::SaveFile::from_file(&edited_path).map_err(|error| error.to_string())?;
    let level = edited.unit_at(0).map_err(|error| error.to_string())?.level;
    assert_eq!(
        level, 42,
        "saved real-copy record must keep the edited level"
    );

    // The same real file also drives the multi-select batch path end to end.
    headless.press("role:button[Select]")?;
    headless.press("id:roster-row-1 >> role:button")?;
    headless.press("id:roster-row-2 >> role:button")?;
    headless.wait_for("text:/2 selected/")?;
    headless.press("role:button[Batch Edit]")?;
    headless.wait_for("role:dialog[Batch Edit Levels]")?;
    headless.clear("role:dialog[Batch Edit Levels] >> label:Level")?;
    headless.type_text("role:dialog[Batch Edit Levels] >> label:Level", "43")?;
    headless.press_key("return")?;
    headless.press("role:dialog[Batch Edit Levels] >> role:button[Apply]")?;
    headless.wait_for("text:/2 characters updated/")?;
    headless.press("role:button[Done]")?;
    headless.press("role:button[Save All]")?;
    headless.wait_for("text:/version #3/")?;
    let edited =
        fefw_core::domain::SaveFile::from_file(&edited_path).map_err(|error| error.to_string())?;
    for (index, expected) in [(0usize, 42u8), (1, 43), (2, 43)] {
        let level = edited
            .unit_at(index)
            .map_err(|error| error.to_string())?
            .level;
        assert_eq!(level, expected, "real-copy record #{index} level");
    }
    assert_eq!(
        std::fs::read(&source).map_err(|error| error.to_string())?,
        source_bytes,
        "the source real save must stay untouched"
    );
    Ok(())
}

#[test]
fn unit_navigation_exposes_editing_tasks_without_a_raw_growth_page() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    assert!(!headless.screen().matches("role:tab[Growth]")?);
    assert!(!headless.screen().matches("text:/Raw Unit Record/")?);
    assert!(
        headless.screen().matches("id:roster-row-0")?,
        "the roster must stay mounted beside the unit inspector"
    );
    for tab in ["Profile & Stats", "Inventory", "Skills"] {
        assert!(
            headless.screen().matches(&format!("role:tab[{tab}]"))?,
            "the {tab} section tab must stay reachable"
        );
    }

    headless.press("role:tab[Profile & Stats]")?;
    headless.wait_for("label:Level")?;
    Ok(())
}

#[test]
fn settings_and_folder_dialogs_close_on_escape() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;

    support::press_recovery_action(&mut headless, "Settings")?;
    headless.wait_for("role:dialog[Settings]")?;
    headless.press_key("escape")?;
    headless.wait_for_gone("role:dialog[Settings]", Duration::from_secs(3))?;
    headless.wait_for("id:open-settings >> role:button")?;

    // The folder chooser is reachable after confirming a discard; its Escape must close it.
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.answer_dialogs_myself();
    headless.press("id:workspace-open-folder >> role:button")?;
    support::answer_confirmation(&mut headless, "Change Save Folder?", "Choose Folder")?;
    headless.wait_for("Open Save Folder")?;
    let before = headless.screen().commands().len();
    headless.press_key("escape")?;
    headless.wait_for_gone("Open Save Folder", Duration::from_secs(3))?;
    wait_for_focus_after(
        &mut headless,
        "id:workspace-open-folder >> role:button",
        before,
    )?;
    headless.press("id:workspace-open-folder >> role:button")?;
    support::answer_confirmation(&mut headless, "Change Save Folder?", "Choose Folder")?;
    headless.wait_for("Open Save Folder")?;
    headless.press("role:dialog[Open Save Folder] >> role:button[Cancel] >> nth=0")?;
    Ok(())
}

#[test]
fn dialogs_return_focus_to_their_trigger_button() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = support::start_headless_desktop();
    headless.answer_dialogs_myself();
    headless.wait_for("Character Roster")?;

    // Close with Cancel, wait for the trigger's Focus command, then Return reopens it.
    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;
    let before = headless.screen().commands().len();
    headless.press("role:dialog[Add Character] >> role:button[Cancel]")?;
    headless.wait_for_gone("role:dialog[Add Character]", Duration::from_secs(3))?;
    wait_for_focus_after(&mut headless, "id:roster-add >> role:button", before)?;
    headless.press_key("return")?;
    headless.wait_for("role:dialog[Add Character]")?;
    // Escape uses the dialog's own binding; it must close once and return focus too.
    let before = headless.screen().commands().len();
    headless.press_key("escape")?;
    headless.wait_for_gone("role:dialog[Add Character]", Duration::from_secs(3))?;
    wait_for_focus_after(&mut headless, "id:roster-add >> role:button", before)?;
    headless.press_key("return")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.press("role:dialog[Add Character] >> role:button[Cancel]")?;
    headless.wait_for_gone("role:dialog[Add Character]", Duration::from_secs(3))?;

    // Same for the delete confirmation.
    headless.press("id:roster-delete >> role:button")?;
    let before = headless.screen().commands().len();
    support::answer_confirmation(&mut headless, "Delete Unit Confirmation", "Cancel")?;
    wait_for_focus_after(&mut headless, "id:roster-delete >> role:button", before)?;
    let dialog_count = headless.screen().dialogs().len();
    headless.press_key("return")?;
    headless.wait_until(
        "the native confirmation to reopen",
        Duration::from_secs(3),
        |screen| screen.dialogs().len() > dialog_count,
    )?;
    let before = headless.screen().commands().len();
    headless.answer_dialog(nsh_testing::DialogAnswer::Dismiss)?;
    wait_for_focus_after(&mut headless, "id:roster-delete >> role:button", before)?;
    let dialog_count = headless.screen().dialogs().len();
    headless.press_key("return")?;
    headless.wait_until(
        "the native confirmation to reopen",
        Duration::from_secs(3),
        |screen| screen.dialogs().len() > dialog_count,
    )?;
    support::answer_confirmation(&mut headless, "Delete Unit Confirmation", "Cancel")?;
    Ok(())
}

#[test]
fn new_unit_keyboard_tab_scopes_return_to_the_focused_button() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = support::start_headless_desktop();

    let select_keyboard_choices = |headless: &mut nsh_testing::Headless| -> Result<(), String> {
        headless.press("id:roster-add >> role:button")?;
        headless.wait_for("role:dialog[Add Character]")?;
        headless.type_text(
            "role:dialog[Add Character] >> Search character name",
            "Leda",
        )?;
        headless.press_key("down")?;
        headless.press_key("return")?;
        headless.wait_for("text:/Character · Leda/")?;
        headless.type_text("Search class name", "Hunter")?;
        headless.press_key("down")?;
        headless.press_key("return")?;
        headless.wait_for("text:/Class · Hunter/")?;
        headless.wait_for("role:dialog[Add Character] >> role:button[Cancel]")?;
        let _ = headless.settle();
        Ok(())
    };

    headless.wait_for("Character Roster")?;

    // Cancel path: Tab moves focus to Cancel; Return must close without creating.
    select_keyboard_choices(&mut headless)?;
    headless.press_key("tab")?;
    headless.press_key("return")?;
    headless.wait_for_gone("role:dialog[Add Character]", Duration::from_secs(5))?;
    assert!(
        !headless
            .screen()
            .matches("text:/Added Leda to the roster/")?,
        "Return on Cancel must not create a unit"
    );
    headless.wait_for("2 units")?;

    // Reverse and inert-arrow path: focus back on the class search, Down while Cancel is
    // focused must not move the class highlight, so the chosen class stays Hunter.
    select_keyboard_choices(&mut headless)?;
    headless.press_key("tab")?;
    headless.press_key("down")?;
    headless.press_key("shift+tab")?;
    headless.press_key("return")?;
    assert!(
        headless.screen().matches("text:/Class · Hunter/")?,
        "arrows on Cancel must not move the class highlight"
    );
    assert!(
        !headless
            .screen()
            .matches("text:/Added Leda to the roster/")?,
        "Return in the class search without a moved highlight must not create"
    );

    // From the class search, Tab reaches Cancel and Add; Return on Add creates once.
    headless.press_key("tab")?;
    headless.press_key("tab")?;
    headless.press_key("return")?;
    headless.wait_for("text:/Added Leda to the roster/")?;
    headless.wait_for("3 units")?;
    headless.wait_for_gone("role:dialog[Add Character]", Duration::from_secs(5))?;
    Ok(())
}

#[test]
fn new_unit_keyboard_tab_wraps_inside_the_native_sheet() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = support::start_headless_desktop();

    headless.wait_for("Character Roster")?;
    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Leda",
    )?;
    headless.press_key("down")?;
    headless.press_key("return")?;
    headless.type_text("Search class name", "Hunter")?;
    headless.press_key("down")?;
    headless.press_key("return")?;
    headless.wait_for("text:/Class · Hunter/")?;

    for _ in 0..5 {
        headless.press_key("tab")?;
    }
    headless.press_key("down")?;
    headless.press_key("return")?;
    assert!(
        headless.screen().matches("role:dialog[Add Character]")?,
        "Tab must wrap through Dismiss, Character, search, Cancel and Add within the sheet"
    );
    assert!(
        !headless
            .screen()
            .matches("text:/Added Leda to the roster/")?,
        "selecting a character after wrap must not create"
    );
    headless.wait_for("2 units")?;
    for _ in 0..5 {
        headless.press_key("shift+tab")?;
    }
    headless.press_key("down")?;
    headless.press_key("return")?;
    headless.wait_for("text:/Class · Hunter/")?;

    headless.press_key("tab")?;
    headless.press_key("return")?;
    headless.wait_for_gone("role:dialog[Add Character]", Duration::from_secs(3))?;
    headless.wait_for("2 units")?;
    Ok(())
}

#[test]
fn new_unit_dialog_offers_only_real_catalog_characters() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;
    headless.press("id:roster-add >> role:button")?;
    headless.wait_for("role:dialog[Add Character]")?;

    // The playable cast comes from the catalog: real characters, not invented sample ids and
    // not catalog rows for generic enemies.
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Leda",
    )?;
    headless.wait_for("role:option[/^Leda /]")?;
    headless.clear("role:dialog[Add Character] >> Search character name")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Sofia",
    )?;
    headless.wait_for("role:option[/^Sofia /]")?;
    headless.clear("role:dialog[Add Character] >> Search character name")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Bandit",
    )?;
    let _ = headless.settle();
    assert!(
        !headless.screen().matches("role:option[/^Bandit /]")?,
        "the picker must not offer an enemy as a playable character"
    );

    // The search narrows the cast by name.
    headless.clear("role:dialog[Add Character] >> Search character name")?;
    headless.type_text(
        "role:dialog[Add Character] >> Search character name",
        "Mikaela",
    )?;
    headless.wait_for("role:option[/^Mikaela /]")?;
    assert!(
        !headless.screen().matches("role:option[/^Leda /]")?,
        "a filtered picker only keeps matching rows"
    );

    // Confirming without a selection explains what is missing and changes nothing.
    assert!(
        !headless
            .screen()
            .enabled("role:dialog[Add Character] >> role:button[Add Character]")?
    );
    headless.press("role:dialog[Add Character] >> role:button[Cancel]")?;
    headless.wait_for("2 units")?;
    Ok(())
}

#[test]
fn convoy_name_sort_lists_items_by_name_and_is_kept_per_file() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    // Give this sorting scenario distinct names without depending on release catalog data.
    let catalog_root = app.path().join("catalog");
    let mut archive = support::catalog::archive("en");
    for (index, item) in archive.catalog.items.iter_mut().enumerate() {
        item.name = format!("Fixture Sword {index}");
        let entity = archive
            .entities
            .iter_mut()
            .find(|entity| entity.hash == item.hash)
            .expect("item definition");
        let name = entity
            .texts
            .iter_mut()
            .find(|text| text.role == "name")
            .expect("item name");
        let fefw_assets::catalog::CatalogTextContent::Resolved { message, .. } = &mut name.content
        else {
            panic!("fixture item name is resolved");
        };
        message.raw = item.name.as_bytes().iter().copied().chain([0]).collect();
        message.tokens = vec![fefw_assets::catalog::CatalogMessageToken::Text(
            item.name.clone(),
        )];
    }
    std::fs::write(
        catalog_root.join("en/catalog.rkyv"),
        fefw_assets::catalog::encode_versioned_catalog(&archive)
            .map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    // Swap the first occupied slot with a later one so name order and slot order disagree.
    let convoy = save
        .convoy()
        .map_err(|e| e.to_string())?
        .ok_or("no convoy aggregate")?;
    let mut slots = convoy.slots.clone();
    let later = slots
        .iter()
        .position(|slot| {
            slot.item
                .as_ref()
                .is_some_and(|item| item.id == 0x0000_6007)
        })
        .ok_or("no 0x00006007 slot")?;
    let catalog_directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    let mut names = fefw_ui::state::AppState::new_in_with_catalog(
        catalog_directory.path().to_path_buf(),
        Some(catalog_root),
    );
    names.set_app_language("en-US").expect("switch language");
    let unknown = names.t("catalog.unknown_item").to_lowercase();
    let mut named_items = names
        .selectable_item_ids()
        .into_iter()
        .map(|identity| (names.item_name(identity), identity))
        .filter(|(name, _)| name.to_lowercase() < unknown)
        .collect::<Vec<_>>();
    named_items.sort_by_key(|(name, _)| name.to_lowercase());
    named_items.dedup_by(|left, right| left.0.eq_ignore_ascii_case(&right.0));
    let mut named_items = named_items.into_iter();
    let (early, early_id) = named_items.next().ok_or("no named catalog items")?;
    let (late, late_id) = named_items
        .next()
        .ok_or("fewer than two distinct catalog names")?;
    assert_ne!(early, late);
    slots[0] = fefw_core::domain::convoy::ConvoySlot::new(
        1,
        fefw_core::domain::CarriedItem::normal(late_id),
    );
    slots[later].item = Some(fefw_core::domain::CarriedItem::normal(early_id));
    save.replace_convoy(&slots).map_err(|e| e.to_string())?;
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    // This test alone takes about 5s, which is also the default wait; under a loaded parallel run
    // the table can appear just after it, so wait on the table itself with a wider bound.
    headless.wait_until(
        "the convoy table to build",
        Duration::from_secs(15),
        |screen| screen.matches("text:/Page 1 of 2/").unwrap_or(false),
    )?;

    let row_y = |headless: &nsh_testing::Headless, label: &str| -> Result<f32, String> {
        headless
            .screen()
            .layout_nodes()
            .iter()
            .find(|node| {
                node.text
                    .as_ref()
                    .is_some_and(|text| text.text.visible_text().trim() == label)
            })
            .map(|node| node.bounds.origin.y.0)
            .ok_or_else(|| format!("no row labelled {label}"))
    };
    let late = late.as_str();
    let early = early.as_str();

    // Slot order keeps the swapped item first even though its name sorts later.
    assert!(
        row_y(&headless, late)? < row_y(&headless, early)?,
        "the default order must follow the slot numbers, not the names"
    );

    headless.press("role:radio[Name]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Name]",
        "the Name order must be selected",
    )?;
    assert!(
        row_y(&headless, early)? < row_y(&headless, late)?,
        "name order must move the earlier name above the later one"
    );
    // The order is page state: it survives a tab switch and is kept per file.
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Name]",
        "the convoy order must survive a tab switch",
    )?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button[Convoy]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Slot]",
        "another file must start with the default convoy order",
    )?;
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Name]",
        "returning to a file must restore its convoy order",
    )?;

    headless.press("role:radio[Slot]")?;
    headless.wait_until(
        "the convoy rows to return to slot order",
        Duration::from_secs(10),
        |screen| {
            let row_y = |label: &str| {
                screen.layout_nodes().iter().find_map(|node| {
                    node.text
                        .as_ref()
                        .is_some_and(|text| text.text.visible_text().trim() == label)
                        .then_some(node.bounds.origin.y.0)
                })
            };
            matches!((row_y(late), row_y(early)), (Some(late), Some(early)) if late < early)
        },
    )?;
    assert!(
        row_y(&headless, late)? < row_y(&headless, early)?,
        "switching back to slot order must restore the saved order"
    );

    // Changing the order from a later page returns to the first page, so the new head of the
    // table is what the user sees instead of an arbitrary slice of it.
    headless.press("role:button[Next]")?;
    headless.wait_for("Page 2 of 2")?;
    headless.press("role:radio[Name]")?;
    headless.wait_for("Page 1 of 2")?;
    assert!(
        row_y(&headless, early)? < row_y(&headless, late)?,
        "the first page after reordering must show the new order"
    );
    Ok(())
}

/// Waits until the roster's first row sits `offset` points inside its scroll viewport. The stored
/// offset is applied a frame after the remounted list's first layout, so tests must poll for it.
fn wait_for_offset(headless: &mut nsh_testing::Headless, offset: f32) -> Result<(), String> {
    headless.wait_until(
        "the roster's stored scroll offset to be restored",
        Duration::from_secs(3),
        |screen| {
            let nodes = screen.layout_nodes();
            let Some(row) = nodes
                .iter()
                .find(|node| node.test_id.as_deref() == Some("roster-row-0"))
            else {
                return false;
            };
            let mut parent = row.parent;
            loop {
                let Some(node) = nodes.iter().find(|node| node.id == parent) else {
                    return false;
                };
                if node.scroll.is_some() {
                    let current = node.bounds.origin.y.0 - row.bounds.origin.y.0;
                    return (current - offset).abs() < 1.0;
                }
                if parent == nsh_core::ROOT_ID {
                    return false;
                }
                parent = node.parent;
            }
        },
    )
}

#[test]
fn roster_scroll_offset_is_restored_per_file() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..30u32 {
        save.new_unit(0, 0x9100_0000 + offset, 0x3333_4444)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("32 units")?;

    // The first row's offset inside the scroll viewport tells where the list is scrolled to.
    let first_row_offset = |headless: &nsh_testing::Headless| -> Result<f32, String> {
        let nodes = headless.screen().layout_nodes();
        let row = nodes
            .iter()
            .find(|node| node.test_id.as_deref() == Some("roster-row-0"))
            .ok_or("no first roster row")?;
        let mut parent = row.parent;
        loop {
            if let Some(node) = nodes.iter().find(|node| node.id == parent) {
                if node.scroll.is_some() {
                    return Ok(node.bounds.origin.y.0 - row.bounds.origin.y.0);
                }
                parent = node.parent;
            } else {
                return Err("no scrolling ancestor for the roster row".to_string());
            }
        }
    };

    // Drag the roster down without moving the selection: the restored offset then cannot come
    // from revealing the inspected row, which still asks for the top of the list.
    headless.clear("label:Search character name")?;
    headless.scroll("id:roster-row-0", nsh_core::geometry::Points(140.0))?;
    let scrolled = first_row_offset(&headless)?;
    assert!(
        (scrolled - 140.0).abs() < 2.0,
        "the roster must scroll by the dragged distance, got {scrolled}"
    );

    // Leaving the tab and returning restores the same offset instead of jumping to the top.
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    // The restore is applied a frame after the first layout, so wait for the offset itself rather
    // than sampling once and hoping the timer already ran.
    wait_for_offset(&mut headless, scrolled)?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-0",
        "the inspected record must stay #01, so the restored offset cannot be a selection change",
    )?;
    let restored = first_row_offset(&headless)?;
    assert!(
        (restored - scrolled).abs() < 1.0,
        "returning to the tab must restore the roster's scroll offset: left at {scrolled}, \
         came back at {restored}"
    );

    // Another file starts at the top; coming back restores this file's offset again.
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.wait_for("Character Roster")?;
    assert!(
        first_row_offset(&headless)?.abs() < 1.0,
        "another file must start with the roster at the top"
    );
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    wait_for_offset(&mut headless, scrolled)?;
    let back_again = first_row_offset(&headless)?;
    assert!(
        (back_again - scrolled).abs() < 1.0,
        "returning to a file must restore its own scroll offset: expected {scrolled}, got \
         {back_again}"
    );

    // A stored offset must beat the "reveal the inspected row" scroll: select a row far down the
    // list (whose reveal would land around its own position), then park the viewport elsewhere.
    headless.press("id:roster-row-20 >> role:button")?;
    headless.wait_for("id:roster-row-20")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-20",
        "the far row must become the inspected record",
    )?;
    headless.scroll("id:roster-row-0", nsh_core::geometry::Points(-10_000.0))?;
    headless.scroll("id:roster-row-0", nsh_core::geometry::Points(90.0))?;
    let parked = first_row_offset(&headless)?;
    assert!(
        (parked - 90.0).abs() < 2.0,
        "the roster must park at the dragged offset, got {parked}"
    );
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    wait_for_offset(&mut headless, 90.0)?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-20",
        "the inspected record must stay the far row across the round trip",
    )?;
    Ok(())
}

#[test]
fn roster_keeps_a_stored_top_position_instead_of_revealing_the_inspected_row() -> Result<(), String>
{
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    for offset in 0..30u32 {
        save.new_unit(0, 0x9200_0000 + offset, 0x3333_4444)
            .map_err(|e| e.to_string())?;
    }
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.wait_for("32 units")?;

    // Inspect a row far down the list, then park the viewport back at the very top. The stored
    // position is an explicit 0, which must survive the round trip: revealing the inspected row
    // would scroll down to it and lose the user's place.
    headless.press("id:roster-row-20 >> role:button")?;
    headless.wait_for("id:roster-row-20")?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-20",
        "the far row must become the inspected record",
    )?;
    // Scroll down and back so the file has an explicit stored offset of exactly 0: a missing
    // entry (None) and a stored top (Some(0)) must not behave the same way.
    headless.scroll("id:roster-row-0", nsh_core::geometry::Points(120.0))?;
    wait_for_offset(&mut headless, 120.0)?;
    headless.scroll("id:roster-row-0", nsh_core::geometry::Points(-120.0))?;
    wait_for_offset(&mut headless, 0.0)?;

    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;

    // Give a reveal the chance to move the viewport before asserting it did not.
    headless.wait_for("id:roster-row-20")?;
    headless.wait_for("text:/Lv\\./")?;
    wait_for_offset(&mut headless, 0.0)?;
    support::wait_selected(
        &mut headless,
        "id:roster-row-20",
        "the inspected record must stay the far row",
    )?;
    Ok(())
}

#[test]
fn flag_value_order_groups_set_flags_and_is_kept_per_file() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = app.workspace().expect("workspace").join("Auto");
    let mut save = fefw_core::domain::SaveFile::from_file(&path).map_err(|e| e.to_string())?;
    // The first hash sorts first by hash but has no value; a later hash is set. Hash order and
    // value order therefore disagree.
    save.set_flag(0x0000_0010, 0).map_err(|e| e.to_string())?;
    save.set_flag(0x0000_0020, 7).map_err(|e| e.to_string())?;
    save.save_atomic(&path, 3).map_err(|e| e.to_string())?;

    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Flags]")?;
    headless.wait_until(
        "the flag table to build",
        Duration::from_secs(15),
        |screen| screen.matches("text:Unknown flag").unwrap_or(false),
    )?;

    let row_y = |headless: &nsh_testing::Headless, label: &str| -> Result<f32, String> {
        headless
            .screen()
            .layout_nodes()
            .iter()
            .find(|node| {
                node.test_id.as_deref().is_some_and(|id| {
                    id.starts_with("data-table-row-flag:")
                        && id.ends_with(label.trim_start_matches("0x"))
                })
            })
            .map(|node| node.bounds.origin.y.0)
            .ok_or_else(|| format!("no row labelled {label}"))
    };
    let unset = "0x00000010";
    let set = "0x00000020";
    // The synthetic save also holds 0xABCD0101 with value 7; registry layout lists it first, so
    // asserting its position is what pins "Hash" to hash order rather than storage order.
    let synthetic = "0xABCD0101";

    assert!(
        row_y(&headless, unset)? < row_y(&headless, set)?,
        "hash order must list the smaller hash first"
    );
    assert!(
        row_y(&headless, set)? < row_y(&headless, synthetic)?,
        "hash order must put the largest hash last, not first"
    );

    headless.press("role:radio[Value]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Value]",
        "the Value order must be selected",
    )?;
    assert!(
        row_y(&headless, set)? < row_y(&headless, unset)?,
        "value order must put the set flag above the unset one"
    );

    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Flags]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Value]",
        "the flag order must survive a tab switch",
    )?;

    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.press("role:button[Flags]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Default]",
        "another file must start with the default flag order",
    )?;
    support::select_auto_file(&mut headless)?;
    headless.wait_for("text:/Auto/")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Value]",
        "returning to a file must restore its flag order",
    )?;

    headless.press("role:radio[Default]")?;
    assert!(
        row_y(&headless, unset)? < row_y(&headless, set)?
            && row_y(&headless, set)? < row_y(&headless, synthetic)?,
        "switching back to hash order must restore hash order"
    );
    Ok(())
}

#[test]
fn support_points_order_lists_the_selected_characters_strongest_partner_first() -> Result<(), String>
{
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for("Relationship Matrix Operations")?;

    // Alexandra has several partners; narrow the character list to her.
    headless.type_text("Search character names", "Alexandra")?;
    headless.wait_for("id:support-partners >> text:Alexandra")?;
    let partner_rows = |screen: &nsh_testing::Screen| -> Vec<String> {
        let mut rows: Vec<(f32, String)> = screen
            .layout_nodes()
            .iter()
            .filter(|node| {
                node.test_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("support-partner-name-"))
            })
            .filter_map(|node| {
                node.text.as_ref().map(|text| {
                    let value = text.text.visible_text().trim().to_string();
                    (node.bounds.origin.y.0, value)
                })
            })
            .collect();
        rows.sort_by(|left, right| left.0.total_cmp(&right.0));
        rows.into_iter().map(|(_, row)| row).collect()
    };
    let initial = partner_rows(headless.screen());
    let boosted = initial
        .get(1)
        .cloned()
        .ok_or("Alexandra needs at least two partners")?;

    // Give the second partner the strongest value, then save so the table reads the document.
    headless.press("role:button[Max Points] >> nth=1")?;
    headless.wait_for("text:/Support points applied to pending changes/")?;
    headless.press("role:button[Save All]")?;
    headless.wait_for("text:/version #2/")?;

    headless.press("role:radio[Points]")?;
    support::wait_selected(
        &mut headless,
        "role:radio[Points]",
        "the Points order must be selected",
    )?;
    headless.wait_for(&format!("id:support-partners >> text:{boosted}"))?;
    let first = partner_rows(headless.screen()).into_iter().next();
    assert_eq!(
        first,
        Some(boosted),
        "the Points order must put the strongest partner first"
    );
    Ok(())
}

#[test]
fn toolbar_names_the_edited_file_even_when_slot_zero_is_read_only() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    // A read-only file sorting before the saves, added only for this case so shared fixtures
    // keep their file counts and navigation order.
    let workspace = app.workspace().expect("synthetic workspace").to_path_buf();
    std::fs::write(
        workspace.join("00-notes.txt"),
        b"read-only notes, not a save",
    )
    .map_err(|error| error.to_string())?;
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;

    // `00-notes.txt` sorts first and is not editable; the editor opens `Auto` instead, so the
    // toolbar must name `Auto` rather than the first slot.
    support::wait_slot(&mut headless, "Auto")?;
    assert!(
        !headless.screen().matches("text:/saves \\/ 00-notes/")?,
        "the toolbar must not display the first slot instead of the edited file"
    );

    // Jumping through the single document selector keeps the name and route consistent.
    support::select_file(&mut headless, "Chapter_")?;
    headless.wait_for("Character Roster")?;
    let shown = headless.screen().matches("text:/Chapter_/")?;
    assert!(
        shown,
        "the toolbar must follow the file chosen in the Files pane"
    );
    Ok(())
}

#[test]
fn item_picker_supports_keyboard_selection_and_escape() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let mut headless = support::start_headless_desktop();
    headless.press("role:tab[Inventory]")?;
    headless.wait_for("Carried Equipment & Items")?;
    headless.press("id:unit-inventory-slot-0 >> role:button[Add]")?;
    headless.wait_for("Search item name")?;
    // The search field is focused on mount, so typing filters without a tab step.
    headless.type_text("label:Search item name", "Sword")?;
    support::wait_input_text(&mut headless, "label:Search item name", "Sword")?;
    let _ = headless.settle();
    headless.wait_for("id:item-option-0")?;

    support::wait_deselected(
        &mut headless,
        "id:item-option-0",
        "no result is active before arrow navigation",
    )?;
    headless.press_key("down")?;
    wait_current(
        &mut headless,
        "id:item-option-0",
        "Down must expose the first result as the selected item",
    )?;
    headless.press_key("down")?;
    support::wait_deselected(
        &mut headless,
        "id:item-option-0",
        "moving Down must move the exposed selection to the next result",
    )?;
    wait_current(
        &mut headless,
        "id:item-option-1",
        "moving Down must move the exposed selection to the next result",
    )?;
    headless.press_key("up")?;
    wait_current(
        &mut headless,
        "id:item-option-0",
        "Up must move the highlight back",
    )?;
    headless.press_key("return")?;
    let _ = headless.settle();
    headless.wait_for("role:button[/^Apply/]")?;
    assert!(
        headless.screen().enabled("role:button[/^Apply/]")?,
        "a carried-item add is a format-safe write and must be applicable"
    );
    assert!(
        !headless.screen().matches("id:commit-dock")?,
        "choosing an item must not publish a carried-item change before Apply"
    );
    headless.press_key("escape")?;
    headless.wait_for_gone("Search item name", Duration::from_secs(2))?;

    // Escape also closes a reopened picker without editing, keeping the slot as it was.
    headless.press("id:unit-inventory-slot-0 >> role:button[Add]")?;
    headless.wait_for("Search item name")?;
    headless.type_text("label:Search item name", "Sword")?;
    support::wait_input_text(&mut headless, "label:Search item name", "Sword")?;
    let _ = headless.settle();
    headless.wait_for("id:item-option-0")?;
    headless.press_key("down")?;
    headless.press_key("escape")?;
    headless.wait_for_gone("Search item name", Duration::from_secs(2))?;

    assert!(!headless.screen().matches("id:commit-dock")?);
    let saved = fefw_core::domain::SaveFile::from_file(
        app.workspace().expect("synthetic workspace").join("Auto"),
    )
    .map_err(|error| error.to_string())?;
    assert!(
        saved
            .unit_at(0)
            .map_err(|error| error.to_string())?
            .items
            .is_empty(),
        "keyboard preview or cancellation wrote a carried item"
    );
    Ok(())
}

#[test]
fn a_draft_on_an_inactive_file_still_blocks_leaving() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    assert!(!headless.screen().matches("id:commit-dock")?);

    // Create an unsettled draft on Auto, then switch to another file so the draft is on a
    // file that is no longer active. The leave decision must consider every draft, not the
    // active file alone.
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "42")?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.wait_for(r"text:/^Changes \(1\)$/")?;
    assert!(!headless.screen().enabled("role:button[Save All]")?);

    headless.answer_dialogs_myself();
    headless.press("id:workspace-open-folder >> role:button")?;
    support::answer_confirmation(&mut headless, "Change Save Folder?", "Cancel")?;
    Ok(())
}
