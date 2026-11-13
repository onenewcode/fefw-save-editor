//! Common language-free catalog rules, thresholds, and masteries.

/// 13 Weapon Mastery discipline names in official game struct order.
pub const DISCIPLINE_NAMES: [&str; 13] = [
    "Swords",
    "Lances",
    "Axes",
    "Bows",
    "Fists",
    "Black Magic",
    "White Magic",
    "Special",
    "Infantry",
    "Riding",
    "Heavy Armor",
    "Flying",
    "Tactics",
];

/// 6 Character Skill Lists in unit record order.
pub const SKILL_LIST_NAMES: [&str; 6] = [
    "Equipped arts",
    "Equipped skills",
    "List 3",
    "Arts known",
    "List 5",
    "Learned (all)",
];

/// Weapon Mastery EXP grade thresholds (E through S+).
pub const SKILL_THRESHOLDS: [u16; 12] = [0, 20, 35, 80, 220, 440, 690, 910, 1215, 1510, 1960, 2560];

/// Weapon Mastery Grade Letters.
pub const GRADES: [&str; 12] = [
    "E", "E+", "D", "D+", "C", "C+", "B", "B+", "A", "A+", "S", "S+",
];

/// Calculate mastery grade index (0..11) for a given EXP value.
pub fn grade_of(exp: u16) -> usize {
    let mut idx = 0;
    for (i, &t) in SKILL_THRESHOLDS.iter().enumerate() {
        if exp >= t {
            idx = i;
        }
    }
    idx
}

/// Retrieve letter rank badge (e.g. "E", "B+", "S+") for an EXP value.
pub fn grade_label(exp: u16) -> &'static str {
    GRADES[grade_of(exp)]
}

/// Classify an item name into a UI category (Sword, Lance, Axe, Bow, Staff, Consumable, Accessory, etc.).
pub fn classify_item_kind(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    const SWORD_KEYS: &[&str] = &[
        "sword", "blade", "katana", "rapier", "calamity", "edge", "saber",
    ];
    const LANCE_KEYS: &[&str] = &["lance", "spear", "pike", "javelin", "halberd"];
    const AXE_KEYS: &[&str] = &["axe", "hatchet", "poleax", "hammer", "cleaver"];
    const CONSUMABLE_KEYS: &[&str] = &[
        "vulnerary",
        "concoction",
        "elixir",
        "seal",
        "water",
        "drop",
        "herb",
        "key",
    ];
    const ACCESSORY_KEYS: &[&str] = &["ring", "band", "amulet", "charm", "gem", "brooch"];
    const TOME_KEYS: &[&str] = &["tome", "grimoire"];
    const FIST_KEYS: &[&str] = &["fist", "knuckle", "gauntlet", "claw", "cestus"];

    if SWORD_KEYS.iter().any(|&k| lower.contains(k)) || name.ends_with('剣') || name.ends_with('刀')
    {
        "Sword"
    } else if LANCE_KEYS.iter().any(|&k| lower.contains(k)) || name.ends_with('槍') {
        "Lance"
    } else if AXE_KEYS.iter().any(|&k| lower.contains(k)) || name.ends_with('斧') {
        "Axe"
    } else if lower.contains("bow") || lower.contains("yumi") || name.ends_with('弓') {
        "Bow"
    } else if lower.contains("staff")
        || lower.contains("rod")
        || lower.contains("cane")
        || lower.contains("wand")
        || name.ends_with('杖')
    {
        "Staff"
    } else if CONSUMABLE_KEYS.iter().any(|&k| lower.contains(k))
        || name.contains('药')
        || name.contains('薬')
        || name.ends_with('プ')
        || name.ends_with('水')
    {
        "Consumable"
    } else if ACCESSORY_KEYS.iter().any(|&k| lower.contains(k))
        || name.contains("戒指")
        || name.contains("指輪")
        || name.contains("腕輪")
    {
        "Accessory"
    } else if TOME_KEYS.iter().any(|&k| lower.contains(k))
        || name.contains("魔导书")
        || name.contains("魔導書")
        || name.contains("魔弾")
        || name.contains("魔轮")
        || name.contains("魔輪")
    {
        "Tome"
    } else if FIST_KEYS.iter().any(|&k| lower.contains(k))
        || name.ends_with('拳')
        || name.ends_with('爪')
    {
        "Fist"
    } else if lower.contains("shield") || lower.contains("buckler") || name.ends_with('盾') {
        "Shield"
    } else {
        "Item"
    }
}

/// Classify a save flag by its identifier prefix into a UI category.
pub fn classify_flag_category(name: &str) -> &'static str {
    if name.starts_with("面識_") || name.starts_with("相识_") {
        "met"
    } else if name.starts_with("加入_") {
        "recruited"
    } else if name.starts_with("支援会話_") || name.starts_with("支援对话_") {
        "support"
    } else if name.starts_with("実績_") || name.starts_with("成就_") {
        "achievement"
    } else if name.starts_with("機能開放_") || name.starts_with("功能开放_") {
        "feature"
    } else if name.starts_with("兵种解放_") || name.starts_with("兵種解放_") {
        "class"
    } else {
        "general"
    }
}
