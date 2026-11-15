//! Common language-free catalog rules, typed masteries, and classification enums.

use std::fmt;
use std::str::FromStr;

/// Classification category for items, weapons, accessories, and consumables.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
#[repr(u8)]
pub enum ItemKind {
    /// Swords, blades, rapiers, and katanas (catalog code 0).
    Sword = 0,
    /// Lances, spears, pikes, and javelins (catalog code 1).
    Lance = 1,
    /// Axes, poleaxes, hammers, and cleavers (catalog code 2).
    Axe = 2,
    /// Bows, yumis, and greatbows (catalog code 3).
    Bow = 3,
    /// Fists, knuckles, and gauntlets (catalog code 4).
    Fist = 4,
    /// Black magic / Reason tomes (catalog code 5).
    BlackMagic = 5,
    /// White magic / Faith staves (catalog code 6).
    WhiteMagic = 6,
    /// Dark magic / Special tomes (catalog code 7).
    DarkMagic = 7,
    /// Shields and bucklers (catalog code 8).
    Shield = 8,
    /// Stat rings, bands, amulets, and accessories (catalog code 9).
    Accessory = 9,
    /// Consumables, potions, herbs, keys, drops, and seals (catalog code 10).
    Consumable = 10,
    /// Miscellaneous, valuables, or unclassified items (catalog code 255).
    #[default]
    Other = 255,
}

impl ItemKind {
    /// All 12 editor categories in their stable catalog-code order.
    pub const ALL: [Self; 12] = [
        Self::Sword,
        Self::Lance,
        Self::Axe,
        Self::Bow,
        Self::Fist,
        Self::BlackMagic,
        Self::WhiteMagic,
        Self::DarkMagic,
        Self::Shield,
        Self::Accessory,
        Self::Consumable,
        Self::Other,
    ];

    /// Decode a stable editor catalog code, not a native GameData kind or usage byte.
    #[must_use]
    pub const fn from_raw_type(raw_type: u8) -> Self {
        match raw_type {
            0 => Self::Sword,
            1 => Self::Lance,
            2 => Self::Axe,
            3 => Self::Bow,
            4 => Self::Fist,
            5 => Self::BlackMagic,
            6 => Self::WhiteMagic,
            7 => Self::DarkMagic,
            8 => Self::Shield,
            9 => Self::Accessory,
            10 => Self::Consumable,
            _ => Self::Other,
        }
    }

    /// Return the stable category code used by the catalog capability fingerprint.
    #[must_use]
    pub const fn raw_type(self) -> u8 {
        self as u8
    }

    /// Whether the kind always occupies exactly one regular convoy slot.
    ///
    /// Equipment spans the first ten editor categories (swords through accessories); a
    /// consumable, material, or unclassified item does not.
    #[must_use]
    pub const fn is_equipment(self) -> bool {
        matches!(
            self,
            Self::Sword
                | Self::Lance
                | Self::Axe
                | Self::Bow
                | Self::Fist
                | Self::BlackMagic
                | Self::WhiteMagic
                | Self::DarkMagic
                | Self::Shield
                | Self::Accessory
        )
    }

    /// Borrow canonical English label (e.g. `"Sword"`, `"Consumable"`, `"Item"` for Other).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sword => "Sword",
            Self::Lance => "Lance",
            Self::Axe => "Axe",
            Self::Bow => "Bow",
            Self::Fist => "Fist",
            Self::BlackMagic => "Black Magic",
            Self::WhiteMagic => "White Magic",
            Self::DarkMagic => "Dark Magic",
            Self::Shield => "Shield",
            Self::Accessory => "Accessory",
            Self::Consumable => "Consumable",
            Self::Other => "Item",
        }
    }

    /// Return localization key prefix for item category (e.g. `"items.kinds.sword"`).
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Sword => "items.kinds.sword",
            Self::Lance => "items.kinds.lance",
            Self::Axe => "items.kinds.axe",
            Self::Bow => "items.kinds.bow",
            Self::Fist => "items.kinds.fist",
            Self::BlackMagic => "items.kinds.black_magic",
            Self::WhiteMagic => "items.kinds.white_magic",
            Self::DarkMagic => "items.kinds.dark_magic",
            Self::Shield => "items.kinds.shield",
            Self::Accessory => "items.kinds.accessory",
            Self::Consumable => "items.kinds.consumable",
            Self::Other => "items.kinds.other",
        }
    }
}

