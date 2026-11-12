//! Domain aggregate and salvage/repair engine for the Convoy (Storage Warehouse).
//!
//! Handles:
//! - 1329 Fixed slots in the Transporter block
//! - Slot layout: Empty (2B: qty=0) vs Normal (7B: qty u16, tag 0x41, item_id u32) vs Forged (15B: qty u16, tag 0x61, item_id u32, extra [u8; 8])
//! - Deposit, Withdraw, Set Item, Set Qty
//! - Resync byte-stepping salvage engine for corrupted lists

use crate::infra::endian::{read_u16_le, read_u32_le, write_u16_le};

use super::unit::CarriedItem;
use crate::error::{Result, SaveError};

pub const CONVOY_CAPACITY: usize = 1329;

/// A single storage slot in the convoy warehouse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoySlot {
    pub qty: u16,
    pub item: Option<CarriedItem>,
}

impl ConvoySlot {
    pub fn empty() -> Self {
        Self { qty: 0, item: None }
    }

    pub fn new(qty: u16, item: CarriedItem) -> Self {
        Self {
            qty,
            item: Some(item),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.qty == 0 || self.item.is_none()
    }

    pub fn serialized_len(&self) -> usize {
        match &self.item {
            None => 2,
            Some(it) if it.tag == 0x61 => 15,
            Some(_) => 7,
        }
    }

    pub fn serialize(&self) -> Vec<u8> {
        match &self.item {
            None => vec![0, 0],
            Some(it) => {
                let mut out = Vec::with_capacity(if it.tag == 0x61 { 15 } else { 7 });
                let mut qty_bytes = [0u8; 2];
                write_u16_le(&mut qty_bytes, self.qty);
                out.extend_from_slice(&qty_bytes);
                out.extend_from_slice(&it.serialize());
                out
            }
        }
    }
}

/// Rich domain aggregate for the convoy storage inventory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoyAggregate {
    pub start: usize,
    pub end: usize,
    pub slots: Vec<ConvoySlot>,
}

impl ConvoyAggregate {
    /// Parse convoy storage from payload starting at `at`.
    pub fn parse(payload: &[u8], at: usize) -> Result<Self> {
        if at + 7 > payload.len() {
            return Err(SaveError::PayloadTooShort(payload.len(), at + 7));
        }

        let end_raw = read_u32_le(&payload[at..at + 4]);
        let end = match crate::infra::pointer::decode_ptr_usize(end_raw) {
            Some(e) if e > at && e <= payload.len() => e,
            _ => {
                return Err(SaveError::Corrupted(format!(
                    "Invalid convoy end pointer at 0x{:X}",
                    at
                )));
            }
        };

        let tag = payload[at + 4];
        if tag != 1 {
            return Err(SaveError::Corrupted(format!(
                "Invalid convoy block tag: expected 1, found {}",
                tag
            )));
        }

        let slot_count = read_u16_le(&payload[at + 5..at + 7]) as usize;
        let mut slots = Vec::with_capacity(slot_count);
        let mut i = at + 7;

        for _ in 0..slot_count {
            if i + 2 > end {
                break;
            }
            let qty = read_u16_le(&payload[i..i + 2]);
            i += 2;

            if qty == 0 {
                slots.push(ConvoySlot::empty());
                continue;
            }

            if i >= end {
                slots.push(ConvoySlot::empty());
                break;
            }

            let item_tag = payload[i];
            if item_tag == 0x41 && i + 5 <= end {
                let id = read_u32_le(&payload[i + 1..i + 5]);
                slots.push(ConvoySlot::new(qty, CarriedItem::normal(id)));
                i += 5;
            } else if item_tag == 0x61 && i + 13 <= end {
                let id = read_u32_le(&payload[i + 1..i + 5]);
                let mut extra = [0u8; 8];
                extra.copy_from_slice(&payload[i + 5..i + 13]);
                slots.push(ConvoySlot::new(qty, CarriedItem::forged(id, extra)));
                i += 13;
            } else {
                slots.push(ConvoySlot::empty());
                i += 1;
            }
        }

        Ok(Self {
            start: at,
            end,
            slots,
        })
    }

    /// Serializes the entire convoy block content into binary bytes.
    pub fn serialize_body(&self) -> Vec<u8> {
        let mut out = Vec::new();
        // Tag 1 + u16 count
        out.push(1);
        let mut count_bytes = [0u8; 2];
        let count = CONVOY_CAPACITY as u16;
        write_u16_le(&mut count_bytes, count);
        out.extend_from_slice(&count_bytes);

        for slot in self.slots.iter().take(CONVOY_CAPACITY) {
            out.extend_from_slice(&slot.serialize());
        }

        // Pad with empty slots if below capacity
        if self.slots.len() < CONVOY_CAPACITY {
            for _ in self.slots.len()..CONVOY_CAPACITY {
                out.extend_from_slice(&[0, 0]);
            }
        }

        out
    }

    /// Deposit an item stack into the first empty slot.
    pub fn deposit(&mut self, item_id: u32, qty: u16) -> Result<usize> {
        let free_idx = self.slots.iter().position(|s| s.is_empty());
        match free_idx {
            Some(idx) => {
                self.slots[idx] = ConvoySlot::new(qty, CarriedItem::normal(item_id));
                Ok(idx)
            }
            None => {
                if self.slots.len() < CONVOY_CAPACITY {
                    self.slots
                        .push(ConvoySlot::new(qty, CarriedItem::normal(item_id)));
                    Ok(self.slots.len() - 1)
                } else {
                    Err(SaveError::Corrupted(
                        "Convoy is completely full".to_string(),
                    ))
                }
            }
        }
    }

