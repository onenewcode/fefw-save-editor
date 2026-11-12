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