impl fmt::Display for ItemKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<u8> for ItemKind {
    fn from(raw: u8) -> Self {
        Self::from_raw_type(raw)
    }
}

impl From<ItemKind> for u8 {
    fn from(kind: ItemKind) -> Self {
        kind.raw_type()
    }
}

/// Error returned when parsing an unrecognized item kind string.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown item kind '{0}'")]
pub struct ParseItemKindError(pub String);

impl FromStr for ItemKind {
    type Err = ParseItemKindError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            s if s.eq_ignore_ascii_case("sword") => Ok(Self::Sword),
            s if s.eq_ignore_ascii_case("lance") => Ok(Self::Lance),
            s if s.eq_ignore_ascii_case("axe") => Ok(Self::Axe),
            s if s.eq_ignore_ascii_case("bow") => Ok(Self::Bow),
            s if s.eq_ignore_ascii_case("fist") => Ok(Self::Fist),
            s if s.eq_ignore_ascii_case("black_magic")
                || s.eq_ignore_ascii_case("black magic")
                || s.eq_ignore_ascii_case("tome") =>
            {
                Ok(Self::BlackMagic)
            }
            s if s.eq_ignore_ascii_case("white_magic")
                || s.eq_ignore_ascii_case("white magic")
                || s.eq_ignore_ascii_case("staff") =>
            {
                Ok(Self::WhiteMagic)
            }
            s if s.eq_ignore_ascii_case("dark_magic") || s.eq_ignore_ascii_case("dark magic") => {
                Ok(Self::DarkMagic)
            }
            s if s.eq_ignore_ascii_case("shield") => Ok(Self::Shield),
            s if s.eq_ignore_ascii_case("accessory") => Ok(Self::Accessory),
            s if s.eq_ignore_ascii_case("consumable") => Ok(Self::Consumable),
            s if s.eq_ignore_ascii_case("item") || s.eq_ignore_ascii_case("other") => {
                Ok(Self::Other)
            }
            _ => Err(ParseItemKindError(s.to_string())),
        }
    }
}

/// Category of a game save flag.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
#[repr(u8)]
pub enum FlagCategory {
    /// Character interaction / met flags.
    Met = 0,
    /// Character recruitment flags.
    Recruited = 1,
    /// Support conversation flags.
    Support = 2,
    /// Achievement and trophy flags.
    Achievement = 3,
    /// System and feature unlocking flags.
    Feature = 4,
    /// Class and unit certification flags.
    Class = 5,
    /// General, plot, or unclassified flags.
    #[default]
    General = 6,
}

impl FlagCategory {
    /// All 7 flag category variants.
    pub const ALL: [Self; 7] = [
        Self::Met,
        Self::Recruited,
        Self::Support,
        Self::Achievement,
        Self::Feature,
        Self::Class,
        Self::General,
    ];

    /// Borrow canonical lower-case slug (e.g. `"met"`, `"recruited"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Met => "met",
            Self::Recruited => "recruited",
            Self::Support => "support",
            Self::Achievement => "achievement",
            Self::Feature => "feature",
            Self::Class => "class",
            Self::General => "general",
        }
    }

    /// Return localization key prefix for flag category (e.g. `"flags.categories.met"`).
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Met => "flags.categories.met",
            Self::Recruited => "flags.categories.recruited",
            Self::Support => "flags.categories.support",
            Self::Achievement => "flags.categories.achievement",
            Self::Feature => "flags.categories.feature",
            Self::Class => "flags.categories.class",
            Self::General => "flags.categories.general",
        }
    }

    /// Classify a flag category from its name or label prefix if not explicitly set.
    #[must_use]
    pub fn classify_from_name(name: &str) -> Self {
        if name.starts_with("加入_")
            || name.starts_with("join_")
            || name.starts_with("recruit_")
            || name.starts_with("Recruited_")
        {
            Self::Recruited
        } else if name.starts_with("面識_")
            || name.starts_with("相识_")
            || name.starts_with("met_")
            || name.starts_with("Met_")
        {
            Self::Met
        } else if name.starts_with("支援会話_")
            || name.starts_with("支援对话_")
            || name.starts_with("support_")
            || name.starts_with("Support_")
        {
            Self::Support
        } else if name.starts_with("機能開放_")
            || name.starts_with("功能开放_")
            || name.starts_with("feature_")
            || name.starts_with("Feature_")
        {
            Self::Feature
        } else if name.starts_with("兵種解放_")
            || name.starts_with("兵种解放_")
            || name.starts_with("兵種開放_")
            || name.starts_with("兵种开放_")
            || name.starts_with("class_")
            || name.starts_with("Class_")
        {
            Self::Class
        } else if name.starts_with("実績_")
            || name.starts_with("成就_")
            || name.starts_with("achievement_")
            || name.starts_with("Achievement_")
        {
            Self::Achievement
        } else {
            Self::General
        }
    }
}

