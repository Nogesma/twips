use cubing::{
    alg::Alg,
    kpuzzle::{KPattern, KPuzzle, OrientationWithMod},
};

use crate::{
    _internal::{
        errors::SearchError,
        search::coordinates::{
            masked_kpuzzle_deriver::MaskedKPuzzleDeriver, pattern_deriver::PatternDeriver,
        },
    },
    experimental_lib_api::SearchPhase,
    scramble::{
        orbit_pieces_byte_slice::orbit_pieces_byte_slice,
        parity::basic_parity,
        puzzles::{
            cube4x4x4::{
                phase2::transfer_orbit,
                phase3_fast::{MoveDef, Phase3Solver},
                wings::{
                    NUM_WINGS, POSITION_IS_PRIMARY, WING_TO_PARTNER_WING,
                    WING_TO_PRIMARY_WING_IN_DEDGE,
                },
            },
            definitions::{cube4x4x4_kpuzzle, cube4x4x4_phase3_search_kpuzzle},
        },
    },
};

#[derive(Clone, Debug)]
pub(crate) struct Cube4x4x4Phase3PatternDeriver {
    masked_kpuzzle_deriver: MaskedKPuzzleDeriver,
    phase3_kpuzzle: KPuzzle,
}

impl PatternDeriver<KPuzzle> for Cube4x4x4Phase3PatternDeriver {
    type DerivedPattern = KPattern;

    fn derive_pattern(&self, source_puzzle_pattern: &KPattern) -> Option<Self::DerivedPattern> {
        let mut unmasked_pattern = self.phase3_kpuzzle.default_pattern();

        // WINGS
        {
            let source_orbit_info = &cube4x4x4_kpuzzle().data.ordered_orbit_info[1];
            debug_assert_eq!(source_orbit_info.name.0, "WINGS");
            let destination_orbit_info =
                &cube4x4x4_phase3_search_kpuzzle().data.ordered_orbit_info[0];
            debug_assert_eq!(destination_orbit_info.name.0, "WINGS");

            transfer_orbit(
                source_puzzle_pattern,
                source_orbit_info,
                &mut unmasked_pattern,
                destination_orbit_info,
            );
        }
        canonicalize_wings(&mut unmasked_pattern);

        // CENTERS
        {
            let source_orbit_info = &cube4x4x4_kpuzzle().data.ordered_orbit_info[2];
            debug_assert_eq!(source_orbit_info.name.0, "CENTERS");
            let destination_orbit_info =
                &cube4x4x4_phase3_search_kpuzzle().data.ordered_orbit_info[1];
            debug_assert_eq!(destination_orbit_info.name.0, "CENTERS");

            transfer_orbit(
                source_puzzle_pattern,
                source_orbit_info,
                &mut unmasked_pattern,
                destination_orbit_info,
            );
        }

        // PLL_PARITY
        {
            let corners_byte_slice = orbit_pieces_byte_slice(source_puzzle_pattern, 0, "CORNERS");
            let wings_byte_slice = orbit_pieces_byte_slice(source_puzzle_pattern, 1, "WINGS");
            let mut wings_in_primary_positions = Vec::<u8>::default();
            for i in 0..NUM_WINGS {
                if POSITION_IS_PRIMARY[i as usize] {
                    wings_in_primary_positions
                        .push(WING_TO_PRIMARY_WING_IN_DEDGE[wings_byte_slice[i as usize] as usize]);
                }
            }

            let pll_parity_orbit_info =
                &cube4x4x4_phase3_search_kpuzzle().data.ordered_orbit_info[2];
            debug_assert_eq!(pll_parity_orbit_info.name.0, "PLL_PARITY");

            let orientation = (basic_parity(corners_byte_slice)
                + basic_parity(&wings_in_primary_positions))
            .to_0_or_1();
            unmasked_pattern.set_orientation_with_mod(
                pll_parity_orbit_info,
                0,
                &OrientationWithMod {
                    orientation,
                    orientation_mod: 0,
                },
            )
        }

        // TODO: Masking is only needed for centers (and only until we update the default pattern in `4x4x4.kpuzzle.json` to have indistinguishable centers).
        let masked_pattern = self
            .masked_kpuzzle_deriver
            .derive_pattern(&unmasked_pattern)?;

        Some(masked_pattern)
    }
}

impl Default for Cube4x4x4Phase3PatternDeriver {
    fn default() -> Self {
        let masked_kpuzzle_deriver =
            MaskedKPuzzleDeriver::new(cube4x4x4_phase3_search_kpuzzle().default_pattern());
        Self {
            masked_kpuzzle_deriver,
            phase3_kpuzzle: cube4x4x4_phase3_search_kpuzzle().clone(),
        }
    }
}