    /// Withdraw item from slot (clears slot to empty).
    pub fn withdraw(&mut self, slot_idx: usize) -> Result<ConvoySlot> {
        if slot_idx >= self.slots.len() {
            return Err(SaveError::Corrupted(format!(
                "Slot index {} exceeds convoy length {}",
                slot_idx,
                self.slots.len()
            )));
        }
        let old = std::mem::replace(&mut self.slots[slot_idx], ConvoySlot::empty());
        Ok(old)
    }

    /// Mutate an occupied slot's item ID.
    pub fn set_item_id(&mut self, slot_idx: usize, new_id: u32) -> Result<()> {
        if slot_idx >= self.slots.len() {
            return Err(SaveError::Corrupted("Slot index out of range".to_string()));
        }
        if let Some(ref mut it) = self.slots[slot_idx].item {
            it.id = new_id;
            Ok(())
        } else {
            self.slots[slot_idx].item = Some(CarriedItem::normal(new_id));
            if self.slots[slot_idx].qty == 0 {
                self.slots[slot_idx].qty = 1;
            }
            Ok(())
        }
    }

    /// Mutate an occupied slot's quantity.
    pub fn set_item_qty(&mut self, slot_idx: usize, qty: u16) -> Result<()> {
        if slot_idx >= self.slots.len() {
            return Err(SaveError::Corrupted("Slot index out of range".to_string()));
        }
        self.slots[slot_idx].qty = qty;
        if qty == 0 {
            self.slots[slot_idx].item = None;
        }
        Ok(())
    }

    /// Resyncs and repairs a damaged convoy block using byte-stepping recovery,
    /// cleaning holes and padding/normalizing back to 1329 slots.
    pub fn salvage_and_repair(
        payload: &[u8],
        at: usize,
        known_item_ids: Option<&std::collections::HashSet<u32>>,
    ) -> Result<Vec<ConvoySlot>> {
        if at + 7 > payload.len() {
            return Err(SaveError::PayloadTooShort(payload.len(), at + 7));
        }

        let end_raw = read_u32_le(&payload[at..at + 4]);
        let end = match crate::infra::pointer::decode_ptr_usize(end_raw) {
            Some(e) if e > at && e <= payload.len() => e,
            _ => {
                return Err(SaveError::Corrupted(
                    "Invalid damaged convoy end ptr".to_string(),
                ));
            }
        };

        let mut out = Vec::with_capacity(CONVOY_CAPACITY);
        let mut i = at + 7;

        while i + 2 <= end {
            let q = read_u16_le(&payload[i..i + 2]);
            if q == 0 {
                out.push(ConvoySlot::empty());
                i += 2;
                continue;
            }

            let tag = payload.get(i + 2).copied();
            let iid = if i + 7 <= end {
                Some(read_u32_le(&payload[i + 3..i + 7]))
            } else {
                None
            };

            let is_known = match (iid, known_item_ids) {
                (Some(id), Some(set)) => set.contains(&id),
                (Some(_), None) => true,
                _ => false,
            };

            if let (Some(tag_val @ (0x41 | 0x61)), Some(item_id)) = (tag, iid) {
                if is_known && q <= 999 {
                    if tag_val == 0x61 && i + 15 <= end {
                        let mut extra = [0u8; 8];
                        extra.copy_from_slice(&payload[i + 7..i + 15]);
                        out.push(ConvoySlot::new(q, CarriedItem::forged(item_id, extra)));
                        i += 15;
                    } else {
                        out.push(ConvoySlot::new(q, CarriedItem::normal(item_id)));
                        i += 7;
                    }
                } else {
                    // Step 1 byte forward to resync alignment
                    i += 1;
                }
            } else {
                // Step 1 byte forward to resync alignment
                i += 1;
            }
        }

        // Normalize to exact CONVOY_CAPACITY
        let items_count = out.iter().filter(|s| !s.is_empty()).count();
        if items_count > CONVOY_CAPACITY {
            return Err(SaveError::Corrupted(format!(
                "Damaged convoy contains {} items, exceeding capacity {}",
                items_count, CONVOY_CAPACITY
            )));
        }
        while out.len() > CONVOY_CAPACITY {
            if let Some(pos) = out.iter().rposition(|s| s.is_empty()) {
                out.remove(pos);
            } else {
                break;
            }
        }
        while out.len() < CONVOY_CAPACITY {
            out.push(ConvoySlot::empty());
        }

        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_convoy_deposit_and_withdraw() {
        let mut convoy = ConvoyAggregate {
            start: 0,
            end: 100,
            slots: vec![ConvoySlot::empty(), ConvoySlot::empty()],
        };

        let idx = convoy.deposit(0x1001, 5).expect("deposit");
        assert_eq!(idx, 0);
        assert_eq!(convoy.slots[0].qty, 5);
        assert_eq!(convoy.slots[0].item.as_ref().unwrap().id, 0x1001);

        let withdrawn = convoy.withdraw(0).expect("withdraw");
        assert_eq!(withdrawn.qty, 5);
        assert!(convoy.slots[0].is_empty());
        assert_eq!(ConvoySlot::empty().serialize(), vec![0, 0]);
    }
}
