//! Reusable core UI component library following NSH Design Guides & Impeccable standards.

pub mod badge;
pub mod button;
pub mod card;
pub mod data_table;
pub mod dialog;
pub mod directory_dialog;
pub mod filter_pills;
pub mod format;
pub mod icons;
pub mod input;
pub mod language_switcher;
pub mod number_input;
pub mod segmented;
pub mod settings_dialog;
pub mod theme_switcher;

pub use badge::{BadgeVariant, ui_badge};
pub use button::{ButtonSize, ButtonVariant, ui_button};
pub use card::card_panel;
pub use data_table::{DataTableLabels, DataTableProps, TableColumnDef, ui_data_table};
pub use dialog::{ConfirmDialogProps, DialogVariant, confirm_dialog, editor_dialog};
pub use directory_dialog::{DirectoryDialogProps, directory_dialog};
pub use filter_pills::category_filter_bar;
pub use format::format_integer;
pub use icons::*;
pub use input::{search_input_box, text_area, text_input};
pub use number_input::{
    DraftCallback, NumberInputLabels, NumberInputProps, begin_numeric_cancel_generation,
    cancel_focused_numeric_draft, end_numeric_cancel_generation, ui_number_input,
};
pub use segmented::{segmented_container, segmented_item};
pub use settings_dialog::render_settings_dialog;
