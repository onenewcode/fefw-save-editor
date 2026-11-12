//! Memento Transactional Undo/Redo historical stack.
//!
//! Stores fine-grained command inverse deltas (<128B per step)
//! providing instant, leak-free Undo/Redo across multiple steps.

use super::commands::Command;
use crate::domain::SaveFile;
use crate::error::Result;

/// Historical undo/redo manager.
#[derive(Default)]
pub struct UndoRedoManager {
    undo_stack: Vec<Box<dyn Command>>,
    redo_stack: Vec<Box<dyn Command>>,
    max_history: usize,
}

impl std::fmt::Debug for UndoRedoManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UndoRedoManager")
            .field("undo_count", &self.undo_stack.len())
            .field("redo_count", &self.redo_stack.len())
            .field("max_history", &self.max_history)
            .finish()
    }
}

impl UndoRedoManager {
    pub fn new(max_history: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_history: if max_history == 0 { 100 } else { max_history },
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Execute command forward and record onto undo stack (clears redo stack).
    pub fn execute(&mut self, mut cmd: Box<dyn Command>, save: &mut SaveFile) -> Result<()> {
        cmd.execute(save)?;
        self.undo_stack.push(cmd);
        if self.undo_stack.len() > self.max_history {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        Ok(())
    }

    /// Undo last command.
    pub fn undo(&mut self, save: &mut SaveFile) -> Result<Option<String>> {
        if let Some(mut cmd) = self.undo_stack.pop() {
            cmd.undo(save)?;
            let desc = cmd.describe();
            self.redo_stack.push(cmd);
            Ok(Some(desc))
        } else {
            Ok(None)
        }
    }

    /// Redo previously undone command.
    pub fn redo(&mut self, save: &mut SaveFile) -> Result<Option<String>> {
        if let Some(mut cmd) = self.redo_stack.pop() {
            cmd.execute(save)?;
            let desc = cmd.describe();
            self.undo_stack.push(cmd);
            Ok(Some(desc))
        } else {
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::commands::SetGoldCommand;
    use crate::infra::endian::write_u32_le;

    #[test]
    fn test_undo_redo_gold_mutation() {
        // Construct a synthetic save with GameUserData block
        // Total length = 64 + 8 = 72 bytes
        let mut payload = vec![0u8; 72];
        let table_offset = 64;
        let v = crate::infra::pointer::encode_ptr(table_offset, 1);
        write_u32_le(&mut payload[0..4], v);

        let user_data_hash = crate::infra::hash::fnv1_32(b"GameUserData");
        write_u32_le(&mut payload[table_offset..table_offset + 4], user_data_hash);
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            crate::infra::pointer::encode_ptr(4, 0),
        );
        write_u32_le(&mut payload[4..8], crate::infra::pointer::encode_ptr(64, 0));

        let mut save = SaveFile::from_payload(payload).expect("save file");
        let mut manager = UndoRedoManager::new(50);

        // Initial gold = 0
        assert_eq!(save.economy().unwrap().unwrap().gold, 0);

        // Execute SetGold to 5000
        manager
            .execute(
                Box::new(SetGoldCommand {
                    new_gold: 5000,
                    old_gold: None,
                }),
                &mut save,
            )
            .expect("execute");
        assert_eq!(save.economy().unwrap().unwrap().gold, 5000);
        assert!(manager.can_undo());
        assert!(!manager.can_redo());

        // Undo -> returns to 0
        manager.undo(&mut save).expect("undo");
        assert_eq!(save.economy().unwrap().unwrap().gold, 0);
        assert!(!manager.can_undo());
        assert!(manager.can_redo());

        // Redo -> returns to 5000
        manager.redo(&mut save).expect("redo");
        assert_eq!(save.economy().unwrap().unwrap().gold, 5000);
        assert!(manager.can_undo());
        assert!(!manager.can_redo());
    }
}
