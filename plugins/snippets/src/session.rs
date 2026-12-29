use crate::template::Stop;
use std::ops::Range;

pub struct Session {
    pub text: String,
    pub stops: Vec<Stop>,
    pub current: u32,
}

impl Session {
    pub fn new(text: String, stops: Vec<Stop>) -> Self {
        let mut session = Self {
            text,
            stops,
            current: 0,
        };
        session.current = session.order().first().copied().unwrap_or(0);
        session
    }

    fn order(&self) -> Vec<u32> {
        let mut numbers: Vec<u32> = self.stops.iter().map(|stop| stop.number).collect();
        numbers.sort_by_key(|number| number.wrapping_sub(1));
        numbers.dedup();
        numbers
    }

    pub fn step(&mut self, forward: bool) -> bool {
        let key = |number: u32| number.wrapping_sub(1);
        let here = key(self.current);
        let order = self.order();
        let next = if forward {
            order.into_iter().find(|number| key(*number) > here)
        } else {
            order.into_iter().rev().find(|number| key(*number) < here)
        };
        self.current = next.unwrap_or(self.current);
        next.is_some()
    }

    pub fn ranges(&self) -> Vec<Range<usize>> {
        let current = self.stops.iter().filter(|stop| stop.number == self.current);
        current.map(|stop| stop.range.clone()).collect()
    }

    pub fn update(&mut self, text: &str) {
        if text != self.text {
            if !self.update_current(text) {
                self.update_any(text);
            }
            self.text = text.to_owned();
        }
    }

    fn update_current(&mut self, text: &str) -> bool {
        let mut ranges = self.ranges();
        ranges.sort_by_key(|range| range.start);
        if ranges.is_empty() || ranges.windows(2).any(|pair| pair[1].start < pair[0].end) {
            return false;
        }
        let (count, total) = (ranges.len() as isize, text.len() as isize - self.text.len() as isize);
        let change = total / count;
        if total % count != 0 || ranges.iter().any(|range| (range.len() as isize) + change < 0) {
            return false;
        }
        let mut from = 0;
        let mut shift = 0;
        for range in ranges.iter().map(Some).chain([None]) {
            let end = range.map_or(self.text.len(), |range| range.start);
            let old = self.text.get(from..end);
            let new = text.get(from.saturating_add_signed(shift)..end.saturating_add_signed(shift));
            if old.is_none() || old != new {
                return false;
            }
            from = range.map_or(end, |range| range.end);
            shift += change;
        }
        let current = self.current;
        let mut own = Vec::new();
        for (index, stop) in self.stops.iter().enumerate() {
            if stop.number == current {
                own.push((index, stop.range.clone()));
            }
        }
        let moved = |at: usize, count: usize| at.saturating_add_signed(change * count as isize);
        let mut index = 0;
        self.stops.retain_mut(|stop| {
            let place = stop.range.clone();
            let is_own = stop.number == current;
            let earlier = |other: usize| other < index;
            let before = own.iter().filter(|(other, range)| {
                range.end <= place.start && (range.start < place.start || (earlier(*other) && place.is_empty()))
            });
            let before = before.count();
            let within = own.iter().filter(|(other, range)| {
                let nested = !place.is_empty() && earlier(*other);
                place.start <= range.start && range.end <= place.end && (*other == index || nested)
            });
            let within = within.count();
            let inside = own.iter().any(|(_, range)| {
                range.start <= place.start
                    && place.end <= range.end
                    && place.start < range.end
                    && place.end > range.start
            });
            stop.range = moved(place.start, before)..moved(place.end, before + within);
            index += 1;
            is_own || !inside
        });
        true
    }

    fn update_any(&mut self, text: &str) {
        let old = &self.text;
        let same = |pair: &(char, char)| pair.0 == pair.1;
        let bytes = |pair: (char, char)| pair.0.len_utf8();
        let start: usize = old.chars().zip(text.chars()).take_while(same).map(bytes).sum();
        let tail = old[start..].chars().rev().zip(text[start..].chars().rev());
        let tail: usize = tail.take_while(same).map(bytes).sum();
        let end = old.len() - tail;
        let delta = text.len() as isize - old.len() as isize;
        self.stops.retain_mut(|stop| {
            let range = &mut stop.range;
            if range.end <= start {
                return true;
            }
            if range.start >= end {
                *range = range.start.saturating_add_signed(delta)..range.end.saturating_add_signed(delta);
                return true;
            }
            let contains = range.start <= start && range.end >= end;
            range.end = range.end.saturating_add_signed(delta);
            contains
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(text: &str, stops: &[(u32, Range<usize>)]) -> Session {
        let stops = stops.iter().map(|(number, range)| Stop {
            number: *number,
            range: range.clone(),
        });
        Session::new(text.into(), stops.collect())
    }

    fn places(session: &Session) -> Vec<(usize, usize)> {
        session.ranges().iter().map(|range| (range.start, range.end)).collect()
    }

    #[test]
    fn typing_in_mirrors_moves_the_rest() {
        let mut s = session("for i < i; x", &[(1, 4..5), (1, 8..9), (2, 11..12), (0, 12..12)]);
        assert_eq!(places(&s), [(4, 5), (8, 9)]);
        s.update("for item < item; x");
        assert_eq!(places(&s), [(4, 8), (11, 15)]);
        assert!(s.step(true));
        assert_eq!(places(&s), [(17, 18)]);
        s.update("for item < item; long");
        assert!(s.step(true));
        assert_eq!(places(&s), [(21, 21)]);
        assert!(!s.step(true));
        assert!(s.step(false));
        assert_eq!(places(&s), [(17, 21)]);
    }

    #[test]
    fn edits_outside_the_current_stop() {
        let mut s = session("ab cd ef", &[(1, 0..2), (2, 6..8), (0, 8..8)]);
        s.update("ab ccccd ef");
        s.step(true);
        assert_eq!(places(&s), [(9, 11)]);
        s.update("");
        s.step(true);
    }

    #[test]
    fn empty_stops_grow() {
        let mut s = session("f() {}", &[(1, 2..2), (0, 5..5)]);
        s.update("f(é) {}");
        assert_eq!(places(&s), [(2, 4)]);
        s.step(true);
        assert_eq!(places(&s), [(7, 7)]);
    }

    #[test]
    fn neighbours_stay_in_order() {
        let mut s = session("", &[(1, 0..0), (2, 0..0), (0, 0..0)]);
        s.update("ab");
        s.step(true);
        s.update("abc");
        assert_eq!(places(&s), [(2, 3)]);
        s.step(true);
        assert_eq!(places(&s), [(3, 3)]);
    }
}
