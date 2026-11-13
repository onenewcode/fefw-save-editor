//! High-speed fuzzy search engine for Command Palette (Cmd+K), Flags, and Items.
//!
//! Powered by modern `nucleo-matcher` (used by Helix editor).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use serde::{Deserialize, Serialize};

/// Type of entity returned in search results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchResultType {
    Unit,
    Item,
    Flag,
    Command,
}

/// A single ranked search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub result_type: SearchResultType,
    pub title: String,
    pub subtitle: String,
    pub id: u32,
    pub score: u32,
}

/// In-memory fuzzy search index.
pub struct SearchEngine {
    items: Vec<(SearchResultType, String, String, u32)>,
}

impl std::fmt::Debug for SearchEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchEngine")
            .field("items", &self.items.len())
            .finish()
    }
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchEngine {
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    /// Register a searchable item into the index.
    pub fn add_item(&mut self, res_type: SearchResultType, title: &str, subtitle: &str, id: u32) {
        self.items
            .push((res_type, title.to_string(), subtitle.to_string(), id));
    }

    /// Perform a fuzzy query against all registered entries, returning top `limit` results sorted by score.
    pub fn query(&self, query_str: &str, limit: usize) -> Vec<SearchResult> {
        if limit == 0 {
            return Vec::new();
        }

        if query_str.trim().is_empty() {
            return self
                .items
                .iter()
                .take(limit)
                .map(|(t, title, sub, id)| SearchResult {
                    result_type: *t,
                    title: title.clone(),
                    subtitle: sub.clone(),
                    id: *id,
                    score: 0,
                })
                .collect();
        }

        let mut matcher = Matcher::new(Config::DEFAULT);
        let pattern = Pattern::parse(query_str, CaseMatching::Ignore, Normalization::Smart);
        let mut buf = Vec::new();
        let capacity = limit.min(self.items.len());
        let mut best: BinaryHeap<Reverse<(u32, Reverse<usize>)>> =
            BinaryHeap::with_capacity(capacity);

        for (index, (_, title, sub, _)) in self.items.iter().enumerate() {
            let score_title = pattern
                .score(Utf32Str::new(title, &mut buf), &mut matcher)
                .unwrap_or(0);
            let score_sub = pattern
                .score(Utf32Str::new(sub, &mut buf), &mut matcher)
                .unwrap_or(0);
            let best_score = score_title.max(score_sub);

            if best_score > 0 {
                best.push(Reverse((best_score, Reverse(index))));
                if best.len() > limit {
                    best.pop();
                }
            }
        }

        let mut selected: Vec<(u32, usize)> = best
            .into_iter()
            .map(|Reverse((score, Reverse(index)))| (score, index))
            .collect();
        selected.sort_unstable_by_key(|&(score, index)| (Reverse(score), index));

        selected
            .into_iter()
            .map(|(score, index)| {
                let (res_type, title, subtitle, id) = &self.items[index];
                SearchResult {
                    result_type: *res_type,
                    title: title.clone(),
                    subtitle: subtitle.clone(),
                    id: *id,
                    score,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_search_engine_fuzzy_matching() {
        let mut engine = SearchEngine::new();
        engine.add_item(SearchResultType::Unit, "Alear", "Divine Dragon", 1);
        engine.add_item(SearchResultType::Unit, "Alfred", "Noble Prince", 2);
        engine.add_item(SearchResultType::Item, "Liberation", "Sword", 101);
        engine.add_item(
            SearchResultType::Flag,
            "FLAG_CHAPTER_01_CLEAR",
            "System Flag",
            5001,
        );

        let results = engine.query("Ale", 10);
        assert!(!results.is_empty());
        assert_eq!(results[0].title, "Alear");

        let sword_res = engine.query("Sword", 10);
        assert!(!sword_res.is_empty());
        assert_eq!(sword_res[0].title, "Liberation");

        let empty_res = engine.query("", 2);
        assert_eq!(empty_res.len(), 2);
        assert!(engine.query("Ale", 0).is_empty());
        assert_eq!(engine.query("a", 1).len(), 1);
    }
}
