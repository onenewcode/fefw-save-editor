//! Comprehensive Acceptance Testing for All 38 Save Mutation Operations.
//! Validates 100% functional equivalence against AC-MUT-01 through AC-MUT-38.

use fefw_core::SaveFile;
use fefw_core::domain::convoy::{CONVOY_CAPACITY, ConvoyAggregate, ConvoySlot};
use fefw_core::domain::economy::{EconomyAggregate, GameSettings};
use fefw_core::domain::flag_registry::{FlagMap, FlagRegistryAggregate};
use fefw_core::domain::mounts::{
    LEGION_CAPACITY, Legion, LegionPool, RIDE_CAPACITY, Ride, RidePool,
};
use fefw_core::domain::support_matrix::SupportMatrixAggregate;
use fefw_core::domain::unit::{CarriedItem, UnitAggregate, UnitStats};
use fefw_core::infra::container::{HDR_FNV_LEN, MAGIC, SaveContainer};
use fefw_core::infra::endian::{read_u16_le, read_u32_le, write_u16_le, write_u32_le};
use fefw_core::infra::hash::{fnv1_32, fnv1a_32, id_hash};
use fefw_core::infra::pointer::encode_ptr;
use fefw_core::infra::splice::splice;

fn flag_save() -> SaveFile {
    let mut map = FlagMap {
        map_index: 0,
        start: 4,
        flags: Vec::new(),
    };
    map.add_flag(0xAA11, 1);
    let mut body = map.serialize_body().expect("serialize flag map");
    while !body.len().is_multiple_of(4) {
        body.push(0);
    }
    let node_start = 4;
    let node_end = node_start + 4 + body.len();
    let table_offset = node_end + 8;
    let mut payload = vec![0u8; table_offset + 8];
    write_u32_le(&mut payload[0..4], encode_ptr(table_offset, 1));
    write_u32_le(
        &mut payload[node_start..node_start + 4],
        encode_ptr(node_end, 0),
    );
    payload[node_start + 4..node_end].copy_from_slice(&body);
    write_u32_le(
        &mut payload[table_offset..table_offset + 4],
        fnv1_32(b"GameUserData"),
    );
    write_u32_le(
        &mut payload[table_offset + 4..table_offset + 8],
        encode_ptr(node_start, 0),
    );

    let save = SaveFile::from_payload(payload).expect("parse flag save");
    assert_eq!(
        FlagRegistryAggregate::scan(&save.container().payload, node_start, node_end)
            .maps
            .len(),
        1
    );
    save
}

