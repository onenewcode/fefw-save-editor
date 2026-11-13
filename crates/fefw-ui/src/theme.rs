//! Design tokens, palette colors, and visual styling for FEFW Save Editor NSH.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - Semantic tokens for backgrounds, text, borders, and actions
//! - High-contrast readable pairs in dark theme
//! - Restrained accents reserved for data representation and primary actions

use nsh_core::color::{Rgba, rgb};

#[allow(dead_code)]
pub mod colors {
    use super::*;

    // Layout Background Surfaces
    pub const BG_APP: Rgba = rgb(0x0B0F19); // Slate-950 deep canvas
    pub const BG_HEADER: Rgba = rgb(0x0F172A); // Slate-900 top navigation bar
    pub const BG_SIDEBAR: Rgba = rgb(0x0D1322); // Deep slate navigation sidebar
    pub const BG_CARD: Rgba = rgb(0x151D30); // Slate-850 surface cards
    pub const BG_CARD_SUBTLE: Rgba = rgb(0x1A233A); // Slightly raised card / table row
    pub const BG_INPUT: Rgba = rgb(0x0B0F19); // Recessed input background
    pub const BG_STATUS: Rgba = rgb(0x080C14); // Ultra-deep bottom status strip

    // Borders & Dividers
    pub const BORDER_DEFAULT: Rgba = rgb(0x24324D); // Slate-700 card/button borders
    pub const BORDER_SUBTLE: Rgba = rgb(0x182236); // Subtle divider lines
    pub const BORDER_FOCUS: Rgba = rgb(0x3B82F6); // Blue-500 active focus ring

    // Button & Interactive Surface Tokens
    pub const BG_BTN_PRIMARY: Rgba = rgb(0x2563EB); // Blue-600 prominent primary action
    pub const BG_BTN_PRIMARY_HOVER: Rgba = rgb(0x1D4ED8); // Blue-700 hover state
    pub const BG_BTN_PRIMARY_ACTIVE: Rgba = rgb(0x1E40AF); // Blue-800 pressed state

    pub const BG_BTN_SECONDARY: Rgba = rgb(0x1E293B); // Slate-800 standard button
    pub const BG_BTN_SECONDARY_HOVER: Rgba = rgb(0x334155); // Slate-700 hover state
    pub const BG_BTN_SECONDARY_ACTIVE: Rgba = rgb(0x475569); // Slate-600 pressed state
    pub const BG_BTN_DEFAULT: Rgba = BG_BTN_SECONDARY; // Backward-compatible alias
    pub const BG_BTN_HOVER: Rgba = BG_BTN_SECONDARY_HOVER; // Backward-compatible alias

    pub const BG_BTN_DANGER: Rgba = rgb(0xDC2626); // Red-600 destructive action
    pub const BG_BTN_DANGER_HOVER: Rgba = rgb(0xB91C1C); // Red-700 hover state
    pub const BG_BTN_DANGER_ACTIVE: Rgba = rgb(0x991B1B); // Red-800 pressed state

    pub const BG_BTN_GHOST_HOVER: Rgba = rgb(0x1A253C); // Ghost button subtle wash
    pub const BG_BTN_ACTIVE: Rgba = rgb(0x2563EB); // Selected navigation button

    // Typography
    pub const TEXT_PRIMARY: Rgba = rgb(0xF8FAFC); // Slate-50 high-contrast body
    pub const TEXT_SECONDARY: Rgba = rgb(0x94A3B8); // Slate-400 supporting labels
    pub const TEXT_MUTED: Rgba = rgb(0x64748B); // Slate-500 secondary metadata
    pub const TEXT_HEADING: Rgba = rgb(0xFFFFFF); // Pure white section headings
    pub const TEXT_ON_PRIMARY: Rgba = rgb(0xFFFFFF); // High contrast text on primary buttons
    pub const TEXT_ON_DANGER: Rgba = rgb(0xFFFFFF); // High contrast text on danger buttons
    pub const TEXT_ACCENT: Rgba = rgb(0xFBBF24); // Gold accent label color

    // Semantic Status Tokens
    pub const STATUS_SUCCESS: Rgba = rgb(0x10B981); // Emerald-500 ok/success
    pub const STATUS_WARNING: Rgba = rgb(0xF59E0B); // Amber-500 warning/modified
    pub const STATUS_ERROR: Rgba = rgb(0xEF4444); // Red-500 error
    pub const STATUS_INFO: Rgba = rgb(0x3B82F6); // Blue-500 info

    // Domain Data Accents (Restrained for weapon types and affinity)
    pub const ACCENT_GOLD: Rgba = rgb(0xF59E0B); // Amber currency & EXP
    pub const ACCENT_BLUE: Rgba = rgb(0x3B82F6); // Lance & Magic
    pub const ACCENT_GREEN: Rgba = rgb(0x10B981); // Staff & Healing
    pub const ACCENT_PURPLE: Rgba = rgb(0x8B5CF6); // Dark Magic & Special
    pub const ACCENT_PINK: Rgba = rgb(0xEC4899); // Social Support & Affinity
    pub const ACCENT_ROSE: Rgba = rgb(0xF43F5E); // Sword & Physical Attack
    pub const ACCENT_INDIGO: Rgba = rgb(0x6366F1); // Emulator & Technology
}