impl fmt::Display for FlagCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when parsing an unrecognized flag category string.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown flag category '{0}'")]
pub struct ParseFlagCategoryError(pub String);

impl FromStr for FlagCategory {
    type Err = ParseFlagCategoryError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            s if s.eq_ignore_ascii_case("met") => Ok(Self::Met),
            s if s.eq_ignore_ascii_case("recruited") => Ok(Self::Recruited),
            s if s.eq_ignore_ascii_case("support") => Ok(Self::Support),
            s if s.eq_ignore_ascii_case("achievement") => Ok(Self::Achievement),
            s if s.eq_ignore_ascii_case("feature") => Ok(Self::Feature),
            s if s.eq_ignore_ascii_case("class") => Ok(Self::Class),
            s if s.eq_ignore_ascii_case("general") => Ok(Self::General),
            _ => Err(ParseFlagCategoryError(s.to_string())),
        }
    }
}

/// Weapon and skill mastery discipline (0..12).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[repr(u8)]
pub enum Discipline {
    /// Swords mastery discipline (index 0).
    Swords = 0,
    /// Lances mastery discipline (index 1).
    Lances = 1,
    /// Axes mastery discipline (index 2).
    Axes = 2,
    /// Bows mastery discipline (index 3).
    Bows = 3,
    /// Fists / Brawling mastery discipline (index 4).
    Fists = 4,
    /// Black / Reason Magic mastery discipline (index 5).
    BlackMagic = 5,
    /// White / Faith Magic mastery discipline (index 6).
    WhiteMagic = 6,
    /// Special / Authority mastery discipline (index 7).
    Special = 7,
    /// Infantry movement mastery discipline (index 8).
    Infantry = 8,
    /// Riding movement mastery discipline (index 9).
    Riding = 9,
    /// Heavy Armor movement mastery discipline (index 10).
    HeavyArmor = 10,
    /// Flying movement mastery discipline (index 11).
    Flying = 11,
    /// Tactics / Leadership mastery discipline (index 12).
    Tactics = 12,
}

impl Discipline {
    /// All 13 weapon mastery discipline variants in canonical index order.
    pub const ALL: [Self; 13] = [
        Self::Swords,
        Self::Lances,
        Self::Axes,
        Self::Bows,
        Self::Fists,
        Self::BlackMagic,
        Self::WhiteMagic,
        Self::Special,
        Self::Infantry,
        Self::Riding,
        Self::HeavyArmor,
        Self::Flying,
        Self::Tactics,
    ];

    /// Construct discipline from 0..12 index.
    #[must_use]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < Self::ALL.len() {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    /// Construct discipline from `u8` byte value.
    #[must_use]
    pub const fn from_u8(val: u8) -> Option<Self> {
        Self::from_index(val as usize)
    }

