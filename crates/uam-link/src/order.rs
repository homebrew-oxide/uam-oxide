// SPDX-License-Identifier: MIT
// Copyright (C) 2009,2012 Intel Corporation
// Copyright (C) 1988-2004 Keith Packard and Bart Massey.

//! Orders that decide the output: the one of the hash table of the original, and the one in which
//! its sort leaves equal elements.

use std::cmp::Ordering;

/// Capacity, size and second modulus of each size that a table grows to.
const SIZES: [(usize, u32, u32); 24] = [
    (2, 5, 3),
    (4, 7, 5),
    (8, 13, 11),
    (16, 19, 17),
    (32, 43, 41),
    (64, 73, 71),
    (128, 151, 149),
    (256, 283, 281),
    (512, 571, 569),
    (1024, 1153, 1151),
    (2048, 2269, 2267),
    (4096, 4519, 4517),
    (8192, 9013, 9011),
    (16384, 18043, 18041),
    (32768, 36109, 36107),
    (65536, 72091, 72089),
    (131072, 144409, 144407),
    (262144, 288361, 288359),
    (524288, 576883, 576881),
    (1048576, 1153459, 1153457),
    (2097152, 2307163, 2307161),
    (4194304, 4613893, 4613891),
    (8388608, 9227641, 9227639),
    (16777216, 18455029, 18455027),
];

