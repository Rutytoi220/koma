use super::types::{AdjustmentGroup, Adjustments, HistoryState, ImageMetadata};

const MAX_UNDO_DEPTH: usize = 200;

/// Non-destructive document model & Undo/Redo command stack.
#[derive(Debug, Default)]
pub struct DocumentState {
    pub metadata: Option<ImageMetadata>,
    pub adjustments: Adjustments,
    undo_stack: Vec<Adjustments>,
    redo_stack: Vec<Adjustments>,
}

impl DocumentState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_image(&mut self, metadata: ImageMetadata) {
        self.metadata = Some(metadata);
        self.adjustments = Adjustments::default();
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn preview_adjustments(&mut self, adj: Adjustments) {
        self.adjustments = adj;
    }

    /// Commit a completed edit (e.g., slider release) onto the undo stack.
    pub fn commit_adjustments(&mut self, before: Adjustments, after: Adjustments) -> HistoryState {
        self.adjustments = after;
        if before != after {
            if self.undo_stack.len() >= MAX_UNDO_DEPTH {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(before);
            self.redo_stack.clear();
        }
        self.history_state()
    }

    pub fn undo(&mut self) -> HistoryState {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.adjustments);
            self.adjustments = prev;
        }
        self.history_state()
    }

    pub fn redo(&mut self) -> HistoryState {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.adjustments);
            self.adjustments = next;
        }
        self.history_state()
    }

    pub fn reset_group(&mut self, group: AdjustmentGroup) -> HistoryState {
        let before = self.adjustments;
        let mut after = before;
        match group {
            AdjustmentGroup::Light => after.reset_light(),
            AdjustmentGroup::Color => after.reset_color(),
            AdjustmentGroup::Detail => after.reset_detail(),
            AdjustmentGroup::Effects => after.reset_effects(),
            AdjustmentGroup::All => after = Adjustments::default(),
        }
        self.commit_adjustments(before, after)
    }

    pub fn history_state(&self) -> HistoryState {
        HistoryState {
            adjustments: self.adjustments,
            can_undo: !self.undo_stack.is_empty(),
            can_redo: !self.redo_stack.is_empty(),
            undo_count: self.undo_stack.len(),
            redo_count: self.redo_stack.len(),
        }
    }
}