    /// Retrieve 0..12 index.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Retrieve `u8` discriminant.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Retrieve canonical slug (matching `mastery.disciplines.<key>` in locales).
    #[must_use]
    pub const fn canonical_key(self) -> &'static str {
        match self {
            Self::Swords => "swords",
            Self::Lances => "lances",
            Self::Axes => "axes",
            Self::Bows => "bows",
            Self::Fists => "fists",
            Self::BlackMagic => "black_magic",
            Self::WhiteMagic => "white_magic",
            Self::Special => "special",
            Self::Infantry => "infantry",
            Self::Riding => "riding",
            Self::HeavyArmor => "heavy_armor",
            Self::Flying => "flying",
            Self::Tactics => "tactics",
        }
    }

    /// Retrieve default English name.
    #[must_use]
    pub const fn default_name(self) -> &'static str {
        match self {
            Self::Swords => "Swords",
            Self::Lances => "Lances",
            Self::Axes => "Axes",
            Self::Bows => "Bows",
            Self::Fists => "Fists",
            Self::BlackMagic => "Black Magic",
            Self::WhiteMagic => "White Magic",
            Self::Special => "Special",
            Self::Infantry => "Infantry",
            Self::Riding => "Riding",
            Self::HeavyArmor => "Heavy Armor",
            Self::Flying => "Flying",
            Self::Tactics => "Tactics",
        }
    }

    /// Retrieve full UI i18n translation key.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Swords => "mastery.disciplines.swords",
            Self::Lances => "mastery.disciplines.lances",
            Self::Axes => "mastery.disciplines.axes",
            Self::Bows => "mastery.disciplines.bows",
            Self::Fists => "mastery.disciplines.fists",
            Self::BlackMagic => "mastery.disciplines.black_magic",
            Self::WhiteMagic => "mastery.disciplines.white_magic",
            Self::Special => "mastery.disciplines.special",
            Self::Infantry => "mastery.disciplines.infantry",
            Self::Riding => "mastery.disciplines.riding",
            Self::HeavyArmor => "mastery.disciplines.heavy_armor",
            Self::Flying => "mastery.disciplines.flying",
            Self::Tactics => "mastery.disciplines.tactics",
        }
    }
}

impl fmt::Display for Discipline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.default_name())
    }
}

/// Error returned when converting an out-of-range integer into a `Discipline`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid discipline index {0}")]
pub struct InvalidDisciplineError(pub usize);

impl TryFrom<u8> for Discipline {
    type Error = InvalidDisciplineError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::from_u8(value).ok_or(InvalidDisciplineError(value as usize))
    }
}

impl TryFrom<usize> for Discipline {
    type Error = InvalidDisciplineError;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        Self::from_index(value).ok_or(InvalidDisciplineError(value))
    }
}

/// Error returned when parsing an unrecognized discipline name or slug.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown discipline '{0}'")]
pub struct ParseDisciplineError(pub String);

impl FromStr for Discipline {
    type Err = ParseDisciplineError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        for &d in &Self::ALL {
            if s.eq_ignore_ascii_case(d.canonical_key()) || s.eq_ignore_ascii_case(d.default_name())
            {
                return Ok(d);
            }
        }
        Err(ParseDisciplineError(s.to_string()))
    }
}

/// Weapon mastery rank grade letter (E through S+).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[repr(u8)]
pub enum MasteryGrade {
    /// Rank E (threshold 0 EXP).
    E = 0,
    /// Rank E+ (threshold 20 EXP).
    EPlus = 1,
    /// Rank D (threshold 35 EXP).
    D = 2,
    /// Rank D+ (threshold 80 EXP).
    DPlus = 3,
    /// Rank C (threshold 220 EXP).
    C = 4,
    /// Rank C+ (threshold 440 EXP).
    CPlus = 5,
    /// Rank B (threshold 690 EXP).
    B = 6,
    /// Rank B+ (threshold 910 EXP).
    BPlus = 7,
    /// Rank A (threshold 1215 EXP).
    A = 8,
    /// Rank A+ (threshold 1510 EXP).
    APlus = 9,
    /// Rank S (threshold 1960 EXP).
    S = 10,
    /// Rank S+ (threshold 2560 EXP).
    SPlus = 11,
}

impl MasteryGrade {
    /// All 12 mastery grade variants in ascending threshold order.
    pub const ALL: [Self; 12] = [
        Self::E,
        Self::EPlus,
        Self::D,
        Self::DPlus,
        Self::C,
        Self::CPlus,
        Self::B,
        Self::BPlus,
        Self::A,
        Self::APlus,
        Self::S,
        Self::SPlus,
    ];

    /// EXP threshold required to achieve this grade.
    #[must_use]
    pub const fn threshold(self) -> u16 {
        const THRESHOLDS: [u16; 12] = [0, 20, 35, 80, 220, 440, 690, 910, 1215, 1510, 1960, 2560];
        THRESHOLDS[self as usize]
    }

