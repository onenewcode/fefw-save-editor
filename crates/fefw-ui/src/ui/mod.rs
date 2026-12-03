//! Reusable core UI component library following NSH Design Guides & Impeccable standards.

pub mod action_error;
pub mod alert_dialog;
pub mod badge;
pub mod button;
pub mod card;
pub mod catalog_description;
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
pub mod menu;
pub mod number_input;
pub mod popover;
pub mod readonly_state;
pub mod resizable;
pub mod segmented;
pub mod settings_dialog;
pub mod sheet;
pub mod tabs;
pub mod theme_switcher;
pub mod toast;
pub mod virtual_list;
pub mod workspace_controls;

pub use action_error::{
    ActionError, ActionErrorKind, ActionErrorLabels, ActionErrorLocalizer, ActionRecovery,
    ActionRequestId, BusyAction, CapabilityAction, StaleAction, StaleReason, ValidationAction,
    ValidationReason, action_error_detail, ui_action_error, ui_action_error_localized,
    ui_action_error_message, ui_action_error_signal, ui_action_error_signal_with_localizer,
    ui_action_error_with_localizer,
};
pub use alert_dialog::ui_alert_dialog;
pub use badge::{BadgeVariant, ui_badge};
pub use button::{ButtonSize, ButtonVariant, ui_button, ui_button_with_icon, ui_icon_button};
pub use card::{card_panel, card_panel_with_action, form_section_with_action};
pub use catalog_description::catalog_description;
pub use catalog_picker::{CandidateAvailability, CandidateUnknownReason};
pub use data_table::{
    DataTableLabels, DataTableProps, ProjectionCache, TableColumnDef, project_cached, ui_data_table,
};
pub use dialog::{ConfirmDialogProps, DialogVariant, confirm_dialog, editor_dialog, form_dialog};
pub use directory_dialog::{DirectoryDialogProps, directory_dialog};
pub use filter_pills::{category_filter_bar, category_filter_bar_reactive};
pub use format::format_integer;
pub use icons::*;
pub use input::{
    search_input_box, search_input_box_auto_focus, search_input_box_auto_focus_fluid,
    search_input_box_fluid, search_input_box_with_change, search_input_box_with_page_reset,
    text_area, text_input, text_input_with_edit, text_input_with_error,
};
pub use list_item::{ui_dense_selectable_row, ui_selectable_row};
pub use menu::{ui_menu, ui_menu_item};
pub use nsh_base::SelectItem;
pub use number_input::{DraftCallback, NumberInputLabels, NumberInputProps, ui_number_input};
pub use popover::ui_popover;
pub use readonly_state::{
    ReadOnlyReason, ReadOnlyState, ReadOnlyStateLabels, ReadOnlyStateLocalizer, StateTone,
    UnknownReason, readonly_state_detail, readonly_state_title, ui_readonly_state,
    ui_readonly_state_localized, ui_readonly_state_signal, ui_readonly_state_signal_with_localizer,
    ui_readonly_state_with_localizer,
};
pub use resizable::{ui_resizable, ui_resizable_panel};
pub use segmented::{
    NavPillVariant, SegmentedRadioVariant, choice_chip, nav_pill, segmented_container,
    segmented_item, segmented_radio, segmented_radio_group, segmented_radio_with_variant,
};
pub use settings_dialog::render_settings_dialog;
pub use sheet::ui_sheet;
pub use tabs::{ui_tab, ui_tabs};
pub use toast::{ToastFeedback, ui_toast_stack};
pub use virtual_list::ui_virtual_list;
pub use workspace_controls::{
    workspace_command, workspace_destination, workspace_icon_button, workspace_slot_select,
    workspace_tooltip,
};
