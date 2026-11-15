//! Cross-platform headless domain-editor interaction contracts.

mod support;

use nsh_core::geometry::Points;
use support::{IsolatedApp, WorkspaceMode, start_headless};

#[test]
fn unit_lifecycle_numeric_stats_and_mastery_actions_publish() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.press("role:button[New Unit]")?;
    headless.wait_for("text:/A new unit was created/")?;
    headless.wait_for("3 units")?;
    headless.press("role:button[Clone Selected]")?;
    headless.wait_for("text:/The selected unit was cloned/")?;
    headless.wait_for("4 units")?;

    headless.clear("label:Level (1..99)")?;
    headless.type_text("label:Level (1..99)", "17")?;
    headless.submit("label:Level (1..99)")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.wait_for("Unsaved Changes")?;

    headless.scroll("All Gained +50 (God Mode)", Points(700.0))?;
    headless.press("role:button[All Gained +50 (God Mode)]")?;
    headless.wait_for("text:/All gained stats were set to 50/")?;
    headless.press("role:button[Reset Gained to 0]")?;
    headless.wait_for("Reset Gained Stats Confirmation")?;
    headless.press(
        "role:dialog[Reset Gained Stats Confirmation] >> role:button[Reset Gained to 0] >> nth=0",
    )?;
    headless.wait_for("text:/All gained stats were reset/")?;

    headless.scroll("Max All (S+)", Points(500.0))?;
    headless.press("role:button[Max All (S+)]")?;
    headless.wait_for("text:/All masteries were set to maximum/")?;

    headless.press("role:button[Delete Unit]")?;
    headless.wait_for("Delete Unit Confirmation")?;
    headless.press("role:dialog[Delete Unit Confirmation] >> role:button[Cancel] >> nth=0")?;
    headless.wait_for("4 units")?;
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

    headless.clear("label:Quantity (1..99) 1")?;
    headless.type_text("label:Quantity (1..99) 1", "42")?;
    headless.submit("label:Quantity (1..99) 1")?;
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
    headless.press("role:button[+10000]")?;
    headless.wait_for("text:/The change was applied/")?;

    headless.press("role:radio[Hard]")?;
    assert!(headless.screen().selected("role:radio[Hard]")?);
    headless.press("role:radio[Classic (Permadeath on Defeat)]")?;
    assert!(
        headless
            .screen()
            .selected("role:radio[Classic (Permadeath on Defeat)]")?
    );
    headless.clear("label:Campaign Playthrough:")?;
    headless.type_text("label:Campaign Playthrough:", "7")?;
    headless.submit("label:Campaign Playthrough:")?;
    headless.wait_for("text:/The change was applied/")?;
    assert_eq!(
        headless
            .screen()
            .input_text("label:Campaign Playthrough:")?,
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
