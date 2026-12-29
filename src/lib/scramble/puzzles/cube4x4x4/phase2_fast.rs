//! Compact IDA* for 4x4 phase 2. Only depends on `std`.

const LR_STATES: usize = 12870; // C(16, 8)
const F_STATES: usize = 70; // C(8, 4)
const UNSEEN: u8 = u8::MAX;
const PRIMARY: u8 = 0x80;

pub const LR_COLOR: u8 = 4;
pub const F_COLOR: u8 = 8;

/// After the move, position `i` holds what was at position `*_src[i]`.
pub struct MoveDef {
    pub wing_src: [u8; 24],
    pub center_src: [u8; 24],
    pub flips_parity: bool,
    /// Index of the move family in the generator list.
    pub class: u8,
    /// Classes on the same axis commute, and are only tried in increasing order.
    pub axis: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Centers {
    lr: u16,
    f: u8,
    parity: u8,
}

fn index(c: Centers) -> usize {
    (c.lr as usize * F_STATES + c.f as usize) * 2 + c.parity as usize
}

pub struct Phase2Solver {
    moves: Vec<MoveDef>,
    lr_moves: Vec<Vec<u16>>,
    f_moves: Vec<Vec<u8>>,
    lr_positions: Vec<usize>,
    f_positions: Vec<usize>,
    lr_rank: Vec<u16>,
    f_rank: Vec<u16>,
    primary_positions: [bool; 24],
    distance: Vec<u8>,
}

/// Ranks every `half`-of-`size` bitmask, and builds a move table over the ranks.
fn coordinate(positions: &[usize], moves: &[MoveDef]) -> (Vec<u16>, Vec<Vec<u16>>) {
    let size = positions.len();
    let masks: Vec<u32> = (0..1u32 << size)
        .filter(|m| m.count_ones() as usize == size / 2)
        .collect();
    let mut rank = vec![u16::MAX; 1 << size];
    for (r, &m) in masks.iter().enumerate() {
        rank[m as usize] = r as u16;
    }
    let tables = moves
        .iter()
        .map(|mv| {
            let from: Vec<usize> = positions
                .iter()
                .map(|&p| {
                    let src = mv.center_src[p] as usize;
                    positions
                        .iter()
                        .position(|&q| q == src)
                        .expect("move mixes F/B with other centers")
                })
                .collect();
            masks
                .iter()
                .map(|&m| {
                    rank[(0..size).fold(0, |new, j| new | (((m >> from[j]) & 1) << j)) as usize]
                })
                .collect()
        })
        .collect();
    (rank, tables)
}

impl Phase2Solver {
    pub fn new(
        moves: Vec<MoveDef>,
        fb_positions: [bool; 24],
        primary_positions: [bool; 24],
        targets: &[([u8; 24], u8)],
    ) -> Self {
        let lr_positions: Vec<usize> = (0..24).filter(|&p| !fb_positions[p]).collect();
        let f_positions: Vec<usize> = (0..24).filter(|&p| fb_positions[p]).collect();
        assert_eq!((lr_positions.len(), f_positions.len()), (16, 8));
        let (lr_rank, lr_moves) = coordinate(&lr_positions, &moves);
        let (f_rank, f_moves) = coordinate(&f_positions, &moves);
        let f_moves = f_moves
            .into_iter()
            .map(|t| t.into_iter().map(|r| r as u8).collect())
            .collect();

        let mut solver = Phase2Solver {
            moves,
            lr_moves,
            f_moves,
            lr_positions,
            f_positions,
            lr_rank,
            f_rank,
            primary_positions,
            distance: vec![UNSEEN; LR_STATES * F_STATES * 2],
        };

        // Exact distance to the nearest target, by breadth-first search.
        let mut frontier = Vec::new();
        for (centers, parity) in targets {
            let c = solver.centers(centers, *parity);
            if solver.distance[index(c)] == UNSEEN {
                solver.distance[index(c)] = 0;
                frontier.push(c);
            }
        }
        let mut depth = 0;
        while !frontier.is_empty() {
            depth += 1;
            let mut next_frontier = Vec::new();
            for &c in &frontier {
                for i in 0..solver.moves.len() {
                    let next = solver.apply(c, i);
                    if solver.distance[index(next)] == UNSEEN {
                        solver.distance[index(next)] = depth;
                        next_frontier.push(next);
                    }
                }
            }
            frontier = next_frontier;
        }
        solver
    }

