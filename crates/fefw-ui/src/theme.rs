//! Design tokens, palette colors, and visual styling for FEFW Save Editor NSH.

use nsh_core::color::{Rgba, rgb};

pub mod colors {
    use super::*;

    // Layout Backgrounds
    pub const BG_APP: Rgba = rgb(0x0F172A); // Slate-900
    pub const BG_HEADER: Rgba = rgb(0x1E293B); // Slate-800
    pub const BG_CARD: Rgba = rgb(0x1E293B); // Slate-800
    pub const BG_STATUS: Rgba = rgb(0x020617); // Slate-950

    // Button & Component Backgrounds
    pub const BG_BTN_DEFAULT: Rgba = rgb(0x475569); // Slate-600
    pub const BG_BTN_HOVER: Rgba = rgb(0x334155); // Slate-700
    pub const BG_BTN_ACTIVE: Rgba = rgb(0x3B82F6); // Blue-500

    // Typography
    pub const TEXT_PRIMARY: Rgba = rgb(0xF1F5F9); // Slate-100
    pub const TEXT_SECONDARY: Rgba = rgb(0x94A3B8); // Slate-400
    pub const TEXT_MUTED: Rgba = rgb(0x94A3B8); // Slate-400
    pub const TEXT_HEADING: Rgba = rgb(0xF8FAFC); // Slate-50

    // Brand Accents
    pub const ACCENT_GOLD: Rgba = rgb(0xEAB308); // Amber-500
    pub const ACCENT_BLUE: Rgba = rgb(0x3B82F6); // Blue-500
    pub const ACCENT_GREEN: Rgba = rgb(0x10B981); // Emerald-500
    pub const ACCENT_PURPLE: Rgba = rgb(0xA855F7); // Purple-500
    pub const ACCENT_PINK: Rgba = rgb(0xEC4899); // Pink-500
    pub const ACCENT_ROSE: Rgba = rgb(0xEF4444); // Rose-500
    pub const ACCENT_INDIGO: Rgba = rgb(0x6366F1); // Indigo-500
}
