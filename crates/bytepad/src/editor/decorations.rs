use super::OpenDocument;
use bytepad_plugin::LineTone;
use std::ops::Range;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Decorations {
    pub lines: Vec<(usize, LineTone)>,
    pub spans: Vec<(Range<usize>, LineTone)>,
    pub colors: Vec<(Range<usize>, [u8; 3])>,
    pub gaps: Vec<(usize, usize)>,
    pub lead: usize,
    pub aligned: bool,
}

impl OpenDocument {
    pub fn decorate(&mut self, owner: &str, decorations: Decorations) {
        self.decoration_version += 1;
        if decorations == Decorations::default() {
            self.decorations.remove(owner);
        } else {
            self.decorations.insert(owner.to_owned(), decorations);
        }
    }

    pub fn undecorate(&mut self, owner: &str) {
        if self.decorations.contains_key(owner) {
            self.decorate(owner, Decorations::default());
        }
    }

    pub fn decorations(&self) -> impl Iterator<Item = &Decorations> {
        self.decorations.values()
    }

    fn alignment(&self) -> Option<&Decorations> {
        self.decorations().find(|d| d.aligned)
    }

    pub fn is_aligned(&self) -> bool {
        self.alignment().is_some()
    }

    pub fn lead(&self) -> usize {
        self.alignment().map_or(0, |d| d.lead)
    }

    pub fn gap_after(&self, line: usize) -> usize {
        let gaps = self.alignment().map(|d| d.gaps.as_slice()).unwrap_or_default();
        gaps.binary_search_by_key(&line, |gap| gap.0)
            .map_or(0, |index| gaps[index].1)
    }
}