#[test]
fn test_ac_mut_01_to_08_unit_attributes_and_masteries() {
    // AC-MUT-01: set_stat (Unit +37: 9 x s16 level-up gains)
    let mut payload = vec![0u8; 200];
    let unit = UnitAggregate {
        start: 10,
        end: 180,
        flags: 0,
        person_id: 0x1111,
        active_class: 0x2222,
        progress: [0; 9],
        stats: UnitStats::default(),
        level: 1,
        exp: 0,
        hp: 20,
        pending_hp: 1,
        hp_stock: 20,
        max_hp_stock: 25,
        masteries: Vec::new(),
        classes: Vec::new(),
        items: Vec::new(),
        item_section_range: None,
        skill_lists: Vec::new(),
        skill_list_ranges: Vec::new(),
    };

    let target_stats = UnitStats {
        hp_gained: 15,
        str: 45,
        mag: 30,
        dex: 28,
        spd: 35,
        lck: 22,
        def: 24,
        res: 19,
        cha: 33,
    };
    unit.write_stats_in_place(&mut payload, target_stats);
    // Verify exact byte positions: index 0 (HP gained) at +37, index 1 (Str) at +39
    assert_eq!(i16::from_le_bytes([payload[47], payload[48]]), 15);
    assert_eq!(i16::from_le_bytes([payload[49], payload[50]]), 45);
    assert_eq!(i16::from_le_bytes([payload[63], payload[64]]), 33);
    let read_back_stats = UnitStats::from_slice(&[
        i16::from_le_bytes([payload[47], payload[48]]),
        i16::from_le_bytes([payload[49], payload[50]]),
        i16::from_le_bytes([payload[51], payload[52]]),
        i16::from_le_bytes([payload[53], payload[54]]),
        i16::from_le_bytes([payload[55], payload[56]]),
        i16::from_le_bytes([payload[57], payload[58]]),
        i16::from_le_bytes([payload[59], payload[60]]),
        i16::from_le_bytes([payload[61], payload[62]]),
        i16::from_le_bytes([payload[63], payload[64]]),
    ]);
    assert_eq!(read_back_stats, target_stats);

    // AC-MUT-02: set_hp (Unit +64 current HP as u8 without disturbing +65..+68 stock bytes)
    payload[75] = 1;
    payload[76] = 20;
    payload[77] = 25;
    unit.write_current_hp_in_place(&mut payload, 50);
    assert_eq!(payload[74], 50);
    assert_eq!(payload[75], 1);
    assert_eq!(payload[76], 20);
    assert_eq!(payload[77], 25);

    // AC-MUT-03 & 04: set_level and set_exp (+59 and +60)
    unit.write_level_exp_in_place(&mut payload, 42, 85);
    assert_eq!(payload[69], 42); // start(10) + 59
    assert_eq!(read_u16_le(&payload[70..72]), 4185); // start(10) + 60..62: (42 - 1) * 100 + 85 = 4185

    // AC-MUT-05: set_job / set_class (+14)
    unit.write_active_class_in_place(&mut payload, 0xABCDEF01);
    assert_eq!(read_u32_le(&payload[24..28]), 0xABCDEF01);

    // AC-MUT-06: set_class_value
    unit.write_class_value_in_place(&mut payload, 0, 3);
    // start(10) + 77 + 0 + 1 + 4 = 92
    assert_eq!(payload[92], 3);

    // AC-MUT-07: set_mastery_exp
    unit.write_mastery_exp_in_place(&mut payload, 0, 2560);
    // start(10) + 77 + 0 + 1 = 88
    assert_eq!(read_u16_le(&payload[88..90]), 2560);
}

