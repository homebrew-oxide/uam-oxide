// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

/// The places in a function where a value is live, as sorted ranges that do not touch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Interval {
    ranges: Vec<(i32, i32)>,
}

impl Interval {
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    pub fn clear(&mut self) {
        self.ranges.clear();
    }

    /// Begin and end of each range.
    pub fn ranges(&self) -> &[(i32, i32)] {
        &self.ranges
    }

    /// The first position, -1 if there is none.
    pub fn begin(&self) -> i32 {
        self.ranges.first().map_or(-1, |range| range.0)
    }

    /// The position behind the last range, -1 if there is none.
    pub fn end(&self) -> i32 {
        self.ranges.last().map_or(-1, |range| range.1)
    }

    pub fn extent(&self) -> i32 {
        self.end() - self.begin()
    }

    /// Adds a range and joins the ranges that it touches.
    pub fn extend(&mut self, begin: i32, end: i32) {
        let first = self.ranges.partition_point(|range| range.1 < begin);
        let mut merged = (begin, end);
        let mut last = first;
        while let Some(&(b, e)) = self.ranges.get(last)
            && b <= merged.1
        {
            merged = (merged.0.min(b), merged.1.max(e));
            last += 1;
        }
        self.ranges.splice(first..last, [merged]);
    }

    pub fn insert(&mut self, that: &Self) {
        for &(begin, end) in &that.ranges {
            self.extend(begin, end);
        }
    }

    /// Takes all ranges of the other interval.
    pub fn unify(&mut self, that: &mut Self) {
        self.insert(that);
        that.clear();
    }

    pub fn contains(&self, pos: i32) -> bool {
        self.ranges
            .iter()
            .take_while(|range| range.0 <= pos)
            .any(|range| range.1 > pos)
    }

    pub fn overlaps(&self, that: &Self) -> bool {
        let (mut a, mut b) = (self.ranges.iter().peekable(), that.ranges.iter().peekable());
        while let (Some(&&(a_begin, a_end)), Some(&&(b_begin, b_end))) = (a.peek(), b.peek()) {
            if b_begin < a_end && b_end > a_begin {
                return true;
            }
            if a_end <= b_begin {
                a.next();
            } else {
                b.next();
            }
        }
        false
    }
}

/// A set of small numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BitSet {
    pub marker: bool,
    words: Vec<u32>,
    size: u32,
}

impl BitSet {
    pub fn new(size: u32) -> Self {
        Self {
            marker: false,
            words: vec![0; size.div_ceil(32) as usize],
            size,
        }
    }

    pub fn size(&self) -> u32 {
        self.size
    }

    /// Changes the size. Without `zero` the old members stay if there was room for the new size.
    pub fn allocate(&mut self, size: u32, zero: bool) {
        if self.size < size {
            self.words.clear();
        }
        self.size = size;
        let words = size.div_ceil(32) as usize;
        if self.words.len() < words {
            self.words.resize(words, 0);
        }
        if zero {
            self.words[..words].fill(0);
        } else if size % 32 != 0 {
            self.words[words - 1] &= (1 << (size % 32)) - 1;
        }
    }

    /// Changes the size and keeps the members. The size stays as it is if the number of words does.
    pub fn resize(&mut self, size: u32) {
        if self.words.is_empty() || size == 0 {
            return self.allocate(size, true);
        }
        let words = size.div_ceil(32);
        if words == self.size.div_ceil(32) {
            return;
        }
        self.words.truncate(self.size.div_ceil(32) as usize);
        self.words.resize(words as usize, 0);
        if size < self.size && size % 32 != 0 {
            self.words[words as usize - 1] &= (1 << (size % 32)) - 1;
        }
        self.size = size;
    }

    fn words(&self) -> &[u32] {
        &self.words[..self.size.div_ceil(32) as usize]
    }

    fn words_mut(&mut self) -> &mut [u32] {
        &mut self.words[..self.size.div_ceil(32) as usize]
    }

    pub fn set(&mut self, i: u32) {
        self.words[(i / 32) as usize] |= 1 << (i % 32);
    }

    pub fn clear(&mut self, i: u32) {
        self.words[(i / 32) as usize] &= !(1 << (i % 32));
    }

    pub fn test(&self, i: u32) -> bool {
        self.words[(i / 32) as usize] & 1 << (i % 32) != 0
    }

    /// The range has to be in one word.
    pub fn set_range(&mut self, i: u32, count: u32) {
        self.words[(i / 32) as usize] |= range_mask(i, count);
    }

    #[doc(alias = "clrRange")]
    pub fn clear_range(&mut self, i: u32, count: u32) {
        self.words[(i / 32) as usize] &= !range_mask(i, count);
    }