    /// Letter rank badge (e.g. `"E"`, `"C+"`, `"S+"`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        const LABELS: [&str; 12] = [
            "E", "E+", "D", "D+", "C", "C+", "B", "B+", "A", "A+", "S", "S+",
        ];
        LABELS[self as usize]
    }

    /// Grade index (0..11).
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Construct grade from index (0..11).
    #[must_use]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < Self::ALL.len() {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    /// Calculate mastery grade from raw cumulative EXP (0..2560+).
    #[must_use]
    pub fn from_exp(exp: u16) -> Self {
        let mut grade = Self::E;
        for &candidate in &Self::ALL {
            if exp >= candidate.threshold() {
                grade = candidate;
            } else {
                break;
            }
        }
        grade
    }

    /// Next rank grade, or `None` if already at maximum `S+`.
    #[must_use]
    pub const fn next_grade(self) -> Option<Self> {
        Self::from_index(self.index() + 1)
    }

    /// Previous rank grade, or `None` if already at base `E`.
    #[must_use]
    pub const fn prev_grade(self) -> Option<Self> {
        if self.index() == 0 {
            None
        } else {
            Self::from_index(self.index() - 1)
        }
    }
}

impl fmt::Display for MasteryGrade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Error returned when converting an out-of-range integer into a `MasteryGrade`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid mastery grade index {0}")]
pub struct InvalidMasteryGradeError(pub usize);

impl TryFrom<u8> for MasteryGrade {
    type Error = InvalidMasteryGradeError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::from_index(value as usize).ok_or(InvalidMasteryGradeError(value as usize))
    }
}

impl TryFrom<usize> for MasteryGrade {
    type Error = InvalidMasteryGradeError;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        Self::from_index(value).ok_or(InvalidMasteryGradeError(value))
    }
}

/// Error returned when parsing an unrecognized grade letter badge.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown mastery grade '{0}'")]
pub struct ParseMasteryGradeError(pub String);

impl FromStr for MasteryGrade {
    type Err = ParseMasteryGradeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        for &g in &Self::ALL {
            if s.eq_ignore_ascii_case(g.label()) {
                return Ok(g);
            }
        }
        Err(ParseMasteryGradeError(s.to_string()))
    }
}

/// Character skill list slot (0..5).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[repr(u8)]
pub enum SkillListSlot {
    /// Equipped combat arts (slot 0).
    EquippedArts = 0,
    /// Equipped passive skills (slot 1).
    EquippedSkills = 1,
    /// Supplementary skill list 3 (slot 2).
    List3 = 2,
    /// Combat arts known / unequipped (slot 3).
    ArtsKnown = 3,
    /// Supplementary skill list 5 (slot 4).
    List5 = 4,
    /// All learned / unlocked skills (slot 5).
    LearnedAll = 5,
}

impl SkillListSlot {
    /// All 6 skill list slot variants.
    pub const ALL: [Self; 6] = [
        Self::EquippedArts,
        Self::EquippedSkills,
        Self::List3,
        Self::ArtsKnown,
        Self::List5,
        Self::LearnedAll,
    ];

    /// Construct slot from 0..5 index.
    #[must_use]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < Self::ALL.len() {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    /// Retrieve slot index (0..5).
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Retrieve canonical slug (matching `skill_lists.<key>` in locales).
    #[must_use]
    pub const fn canonical_key(self) -> &'static str {
        match self {
            Self::EquippedArts => "list_0",
            Self::EquippedSkills => "list_1",
            Self::List3 => "list_2",
            Self::ArtsKnown => "list_3",
            Self::List5 => "list_4",
            Self::LearnedAll => "list_5",
        }
    }

    /// Retrieve default English name.
    #[must_use]
    pub const fn default_name(self) -> &'static str {
        match self {
            Self::EquippedArts => "Equipped arts",
            Self::EquippedSkills => "Equipped skills",
            Self::List3 => "List 3",
            Self::ArtsKnown => "Arts known",
            Self::List5 => "List 5",
            Self::LearnedAll => "Learned (all)",
        }
    }

    /// Retrieve full UI i18n translation key.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::EquippedArts => "skill_lists.list_0",
            Self::EquippedSkills => "skill_lists.list_1",
            Self::List3 => "skill_lists.list_2",
            Self::ArtsKnown => "skill_lists.list_3",
            Self::List5 => "skill_lists.list_4",
            Self::LearnedAll => "skill_lists.list_5",
        }
    }
}