#[doc(alias = "_mesa_hash_string")]
fn hash(key: &str) -> u32 {
    key.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// The order in which the original walks over a hash table with these keys, all different, that
/// were added one after the other.
#[doc(alias = "hash_table_foreach")]
pub fn table_order(keys: &[&str]) -> Vec<usize> {
    let hashes: Vec<_> = keys.iter().map(|key| hash(key)).collect();
    let mut sizes = SIZES.iter();
    let mut capacity = 0;
    let (mut size, mut rehash) = (0, 1);
    let mut table = Vec::new();
    let insert = |table: &mut [Option<usize>], size: u32, rehash: u32, entry: usize| {
        let mut address = hashes[entry] % size;
        while table[address as usize].is_some() {
            address = (address + 1 + hashes[entry] % rehash) % size;
        }
        table[address as usize] = Some(entry);
    };
    for entry in 0..keys.len() {
        if entry >= capacity
            && let Some(next) = sizes.next()
        {
            (capacity, size, rehash) = *next;
            let old = std::mem::replace(&mut table, vec![None; size as usize]);
            for entry in old.into_iter().flatten() {
                insert(&mut table, size, rehash, entry);
            }
        }
        insert(&mut table, size, rehash, entry);
    }
    table.into_iter().flatten().collect()
}

/// Sorts like `qsort` of the system that the original is compared on. Equal elements do not keep
/// their order.
#[doc(alias = "qsort")]
pub fn sort<T>(items: &mut [T], compare: &impl Fn(&T, &T) -> Ordering) {
    quick_sort(items, compare, 2 * items.len().checked_ilog2().unwrap_or(0));
}

fn insertion_sort<T>(
    items: &mut [T],
    compare: &impl Fn(&T, &T) -> Ordering,
    max_swaps: usize,
) -> bool {
    let mut swaps = 0;
    for i in 1..items.len() {
        for j in (1..=i).rev() {
            if compare(&items[j - 1], &items[j]).is_le() {
                break;
            }
            items.swap(j, j - 1);
            swaps += 1;
            if swaps > max_swaps {
                return false;
            }
        }
    }
    true
}

fn median<T>(items: &[T], compare: &impl Fn(&T, &T) -> Ordering, [a, b, c]: [usize; 3]) -> usize {
    let compare = |x: usize, y: usize| compare(&items[x], &items[y]);
    if compare(a, b).is_lt() {
        if compare(b, c).is_lt() {
            b
        } else if compare(a, c).is_lt() {
            c
        } else {
            a
        }
    } else if compare(b, c).is_gt() {
        b
    } else if compare(a, c).is_lt() {
        a
    } else {
        c
    }
}

fn quick_sort<T>(mut items: &mut [T], compare: &impl Fn(&T, &T) -> Ordering, mut depth: u32) {
    loop {
        let n = items.len();
        if depth == 0 {
            heap_sort(items, compare);
            return;
        }
        depth -= 1;
        if n <= 7 {
            insertion_sort(items, compare, usize::MAX);
            return;
        }
        let (mut low, mut middle, mut high) = (0, n / 2, n - 1);
        if n > 40 {
            let d = n / 8;
            low = median(items, compare, [low, low + d, low + 2 * d]);
            middle = median(items, compare, [middle - d, middle, middle + d]);
            high = median(items, compare, [high - 2 * d, high - d, high]);
        }
        let pivot = median(items, compare, [low, middle, high]);
        items.swap(0, pivot);

        // Elements that equal the pivot gather in `..a` and `d + 1..`.
        let (mut a, mut b) = (1, 1);
        let (mut c, mut d) = (n - 1, n - 1);
        let mut swapped = false;
        loop {
            while b <= c {
                let order = compare(&items[b], &items[0]);
                if order.is_gt() {
                    break;
                }
                if order.is_eq() {
                    swapped = true;
                    items.swap(a, b);
                    a += 1;
                }
                b += 1;
            }
            while b <= c {
                let order = compare(&items[c], &items[0]);
                if order.is_lt() {
                    break;
                }
                if order.is_eq() {
                    swapped = true;
                    items.swap(c, d);
                    d -= 1;
                }
                c -= 1;
            }
            if b > c {
                break;
            }
            items.swap(b, c);
            swapped = true;
            b += 1;
            c -= 1;
        }
        let equal = a.min(b - a);
        for i in 0..equal {
            items.swap(i, b - equal + i);
        }
        let equal = (d - c).min(n - d - 1);
        for i in 0..equal {
            items.swap(b + i, n - equal + i);
        }
        if !swapped && insertion_sort(items, compare, 1 + n / 4) {
            return;
        }
        let (less, greater) = (b - a, d - c);
        if less > 1 {
            quick_sort(&mut items[..less], compare, depth);
        }
        if greater <= 1 {
            return;
        }
        items = &mut items[n - greater..];
    }
}

fn heap_sort<T>(items: &mut [T], compare: &impl Fn(&T, &T) -> Ordering) {
    let larger_child = |items: &[T], parent: usize| {
        let child = 2 * parent + 1;
        let second = child + 1 < items.len() && compare(&items[child], &items[child + 1]).is_lt();
        (child < items.len()).then_some(child + usize::from(second))
    };
    for start in (0..items.len() / 2).rev() {
        let mut parent = start;
        while let Some(child) = larger_child(items, parent) {
            if compare(&items[child], &items[parent]).is_le() {
                break;
            }
            items.swap(parent, child);
            parent = child;
        }
    }
    for end in (1..items.len()).rev() {
        items.swap(0, end);
        let heap = &mut items[..end];
        // The element from the end is small, so it goes down all the way and then up again.
        let mut at = 0;
        while let Some(child) = larger_child(heap, at) {
            heap.swap(at, child);
            at = child;
        }
        while at > 0 && compare(&heap[at], &heap[(at - 1) / 2]).is_ge() {
            heap.swap(at, (at - 1) / 2);
            at = (at - 1) / 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(keys: &[u32]) -> Vec<usize> {
        let mut items: Vec<_> = keys.iter().enumerate().collect();
        sort(&mut items, &|a, b| a.1.cmp(b.1));
        assert!(items.is_sorted_by_key(|item| item.1));
        items.into_iter().map(|item| item.0).collect()
    }

    #[test]
    fn equal_elements_move() {
        assert_eq!(sorted(&[0; 7]), [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(sorted(&[0; 8]), [7, 1, 2, 3, 4, 5, 6, 0]);
        assert_eq!(sorted(&[0; 12]), [11, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 0]);
        assert_eq!(
            sorted(&[1, 1, 1, 0, 0, 1, 1, 2, 0, 0, 0, 2, 2, 1, 0, 0, 2, 2, 1, 0]),
            [
                19, 3, 4, 8, 9, 10, 14, 15, 0, 2, 13, 18, 5, 6, 1, 16, 17, 11, 12, 7
            ]
        );
    }

    #[test]
    fn heap_sort_sorts() {
        for n in 0..40u32 {
            let mut items: Vec<_> = (0..n).map(|i| i * 7 % 11).collect();
            heap_sort(&mut items, &|a, b| a.cmp(b));
            assert!(items.is_sorted());
        }
    }

    #[test]
    fn table_order_follows_the_hashes() {
        let keys = [
            "Lights",
            "Camera",
            "Material",
            "Bones",
            "Shadow",
            "Fog",
            "Scene",
            "Particles",
            "Tiles",
            "Draw",
            "A",
            "B",
        ];
        assert_eq!(table_order(&keys[..2]), [1, 0]);
        assert_eq!(table_order(&keys[..5]), [3, 2, 4, 0, 1]);
        assert_eq!(table_order(&keys[..8]), [7, 3, 2, 4, 6, 5, 0, 1]);
        assert_eq!(table_order(&keys), [2, 7, 9, 1, 4, 3, 10, 6, 0, 5, 8, 11]);
    }
}
