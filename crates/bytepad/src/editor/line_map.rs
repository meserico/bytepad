pub struct LineMap {
    len: usize,
    lead: usize,
    rows: Vec<u32>,
    tree: Vec<u32>,
}

impl LineMap {
    pub fn identity(len: usize) -> Self {
        Self {
            len,
            lead: 0,
            rows: Vec::new(),
            tree: Vec::new(),
        }
    }

    pub fn new(rows: Vec<u32>) -> Self {
        let mut tree = rows.clone();
        for index in 0..tree.len() {
            let parent = index | (index + 1);
            if parent < tree.len() {
                tree[parent] += tree[index];
            }
        }
        Self {
            len: rows.len(),
            lead: 0,
            rows,
            tree,
        }
    }

    pub fn with_lead(mut self, lead: usize) -> Self {
        self.lead = lead;
        self
    }

    pub fn into_rows(self) -> Vec<u32> {
        self.rows
    }

    fn is_identity(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn total(&self) -> usize {
        self.row_of(self.len)
    }

    pub fn rows(&self, line: usize) -> usize {
        if self.is_identity() {
            1
        } else {
            self.rows.get(line).map_or(0, |r| *r as usize)
        }
    }

    pub fn row_of(&self, line: usize) -> usize {
        if self.is_identity() {
            return self.lead + line.min(self.len);
        }
        let mut end = line.min(self.len);
        let mut sum = self.lead;
        while end > 0 {
            sum += self.tree[end - 1] as usize;
            end &= end - 1;
        }
        sum
    }

    pub fn line_at(&self, row: usize) -> (usize, usize) {
        let row = row.saturating_sub(self.lead);
        if self.is_identity() {
            return (row.min(self.len.saturating_sub(1)), 0);
        }
        let mut position = 0;
        let mut remaining = row;
        let mut step = self.len.next_power_of_two();
        while step > 0 {
            let next = position + step;
            if next <= self.len && self.tree[next - 1] as usize <= remaining {
                position = next;
                remaining -= self.tree[next - 1] as usize;
            }
            step /= 2;
        }
        if position >= self.len {
            let last = self.rows.iter().rposition(|r| *r > 0).unwrap_or(0);
            return (last, self.rows(last).saturating_sub(1));
        }
        (position, remaining)
    }

    pub fn set(&mut self, line: usize, rows: usize) -> bool {
        if self.is_identity() || self.rows[line] as usize == rows {
            return false;
        }
        let old = std::mem::replace(&mut self.rows[line], rows as u32);
        let mut index = line;
        while index < self.len {
            self.tree[index] = self.tree[index] + rows as u32 - old;
            index |= index + 1;
        }
        true
    }

    pub fn is_visible(&self, line: usize) -> bool {
        self.rows(line) > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_rows_and_lines() {
        let mut map = LineMap::new(vec![1, 3, 0, 2, 1]);
        assert_eq!(map.total(), 7);
        assert_eq!(map.row_of(3), 4);
        let lines: Vec<_> = (0..8).map(|row| map.line_at(row)).collect();
        assert_eq!(lines, [(0, 0), (1, 0), (1, 1), (1, 2), (3, 0), (3, 1), (4, 0), (4, 0)]);
        map.set(2, 5);
        map.set(1, 1);
        assert_eq!((map.total(), map.line_at(3)), (10, (2, 1)));
    }

    #[test]
    fn identity_is_free() {
        let map = LineMap::identity(10);
        assert_eq!((map.total(), map.row_of(4), map.line_at(20)), (10, 4, (9, 0)));
    }
}
