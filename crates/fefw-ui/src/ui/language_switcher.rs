//! Supported UI localization definitions.

/// Supported UI localization options: locale code and endonym.
///
/// Each language is named in its own language, so someone who cannot read the
/// current interface language still recognizes their option.
pub const AVAILABLE_LOCALES: [(&str, &str); 3] = [
    ("en-US", "English"),
    ("zh-CN", "简体中文"),
    ("ja-JP", "日本語"),
];