/*

Wings and centers are indexed by Speffz ordering: https://www.speedsolving.com/wiki/index.php?title=Speffz

╭──────────────────────────────────────────────────╮
│                  (16)                            │
│               ╭─────┬───╮                        │
│               │    0│   │                        │
│               ├───┬─┤  1│                        │
│               │3  ├─┴───┤(12)                    │
│         (3)   │   │2    │   (1)       (0)        │
│     ╭─────┬───┼───┴─┬───┼─────┬───┬─────┬───╮    │
│     │    4│   │    8│   │   12│   │16   │   │    │
│ (17)├───┬─┤  5├───┬─┤  9│───┬─┤ 13├───┬─┤ 17│    │
│     │7  ├─┴───┤11 ├─┴───┤15 ├─┴───┤19 ├─┴───┤(7) │
│     │   │6    │   │10   │   │14   │   │18   │    │
│     ╰───┴─────┼───┴─────┼───┴─────┴───┴─────╯    │
│         (23)  │   20│   │   (21)      (22)       │
│            (6)├───┬─┤ 21│                        │
│               │23 ├─┴───┤(14)                    │
│               │   │22   │                        │
│               ╰───┴─────╯                        │
│                   (18)                           │
╰──────────────────────────────────────────────────╯

*/

/// This performs canonicalization with respect to outer moves. That is, we
/// want 3×3×3 pre-moves on a pattern to have no effect on the canonicalized
/// wing state in phase 3.
///
/// This is similar to "pre-moves" (e.g. in FMC) where you can conjugate by
/// any combination of 3 rotation moves (24 possibilities total), except
/// that here you can conjugate by any of 6 face moves (12! * 2^12 states,
/// ignoring parity considerations).
fn canonicalize_wings(pattern: &mut KPattern) {
    let orbit_info = &cube4x4x4_phase3_search_kpuzzle().data.ordered_orbit_info[0];
    debug_assert_eq!(orbit_info.name.0, "WINGS");

    // Input
    // [14, 16, 4, 18, 2, 17, 8, 12, 21, 7, 20, 6, 3, 5, 22, 23, 10, 15, 0, 9, 1, 13, 19, 11]
    //   ↑   ↑  ↑   ↑                    ↑      ↑                     ↑     ↑  ↑   ↑   ↑   ↑

    // POSITION_IS_LOW = [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1, 1, 1]
    // PIECE_TO_LOW_PIECE = [0, 1, 2, 3, 3, 11, 23, 17, 2, 9, 20, 11, 1, 19, 21, 9, 0, 17, 22, 19, 20, 21, 22, 23];
    // PIECE_TO_HIGH_PIECE = [16, 12, 8, 4, 4, 5, 6, 7, 8, 15, 10, 5, 12, 13, 14, 15, 16, 7, 18, 13, 10, 14, 18, 6];

    // low_position_to_canonicalized_low_piece
    // [N, N, N, N,   N, N, N, N,   N, N, N, N,   N, N, 0, N,   N, N, N, N,   N, 16, N, N]

    // Output:
    // [ 0,  1,  2,  3,  _,  _,  _,  _,  _,  _,  _, _,  _,  _,  _,  _, 17,  _, 19, 20, 21, 22, 23]
    //   ↑   ↑   ↑   ↑                       ↑      ↑                            ↑   ↑  ↑   ↑   ↑
    // [ 0,  1,  2,  3,  _,  _,  _, 16,  _,  _,  _, _,  _,  _,  _,  _,  _,  _,  _,  _,  _,  _,  _]

    // dbg!(&pattern);

    //    [0, 1, 5, 18, 16, 20, 21, 7, 11, 10, 9, 14, 3, 15, 8, 2, 12, 17, 4, 19, 13, 6, 22, 23]
    // i:  0  1  2   3   4   5   6  7   8   9 10

    // 9 ↔ 15
    // 10 ↔ 20
    // {
    //     let mut seen_in_low_position: [bool; 24] = [false; 24];
    //     let mut seen_in_high_position: [bool; 24] = [false; 24];
    //     for i in 0..orbit_info.num_pieces {
    //         if POSITION_IS_LOW[i as usize] {
    //             seen_in_low_position
    //                 [PIECE_TO_LOW_PIECE[pattern.get_piece(orbit_info, i) as usize] as usize] =
    //                 true;
    //         } else {
    //             seen_in_high_position
    //                 [PIECE_TO_LOW_PIECE[pattern.get_piece(orbit_info, i) as usize] as usize] =
    //                 true;
    //         }
    //     }
    //     dbg!(seen_in_low_position);
    //     dbg!(seen_in_high_position);
    //     dbg!(seen_in_low_position == seen_in_high_position);
    // }

    // let mut piece_mapping: [Option<u8>; 24] = [None; 24];
    // for i in 0..orbit_info.num_pieces {
    //     // i == 0
    //     if POSITION_IS_LOW[i as usize] {
    //         let piece = pattern.get_piece(orbit_info, i); // 14 (high piece)
    //         let partner_piece = PIECE_TO_PARTNER_PIECE[piece as usize]; // 21 (low piece)
    //         piece_mapping[partner_piece as usize] = Some(PIECE_TO_PARTNER_PIECE[i as usize]);
    //         // piece_mapping[21] = 16;
    //     }
    // }
    // dbg!(&piece_mapping);
    // for i in 0..orbit_info.num_pieces {
    //     if POSITION_IS_LOW[i as usize] {
    //         pattern.set_piece(orbit_info, i, i);
    //     } else {
    //         dbg!(i);
    //         // i == 7
    //         let original_piece_in_position_i = pattern.get_piece(orbit_info, i); // 21
    //         dbg!(original_piece_in_position_i);
    //         let new_piece_in_position_i =
    //             piece_mapping[original_piece_in_position_i as usize].unwrap(); // 16
    //         assert!(!POSITION_IS_LOW[new_piece_in_position_i as usize]);
    //         pattern.set_piece(orbit_info, i, new_piece_in_position_i);
    //     }
    // }

    // Tracks piece assignments for the canonicalization remapping.
    // The piece with value `i` (regardless of its position) will be replaced with the value `piece_mapping[i]`.
    let mut piece_mapping: [Option<u8>; 24] = [None; 24];
    // When a piece has not yet been assigned a mapping (due to its partner), we use this to select the next available value.
    let mut next_assignment: u8 = 0;
    // Tracks piece assignments that cannot be used for future pieces because they were used by (the partner of) a previous assigned piece.
    let mut blocked_assignments: [bool; 24] = [false; 24];
    for i in 0..orbit_info.num_pieces {
        let piece = pattern.get_piece(orbit_info, i) as usize;
        if piece_mapping[piece].is_none() {
            let assigned_piece = next_assignment;
            piece_mapping[piece] = Some(assigned_piece);

            let partner_piece = WING_TO_PARTNER_WING[piece];
            let assigned_piece_partner = WING_TO_PARTNER_WING[assigned_piece as usize];
            piece_mapping[partner_piece as usize] = Some(assigned_piece_partner);
            blocked_assignments[assigned_piece_partner as usize] = true;

            next_assignment += 1;
            while next_assignment < orbit_info.num_pieces
                && blocked_assignments[next_assignment as usize]
            {
                next_assignment += 1;
            }
        }
    }
    for i in 0..orbit_info.num_pieces {
        pattern.set_piece(
            orbit_info,
            i,
            // By the time we reach this loop, every entry of `piece_mapping` has a `Some(…)` value.
            // (If not, the input piece array was invalid. We don't perform validation in this function, since it's very hot code.)
            piece_mapping[pattern.get_piece(orbit_info, i) as usize].unwrap(),
        );
    }

    // dbg!(&pattern);
    // {
    //     let mut seen_in_low_position: [bool; 24] = [false; 24];
    //     let mut seen_in_high_position: [bool; 24] = [false; 24];
    //     for i in 0..orbit_info.num_pieces {
    //         if POSITION_IS_LOW[i as usize] {
    //             seen_in_low_position
    //                 [PIECE_TO_LOW_PIECE[pattern.get_piece(orbit_info, i) as usize] as usize] =
    //                 true;
    //         } else {
    //             seen_in_high_position
    //                 [PIECE_TO_LOW_PIECE[pattern.get_piece(orbit_info, i) as usize] as usize] =
    //                 true;
    //         }
    //     }
    //     dbg!(seen_in_low_position);
    //     dbg!(seen_in_high_position);
    //     dbg!(seen_in_low_position == seen_in_high_position);
    // }
}

