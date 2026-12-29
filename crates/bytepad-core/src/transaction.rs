use ropey::Rope;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bias {
    Before,
    After,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    start: usize,
    removed: Box<str>,
    removed_len: usize,
    inserted: Box<str>,
    inserted_len: usize,
    start_byte: usize,
    start_line: usize,
}

impl Change {
    pub fn start_byte(&self) -> usize {
        self.start_byte
    }

    pub fn start_line(&self) -> usize {
        self.start_line
    }

    pub fn start(&self) -> usize {
        self.start
    }

    pub fn end(&self) -> usize {
        self.start + self.removed_len
    }

    pub fn removed(&self) -> &str {
        &self.removed
    }

    pub fn inserted(&self) -> &str {
        &self.inserted
    }

    pub fn inserted_len(&self) -> usize {
        self.inserted_len
    }

    fn delta(&self) -> isize {
        self.inserted_len as isize - self.removed_len as isize
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Transaction {
    changes: Vec<Change>,
}

impl Transaction {
    pub fn replace_all<I, S>(rope: &Rope, edits: I) -> Self
    where
        I: IntoIterator<Item = (usize, usize, S)>,
        S: AsRef<str>,
    {
        let len = rope.len_chars();
        let mut edits: Vec<_> = edits
            .into_iter()
            .map(|(start, end, text)| (start.min(len), end.clamp(start.min(len), len), text))
            .collect();
        edits.sort_by_key(|(start, end, _)| (*start, *end));
        let mut changes: Vec<Change> = Vec::with_capacity(edits.len());
        for (start, end, text) in edits {
            let start = start.max(changes.last().map_or(0, Change::end));
            let end = end.max(start);
            let inserted = text.as_ref();
            if start == end && inserted.is_empty() {
                continue;
            }
            let removed = rope.slice(start..end).to_string();
            if removed == inserted {
                continue;
            }
            changes.push(Change {
                start,
                removed: removed.into(),
                removed_len: end - start,
                inserted: inserted.into(),
                inserted_len: inserted.chars().count(),
                start_byte: rope.char_to_byte(start),
                start_line: rope.char_to_line(start),
            });
        }
        Self { changes }
    }

    pub fn replace(rope: &Rope, start: usize, end: usize, text: &str) -> Self {
        Self::replace_all(rope, [(start, end, text)])
    }

    pub fn replace_minimal(rope: &Rope, start: usize, end: usize, text: &str) -> Self {
        let old = rope.slice(start..end);
        let prefix = old
            .chars()
            .zip(text.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let new_len = text.chars().count();
        let room = (end - start).min(new_len) - prefix;
        let mut old_tail = old.chars_at(old.len_chars());
        let suffix = text
            .chars()
            .rev()
            .take(room)
            .take_while(|c| old_tail.prev() == Some(*c))
            .count();
        let middle: String = text
            .chars()
            .skip(prefix)
            .take(new_len - prefix - suffix)
            .collect();
        Self::replace(rope, start + prefix, end - suffix, &middle)
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    pub fn apply(&self, rope: &mut Rope) {
        for change in self.changes.iter().rev() {
            if change.removed_len > 0 {
                rope.remove(change.start..change.end());
            }
            if change.inserted_len > 0 {
                rope.insert(change.start, &change.inserted);
            }
        }
    }

    pub fn invert(&self) -> Self {
        let mut delta = 0isize;
        let mut bytes = 0isize;
        let mut lines = 0isize;
        let changes = self
            .changes
            .iter()
            .map(|change| {
                let start = change.start.saturating_add_signed(delta);
                let start_byte = change.start_byte.saturating_add_signed(bytes);
                let start_line = change.start_line.saturating_add_signed(lines);
                delta += change.delta();
                bytes += change.inserted.len() as isize - change.removed.len() as isize;
                lines +=
                    line_breaks(&change.inserted) as isize - line_breaks(&change.removed) as isize;
                Change {
                    start_byte,
                    start_line,
                    start,
                    removed: change.inserted.clone(),
                    removed_len: change.inserted_len,
                    inserted: change.removed.clone(),
                    inserted_len: change.removed_len,
                }
            })
            .collect();
        Self { changes }
    }

    pub fn map(&self, position: usize, bias: Bias) -> usize {
        let index = self.changes.partition_point(|c| c.end() < position);
        let delta: isize = self.changes[..index].iter().map(Change::delta).sum();
        self.map_from(index, delta, position, bias)
    }

    fn map_from(&self, mut index: usize, mut delta: isize, position: usize, bias: Bias) -> usize {
        while let Some(change) = self.changes.get(index) {
            if position < change.start || (position == change.start && bias == Bias::Before) {
                break;
            }
            if position >= change.end() {
                delta += change.delta();
                index += 1;
                continue;
            }
            let offset = (position - change.start).min(change.inserted_len);
            return (change.start + offset).saturating_add_signed(delta);
        }
        position.saturating_add_signed(delta)
    }

    pub fn map_sorted(&self, positions: &mut Vec<usize>, bias: Bias) {
        let mut index = 0;
        let mut delta = 0isize;
        for position in positions.iter_mut() {
            while let Some(change) = self.changes.get(index)
                && change.end() < *position
            {
                delta += change.delta();
                index += 1;
            }
            *position = self.map_from(index, delta, *position, bias);
        }
        positions.dedup();
    }

    pub fn touched_ranges(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let mut delta = 0isize;
        self.changes.iter().map(move |change| {
            let start = change.start.saturating_add_signed(delta);
            delta += change.delta();
            (start, start + change.inserted_len)
        })
    }

    pub fn weight(&self) -> usize {
        self.changes
            .iter()
            .map(|c| c.removed.len() + c.inserted.len() + size_of::<Change>())
            .sum()
    }
}

fn line_breaks(text: &str) -> usize {
    let bytes = text.as_bytes();
    let paired = |at: usize| bytes[at] == b'\n' && at > 0 && bytes[at - 1] == b'\r';
    (0..bytes.len())
        .filter(|at| matches!(bytes[*at], b'\n' | b'\r') && !paired(*at))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_and_inverts_multiple_edits() {
        let mut rope = Rope::from_str("one two three");
        let original = rope.clone();
        let tx = Transaction::replace_all(&rope, [(8, 13, "3"), (0, 3, "uno"), (4, 4, "x")]);
        tx.apply(&mut rope);
        assert_eq!(rope.to_string(), "uno xtwo 3");
        tx.invert().apply(&mut rope);
        assert_eq!(rope, original);
    }

    #[test]
    fn maps_positions_around_edits() {
        let rope = Rope::from_str("abcdef");
        let tx = Transaction::replace_all(&rope, [(1, 3, "XYZ"), (4, 4, "!")]);
        assert_eq!(tx.map(0, Bias::After), 0);
        assert_eq!(tx.map(3, Bias::After), 4);
        assert_eq!(tx.map(4, Bias::Before), 5);
        assert_eq!(tx.map(4, Bias::After), 6);
        let mut sorted = vec![0, 3, 4, 6];
        tx.map_sorted(&mut sorted, Bias::After);
        assert_eq!(sorted, [0, 4, 6, 8]);
    }

    #[test]
    fn minimal_replacement_keeps_common_ends() {
        let rope = Rope::from_str("aaaa");
        let tx = Transaction::replace_minimal(&rope, 0, 4, "aa");
        assert_eq!(tx.changes()[0].removed(), "aa");
        let mut out = rope.clone();
        tx.apply(&mut out);
        assert_eq!(out.to_string(), "aa");
        let rope = Rope::from_str("head old tail");
        let tx = Transaction::replace_minimal(&rope, 0, 13, "head new tail");
        assert_eq!(
            (tx.changes()[0].start(), tx.changes()[0].inserted()),
            (5, "new")
        );
    }
}
