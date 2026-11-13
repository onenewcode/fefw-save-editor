//! Reusable core UI component library following NSH Design Guides & Impeccable standards.

pub mod badge;
pub mod button;
pub mod card;
pub mod data_table;
pub mod dialog;
pub mod empty_state;
pub mod input;
pub mod number_input;

pub use badge::{BadgeVariant, ui_badge};
pub use button::{ButtonSize, ButtonVariant, ui_button};
pub use card::card_panel;
pub use data_table::{DataTableProps, TableColumnDef, ui_data_table};
#[allow(unused_imports)]
pub use dialog::{ConfirmDialogProps, DialogVariant, confirm_dialog};
pub use empty_state::render_empty_state;
pub use input::search_input_box;
#[allow(unused_imports)]
pub use number_input::{NumberInputProps, Numeric, ui_number_input};
