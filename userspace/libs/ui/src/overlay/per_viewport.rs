use std::mem;

use egui::{ViewportId, ViewportIdMap};

pub(crate) struct PerViewport<T> {
    entries: ViewportIdMap<Entry<T>>,
}

#[derive(Default)]
struct Entry<T> {
    value: T,
    is_used_since_window_pass: bool,
}

impl<T> Default for PerViewport<T> {
    fn default() -> Self {
        Self {
            entries: ViewportIdMap::default(),
        }
    }
}

impl<T: Default> PerViewport<T> {
    pub fn begin_pass(&mut self, viewport: ViewportId) -> &mut T {
        // egui does not tell a plugin that a popup closed. The pass of an open popup is
        // inside the pass of the window, so a value that no pass used since the last
        // start of a window pass belongs to a closed popup.
        if viewport == ViewportId::ROOT {
            self.entries
                .retain(|_, entry| mem::take(&mut entry.is_used_since_window_pass));
        }
        self.get_or_default(viewport)
    }

    pub fn get_or_default(&mut self, viewport: ViewportId) -> &mut T {
        let entry = self.entries.entry(viewport).or_default();
        entry.is_used_since_window_pass = true;
        &mut entry.value
    }

    // This function does not mark the value as used, so it does not keep the value of a
    // closed popup.
    pub fn peek(&self, viewport: ViewportId) -> Option<&T> {
        self.entries.get(&viewport).map(|entry| &entry.value)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.entries.values_mut().map(|entry| &mut entry.value)
    }
}

#[cfg(test)]
mod tests {
    use egui::Id;

    use super::*;

    #[test]
    fn given_popup_that_closed_when_window_has_two_passes_then_its_value_is_gone() {
        let mut values = PerViewport::<u32>::default();
        let popup = ViewportId(Id::unique("popup"));
        for viewport in [ViewportId::ROOT, popup] {
            *values.begin_pass(viewport) += 1;
        }

        assert_eq!(*values.begin_pass(ViewportId::ROOT), 1);
        assert_eq!(*values.begin_pass(popup), 1);
        values.begin_pass(ViewportId::ROOT);
        values.begin_pass(ViewportId::ROOT);

        assert_eq!(*values.begin_pass(popup), 0);
    }
}