    fn centers(&self, colors: &[u8; 24], parity: u8) -> Centers {
        let mask = |positions: &[usize], color: u8| {
            positions.iter().enumerate().fold(0usize, |m, (j, &p)| {
                m | usize::from(colors[p] == color) << j
            })
        };
        let lr = self.lr_rank[mask(&self.lr_positions, LR_COLOR)];
        let f = self.f_rank[mask(&self.f_positions, F_COLOR)];
        assert!(lr != u16::MAX && f != u16::MAX, "not a phase 2 state");
        Centers {
            lr,
            f: f as u8,
            parity,
        }
    }

    #[inline(always)]
    fn apply(&self, c: Centers, i: usize) -> Centers {
        Centers {
            lr: self.lr_moves[i][c.lr as usize],
            f: self.f_moves[i][c.f as usize],
            parity: c.parity ^ self.moves[i].flips_parity as u8,
        }
    }

    /// One wing of each dedge in a primary position, with even parity.
    fn separated(&self, wings: &[u8; 24]) -> bool {
        let (mut seen, mut primary) = (0u32, 0u32);
        for (p, wing) in wings.iter().enumerate() {
            if self.primary_positions[p] {
                let bit = 1u32 << (wing & !PRIMARY);
                if seen & bit != 0 {
                    return false;
                }
                seen |= bit;
                primary += u32::from(wing & PRIMARY != 0);
            }
        }
        primary % 2 == 0
    }

    /// All accepted solutions, shortest first, as move indices.
    ///
    /// `wings[i]` is `(dedge id, is primary piece)` for the piece at position i.
    pub fn solutions(
        &self,
        colors: &[u8; 24],
        parity: u8,
        wings: [(u8, bool); 24],
        max_depth: usize,
    ) -> Solutions<'_> {
        let root = Frame {
            centers: self.centers(colors, parity),
            wings: wings.map(|(dedge, primary)| dedge | if primary { PRIMARY } else { 0 }),
            next_move: 0,
        };
        Solutions {
            solver: self,
            root,
            stack: Vec::new(),
            path: Vec::new(),
            depth: 0,
            max_depth,
            started: false,
        }
    }
}

#[derive(Clone, Copy)]
struct Frame {
    centers: Centers,
    wings: [u8; 24],
    next_move: usize,
}

/// A depth-first search that can be resumed after each solution.
pub struct Solutions<'a> {
    solver: &'a Phase2Solver,
    root: Frame,
    stack: Vec<Frame>,
    path: Vec<usize>,
    depth: usize,
    max_depth: usize,
    started: bool,
}

impl Iterator for Solutions<'_> {
    type Item = Vec<usize>;

    fn next(&mut self) -> Option<Vec<usize>> {
        let solver = self.solver;
        if !self.started {
            self.started = true;
            if solver.distance[index(self.root.centers)] == 0 && solver.separated(&self.root.wings)
            {
                return Some(Vec::new());
            }
        }
        loop {
            let len = self.stack.len();
            let Some(frame) = self.stack.last_mut() else {
                if self.depth == self.max_depth {
                    return None;
                }
                self.depth += 1;
                self.stack.push(self.root);
                continue;
            };
            let i = frame.next_move;
            if i == solver.moves.len() {
                self.stack.pop();
                self.path.pop();
                continue;
            }
            frame.next_move += 1;

            let mv = &solver.moves[i];
            if let Some(&last) = self.path.last() {
                let last = &solver.moves[last];
                if mv.axis == last.axis && mv.class <= last.class {
                    continue;
                }
            }
            let centers = solver.apply(frame.centers, i);
            let left = self.depth - len;
            // Like the generic search, skip moves that leave the state unchanged.
            if solver.distance[index(centers)] as usize > left || centers == frame.centers {
                continue;
            }
            let parent = frame.wings;
            let wings = std::array::from_fn(|p| parent[mv.wing_src[p] as usize]);
            if left == 0 {
                if solver.separated(&wings) {
                    let mut solution = self.path.clone();
                    solution.push(i);
                    return Some(solution);
                }
                continue;
            }
            self.path.push(i);
            self.stack.push(Frame {
                centers,
                wings,
                next_move: 0,
            });
        }
    }
}
