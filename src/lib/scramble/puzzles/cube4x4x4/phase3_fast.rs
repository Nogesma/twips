//! Compact IDA* for 4x4 phase 3. Only depends on `std`.

const UNSEEN: u8 = u8::MAX;
// U/D and L/R centers are two orbits of 8 positions. F/B centers are two
// orbits of 4, because phase 3 has no F or B quarter turns.
const ORBITS: usize = 4;
const MAX_MOVES: usize = 32;

/// After the move, position `i` holds what was at position `*_src[i]`.
pub struct MoveDef {
    pub wing_src: [u8; 24],
    pub center_src: [u8; 24],
    pub flips_parity: bool,
    /// Moves of the same class are never consecutive (e.g. U, U2, U').
    pub class: u8,
    /// Classes on the same axis commute, and are only tried in increasing order.
    pub axis: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct State {
    /// wings[i] = which B position holds the partner of A position i.
    wings: [u8; 16],
    centers: [u8; ORBITS],
    parity: u8,
}

struct Move {
    src_a: [u8; 16],
    dst_b: [u8; 16],
    centers: [[u8; 70]; ORBITS],
    parity: u8,
    class: u8,
    axis: u8,
}

pub struct Phase3Solver {
    moves: Vec<Move>,
    wing_a: Vec<usize>,
    wing_b: Vec<usize>,
    center_orbits: Vec<Vec<usize>>,
    center_colors: [u8; ORBITS],
    mask_rank: [[u8; 256]; ORBITS],
    radix: [usize; ORBITS],
    solved: State,
    center_table: Vec<u8>,
    table: Vec<u8>,
    table_depth: u8,
}

#[inline(always)]
fn prefetch(_entry: &u8) {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: prefetching is only a hint, and the pointer comes from a reference.
    unsafe {
        use std::arch::x86_64::{_mm_prefetch, _MM_HINT_T0};
        _mm_prefetch::<_MM_HINT_T0>((_entry as *const u8).cast());
    }
}

fn orbit(start: usize, perms: &[&[u8; 24]]) -> Vec<usize> {
    let mut seen = vec![start];
    let mut i = 0;
    while i < seen.len() {
        for p in perms {
            let next = p[seen[i]] as usize;
            if !seen.contains(&next) {
                seen.push(next);
            }
        }
        i += 1;
    }
    seen.sort_unstable();
    seen
}

/// Returns `dst[src[wings[..]]]`, i.e. new[i] = dst[wings[src[i]]].
#[cfg(all(target_arch = "x86_64", target_feature = "ssse3"))]
#[inline(always)]
fn shuffle(wings: &[u8; 16], src: &[u8; 16], dst: &[u8; 16]) -> [u8; 16] {
    use std::arch::x86_64::*;
    let mut out = [0u8; 16];
    // SAFETY: SSSE3 is enabled by cfg, and all pointers cover 16 bytes.
    unsafe {
        let w = _mm_loadu_si128(wings.as_ptr().cast());
        let s = _mm_loadu_si128(src.as_ptr().cast());
        let d = _mm_loadu_si128(dst.as_ptr().cast());
        let r = _mm_shuffle_epi8(d, _mm_shuffle_epi8(w, s));
        _mm_storeu_si128(out.as_mut_ptr().cast(), r);
    }
    out
}

#[cfg(not(all(target_arch = "x86_64", target_feature = "ssse3")))]
#[inline(always)]
fn shuffle(wings: &[u8; 16], src: &[u8; 16], dst: &[u8; 16]) -> [u8; 16] {
    std::array::from_fn(|i| dst[wings[src[i] as usize] as usize])
}

impl Phase3Solver {
    /// `solved_wings[i]` is the dedge id at wing position i (two positions per id).
    /// `solved_centers[i]` is the color at center position i.
    pub fn new(
        defs: &[MoveDef],
        solved_wings: &[u8; 24],
        solved_centers: &[u8; 24],
        table_depth: u8,
        table_log2: u32,
    ) -> Self {
        assert!(defs.len() <= MAX_MOVES);
        let wing_perms: Vec<_> = defs.iter().map(|m| &m.wing_src).collect();
        let center_perms: Vec<_> = defs.iter().map(|m| &m.center_src).collect();
        let wing_a = orbit(0, &wing_perms);
        let wing_b: Vec<usize> = (0..24).filter(|p| !wing_a.contains(p)).collect();
        assert_eq!(wing_a.len(), 12, "wings must split into two orbits");

        let mut center_orbits: Vec<Vec<usize>> = Vec::new();
        for p in 0..24 {
            if !center_orbits.iter().any(|o| o.contains(&p)) {
                center_orbits.push(orbit(p, &center_perms));
            }
        }
        assert_eq!(center_orbits.len(), ORBITS, "unexpected center orbits");

        // All masks with half of an orbit's bits set.
        let masks: [Vec<u8>; ORBITS] = std::array::from_fn(|k| {
            let size = center_orbits[k].len() as u32;
            (0..1u16 << size)
                .filter(|m| m.count_ones() == size / 2)
                .map(|m| m as u8)
                .collect()
        });
        let mut mask_rank = [[UNSEEN; 256]; ORBITS];
        for k in 0..ORBITS {
            for (rank, &mask) in masks[k].iter().enumerate() {
                mask_rank[k][mask as usize] = rank as u8;
            }
        }
        let radix = std::array::from_fn(|k| masks[k].len());

        let index_in =
            |set: &[usize], p: u8| set.iter().position(|&q| q == p as usize).unwrap() as u8;
        let identity: [u8; 16] = std::array::from_fn(|i| i as u8);

        let moves = defs
            .iter()
            .map(|def| {
                let mut src_a = identity;
                let mut dst_b = identity;
                for i in 0..12 {
                    src_a[i] = index_in(&wing_a, def.wing_src[wing_a[i]]);
                    dst_b[index_in(&wing_b, def.wing_src[wing_b[i]]) as usize] = i as u8;
                }
                let centers = std::array::from_fn(|k| {
                    let o = &center_orbits[k];
                    let mut moved = [0u8; 70];
                    for (rank, &mask) in masks[k].iter().enumerate() {
                        let mut new = 0u8;
                        for j in 0..o.len() {
                            let from = index_in(o, def.center_src[o[j]]);
                            new |= ((mask >> from) & 1) << j;
                        }
                        moved[rank] = mask_rank[k][new as usize];
                    }
                    moved
                });
                Move {
                    src_a,
                    dst_b,
                    centers,
                    parity: def.flips_parity as u8,
                    class: def.class,
                    axis: def.axis,
                }
            })
            .collect();

        let center_colors = std::array::from_fn(|k| solved_centers[center_orbits[k][0]]);
        let mut solver = Phase3Solver {
            moves,
            wing_a,
            wing_b,
            center_orbits,
            center_colors,
            mask_rank,
            radix,
            solved: State {
                wings: identity,
                centers: [0; ORBITS],
                parity: 0,
            },
            center_table: Vec::new(),
            table: vec![UNSEEN; 1 << table_log2],
            table_depth,
        };
        solver.solved = solver.state(solved_wings, solved_centers, 0);
        solver.build_center_table();
        let solved = solver.solved;
        let slot = solver.slot(&solved);
        solver.table[slot] = 0;
        solver.fill(solved, 0, 0, UNSEEN);
        solver
    }

