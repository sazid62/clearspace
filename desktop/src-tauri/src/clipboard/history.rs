//! The last 30 texts copied, newest first. Copying a text already in the list moves it back to the
//! top instead of keeping it twice.

use serde::{Deserialize, Serialize};

pub const LIMIT: usize = 30;
/// Bigger copies (a whole log, say) aren't kept: every change sends the full list to the windows.
pub const MAX_BYTES: usize = 256 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: u64,
    pub text: String,
    /// Milliseconds since the Unix epoch.
    pub copied_at: u64,
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct History {
    entries: Vec<Entry>,
    #[serde(skip)]
    next_id: u64,
}

impl History {
    /// Reads a saved history, dropping anything a newer limit no longer allows.
    pub fn from_json(json: &str) -> Self {
        let mut history: History = serde_json::from_str(json).unwrap_or_default();
        history.entries.retain(|e| keepable(&e.text));
        history.entries.truncate(LIMIT);
        history.next_id = history.entries.iter().map(|e| e.id).max().unwrap_or(0);
        history
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{\"entries\":[]}".into())
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Puts `text` at the top. Returns false when nothing changed (blank, too big, already on top).
    pub fn add(&mut self, text: String, now: u64) -> bool {
        if !keepable(&text) || self.entries.first().is_some_and(|e| e.text == text) {
            return false;
        }
        self.entries.retain(|e| e.text != text);
        self.next_id += 1;
        self.entries.insert(0, Entry { id: self.next_id, text, copied_at: now });
        self.entries.truncate(LIMIT);
        true
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() != before
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

fn keepable(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= MAX_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(h: &History) -> Vec<&str> {
        h.entries().iter().map(|e| e.text.as_str()).collect()
    }

    #[test]
    fn newest_first_and_a_repeat_moves_to_the_top() {
        let mut h = History::default();
        assert!(h.add("a".into(), 1));
        assert!(h.add("b".into(), 2));
        assert!(h.add("a".into(), 3));
        assert_eq!(texts(&h), ["a", "b"]);
        assert_eq!(h.entries()[0].copied_at, 3);
        assert!(!h.add("a".into(), 4), "already on top");
    }

    #[test]
    fn keeps_only_the_latest_thirty() {
        let mut h = History::default();
        for i in 0..40 {
            h.add(format!("item {i}"), i);
        }
        assert_eq!(h.entries().len(), LIMIT);
        assert_eq!(h.entries()[0].text, "item 39");
        assert_eq!(h.entries()[LIMIT - 1].text, "item 10");
    }

    #[test]
    fn skips_blank_and_huge_copies() {
        let mut h = History::default();
        assert!(!h.add("  \n\t".into(), 1));
        assert!(!h.add("x".repeat(MAX_BYTES + 1), 1));
        assert!(h.entries().is_empty());
    }

    #[test]
    fn ids_stay_unique_after_a_reload() {
        let mut h = History::default();
        h.add("a".into(), 1);
        h.add("b".into(), 2);
        let mut loaded = History::from_json(&h.to_json());
        assert_eq!(texts(&loaded), ["b", "a"]);
        loaded.add("c".into(), 3);
        let ids: Vec<u64> = loaded.entries().iter().map(|e| e.id).collect();
        assert_eq!(ids, [3, 2, 1]);
    }

    #[test]
    fn removes_and_clears() {
        let mut h = History::default();
        h.add("a".into(), 1);
        h.add("b".into(), 2);
        let id = h.entries()[1].id;
        assert!(h.remove(id));
        assert!(!h.remove(id));
        assert_eq!(texts(&h), ["b"]);
        h.clear();
        assert!(h.entries().is_empty());
    }

    #[test]
    fn a_damaged_file_starts_empty() {
        assert!(History::from_json("not json").entries().is_empty());
    }
}
