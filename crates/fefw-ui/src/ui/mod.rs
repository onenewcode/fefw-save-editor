//! Reusable core UI component library following NSH Design Guides & Impeccable standards.

pub mod action_error;
pub mod badge;
pub mod button;
pub mod card;
pub mod catalog_picker;
pub mod data_table;
pub mod dialog;
pub mod directory_dialog;
pub mod filter_pills;
pub mod format;
pub mod icons;
pub mod input;
pub mod language_switcher;
pub mod list_item;
pub mod number_input;
pub mod readonly_state;
pub mod segmented;
pub mod settings_dialog;
pub mod theme_switcher;
pub mod workspace_controls;

pub use action_error::{
    ActionError, ActionErrorKind, ActionErrorLabels, ActionErrorLocalizer, ActionRecovery,
    ActionRequestId, BusyAction, CapabilityAction, StaleAction, StaleReason, ValidationAction,
    ValidationReason, action_error_detail, ui_action_error, ui_action_error_signal,
    ui_action_error_signal_with_localizer, ui_action_error_with_localizer,
};
pub use badge::{BadgeVariant, ui_badge};
pub use button::{
    ButtonSize, ButtonVariant, ui_button, ui_button_with_icon, ui_chip, ui_icon_button,
    ui_unfocusable_icon_button,
};
pub use card::{card_panel, card_panel_with_action};
pub use catalog_picker::{
    CandidateAvailability, CandidateUnknownReason, CatalogCandidate, CatalogEmptyState,
    CatalogPickerLabels, CatalogPickerLocalizer, CatalogPickerModel, CatalogPickerProps,
    CatalogPickerStatus, CatalogQueryError, CatalogQueryRequest, CatalogSearchOutcome,
    CatalogSearchResult, CatalogSnapshotId, PickerCloseReason, PickerConfirmation, PickerDismissal,
    PickerEvent, PickerFocus, PickerKey, PickerRequest, PickerRequestId, PickerRowRole,
    PickerTriggerId, QueryGeneration, catalog_picker, catalog_picker_fallback_text,
    picker_empty_text, picker_empty_text_with_labels, picker_error_text, picker_row_role,
    picker_row_text, picker_unknown_text,
};
pub use data_table::{
    DataTableLabels, DataTableProps, ProjectionCache, TableColumnDef, project_cached, ui_data_table,
};
pub use dialog::{ConfirmDialogProps, DialogVariant, confirm_dialog, editor_dialog, form_dialog};
pub use directory_dialog::{DirectoryDialogProps, directory_dialog};
pub use filter_pills::category_filter_bar;
pub use format::format_integer;
pub use icons::*;
pub use input::{
    search_input_box, search_input_box_auto_focus, search_input_box_auto_focus_fluid,
    search_input_box_fluid, search_input_box_with_change, text_area, text_input,
    text_input_with_edit, text_input_with_error,
};
pub use list_item::ui_selectable_row;
pub use number_input::{
    DraftCallback, NumberInputLabels, NumberInputProps, begin_numeric_cancel_generation,
    cancel_focused_numeric_draft, end_numeric_cancel_generation, ui_number_input,
};
pub use readonly_state::{
    EvidenceReason, ReadOnlyReason, ReadOnlyState, ReadOnlyStateLabels, ReadOnlyStateLocalizer,
    StateTone, UnknownReason, readonly_state_detail, readonly_state_title, ui_readonly_state,
    ui_readonly_state_signal, ui_readonly_state_signal_with_localizer,
    ui_readonly_state_with_localizer,
};
pub use segmented::{
    NavPillVariant, choice_chip, nav_pill, segmented_container, segmented_item, segmented_radio,
    segmented_radio_group,
};
pub use settings_dialog::render_settings_dialog;
pub use workspace_controls::{
    workspace_command, workspace_destination, workspace_icon_button, workspace_slot_select,
    workspace_tooltip,
};
