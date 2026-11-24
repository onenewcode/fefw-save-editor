//! Search, category, order, and stable `SlotKey` projection for the convoy table.
//!
//! The table never uses a filtered row number or a localized name as a target.
//! Every row keeps the physical `SlotKey` returned by the topology-aware read
//! model, so sorting and paging only reorder the view.

use std::collections::HashSet;

use fefw_assets::ItemKind;
use fefw_core::app::search::{SearchEngine, SearchResultType};
use fefw_core::app::workspace::editor_actions::{
    ActionCapability, InventoryContainer, SlotKey, TypedInventoryTarget,
};
use fefw_core::app::workspace::read_model::{ConvoyView, InventorySlotView};
use fefw_core::domain::convoy_topology::{StackHome, Stackability};

use super::convoy_scope::ConvoyPartition;

/// Localized display metadata resolved by the adapter, never a rule input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoyRowLabel {
    pub name: String,
    pub kind: ItemKind,
    pub kind_label: String,
}

/// One occupied physical convoy row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoyRow {
    pub slot: SlotKey,
    pub slot_index: u32,
    pub partition: ConvoyPartition,
    pub item_id: u32,
    pub name: String,
    pub kind: ItemKind,
    pub kind_label: String,
    pub quantity: u16,
    pub container: InventoryContainer,
    pub stackability: Stackability,
    pub home: Option<StackHome>,
    pub capacity: Option<u16>,
    /// A regular instance must store exactly one copy; an abnormal value is retained read-only.
    pub quantity_anomaly: bool,
    pub tag: u8,
    pub extra: [u8; 8],
    pub target: Option<TypedInventoryTarget>,
    pub write_capability: ActionCapability,
    pub search_text: String,
}

impl ConvoyRow {
    #[must_use]
    pub fn identity(&self) -> String {
        format!("{}:{}", self.slot.scope().canonical(), self.slot.index())
    }

    #[must_use]
    pub fn hex_id(&self) -> String {
        format!("0x{:08X}", self.item_id)
    }

    /// One-based display number; the detail panel also states the physical 0-based index.
    #[must_use]
    pub const fn display_slot(&self) -> u32 {
        self.slot_index.saturating_add(1)
    }
}

/// Catalog-confirmed category buckets. Unknown kinds stay `Other`; names never infer a kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConvoyCategory {
    All,
    Sword,
    Lance,
    Axe,
    Bow,
    Magic,
    Consumable,
    Other,
}

impl ConvoyCategory {
    pub const ALL: [Self; 8] = [
        Self::All,
        Self::Sword,
        Self::Lance,
        Self::Axe,
        Self::Bow,
        Self::Magic,
        Self::Consumable,
        Self::Other,
    ];

    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Sword,
            2 => Self::Lance,
            3 => Self::Axe,
            4 => Self::Bow,
            5 => Self::Magic,
            6 => Self::Consumable,
            7 => Self::Other,
            _ => Self::All,
        }
    }

    #[must_use]
    pub const fn matches(self, kind: ItemKind) -> bool {
        match self {
            Self::All => true,
            Self::Sword => matches!(kind, ItemKind::Sword),
            Self::Lance => matches!(kind, ItemKind::Lance),
            Self::Axe => matches!(kind, ItemKind::Axe),
            Self::Bow => matches!(kind, ItemKind::Bow),
            Self::Magic => matches!(
                kind,
                ItemKind::BlackMagic | ItemKind::WhiteMagic | ItemKind::DarkMagic
            ),
            Self::Consumable => matches!(kind, ItemKind::Consumable),
            Self::Other => !matches!(
                kind,
                ItemKind::Sword
                    | ItemKind::Lance
                    | ItemKind::Axe
                    | ItemKind::Bow
                    | ItemKind::BlackMagic
                    | ItemKind::WhiteMagic
                    | ItemKind::DarkMagic
                    | ItemKind::Consumable
            ),
        }
    }
}

/// View order. Every comparator ends with the physical slot index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConvoyOrder {
    Slot,
    Name,
    Category,
    Quantity,
}

impl ConvoyOrder {
    pub const ALL: [Self; 4] = [Self::Slot, Self::Name, Self::Category, Self::Quantity];

    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Name,
            2 => Self::Category,
            3 => Self::Quantity,
            _ => Self::Slot,
        }
    }
}

/// Projects the occupied rows in one partition.
///
/// Empty slots are intentionally absent: the table is the held-items view, and
/// the capacity summary plus add preview describe empty destinations. This
/// keeps a 1329-slot warehouse from painting hundreds of placeholder rows.
#[must_use]
pub fn project_rows(
    convoy: &ConvoyView,
    partition: ConvoyPartition,
    label: impl Fn(u32) -> ConvoyRowLabel,
) -> Vec<ConvoyRow> {
    let Some((first, last)) = partition.range(convoy) else {
        return Vec::new();
    };
    convoy
        .slots
        .iter()
        .filter(|slot| (first..=last).contains(&slot.slot.index()) && slot.item.is_some())
        .filter_map(|slot| project_row(slot, partition, &label))
        .collect()
}

