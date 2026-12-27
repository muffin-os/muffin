use crate::search::{SearchResult, Target};

#[derive(Debug, Default)]
pub struct ResultList {
    results: Vec<SearchResult>,
    current_index: usize,
    max_count: usize,
}

impl ResultList {
    pub const fn len(&self) -> usize {
        self.results.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.results.is_empty()
    }

    pub const fn max_count(&self) -> usize {
        self.max_count
    }

    pub fn iter(&self) -> impl Iterator<Item = &SearchResult> {
        self.results.iter()
    }

    pub fn get(&self, index: usize) -> Option<&SearchResult> {
        self.results.get(index)
    }

    pub fn current(&self) -> Option<&SearchResult> {
        self.get(self.current_index)
    }

    pub fn current_index(&self) -> Option<usize> {
        (!self.is_empty()).then_some(self.current_index)
    }

    pub fn select_next(&mut self) {
        self.select(self.current_index + 1);
    }

    pub const fn select_previous(&mut self) {
        self.current_index = self.current_index.saturating_sub(1);
    }

    pub const fn select(&mut self, index: usize) {
        if index < self.len() {
            self.current_index = index;
        }
    }

    pub fn replace(&mut self, mut found: Vec<SearchResult>, max_count: usize) {
        found.truncate(max_count);
        *self = Self {
            results: found,
            current_index: 0,
            max_count,
        };
    }

    pub fn update_keeping_order_and_current(
        &mut self,
        mut found: Vec<SearchResult>,
        max_count: usize,
    ) {
        found.sort_by_cached_key(|result| {
            position_of(&self.results, &result.target).unwrap_or(self.len())
        });
        found.truncate(max_count);
        let index_of_current = self
            .current()
            .and_then(|current| position_of(&found, &current.target));
        let last_index = found.len().saturating_sub(1);
        *self = Self {
            current_index: index_of_current.unwrap_or(self.current_index.min(last_index)),
            results: found,
            max_count,
        };
    }
}

fn position_of(results: &[SearchResult], target: &Target) -> Option<usize> {
    results.iter().position(|result| result.target == *target)
}