const MOVES: [(&str, u8, u8); 17] = [
    // (move, class, axis)
    ("Uw2", 0, 0),
    ("U", 1, 0),
    ("U2", 1, 0),
    ("U'", 1, 0),
    ("D", 2, 0),
    ("D2", 2, 0),
    ("D'", 2, 0),
    ("L", 3, 1),
    ("L2", 3, 1),
    ("L'", 3, 1),
    ("R", 4, 1),
    ("R2", 4, 1),
    ("R'", 4, 1),
    ("Rw2", 5, 1),
    ("Fw2", 6, 2),
    ("F2", 7, 2),
    ("B2", 8, 2),
];

/// (wing dedge ids, center colors, parity)
fn coords(pattern: &KPattern) -> ([u8; 24], [u8; 24], u8) {
    let orbits = &pattern.kpuzzle().data.ordered_orbit_info;
    let wings = std::array::from_fn(|i| {
        let piece = pattern.get_piece(&orbits[0], i as u8);
        piece.min(WING_TO_PARTNER_WING[piece as usize])
    });
    let centers = std::array::from_fn(|i| pattern.get_piece(&orbits[1], i as u8));
    let parity = pattern.get_orientation_with_mod(&orbits[2], 0).orientation;
    (wings, centers, parity)
}

fn move_def(name: &str, class: u8, axis: u8) -> MoveDef {
    let kpuzzle = cube4x4x4_phase3_search_kpuzzle();
    let orbits = &kpuzzle.data.ordered_orbit_info;
    // Label every position, so the move reveals its permutation.
    let mut labelled = kpuzzle.default_pattern();
    for i in 0..24 {
        labelled.set_piece(&orbits[0], i, i);
        labelled.set_piece(&orbits[1], i, i);
    }
    let moved = labelled.apply_alg(&name.parse::<Alg>().unwrap()).unwrap();
    MoveDef {
        wing_src: std::array::from_fn(|i| moved.get_piece(&orbits[0], i as u8)),
        center_src: std::array::from_fn(|i| moved.get_piece(&orbits[1], i as u8)),
        flips_parity: moved.get_orientation_with_mod(&orbits[2], 0).orientation != 0,
        class,
        axis,
    }
}

