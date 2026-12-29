use crate::transaction::{Bias, Transaction};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn caret(position: usize) -> Self {
        Self::new(position, position)
    }

    pub fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }

    pub fn start(&self) -> usize {
        self.anchor.min(self.head)
    }

    pub fn end(&self) -> usize {
        self.anchor.max(self.head)
    }

    pub fn range(&self) -> Range<usize> {
        self.start()..self.end()
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn len(&self) -> usize {
        self.end() - self.start()
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Selections {
    ranges: Vec<Selection>,
    primary: usize,
}

impl Default for Selections {
    fn default() -> Self {
        Self::single(Selection::default())
    }
}

impl Selections {
    pub fn single(selection: Selection) -> Self {
        Self {
            ranges: vec![selection],
            primary: 0,
        }
    }

    pub fn caret(position: usize) -> Self {
        Self::single(Selection::caret(position))
    }

    pub fn from_ranges(ranges: Vec<Selection>, primary: usize) -> Self {
        if ranges.is_empty() {
            return Self::default();
        }
        let mut result = Self {
            primary: primary.min(ranges.len() - 1),
            ranges,
        };
        result.normalize();
        result
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Selection> {
        self.ranges.iter()
    }

    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.iter().all(Selection::is_empty)
    }

    pub fn is_multiple(&self) -> bool {
        self.ranges.len() > 1
    }

    pub fn primary(&self) -> Selection {
        self.ranges[self.primary]
    }

    pub fn primary_index(&self) -> usize {
        self.primary
    }

    pub fn push(&mut self, selection: Selection) {
        self.ranges.push(selection);
        self.primary = self.ranges.len() - 1;
        self.normalize();
    }

    pub fn remove_primary(&mut self) {
        if self.is_multiple() {
            self.ranges.remove(self.primary);
            self.primary = self.primary.saturating_sub(1);
        }
    }

    pub fn transform(&self, f: impl FnMut(&Selection) -> Selection) -> Self {
        Self::from_ranges(self.ranges.iter().map(f).collect(), self.primary)
    }

    pub fn mapped(&self, tx: &Transaction, bias: Bias) -> Self {
        self.transform(|s| Selection::new(tx.map(s.anchor, bias), tx.map(s.head, bias)))
    }

    pub fn clamped(&self, len: usize) -> Self {
        self.transform(|s| Selection::new(s.anchor.min(len), s.head.min(len)))
    }

    fn normalize(&mut self) {
        if self.ranges.len() < 2 {
            return;
        }
        let primary = self.ranges[self.primary];
        self.ranges.sort_by_key(|s| (s.start(), s.end()));
        let mut merged: Vec<Selection> = Vec::with_capacity(self.ranges.len());
        for next in self.ranges.drain(..) {
            match merged.last_mut() {
                Some(last)
                    if next.start() < last.end()
                        || (next.start() == last.end() && (next.is_empty() || last.is_empty())) =>
                {
                    let (start, end) = (last.start(), last.end().max(next.end()));
                    let forward = if last.is_empty() {
                        next.head >= next.anchor
                    } else {
                        last.head >= last.anchor
                    };
                    *last = if forward {
                        Selection::new(start, end)
                    } else {
                        Selection::new(end, start)
                    };
                }
                _ => merged.push(next),
            }
        }
        self.primary = merged
            .iter()
            .position(|s| s.start() <= primary.start() && s.end() >= primary.end())
            .unwrap_or(0);
        self.ranges = merged;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_overlaps_and_tracks_primary() {
        let s = Selections::from_ranges(
            vec![
                Selection::new(5, 9),
                Selection::new(0, 2),
                Selection::new(8, 12),
            ],
            2,
        );
        assert_eq!(s.len(), 2);
        assert_eq!(s.primary(), Selection::new(5, 12));
    }

    #[test]
    fn adjacent_non_empty_ranges_stay_apart() {
        let s = Selections::from_ranges(vec![Selection::new(0, 2), Selection::new(2, 4)], 0);
        assert_eq!(s.len(), 2);
    }
}
