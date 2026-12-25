//! Filtered indices are transient: never reorder the saved list or its page.
use crate::Entry;

#[derive(Default)]
pub struct Search {
    pub text: String,
    applied: String,
    matches: Vec<usize>,
    cursor: usize,
}
impl Search {
    pub fn active(&self) -> bool {
        !self.applied.is_empty()
    }
    pub fn clear(&mut self) {
        self.text.clear();
        self.applied.clear();
        self.matches.clear();
        self.cursor = 0;
    }
    pub fn refresh(&mut self, entries: &[Entry]) {
        let query = self.text.trim();
        if query == self.applied {
            return;
        }
        self.applied.clear();
        self.applied.push_str(query);
        self.cursor = 0;
        self.matches.clear();
        if query.is_empty() {
            return;
        }
        let needle = query.to_lowercase();
        self.matches.extend(
            entries
                .iter()
                .enumerate()
                .filter_map(|(i, e)| e.folded.contains(&needle).then_some(i)),
        );
    }
    pub fn selected(&self) -> Option<usize> {
        self.matches.get(self.cursor).copied()
    }
    pub fn step(&mut self, delta: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.matches.len().saturating_sub(1));
    }
    pub fn count(&self, total: usize) -> usize {
        if self.active() {
            self.matches.len()
        } else {
            total
        }
    }
    pub fn page(&self, normal: usize, capacity: usize) -> usize {
        if self.active() {
            self.cursor / capacity
        } else {
            normal
        }
    }
    pub fn set_page(&mut self, normal: &mut usize, page: usize, capacity: usize) {
        if self.active() {
            self.cursor = (page * capacity).min(self.matches.len().saturating_sub(1));
        } else {
            *normal = page;
        }
    }
    pub fn visible<'a>(&self, normal: usize, total: usize, buf: &'a mut [usize]) -> &'a [usize] {
        let offset = self.page(normal, buf.len()) * buf.len();
        let len = self.count(total).saturating_sub(offset).min(buf.len());
        for (i, index) in buf[..len].iter_mut().enumerate() {
            *index = if self.active() {
                self.matches[offset + i]
            } else {
                offset + i
            };
        }
        &buf[..len]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const PER_PAGE: usize = 6;
    fn entries(names: &[&str]) -> Vec<Entry> {
        names
            .iter()
            .map(|name| Entry::new(format!("{name}.exe").into(), &[]))
            .collect()
    }
    #[test]
    fn complete_name_and_original_indices() {
        let data = entries(&[
            "工具",
            "很长很长的应用程序名字未截断的中文Editor",
            "另一个EDITOR",
        ]);
        let mut s = Search {
            text: " 中文eDiToR  ".into(),
            ..Default::default()
        };
        s.refresh(&data);
        assert_eq!(s.selected(), Some(1));
        s.text = "editor".into();
        s.refresh(&data);
        assert_eq!(s.matches, [1, 2]);
        s.step(1);
        s.refresh(&data);
        assert_eq!(s.selected(), Some(2));
        s.text = "工具".into();
        s.refresh(&data);
        assert_eq!(s.selected(), Some(0));
    }
    #[test]
    fn empty_input_and_no_matches_never_launch() {
        let data = entries(&["calc"]);
        let mut buf = [0; PER_PAGE];
        for text in ["", "  ", "missing"] {
            let mut s = Search {
                text: text.into(),
                ..Default::default()
            };
            s.refresh(&data);
            s.step(1);
            s.step(-1);
            assert_eq!(s.selected(), None);
            assert_eq!(
                s.visible(0, data.len(), &mut buf).len(),
                usize::from(!s.active())
            );
        }
    }
    #[test]
    fn paging_does_not_change_original_page() {
        let data = entries(&["one", "x1", "x2", "two", "x3", "x4", "x5", "x6", "x7"]);
        let mut normal = 1;
        let mut buf = [0; PER_PAGE];
        let mut s = Search {
            text: "X".into(),
            ..Default::default()
        };
        s.refresh(&data);
        assert_eq!(s.visible(normal, data.len(), &mut buf), [1, 2, 4, 5, 6, 7]);
        s.step(-1);
        assert_eq!(s.selected(), Some(1));
        for _ in 0..9 {
            s.step(1);
        }
        assert_eq!(s.visible(normal, data.len(), &mut buf), [8]);
        s.set_page(&mut normal, 0, PER_PAGE);
        assert_eq!(s.selected(), Some(1));
        s.clear();
        assert_eq!(normal, 1);
        assert_eq!(s.visible(normal, data.len(), &mut buf), [6, 7, 8]);
    }
}
