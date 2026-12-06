//! Memos for what the panels derive every frame from files or from the open project: a listing of a folder, a parsed retail file,
//! the missions of a mod. egui draws every frame, so without a memo a large mod or import is read from disk ~60 times a second.
//!
//! A [`Memo`] holds one value and the key it was made for; a new key makes it again. Keys are what can change the value: the
//! project's [`crate::project::Project::cache_key`] (any edit, save, undo, reload, or a file changed on disk, which the
//! once-a-second poll turns into a rebuild), or a path of the player's import, which the editor never writes and so never changes
//! while it runs. Memos live in `thread_local!` statics at their call site: nothing is shared between threads (or tests).

use std::cell::RefCell;

pub struct Memo<K, V>(RefCell<Option<(K, V)>>);

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Memo(RefCell::new(None))
    }
}

impl<K: PartialEq, V: Clone> Memo<K, V> {
    /// The value made for `key`, made now by `make` when the last one was for another key.
    pub fn get(&self, key: K, make: impl FnOnce() -> V) -> V {
        if let Some((k, v)) = &*self.0.borrow()
            && *k == key
        {
            return v.clone();
        }
        let v = make();
        *self.0.borrow_mut() = Some((key, v.clone()));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_memo_makes_its_value_once_per_key() {
        let m: Memo<u32, String> = Memo::default();
        let mut made = 0;
        for _ in 0..3 {
            assert_eq!(
                m.get(1, || {
                    made += 1;
                    "one".to_string()
                }),
                "one"
            );
        }
        assert_eq!(made, 1);
        assert_eq!(m.get(2, || "two".to_string()), "two");
        assert_eq!(m.get(1, || "again".to_string()), "again", "only the last key is kept");
    }
}
