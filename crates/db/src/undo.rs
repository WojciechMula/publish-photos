use crate::PostId;
use crate::SpeciesId;
use crate::edit_details::EditDetails;

/// Changes of a single post made by one user action.
pub(crate) struct Transaction {
    pub post: PostId,
    /// Edits reverting the changes, in the order the changes were made.
    pub reverse: Vec<EditDetails>,
}

/// Undo stack shared by all posts.
#[derive(Default)]
pub(crate) struct UndoStack(Vec<Transaction>);

impl UndoStack {
    pub fn push(&mut self, transaction: Transaction) {
        self.0.push(transaction);
    }

    /// Takes the latest transaction.
    pub fn pop(&mut self) -> Option<Transaction> {
        self.0.pop()
    }

    /// Takes the latest transaction of the given post.
    ///
    /// Transactions of different posts are independent, thus it is safe to
    /// take one from the middle of the stack.
    pub fn pop_post(&mut self, id: PostId) -> Option<Transaction> {
        let pos = self.0.iter().rposition(|entry| entry.post == id)?;

        Some(self.0.remove(pos))
    }

    pub fn contains(&self, id: PostId) -> bool {
        self.0.iter().any(|entry| entry.post == id)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn rename_species(&mut self, old: &SpeciesId, new: &SpeciesId) {
        for action in self.0.iter_mut().flat_map(|entry| &mut entry.reverse) {
            if let EditDetails::SetSpecies(_, Some(id)) = action
                && id == old
            {
                *id = new.clone();
            }
        }
    }
}