impl fmt::Display for SkillListSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.default_name())
    }
}

/// Error returned when converting an out-of-range integer into a `SkillListSlot`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid skill list slot index {0}")]
pub struct InvalidSkillListSlotError(pub usize);

impl TryFrom<u8> for SkillListSlot {
    type Error = InvalidSkillListSlotError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::from_index(value as usize).ok_or(InvalidSkillListSlotError(value as usize))
    }
}

impl TryFrom<usize> for SkillListSlot {
    type Error = InvalidSkillListSlotError;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        Self::from_index(value).ok_or(InvalidSkillListSlotError(value))
    }
}

// ---------------------------------------------------------------------------
// Canonical array constants and helpers
// ---------------------------------------------------------------------------

/// 13 Weapon Mastery discipline canonical keys (matching `mastery.disciplines.<key>` in locales).
pub const DISCIPLINE_KEYS: [&str; 13] = [
    Discipline::Swords.canonical_key(),
    Discipline::Lances.canonical_key(),
    Discipline::Axes.canonical_key(),
    Discipline::Bows.canonical_key(),
    Discipline::Fists.canonical_key(),
    Discipline::BlackMagic.canonical_key(),
    Discipline::WhiteMagic.canonical_key(),
    Discipline::Special.canonical_key(),
    Discipline::Infantry.canonical_key(),
    Discipline::Riding.canonical_key(),
    Discipline::HeavyArmor.canonical_key(),
    Discipline::Flying.canonical_key(),
    Discipline::Tactics.canonical_key(),
];

/// 13 Weapon Mastery discipline default English names (for fallback / non-UI contexts).
pub const DISCIPLINE_NAMES: [&str; 13] = [
    Discipline::Swords.default_name(),
    Discipline::Lances.default_name(),
    Discipline::Axes.default_name(),
    Discipline::Bows.default_name(),
    Discipline::Fists.default_name(),
    Discipline::BlackMagic.default_name(),
    Discipline::WhiteMagic.default_name(),
    Discipline::Special.default_name(),
    Discipline::Infantry.default_name(),
    Discipline::Riding.default_name(),
    Discipline::HeavyArmor.default_name(),
    Discipline::Flying.default_name(),
    Discipline::Tactics.default_name(),
];

/// 6 Character Skill Lists canonical keys (matching `skill_lists.<key>` in locales).
pub const SKILL_LIST_KEYS: [&str; 6] = [
    SkillListSlot::EquippedArts.canonical_key(),
    SkillListSlot::EquippedSkills.canonical_key(),
    SkillListSlot::List3.canonical_key(),
    SkillListSlot::ArtsKnown.canonical_key(),
    SkillListSlot::List5.canonical_key(),
    SkillListSlot::LearnedAll.canonical_key(),
];

/// 6 Character Skill Lists default English names.
pub const SKILL_LIST_NAMES: [&str; 6] = [
    SkillListSlot::EquippedArts.default_name(),
    SkillListSlot::EquippedSkills.default_name(),
    SkillListSlot::List3.default_name(),
    SkillListSlot::ArtsKnown.default_name(),
    SkillListSlot::List5.default_name(),
    SkillListSlot::LearnedAll.default_name(),
];

/// Weapon Mastery EXP grade thresholds (E through S+).
pub const SKILL_THRESHOLDS: [u16; 12] = [
    MasteryGrade::E.threshold(),
    MasteryGrade::EPlus.threshold(),
    MasteryGrade::D.threshold(),
    MasteryGrade::DPlus.threshold(),
    MasteryGrade::C.threshold(),
    MasteryGrade::CPlus.threshold(),
    MasteryGrade::B.threshold(),
    MasteryGrade::BPlus.threshold(),
    MasteryGrade::A.threshold(),
    MasteryGrade::APlus.threshold(),
    MasteryGrade::S.threshold(),
    MasteryGrade::SPlus.threshold(),
];

/// Weapon Mastery Grade Letters.
pub const GRADES: [&str; 12] = [
    MasteryGrade::E.label(),
    MasteryGrade::EPlus.label(),
    MasteryGrade::D.label(),
    MasteryGrade::DPlus.label(),
    MasteryGrade::C.label(),
    MasteryGrade::CPlus.label(),
    MasteryGrade::B.label(),
    MasteryGrade::BPlus.label(),
    MasteryGrade::A.label(),
    MasteryGrade::APlus.label(),
    MasteryGrade::S.label(),
    MasteryGrade::SPlus.label(),
];