fn project_row(
    slot: &InventorySlotView,
    partition: ConvoyPartition,
    label: &impl Fn(u32) -> ConvoyRowLabel,
) -> Option<ConvoyRow> {
    let item = slot.item.as_ref()?;
    let display = label(item.item_id);
    let (home, capacity) = match slot.container {
        InventoryContainer::ConvoyFixedStack { home, capacity } => (Some(home), Some(capacity)),
        _ => (None, None),
    };
    let quantity_anomaly = is_regular_quantity_anomaly(&slot.container, slot.quantity);
    let search_text = format!(
        "{} {} 0x{:08X} #{}",
        display.name,
        display.kind_label,
        item.item_id,
        slot.slot.index().saturating_add(1)
    );
    Some(ConvoyRow {
        slot: slot.slot.clone(),
        slot_index: slot.slot.index(),
        partition,
        item_id: item.item_id,
        name: display.name,
        kind: display.kind,
        kind_label: display.kind_label,
        quantity: slot.quantity,
        container: slot.container.clone(),
        stackability: slot.stackability.clone(),
        home,
        capacity,
        quantity_anomaly,
        tag: item.tag,
        extra: item.extra,
        target: slot.existing_target.clone(),
        write_capability: slot.write_capability.clone(),
        search_text,
    })
}

/// A regular slot is one instance per slot; any other stored quantity is an anomaly.
#[must_use]
pub fn is_regular_quantity_anomaly(container: &InventoryContainer, quantity: u16) -> bool {
    matches!(container, InventoryContainer::ConvoyRegular) && quantity != 1
}

/// Filters held rows by the held-items search and catalog-confirmed category.
#[must_use]
pub fn filter_rows(rows: &[ConvoyRow], query: &str, category: ConvoyCategory) -> Vec<ConvoyRow> {
    let query = query.trim();
    let mut filtered: Vec<ConvoyRow> = if query.is_empty() {
        rows.to_vec()
    } else {
        let matched = search_matches(rows, query);
        rows.iter()
            .enumerate()
            .filter(|(index, _)| matched.contains(index))
            .map(|(_, row)| row.clone())
            .collect()
    };
    filtered.retain(|row| category.matches(row.kind));
    filtered
}

fn search_matches(rows: &[ConvoyRow], query: &str) -> HashSet<usize> {
    let mut matched = HashSet::new();
    if let Some(slot_query) = query.trim().strip_prefix('#')
        && let Ok(one_based) = slot_query.parse::<u32>()
    {
        if let Some(index) = rows.iter().position(|row| row.display_slot() == one_based) {
            matched.insert(index);
        }
        return matched;
    }
    let slot_query = query.trim_start_matches('#');
    if let Ok(one_based) = slot_query.parse::<u32>()
        && one_based > 0
        && let Some(index) = rows.iter().position(|row| row.display_slot() == one_based)
    {
        matched.insert(index);
    }

    let mut engine = SearchEngine::new();
    for (index, row) in rows.iter().enumerate() {
        engine.add_item(
            SearchResultType::Item,
            &row.search_text,
            &row.hex_id(),
            u32::try_from(index).unwrap_or(u32::MAX),
        );
    }
    for result in engine.query(query, rows.len().max(1)) {
        if let Ok(index) = usize::try_from(result.id)
            && index < rows.len()
        {
            matched.insert(index);
        }
    }

    let hex = query
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .to_ascii_lowercase();
    if hex.len() >= 4 && hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        for (index, row) in rows.iter().enumerate() {
            if row
                .hex_id()
                .trim_start_matches("0x")
                .to_ascii_lowercase()
                .contains(&hex)
            {
                matched.insert(index);
            }
        }
    }
    matched
}

/// Stable view ordering. Slot identity is the final tie-breaker for every order.
pub fn sort_rows(rows: &mut [ConvoyRow], order: ConvoyOrder) {
    match order {
        ConvoyOrder::Slot => rows.sort_by_key(|row| row.slot_index),
        ConvoyOrder::Name => rows.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.kind_label.cmp(&right.kind_label))
                .then_with(|| left.slot_index.cmp(&right.slot_index))
        }),
        ConvoyOrder::Category => rows.sort_by(|left, right| {
            left.kind_label
                .cmp(&right.kind_label)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.slot_index.cmp(&right.slot_index))
        }),
        ConvoyOrder::Quantity => rows.sort_by(|left, right| {
            right
                .quantity
                .cmp(&left.quantity)
                .then_with(|| left.slot_index.cmp(&right.slot_index))
        }),
    }
}

/// Resolves the exact physical row selected by a `SlotKey`.
#[must_use]
pub fn row_for_slot(rows: &[ConvoyRow], slot_index: u32) -> Option<&ConvoyRow> {
    rows.iter().find(|row| row.slot_index == slot_index)
}

/// Empty regular destination indexes, in increasing payload order.
#[must_use]
pub fn empty_regular_indexes(convoy: &ConvoyView) -> Vec<u32> {
    let Some((first, last)) = ConvoyPartition::Regular.range(convoy) else {
        return Vec::new();
    };
    convoy
        .slots
        .iter()
        .filter(|slot| (first..=last).contains(&slot.slot.index()) && slot.item.is_none())
        .map(|slot| slot.slot.index())
        .collect()
}

/// Fixed stack home slot for an item rule, if the topology declares one.
#[must_use]
pub fn stack_home_for(convoy: &ConvoyView, item_id: u32) -> Option<StackHome> {
    match convoy
        .topology
        .as_ref()
        .map(|topology| topology.stackability(item_id))
    {
        Some(Stackability::Stack { home, .. }) => Some(home),
        _ => None,
    }
}
