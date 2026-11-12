//! Domain feature screens and tab panes.

pub mod convoy;
pub mod economy;
pub mod flags;
pub mod supports;
pub mod units;

pub use convoy::convoy_pane;
pub use economy::economy_pane;
pub use flags::flags_pane;
pub use supports::supports_pane;
pub use units::units_pane;