pub(crate) struct Cube4x4x4Phase3Search {
    deriver: Cube4x4x4Phase3PatternDeriver,
    solver: Phase3Solver,
}

impl Cube4x4x4Phase3Search {
    fn with_table(table_depth: u8, table_log2: u32) -> Self {
        let defs = MOVES.map(|(name, class, axis)| move_def(name, class, axis));
        let (wings, centers, _) = coords(&cube4x4x4_phase3_search_kpuzzle().default_pattern());
        Self {
            deriver: Default::default(),
            solver: Phase3Solver::new(&defs, &wings, &centers, table_depth, table_log2),
        }
    }
}

impl Default for Cube4x4x4Phase3Search {
    fn default() -> Self {
        Self::with_table(8, 28)
    }
}

impl SearchPhase<KPuzzle> for Cube4x4x4Phase3Search {
    fn phase_name(&self) -> &str {
        "4×4×4 reduction with parity avoidance"
    }

    fn solutions(
        &self,
        phase_search_pattern: &KPattern,
    ) -> Result<Box<dyn Iterator<Item = Alg> + '_>, SearchError> {
        let pattern = self
            .deriver
            .derive_pattern(phase_search_pattern)
            .expect("phase 2 should leave a valid phase 3 pattern");
        let (wings, centers, parity) = coords(&pattern);
        let solution = self.solver.solve(&wings, &centers, parity, 14).map(|path| {
            let names: Vec<_> = path.iter().map(|&i| MOVES[i].0).collect();
            names.join(" ").parse::<Alg>().unwrap()
        });
        Ok(Box::new(solution.into_iter()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solutions_solve_phase3() {
        let search = Cube4x4x4Phase3Search::with_table(6, 22);
        let solved = coords(&cube4x4x4_phase3_search_kpuzzle().default_pattern());

        // Fixed seed, so failures are reproducible.
        let mut seed = 0x1234_5678_9abc_def1_u64;
        let mut random_move = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            MOVES[(seed % MOVES.len() as u64) as usize].0
        };

        for case in 0..100 {
            let length = 1 + case % 10;
            let scramble = (0..length)
                .map(|_| random_move())
                .collect::<Vec<_>>()
                .join(" ");
            let pattern = cube4x4x4_kpuzzle()
                .default_pattern()
                .apply_alg(&scramble.parse::<Alg>().unwrap())
                .unwrap();

            let solution = search
                .solutions(&pattern)
                .unwrap()
                .next()
                .unwrap_or_else(|| panic!("no solution for {scramble}"));

            let result = pattern.apply_alg(&solution).unwrap();
            let derived = search.deriver.derive_pattern(&result).unwrap();
            assert_eq!(
                coords(&derived),
                solved,
                "scramble: {scramble}, solution: {solution}"
            );
        }
    }
}
