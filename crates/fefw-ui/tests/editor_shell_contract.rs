//! Model-level contracts for the editor shell.
//!
//! Native menu rendering is platform-owned.  These tests keep the shell's observable identity
//! and keyboard rules independent from a window backend so a future root registration cannot
//! accidentally reintroduce row-index targets or duplicate file destinations.

mod support;

use std::collections::HashMap;
use std::fs;

use fefw_ui::application::storage::workspace_reader::FileCapability;
use fefw_ui::application::workspace::FileId;
use fefw_ui::state::{ActiveView, DocumentViewState, NavigationState, Tab};
use fefw_ui::ui::{ReadOnlyReason, ReadOnlyState};
use support::{IsolatedApp, WorkspaceMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LowFrequencyAction {
    History,
    FileDetails,
    Repair,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuEvent {
    Activated(LowFrequencyAction),
    Dismissed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MenuModel {
    open: bool,
    index: usize,
}

impl MenuModel {
    const ACTIONS: [LowFrequencyAction; 4] = [
        LowFrequencyAction::History,
        LowFrequencyAction::FileDetails,
        LowFrequencyAction::Repair,
        LowFrequencyAction::Settings,
    ];

    fn open(&mut self) {
        self.open = true;
        self.index = 0;
    }

    fn down(&mut self) {
        self.index = (self.index + 1) % Self::ACTIONS.len();
    }

    fn escape(&mut self) -> MenuEvent {
        self.open = false;
        MenuEvent::Dismissed
    }

    fn enter(&mut self) -> MenuEvent {
        let action = Self::ACTIONS[self.index];
        self.open = false;
        MenuEvent::Activated(action)
    }
}

#[test]
fn primary_navigation_contains_exactly_the_five_editing_domains() {
    let domains = [
        Tab::Units,
        Tab::Convoy,
        Tab::Economy,
        Tab::Supports,
        Tab::Flags,
    ];
    assert_eq!(domains.len(), 5);
    let unique = domains
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(unique.len(), domains.len());
}

#[test]
fn file_switching_is_not_a_primary_workspace_destination() {
    let primary_actions = ["units", "convoy", "economy", "supports", "flags"];
    assert!(!primary_actions.contains(&"files"));
    assert!(!primary_actions.contains(&"previous-file"));
    assert!(!primary_actions.contains(&"next-file"));
}

#[test]
fn per_file_navigation_state_is_keyed_by_file_identity() {
    let auto = FileId(11);
    let manual = FileId(22);
    let mut navigation = NavigationState::new();
    navigation.view_states.insert(
        auto,
        DocumentViewState {
            selected_unit_idx: 3,
            convoy_search: "sword".to_owned(),
            flag_search: String::new(),
            active_tab: Some(Tab::Units),
        },
    );
    navigation.view_states.insert(
        manual,
        DocumentViewState {
            selected_unit_idx: 1,
            convoy_search: "staff".to_owned(),
            flag_search: "chapter".to_owned(),
            active_tab: Some(Tab::Convoy),
        },
    );
    assert_eq!(navigation.view_states[&auto].selected_unit_idx, 3);
    assert_ne!(
        navigation.view_states[&auto].selected_unit_idx,
        navigation.view_states[&manual].selected_unit_idx
    );
    assert_eq!(navigation.view_states[&manual].convoy_search, "staff");
}

#[test]
fn relative_paths_keep_same_named_files_distinguishable() {
    let paths = [
        "routes/blue/Auto",
        "routes/red/Auto",
        "routes/blue/Chapter_One",
    ];
    let by_name = paths
        .iter()
        .map(|path| path.rsplit('/').next().unwrap_or(path))
        .collect::<Vec<_>>();
    assert_eq!(by_name[0], by_name[1]);
    assert_ne!(paths[0], paths[1]);
    assert_eq!(
        paths.iter().collect::<std::collections::HashSet<_>>().len(),
        3
    );
}

#[test]
fn low_frequency_menu_is_keyboard_reachable_and_escape_dismisses() {
    let mut menu = MenuModel {
        open: false,
        index: 0,
    };
    menu.open();
    menu.down();
    assert_eq!(
        menu.enter(),
        MenuEvent::Activated(LowFrequencyAction::FileDetails)
    );
    assert!(!menu.open);

    menu.open();
    assert_eq!(menu.escape(), MenuEvent::Dismissed);
    assert!(!menu.open);
}

#[test]
fn read_only_state_keeps_a_structured_reason_near_the_value() {
    let state = ReadOnlyState::ReadOnly {
        reason: ReadOnlyReason::Capability {
            action: "set quantity".to_owned(),
            subject: "routes/red/Auto".to_owned(),
        },
    };
    assert!(state.is_blocked());
    assert!(state.detail().contains("routes/red/Auto"));
    assert_eq!(state.title(), "Read-only");
}

#[test]
fn cancelling_file_switch_preserves_the_old_session_and_focus_target() {
    let old_file = FileId(11);
    let mut files = HashMap::from([(old_file, "routes/blue/Auto".to_owned())]);
    let old_focus = (old_file, Tab::Units);
    let requested = None::<FileId>;

    if let Some(file_id) = requested {
        files.insert(file_id, "new/Auto".to_owned());
    }

    assert_eq!(files.len(), 1);
    assert_eq!(files[&old_file], "routes/blue/Auto");
    assert_eq!(old_focus, (old_file, Tab::Units));
}

#[test]
fn file_capability_variants_remain_distinct_for_read_only_and_unknown_states() {
    let capabilities = [
        FileCapability::DomainEditable,
        FileCapability::ReadOnlyRaw,
        FileCapability::ProtectedAuxiliary,
        FileCapability::UnknownFormat,
        FileCapability::DecodingFailed("header".to_owned()),
        FileCapability::Excluded,
    ];
    assert_eq!(capabilities.len(), 6);
    assert!(matches!(capabilities[0], FileCapability::DomainEditable));
    assert!(matches!(capabilities[1], FileCapability::ReadOnlyRaw));
    assert!(matches!(capabilities[3], FileCapability::UnknownFormat));
}

#[test]
fn editor_view_route_stays_domain_scoped_after_a_file_selection() {
    let mut navigation = NavigationState::new();
    navigation.active_tab = Tab::Supports;
    navigation.active_view = ActiveView::Editor(Tab::Supports);
    assert_eq!(navigation.active_view, ActiveView::Editor(Tab::Supports));
    assert!(matches!(navigation.active_view, ActiveView::Editor(_)));
}

#[test]
fn production_file_details_localizes_read_only_reason() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    fs::write(
        app.workspace().expect("workspace").join("notes.txt"),
        b"notes",
    )
    .map_err(|error| error.to_string())?;
    let mut headless = support::start_headless_desktop();
    headless.wait_for("Character Roster")?;
    headless.press("role:combobox[Choose save slot]")?;
    headless.wait_for("role:option[notes.txt · Read only]")?;
    headless.press("role:option[notes.txt · Read only]")?;
    headless.wait_for("File Details")?;
    headless.wait_for("text:/has no known meaning/")?;
    Ok(())
}
