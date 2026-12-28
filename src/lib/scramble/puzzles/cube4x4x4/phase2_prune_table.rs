use cubing::kpuzzle::KPattern;

use crate::_internal::{
    puzzle_traits::puzzle_traits::SemiGroupActionPuzzle,
    search::{
        iterative_deepening::iterative_deepening_search::ImmutableSearchData,
        prune_table_trait::{Depth, PruneTable},
    },
};

use super::phase2::Cube4x4x4Phase2Puzzle;

const SIZE: usize = 12870 * 70 * 2;
const UNSEEN: u8 = u8::MAX;

const fn binomials() -> [[usize; 9]; 16] {
    let mut t = [[0; 9]; 16];
    let mut n = 0;
    while n < 16 {
        t[n][0] = 1;
        let mut k = 1;
        while n > 0 && k <= 8 {
            t[n][k] = t[n - 1][k - 1] + t[n - 1][k];
            k += 1;
        }
        n += 1;
    }
    t
}
const BINOMIAL: [[usize; 9]; 16] = binomials();

fn rank(mut bits: u32) -> usize {
    let (mut r, mut k) = (0, 0);
    while bits != 0 {
        k += 1;
        r += BINOMIAL[bits.trailing_zeros() as usize][k];
        bits &= bits - 1;
    }
    r
}

fn index(pattern: &KPattern) -> usize {
    let orbits = &pattern.kpuzzle().data.ordered_orbit_info;
    let (mut lr, mut f, mut lr_bit, mut f_bit) = (0u32, 0u32, 0, 0);
    for position in 0..24u8 {
        let piece = pattern.get_piece(&orbits[0], position);
        // F face is 8..12, B face is 16..20
        if matches!(position, 8..=11 | 16..=19) {
            f |= u32::from(piece == 8) << f_bit;
            f_bit += 1;
        } else {
            lr |= u32::from(piece == 4) << lr_bit;
            lr_bit += 1;
        }
    }
    debug_assert_eq!((lr.count_ones(), f.count_ones()), (8, 4));
    let parity = pattern.get_orientation_with_mod(&orbits[1], 0).orientation;
    (rank(lr) * 70 + rank(f)) * 2 + parity as usize
}

pub(crate) struct Phase2PruneTable(Vec<u8>);

impl Phase2PruneTable {
    pub(crate) fn new(data: &ImmutableSearchData<Cube4x4x4Phase2Puzzle>) -> Self {
        let mut table = vec![UNSEEN; SIZE];
        let mut frontier = Vec::new();
        for target in &data.target_patterns {
            let i = index(target);
            if table[i] == UNSEEN {
                table[i] = 0;
                frontier.push(target.clone());
            }
        }
        let mut depth = 0;
        while !frontier.is_empty() {
            depth += 1;
            let mut next_frontier = Vec::new();
            for pattern in &frontier {
                for (_, multiples) in data.search_generators.by_move_class.iter() {
                    for m in multiples {
                        let Some(next) = data
                            .tpuzzle
                            .pattern_apply_transformation(pattern, &m.transformation)
                        else {
                            continue;
                        };
                        let i = index(&next);
                        if table[i] == UNSEEN {
                            table[i] = depth;
                            next_frontier.push(next);
                        }
                    }
                }
            }
            frontier = next_frontier;
        }

        assert!(!table.contains(&UNSEEN));
        Self(table)
    }
}

impl PruneTable<Cube4x4x4Phase2Puzzle> for Phase2PruneTable {
    fn lookup(&self, pattern: &KPattern) -> Depth {
        Depth(self.0[index(pattern)] as usize)
    }

    // The table is complete from the start.
    fn extend_for_search_depth(&mut self, _: Depth, _: usize) {}
}