    /// Whether any number of the range is in the set.
    pub fn test_range(&self, i: u32, count: u32) -> bool {
        self.words[(i / 32) as usize] & range_mask(i, count) != 0
    }

    pub fn set_mask(&mut self, i: u32, mask: u32) {
        self.words[(i / 32) as usize] |= mask;
    }

    /// Sets all words. The last word becomes 0 if the size is a multiple of 32.
    pub fn fill(&mut self, value: u32) {
        let size = self.size;
        let words = self.words_mut();
        words.fill(value);
        if value != 0
            && let Some(last) = words.last_mut()
        {
            *last &= (1 << (size % 32)) - 1;
        }
    }

    /// Takes the members of a set with the same size, but not its marker.
    #[doc(alias = "operator=")]
    pub fn copy_from(&mut self, that: &Self) {
        let words = that.words();
        self.words[..words.len()].copy_from_slice(words);
    }

    /// Becomes the union of two sets.
    pub fn set_or(&mut self, a: &Self, b: &Self) {
        for ((word, a), b) in self.words_mut().iter_mut().zip(&a.words).zip(&b.words) {
            *word = a | b;
        }
    }

    #[doc(alias = "operator|=")]
    pub fn union_with(&mut self, that: &Self) {
        for (word, other) in self.words.iter_mut().zip(that.words()) {
            *word |= other;
        }
    }

    pub fn and_not(&mut self, that: &Self) {
        for (word, other) in self.words.iter_mut().zip(that.words()) {
            *word &= !other;
        }
    }

    pub fn periodic_mask32(&mut self, set: u32, clear: u32) {
        for word in self.words_mut() {
            *word = (*word | set) & !clear;
        }
    }

    #[doc(alias = "popCount")]
    pub fn count(&self) -> u32 {
        self.words().iter().map(|word| word.count_ones()).sum()
    }

    /// Finds `count` numbers below `max` that are not in the set. They start at a multiple of the
    /// next power of two.
    pub fn find_free_range(&self, count: u32, max: u32) -> Option<u32> {
        let step = match count {
            0..=2 => count.max(1),
            3 | 4 => 4,
            5..=8 => 8,
            9..=16 => 16,
            _ => 32,
        };
        let mask = range_mask(0, if count > 4 { count } else { step });
        for (i, &word) in self
            .words
            .iter()
            .take(max.div_ceil(32) as usize)
            .enumerate()
        {
            let free = (0..32)
                .step_by(step as usize)
                .find(|&pos| word & mask << pos == 0);
            if let Some(pos) = free {
                let pos = pos + i as u32 * 32;
                return (pos + if count > 4 { step } else { count } <= max).then_some(pos);
            }
        }
        None
    }
}

fn range_mask(i: u32, count: u32) -> u32 {
    let ones = if count >= 32 {
        u32::MAX
    } else {
        (1 << count) - 1
    };
    ones << (i % 32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals() {
        let mut a = Interval::default();
        a.extend(4, 8);
        a.extend(12, 14);
        a.extend(1, 2);
        assert_eq!(a.ranges(), [(1, 2), (4, 8), (12, 14)]);
        assert_eq!((a.begin(), a.end(), a.extent()), (1, 14, 13));
        assert!(a.contains(7) && !a.contains(8));
        let mut b = Interval::default();
        b.extend(2, 4);
        assert!(!a.overlaps(&b) && !b.overlaps(&a));
        b.extend(13, 13);
        assert!(a.overlaps(&b));
        a.unify(&mut b);
        assert_eq!(a.ranges(), [(1, 8), (12, 14)]);
        assert!(b.is_empty());
        a.extend(0, 20);
        assert_eq!(a.ranges(), [(0, 20)]);
    }

    #[test]
    fn free_ranges() {
        let mut set = BitSet::new(70);
        assert_eq!(set.find_free_range(1, 70), Some(0));
        set.set(0);
        assert_eq!(set.find_free_range(1, 70), Some(1));
        assert_eq!(set.find_free_range(2, 70), Some(2));
        assert_eq!(set.find_free_range(3, 70), Some(4));
        assert_eq!(set.find_free_range(6, 70), Some(8));
        set.set_range(0, 32);
        set.set_range(32, 32);
        assert_eq!(set.find_free_range(4, 70), Some(64));
        assert_eq!(set.find_free_range(8, 70), None);
        assert_eq!(set.count(), 64);
        set.fill(u32::MAX);
        assert_eq!(set.count(), 70);
        set.allocate(64, false);
        assert_eq!(set.count(), 64);
        set.allocate(100, false);
        assert_eq!(set.count(), 0);
    }
}
