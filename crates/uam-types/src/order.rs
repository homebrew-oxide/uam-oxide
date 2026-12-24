// SPDX-License-Identifier: MIT
// Copyright (C) 2009,2012 Intel Corporation
// Copyright (C) 1988-2004 Keith Packard and Bart Massey.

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

/// The order in which the original walks over a hash table with entries of these hashes that were
/// added one after the other. All keys are different.
#[doc(alias = "hash_table_foreach")]
pub fn hash_order(hashes: &[u32]) -> Vec<usize> {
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
    for entry in 0..hashes.len() {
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

#[doc(alias = "_mesa_hash_string")]
fn hash(key: &str) -> u32 {
    key.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// Like [`hash_order`], for things that are found by their names.
pub fn table_order(keys: &[&str]) -> Vec<usize> {
    let hashes: Vec<_> = keys.iter().map(|key| hash(key)).collect();
    hash_order(&hashes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_hashes() {
        assert_eq!(hash_order(&[7, 3, 12, 1]), [0, 3, 1, 2]);
        assert_eq!(hash_order(&[]), []);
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