    fn state(&self, wings: &[u8; 24], centers: &[u8; 24], parity: u8) -> State {
        let mut w: [u8; 16] = std::array::from_fn(|i| i as u8);
        for (i, &a) in self.wing_a.iter().enumerate() {
            w[i] = self
                .wing_b
                .iter()
                .position(|&b| wings[b] == wings[a])
                .expect("partner") as u8;
        }
        let c = std::array::from_fn(|k| {
            let mut mask = 0u8;
            for (j, &p) in self.center_orbits[k].iter().enumerate() {
                mask |= u8::from(centers[p] == self.center_colors[k]) << j;
            }
            let rank = self.mask_rank[k][mask as usize];
            assert_ne!(rank, UNSEEN, "centers not solvable with phase 3 moves");
            rank
        });
        State {
            wings: w,
            centers: c,
            parity,
        }
    }

    #[inline(always)]
    fn center_index(&self, s: &State) -> usize {
        (0..ORBITS).fold(s.parity as usize, |acc, k| {
            acc * self.radix[k] + s.centers[k] as usize
        })
    }

    #[inline(always)]
    fn apply(&self, s: &State, m: &Move) -> State {
        State {
            wings: shuffle(&s.wings, &m.src_a, &m.dst_b),
            centers: std::array::from_fn(|k| m.centers[k][s.centers[k] as usize]),
            parity: s.parity ^ m.parity,
        }
    }

