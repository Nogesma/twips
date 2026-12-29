use std::sync::Arc;

use cubing::{
    alg::Alg,
    kpuzzle::{KPattern, KPuzzle, KPuzzleOrbitInfo, OrientationWithMod},
};

use crate::{
    _internal::{
        errors::SearchError,
        puzzle_traits::puzzle_traits::HashablePatternPuzzle,
        search::{
            coordinates::{
                pattern_deriver::PatternDeriver,
                unenumerated_derived_pattern_puzzle::UnenumeratedDerivedPatternPuzzle,
            },
            mask_pattern::apply_mask,
            search_logger::SearchLogger,
        },
    },
    experimental_lib_api::SearchPhase,
    scramble::{
        orbit_pieces_byte_slice::orbit_pieces_byte_slice,
        parity::basic_parity,
        puzzles::{
            cube4x4x4::{
                phase2_fast::{MoveDef, Phase2Solver},
                wings::{POSITION_IS_PRIMARY, WING_TO_PRIMARY_WING_IN_DEDGE},
            },
            definitions::{cube4x4x4_kpuzzle, cube4x4x4_phase2_search_kpuzzle},
        },
    },
};

pub fn transfer_orbit(
    source_pattern: &KPattern,
    source_orbit_info: &KPuzzleOrbitInfo,
    destination_pattern: &mut KPattern,
    destination_orbit_info: &KPuzzleOrbitInfo,
) {
    assert_eq!(
        source_orbit_info.num_pieces,
        destination_orbit_info.num_pieces
    );
    assert_eq!(
        source_orbit_info.num_orientations,
        destination_orbit_info.num_orientations
    );
    for i in 0..source_orbit_info.num_pieces {
        destination_pattern.set_piece(
            destination_orbit_info,
            i,
            source_pattern.get_piece(source_orbit_info, i),
        );
        destination_pattern.set_orientation_with_mod(
            destination_orbit_info,
            i,
            source_pattern.get_orientation_with_mod(source_orbit_info, i),
        );
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Cube4x4x4Phase2PatternDeriver {}

impl PatternDeriver<KPuzzle> for Cube4x4x4Phase2PatternDeriver {
    type DerivedPattern = KPattern;

    fn derive_pattern(&self, source_puzzle_pattern: &KPattern) -> Option<Self::DerivedPattern> {
        // TODO: optimize this
        let kpuzzle = cube4x4x4_phase2_search_kpuzzle(); // TODO: cache on self?
        let mut pattern = kpuzzle.default_pattern();
        {
            let source_centers_orbit_info = &cube4x4x4_kpuzzle().data.ordered_orbit_info[2];
            assert_eq!(source_centers_orbit_info.name.0, "CENTERS");
            let destination_centers_orbit_info = &kpuzzle.data.ordered_orbit_info[0];
            assert_eq!(destination_centers_orbit_info.name.0, "CENTERS");
            transfer_orbit(
                source_puzzle_pattern,
                source_centers_orbit_info,
                &mut pattern,
                destination_centers_orbit_info,
            );
        }
        {
            let orbit_info = &kpuzzle.data.ordered_orbit_info[1];
            assert_eq!(orbit_info.name.0, "WING_PARITY");
            let parity = basic_parity(orbit_pieces_byte_slice(source_puzzle_pattern, 1, "WINGS"));

            pattern.set_orientation_with_mod(
                orbit_info,
                0,
                &OrientationWithMod::new_using_default_orientation_mod(parity.to_0_or_1()),
            );
        }

        Some(apply_mask(&pattern, &kpuzzle.default_pattern()).unwrap())
    }
}

pub(crate) type Cube4x4x4Phase2Puzzle =
    UnenumeratedDerivedPatternPuzzle<KPuzzle, KPuzzle, Cube4x4x4Phase2PatternDeriver>;

impl Default for Cube4x4x4Phase2Puzzle {
    fn default() -> Self {
        let pattern_deriver = Cube4x4x4Phase2PatternDeriver {};

        UnenumeratedDerivedPatternPuzzle {
            source_puzzle: cube4x4x4_kpuzzle().clone(),
            derived_puzzle: cube4x4x4_phase2_search_kpuzzle().clone(),
            pattern_deriver,
        }
    }
}

impl HashablePatternPuzzle for Cube4x4x4Phase2Puzzle {
    fn pattern_hash_u64(&self, pattern: &Self::Pattern) -> u64 {
        self.derived_puzzle.pattern_hash_u64(pattern)
    }
}

// In generator order: (move, class, axis)
const MOVES: [(&str, u8, u8); 23] = [
    ("Uw2", 0, 0),
    ("U", 1, 0),
    ("U2", 1, 0),
    ("U'", 1, 0),
    ("L", 2, 1),
    ("L2", 2, 1),
    ("L'", 2, 1),
    ("Fw", 3, 2),
    ("Fw2", 3, 2),
    ("Fw'", 3, 2),
    ("F", 4, 2),
    ("F2", 4, 2),
    ("F'", 4, 2),
    ("Rw2", 5, 1),
    ("R", 6, 1),
    ("R2", 6, 1),
    ("R'", 6, 1),
    ("B", 7, 2),
    ("B2", 7, 2),
    ("B'", 7, 2),
    ("D", 8, 0),
    ("D2", 8, 0),
    ("D'", 8, 0),
];

fn center_colors(pattern: &KPattern) -> ([u8; 24], u8) {
    let orbits = &pattern.kpuzzle().data.ordered_orbit_info;
    let colors = std::array::from_fn(|i| pattern.get_piece(&orbits[0], i as u8));
    (
        colors,
        pattern.get_orientation_with_mod(&orbits[1], 0).orientation,
    )
}

fn move_def(name: &str, class: u8, axis: u8) -> MoveDef {
    let alg: Alg = name.parse().unwrap();

    let centers_puzzle = cube4x4x4_phase2_search_kpuzzle();
    let orbits = &centers_puzzle.data.ordered_orbit_info;
    let mut centers = centers_puzzle.default_pattern();
    for i in 0..24 {
        centers.set_piece(&orbits[0], i, i);
    }
    let centers = centers.apply_alg(&alg).unwrap();

    let wings_orbit = &cube4x4x4_kpuzzle().data.ordered_orbit_info[1];
    let wings = cube4x4x4_kpuzzle()
        .default_pattern()
        .apply_alg(&alg)
        .unwrap();

    MoveDef {
        wing_src: std::array::from_fn(|i| wings.get_piece(wings_orbit, i as u8)),
        center_src: std::array::from_fn(|i| centers.get_piece(&orbits[0], i as u8)),
        flips_parity: centers.get_orientation_with_mod(&orbits[1], 0).orientation != 0,
        class,
        axis,
    }
}

pub(crate) struct Cube4x4x4Phase2Search {
    puzzle: Cube4x4x4Phase2Puzzle,
    solver: Phase2Solver,
}

pub(crate) fn phase2_search(_search_logger: Arc<SearchLogger>) -> Cube4x4x4Phase2Search {
    let puzzle = Cube4x4x4Phase2Puzzle::default();
    let targets = [
        "",
        "y2",
        "Lw2",
        "Rw2",
        "Uw2",
        "Dw2",
        "Lw2 Fw2",
        "Rw2 Fw2",
        "Uw2 Fw2",
        "Dw2 Fw2",
        "Dw2 Fw2 Lw2",
        "Lw2 Fw2 Uw2",
    ]
    .map(|alg| {
        let pattern = cube4x4x4_kpuzzle()
            .default_pattern()
            .apply_alg(&alg.parse::<Alg>().unwrap())
            .unwrap();
        center_colors(&puzzle.derive_pattern(&pattern).unwrap())
    });
    let (solved, _) = center_colors(&cube4x4x4_phase2_search_kpuzzle().default_pattern());
    let solver = Phase2Solver::new(
        MOVES
            .map(|(name, class, axis)| move_def(name, class, axis))
            .into(),
        solved.map(|color| color == 8 || color == 16),
        POSITION_IS_PRIMARY,
        &targets,
    );
    Cube4x4x4Phase2Search { puzzle, solver }
}

impl SearchPhase<KPuzzle> for Cube4x4x4Phase2Search {
    fn phase_name(&self) -> &str {
        "Place L/R and U/D centers on correct axes and make F/B solvable with half turns"
    }

    fn solutions(
        &self,
        phase_search_pattern: &KPattern,
    ) -> Result<Box<dyn Iterator<Item = Alg> + '_>, SearchError> {
        let derived = self
            .puzzle
            .derive_pattern(phase_search_pattern)
            .expect("phase 1 should leave a valid phase 2 pattern");
        let (colors, parity) = center_colors(&derived);
        let orbit = &cube4x4x4_kpuzzle().data.ordered_orbit_info[1];
        let wings = std::array::from_fn(|i| {
            let piece = phase_search_pattern.get_piece(orbit, i as u8) as usize;
            (
                WING_TO_PRIMARY_WING_IN_DEDGE[piece],
                POSITION_IS_PRIMARY[piece],
            )
        });
        Ok(Box::new(
            self.solver
                .solutions(&colors, parity, wings, 30)
                .map(|path| {
                    let names: Vec<_> = path.iter().map(|&i| MOVES[i].0).collect();
                    names.join(" ").parse::<Alg>().unwrap()
                }),
        ))
    }
}

#[cfg(test)]
mod tests {
    use crate::scramble::{parity::BasicParity, puzzles::cube4x4x4::wings::NUM_WINGS};

    use super::*;

    fn is_each_wing_pair_separated_across_primary_and_secondary(pattern: &KPattern) -> bool {
        let orbit_info = &pattern.kpuzzle().data.ordered_orbit_info[1];
        debug_assert_eq!(orbit_info.name.0, "WINGS");

        // TODO: There are some clever ways to optimize this. Are any of them worth it?
        let mut seen_in_primary_position = [false; NUM_WINGS as usize];
        let mut seen_in_secondary_position = [false; NUM_WINGS as usize];

        // println!("is_each_wing_pair_separated_across_low_high");
        let mut primary_pieces_in_primary_positions_parity = BasicParity::Even;
        for position in 0..NUM_WINGS {
            let piece = pattern.get_piece(orbit_info, position);
            let arr = if POSITION_IS_PRIMARY[position as usize] {
                if POSITION_IS_PRIMARY[piece as usize] {
                    primary_pieces_in_primary_positions_parity.flip();
                }
                &mut seen_in_primary_position
            } else {
                &mut seen_in_secondary_position
            };
            let primary_piece = WING_TO_PRIMARY_WING_IN_DEDGE[piece as usize];
            if arr[primary_piece as usize] {
                return false;
            }
            arr[primary_piece as usize] = true;
        }
        primary_pieces_in_primary_positions_parity == BasicParity::Even
    }

    #[test]
    fn solutions_solve_phase2() {
        let search = phase2_search(Default::default());
        for scramble in [
            "Rw2 U Fw R D",
            "Fw' L Uw2 B Rw2 F U'",
            "R Fw D' Rw2 L F' Uw2 B2 U Fw",
        ] {
            let pattern = cube4x4x4_kpuzzle()
                .default_pattern()
                .apply_alg(&scramble.parse::<Alg>().unwrap())
                .unwrap();
            for solution in search.solutions(&pattern).unwrap().take(3) {
                let result = pattern.apply_alg(&solution).unwrap();
                assert!(
                    is_each_wing_pair_separated_across_primary_and_secondary(&result),
                    "{solution}"
                );

                // Already solved for phase 2, so the first solution is empty.
                let next = search.solutions(&result).unwrap().next().unwrap();
                assert_eq!(
                    next,
                    Alg::default(),
                    "scramble: {scramble}, solution: {solution}"
                );
            }
        }
    }
}