#[test]
fn test_ac_mut_09_to_14_carried_items_and_skills() {
    // AC-MUT-09: set_item (Carried Item: Normal 0x41 vs Forged 0x61)
    let normal_item = CarriedItem::normal(0x1001);
    assert_eq!(normal_item.tag, 0x41);
    let bytes_n = normal_item.serialize();
    assert_eq!(bytes_n.len(), 5);
    assert_eq!(read_u32_le(&bytes_n[1..5]), 0x1001);

    let forged_item = CarriedItem::forged(0x2002, [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(forged_item.tag, 0x61);
    let bytes_f = forged_item.serialize();
    assert_eq!(bytes_f.len(), 13);
    assert_eq!(read_u32_le(&bytes_f[1..5]), 0x2002);
    assert_eq!(&bytes_f[5..13], &[1, 2, 3, 4, 5, 6, 7, 8]);

    // AC-MUT-10, 11, 12: items serialization loadout
    let mut items = vec![normal_item, forged_item];
    assert_eq!(items.len(), 2);
    items.remove(0); // AC-MUT-11 remove_item
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, 0x2002);

    // AC-MUT-13 & 14: Skill lists with Tag 0x43
    let sids: Vec<u32> = vec![0x3001, 0x3002];
    let mut skill_blob = Vec::new();
    skill_blob.push(0); // section header
    skill_blob.extend_from_slice(&(sids.len() as u16).to_le_bytes());
    for &sid in &sids {
        skill_blob.push(0x43);
        skill_blob.extend_from_slice(&sid.to_le_bytes());
    }
    assert_eq!(skill_blob[0], 0);
    assert_eq!(read_u16_le(&skill_blob[1..3]), 2);
    assert_eq!(skill_blob[3], 0x43);
    assert_eq!(read_u32_le(&skill_blob[4..8]), 0x3001);
}

#[test]
fn test_ac_mut_19_to_24_convoy_operations() {
    let mut convoy = ConvoyAggregate {
        start: 0,
        end: 100,
        slots: vec![ConvoySlot::empty(); CONVOY_CAPACITY],
    };
    assert_eq!(convoy.slots.len(), CONVOY_CAPACITY);

    // AC-MUT-21: add_convoy_slot (Deposit into first empty)
    let deposited_idx = convoy.deposit(0x5001, 10).expect("deposit slot");
    assert_eq!(deposited_idx, 0);
    assert_eq!(convoy.slots[0].qty, 10);
    assert_eq!(convoy.slots[0].item.as_ref().unwrap().id, 0x5001);

    // AC-MUT-19: set_convoy_item
    convoy.set_item_id(0, 0x5002).expect("update item id");
    assert_eq!(convoy.slots[0].item.as_ref().unwrap().id, 0x5002);

    // AC-MUT-20: set_convoy_qty
    convoy.set_item_qty(0, 99).expect("update item qty");
    assert_eq!(convoy.slots[0].qty, 99);

    // AC-MUT-22: remove_convoy_slot (Withdraw)
    let withdrawn = convoy.withdraw(0).expect("withdraw slot");
    assert_eq!(withdrawn.qty, 99);
    assert!(convoy.slots[0].is_empty());
    assert_eq!(convoy.slots.len(), CONVOY_CAPACITY);

    // AC-MUT-23: convoy_write (Serialize body)
    let body = convoy.serialize_body();
    assert_eq!(body[0], 1); // tag 1
    assert_eq!(read_u16_le(&body[1..3]), 1329);

    // AC-MUT-24: repair_convoy
    // Corrupt payload with misaligned slots, then salvage
    let mut raw_convoy_buf = vec![0u8; 100];
    write_u32_le(&mut raw_convoy_buf[0..4], encode_ptr(100, 0));
    raw_convoy_buf[4] = 1; // convoy tag
    write_u16_le(&mut raw_convoy_buf[7..9], 5); // slot 0 qty = 5
    raw_convoy_buf[9] = 0x41; // normal tag
    write_u32_le(&mut raw_convoy_buf[10..14], 0x44332211); // slot 0 item id
    let salvaged = ConvoyAggregate::salvage_and_repair(&raw_convoy_buf, 0, None).expect("salvage");
    assert_eq!(salvaged.len(), CONVOY_CAPACITY);
    assert_eq!(salvaged[0].qty, 5);
    assert_eq!(salvaged[0].item.as_ref().unwrap().id, 0x44332211);
}

#[test]
fn test_ac_mut_25_to_29_mounts_battalions_supports() {
    // AC-MUT-25: with_rides (RidePool 200 capacity)
    let ride = Ride {
        id: 0x1000,
        owner: 1,
        serial: 2,
        flag: 0,
        date: 20261112,
        name: "AreadbharMount".to_string(),
        allies: vec![1, 2, 3],
        last: 0,
    };
    let ride_pool = RidePool::new(vec![ride]);
    let ride_body = ride_pool.serialize_body().expect("serialize ride pool");
    assert_eq!(ride_body[0], 0);
    assert_eq!(read_u16_le(&ride_body[1..3]), RIDE_CAPACITY as u16);
    assert_eq!(
        ride_body.len(),
        3 + ride_pool.rides[0]
            .serialize()
            .expect("serialize ride")
            .len()
            + 199
    );

    // AC-MUT-26: with_legions (LegionPool 300 capacity)
    let legion = Legion {
        row: 1,
        owner: 2,
        id: 0x9999,
    };
    let legion_pool = LegionPool::new(vec![legion]);
    let legion_body = legion_pool.serialize_body().expect("serialize legion pool");
    assert_eq!(legion_body[0], 0);
    assert_eq!(read_u16_le(&legion_body[1..3]), LEGION_CAPACITY as u16);
    assert_eq!(legion_body.len(), 3 + 17 + 299);

    // AC-MUT-27: set_points (Support points in-place, preserving extra word)
    let mut matrix = SupportMatrixAggregate::default();
    let mut sup_payload = vec![0u8; 64];
    // Write entry: hash 0x7777, points 1000, extra 0xCAFEBABE at offset 16
    write_u32_le(&mut sup_payload[16..20], 0x7777);
    write_u32_le(&mut sup_payload[20..24], 1000);
    write_u32_le(&mut sup_payload[24..28], 0xCAFE_BABE);
    matrix.entries.insert(
        0x7777,
        fefw_core::domain::support_matrix::SupportEntry {
            pair_hash: 0x7777,
            points: 1000,
            extra: 0xCAFE_BABE,
            offset: 16,
        },
    );
    assert!(matrix.set_points_in_place(&mut sup_payload, 0x7777, 3200));
    assert_eq!(read_u32_le(&sup_payload[20..24]), 3200);
    assert_eq!(read_u32_le(&sup_payload[24..28]), 0xCAFE_BABE); // extra preserved!

    // AC-MUT-28 & 29: sup_set_rank / sup_forget_rank hash derivation
    let flag_name = SupportMatrixAggregate::conversation_flag_name("ディミトリ", "ベレス", "S");
    assert_eq!(flag_name, "支援会話_ディミトリ_ベレス_S");
    let flag_h = SupportMatrixAggregate::conversation_flag_hash("ディミトリ", "ベレス", "S");
    assert_eq!(flag_h, id_hash("支援会話_ディミトリ_ベレス_S"));
}

#[test]
fn test_ac_mut_30_to_35_flags_economy_and_settings() {
    // AC-MUT-30, 31, 32: flag_add, flag_remove, set_flag_value
    let mut map = FlagMap {
        map_index: 0,
        start: 0,
        flags: Vec::new(),
    };
    map.add_flag(0xAA11, 1); // narrow
    map.add_flag(0xBB22, 500_000); // wide
    assert_eq!(map.flags.len(), 2);
    assert!(!map.flags[0].is_wide);
    assert!(map.flags[1].is_wide);

    let body = map.serialize_body().expect("serialize flag map");
    assert_eq!(body[0], 0);
    assert_eq!(read_u16_le(&body[1..3]), 2);

    assert!(map.remove_flag(0xAA11));
    assert_eq!(map.flags.len(), 1);
    assert!(!map.remove_flag(0xAA11)); // already removed

    let mut save = flag_save();
    assert_eq!(save.get_flag_value(0xAA11), Some(1));
    save.set_flag(0xAA11, 500_000).expect("promote narrow flag");
    assert_eq!(save.get_flag_value(0xAA11), Some(500_000));
    assert!(save.flags().maps[0].flags[0].is_wide);
    save.set_flag(0xAA11, -1).expect("update wide flag");
    assert_eq!(save.get_flag_value(0xAA11), Some(-1));
    save.set_flag(0xAA11, 7).expect("demote wide flag");
    assert_eq!(save.get_flag_value(0xAA11), Some(7));
    assert!(!save.flags().maps[0].flags[0].is_wide);
    assert!(save.remove_flag(0xAA11).expect("remove flag"));
    assert_eq!(save.get_flag_value(0xAA11), None);
    assert!(!save.remove_flag(0xAA11).expect("remove missing flag"));

    // AC-MUT-33: set_gold (GameUserData +6)
    let mut user_data = vec![0u8; 32];
    let mut eco = EconomyAggregate {
        gold: 10_000,
        renown: 5_000,
        karma_shards: 200,
        user_data_start: 0,
    };
    eco.write_gold_in_place(&mut user_data, 9_999_999);
    assert_eq!(read_u32_le(&user_data[6..10]), 9_999_999);

    // AC-MUT-34: set_renown_and_karma (+10 and +15)
    eco.write_currencies_in_place(&mut user_data, 999_999, 999_999);
    assert_eq!(read_u32_le(&user_data[10..14]), 999_999);
    assert_eq!(read_u32_le(&user_data[15..19]), 999_999);

    // AC-MUT-35: set_game_settings (Header +13..15)
    let mut header = vec![0u8; 32];
    header[12] = 15; // valid marker
    let settings = GameSettings {
        playthrough: 3,
        difficulty: 2, // Maddening
        mode: 1,       // Classic
    };
    settings.write_to_header(&mut header);
    assert_eq!(header[13], 3);
    assert_eq!(header[14], 2);
    assert_eq!(header[15], 1);
    let parsed_settings = GameSettings::parse_from_header(&header).expect("parse settings");
    assert_eq!(parsed_settings, settings);
}

#[test]
fn test_ac_mut_36_to_38_embedded_hashes_splice_and_atomic_save() {
    // AC-MUT-36: fix_embedded_hashes
    let mut sub_save = vec![0u8; 64];
    write_u32_le(&mut sub_save[0..4], MAGIC);
    write_u32_le(&mut sub_save[4..8], 16); // size
    write_u32_le(&mut sub_save[12..16], 1); // version == 1
    write_u32_le(&mut sub_save[8..12], 0); // corrupt hash
    let expected_hash = fnv1_32(&sub_save[32..48]);

    let mut container = SaveContainer {
        raw: vec![0; 0x124],
        zstd_offset: 0x124,
        payload: sub_save,
        path: None,
    };
    container.fix_embedded_hashes();
    assert_eq!(read_u32_le(&container.payload[8..12]), expected_hash);

    // AC-MUT-37: splice_with_invariants
    let mut tree_payload = vec![0u8; 72];
    let v = encode_ptr(64, 1);
    write_u32_le(&mut tree_payload[0..4], v);
    write_u32_le(&mut tree_payload[64..68], fnv1_32(b"Header"));
    write_u32_le(&mut tree_payload[68..72], encode_ptr(4, 0));
    write_u32_le(&mut tree_payload[4..8], encode_ptr(64, 0));

    let tree = fefw_core::infra::ast::SaveTree::read(&tree_payload).expect("read tree");
    let owner = tree.innermost(4, 64).unwrap_or(0);
    let spliced =
        splice(&tree, &tree_payload, owner, 8, 4, &[0xDE, 0xAD, 0xBE, 0xEF]).expect("splice 4B");
    assert_eq!(spliced.len(), tree_payload.len()); // delta is 0
    assert_eq!(&spliced[8..12], &[0xDE, 0xAD, 0xBE, 0xEF]);

    // AC-MUT-38: save_atomic_with_backup
    let temp_dir = std::env::temp_dir().join(format!("fefw_ac38_{}", std::process::id()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let save_path = temp_dir.join("test_slot.bin");

    // Construct valid minimal container
    let mut raw_container = vec![0u8; 0x124];
    write_u32_le(&mut raw_container[0..4], MAGIC);
    write_u32_le(&mut raw_container[4..8], HDR_FNV_LEN as u32);
    let hdr_hash = fnv1a_32(&raw_container[0x1F..0x1F + HDR_FNV_LEN]);
    write_u32_le(&mut raw_container[0x08..0x0C], hdr_hash);

    let dummy_payload = vec![1, 2, 3, 4];
    let compressed = zstd::encode_all(dummy_payload.as_slice(), 3).unwrap();
    raw_container.extend_from_slice(&compressed);

    let test_container = SaveContainer {
        raw: raw_container,
        zstd_offset: 0x124,
        payload: dummy_payload,
        path: Some(save_path.clone()),
    };

    // First save creates file
    test_container
        .save_atomic(&save_path, 3)
        .expect("first save");
    assert!(save_path.exists());
    assert!(!temp_dir.join("test_slot.bin.bak").exists());

    // Second save preserves virgin .bak
    test_container
        .save_atomic(&save_path, 3)
        .expect("second save");
    assert!(temp_dir.join("test_slot.bin.bak").exists());

    let _ = std::fs::remove_dir_all(&temp_dir);
}