    #[inline(always)]
    fn slot(&self, s: &State) -> usize {
        let packed = (0..12).fold(0u64, |acc, i| (acc << 4) | u64::from(s.wings[i]));
        let mut h = packed ^ (self.center_index(s) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (h ^ (h >> 31)) as usize & (self.table.len() - 1)
    }

    fn build_center_table(&mut self) {
        let mut table = vec![UNSEEN; 2 * self.radix.iter().product::<usize>()];
        table[self.center_index(&self.solved)] = 0;
        let mut frontier = vec![self.solved];
        let mut depth = 0;
        while !frontier.is_empty() {
            depth += 1;
            let mut next_frontier = Vec::new();
            for s in &frontier {
                for m in &self.moves {
                    let next = self.apply(s, m);
                    let i = self.center_index(&next);
                    if table[i] == UNSEEN {
                        table[i] = depth;
                        next_frontier.push(next);
                    }
                }
            }
            frontier = next_frontier;
        }
        self.center_table = table;
    }

    /// Records the smallest depth at which each hash slot is reached.
    fn fill(&mut self, s: State, depth: u8, last_class: u8, last_axis: u8) {
        for i in 0..self.moves.len() {
            let m = &self.moves[i];
            let (class, axis) = (m.class, m.axis);
            if axis == last_axis && class <= last_class {
                continue;
            }
            let next = self.apply(&s, m);
            if next == s {
                continue;
            }
            let slot = self.slot(&next);
            self.table[slot] = self.table[slot].min(depth + 1);
            if depth + 1 < self.table_depth {
                self.fill(next, depth + 1, class, axis);
            }
        }
    }

    /// Returns the indices of the moves of a shortest solution.
    pub fn solve(
        &self,
        wings: &[u8; 24],
        centers: &[u8; 24],
        parity: u8,
        max_depth: u8,
    ) -> Option<Vec<usize>> {
        let start = self.state(wings, centers, parity);
        let mut path = Vec::new();
        (0..=max_depth).find_map(|depth| {
            self.search(start, depth, 0, UNSEEN, &mut path)
                .then(|| path.clone())
        })
    }

    fn search(
        &self,
        s: State,
        remaining: u8,
        last_class: u8,
        last_axis: u8,
        path: &mut Vec<usize>,
    ) -> bool {
        if remaining == 0 {
            return s == self.solved;
        }
        let left = remaining - 1;
        // Generate all children and prefetch their table slots first, so the
        // cache misses overlap instead of happening one after another.
        let mut children = [(s, 0usize, 0usize); MAX_MOVES];
        let mut count = 0;
        for (i, m) in self.moves.iter().enumerate() {
            if m.axis == last_axis && m.class <= last_class {
                continue;
            }
            let next = self.apply(&s, m);
            // Cheap, cache-friendly check first.
            if self.center_table[self.center_index(&next)] > left || next == s {
                continue;
            }
            let slot = self.slot(&next);
            prefetch(&self.table[slot]);
            children[count] = (next, slot, i);
            count += 1;
        }
        for &(next, slot, i) in &children[..count] {
            let bound = match self.table[slot] {
                UNSEEN => self.table_depth + 1,
                d => d,
            };
            if bound > left {
                continue;
            }
            let m = &self.moves[i];
            path.push(i);
            if self.search(next, left, m.class, m.axis, path) {
                return true;
            }
            path.pop();
        }
        false
    }
}