/// Calculate mastery grade index (0..11) for a given EXP value.
#[must_use]
pub fn grade_of(exp: u16) -> usize {
    MasteryGrade::from_exp(exp).index()
}

/// Retrieve letter rank badge (e.g. "E", "B+", "S+") for an EXP value.
#[must_use]
pub fn grade_label(exp: u16) -> &'static str {
    MasteryGrade::from_exp(exp).label()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discipline_enum_methods_and_conversions() {
        assert_eq!(Discipline::ALL.len(), 13);
        assert_eq!(DISCIPLINE_KEYS.len(), 13);
        assert_eq!(DISCIPLINE_NAMES.len(), 13);

        for (i, &d) in Discipline::ALL.iter().enumerate() {
            assert_eq!(d.index(), i);
            assert_eq!(d.as_u8(), i as u8);
            assert_eq!(Discipline::from_index(i), Some(d));
            assert_eq!(Discipline::from_u8(i as u8), Some(d));
            assert_eq!(Discipline::try_from(i).ok(), Some(d));
            assert_eq!(Discipline::try_from(i as u8).ok(), Some(d));
            assert_eq!(d.canonical_key(), DISCIPLINE_KEYS[i]);
            assert_eq!(d.default_name(), DISCIPLINE_NAMES[i]);
            assert_eq!(d.to_string(), DISCIPLINE_NAMES[i]);

            // FromStr round-trip
            assert_eq!(d.canonical_key().parse::<Discipline>().ok(), Some(d));
            assert_eq!(d.default_name().parse::<Discipline>().ok(), Some(d));
        }

        assert_eq!(Discipline::from_index(13), None);
        assert!(Discipline::try_from(13usize).is_err());
        assert!("invalid_discipline".parse::<Discipline>().is_err());
    }

    #[test]
    fn test_mastery_grade_enum_methods_and_thresholds() {
        assert_eq!(MasteryGrade::ALL.len(), 12);
        assert_eq!(SKILL_THRESHOLDS.len(), 12);
        assert_eq!(GRADES.len(), 12);

        assert_eq!(MasteryGrade::from_exp(0), MasteryGrade::E);
        assert_eq!(MasteryGrade::from_exp(19), MasteryGrade::E);
        assert_eq!(MasteryGrade::from_exp(20), MasteryGrade::EPlus);
        assert_eq!(MasteryGrade::from_exp(220), MasteryGrade::C);
        assert_eq!(MasteryGrade::from_exp(2559), MasteryGrade::S);
        assert_eq!(MasteryGrade::from_exp(2560), MasteryGrade::SPlus);
        assert_eq!(MasteryGrade::from_exp(5000), MasteryGrade::SPlus);

        for (i, &g) in MasteryGrade::ALL.iter().enumerate() {
            assert_eq!(g.index(), i);
            assert_eq!(g.threshold(), SKILL_THRESHOLDS[i]);
            assert_eq!(g.label(), GRADES[i]);
            assert_eq!(g.to_string(), GRADES[i]);
            assert_eq!(grade_label(g.threshold()), GRADES[i]);
            assert_eq!(grade_of(g.threshold()), i);

            // FromStr round-trip
            assert_eq!(g.label().parse::<MasteryGrade>().ok(), Some(g));
        }

        assert_eq!(MasteryGrade::E.prev_grade(), None);
        assert_eq!(MasteryGrade::E.next_grade(), Some(MasteryGrade::EPlus));
        assert_eq!(MasteryGrade::SPlus.next_grade(), None);
        assert_eq!(MasteryGrade::SPlus.prev_grade(), Some(MasteryGrade::S));
    }

    #[test]
    fn test_skill_list_slot_enum() {
        assert_eq!(SkillListSlot::ALL.len(), 6);
        assert_eq!(SKILL_LIST_KEYS.len(), 6);
        assert_eq!(SKILL_LIST_NAMES.len(), 6);

        for (i, &slot) in SkillListSlot::ALL.iter().enumerate() {
            assert_eq!(slot.index(), i);
            assert_eq!(SkillListSlot::from_index(i), Some(slot));
            assert_eq!(slot.canonical_key(), SKILL_LIST_KEYS[i]);
            assert_eq!(slot.default_name(), SKILL_LIST_NAMES[i]);
            assert_eq!(slot.to_string(), SKILL_LIST_NAMES[i]);
        }
        assert_eq!(SkillListSlot::from_index(6), None);
    }

    #[test]
    fn test_equipment_kinds_are_the_first_ten_raw_types() {
        let equipment = ItemKind::ALL
            .iter()
            .filter(|kind| kind.is_equipment())
            .count();
        assert_eq!(equipment, 10, "swords through accessories occupy one slot");
        for kind in ItemKind::ALL {
            assert_eq!(
                kind.is_equipment(),
                kind.raw_type() <= 9,
                "{kind:?} must agree with its raw type"
            );
        }
        assert!(!ItemKind::Consumable.is_equipment());
        assert!(!ItemKind::Other.is_equipment());
    }

    #[test]
    fn test_item_kind_enum_and_from_str() {
        assert_eq!(ItemKind::ALL.len(), 12);
        for &k in &ItemKind::ALL {
            assert_eq!(k.to_string(), k.as_str());
            assert!(!k.i18n_key().is_empty());
            assert_eq!(ItemKind::from_raw_type(k.raw_type()), k);
        }

        // Strict 1:1 raw_type mappings
        assert_eq!(ItemKind::from_raw_type(0), ItemKind::Sword);
        assert_eq!(ItemKind::from_raw_type(1), ItemKind::Lance);
        assert_eq!(ItemKind::from_raw_type(2), ItemKind::Axe);
        assert_eq!(ItemKind::from_raw_type(3), ItemKind::Bow);
        assert_eq!(ItemKind::from_raw_type(4), ItemKind::Fist);
        assert_eq!(ItemKind::from_raw_type(5), ItemKind::BlackMagic);
        assert_eq!(ItemKind::from_raw_type(6), ItemKind::WhiteMagic);
        assert_eq!(ItemKind::from_raw_type(7), ItemKind::DarkMagic);
        assert_eq!(ItemKind::from_raw_type(8), ItemKind::Shield);
        assert_eq!(ItemKind::from_raw_type(9), ItemKind::Accessory);
        assert_eq!(ItemKind::from_raw_type(10), ItemKind::Consumable);
        assert_eq!(ItemKind::from_raw_type(255), ItemKind::Other);

        assert_eq!(ItemKind::Sword.raw_type(), 0);
        assert_eq!(ItemKind::DarkMagic.raw_type(), 7);
        assert_eq!(ItemKind::from(0u8), ItemKind::Sword);
        assert_eq!(u8::from(ItemKind::Sword), 0);

        // FromStr
        assert_eq!("Sword".parse::<ItemKind>().ok(), Some(ItemKind::Sword));
        assert_eq!("Lance".parse::<ItemKind>().ok(), Some(ItemKind::Lance));
        assert_eq!(
            "black_magic".parse::<ItemKind>().ok(),
            Some(ItemKind::BlackMagic)
        );
        assert_eq!(
            "white_magic".parse::<ItemKind>().ok(),
            Some(ItemKind::WhiteMagic)
        );
        assert_eq!(
            "dark_magic".parse::<ItemKind>().ok(),
            Some(ItemKind::DarkMagic)
        );
        assert_eq!("item".parse::<ItemKind>().ok(), Some(ItemKind::Other));
        assert_eq!("other".parse::<ItemKind>().ok(), Some(ItemKind::Other));
        assert!("unknown".parse::<ItemKind>().is_err());
    }

    #[test]
    fn test_flag_category_from_str_and_display() {
        assert_eq!("met".parse::<FlagCategory>().ok(), Some(FlagCategory::Met));
        assert_eq!(
            "recruited".parse::<FlagCategory>().ok(),
            Some(FlagCategory::Recruited)
        );
        assert_eq!(
            "support".parse::<FlagCategory>().ok(),
            Some(FlagCategory::Support)
        );
        assert_eq!(
            "general".parse::<FlagCategory>().ok(),
            Some(FlagCategory::General)
        );
        assert_eq!(FlagCategory::Met.to_string(), "met");
        assert_eq!(FlagCategory::General.to_string(), "general");
        assert!("invalid".parse::<FlagCategory>().is_err());
    }
}
