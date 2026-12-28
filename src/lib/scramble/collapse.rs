use cubing::alg::{Alg, AlgNode, Move};

enum CombinedMoves {
    Cancelled(),
    Collapsed(Move),
    Separate(Move, Move),
}

fn mod_move(mut r#move: Move, mod_n: i32, mod_offset: i32) -> Option<Move> {
    let amount = (r#move.amount - mod_offset).rem_euclid(mod_n) + mod_offset;
    if amount == 0 {
        return None;
    }
    r#move.amount = amount;
    Some(r#move)
}

fn combine_adjacent_moves(
    move1: Move,
    mut move2: Move,
    mod_n: i32,
    mod_offset: i32,
) -> CombinedMoves {
    if move2.quantum.family != move1.quantum.family {
        return CombinedMoves::Separate(move1, move2);
    }

    move2.amount += move1.amount;
    match mod_move(move2, mod_n, mod_offset) {
        Some(move2) => CombinedMoves::Collapsed(move2),
        None => CombinedMoves::Cancelled(),
    }
}

fn pop_final_move(nodes: &mut Vec<AlgNode>) -> Option<Move> {
    if let Some(popped_node) = nodes.pop() {
        if let AlgNode::MoveNode(popped_move) = popped_node {
            Some(popped_move)
        } else {
            nodes.push(popped_node);
            None
        }
    } else {
        None
    }
}

/// This is a minimal implementation of https://js.cubing.net/cubing/api/classes/alg.Alg.html#experimentalSimplify for collapsing moves between phases.
/// For face turns and face rotations of a cube, pass:
/// - `mod_n`: 4
/// - `mod_offset`: -1
// TODO: `R4` is not collapsed into an empty alg.
// TODO: support taking a reference for cases where that's more efficient?
pub fn collapse_adjacent_moves(alg: Alg, mod_n: i32, mod_offset: i32) -> Alg {
    let mut nodes = Vec::<AlgNode>::new();

    let mut maybe_pending_move: Option<Move> = None;
    for new_node in alg.nodes {
        maybe_pending_move = if let AlgNode::MoveNode(new_move) = new_node {
            if let Some(pending_move) = maybe_pending_move {
                match combine_adjacent_moves(pending_move, new_move, mod_n, mod_offset) {
                    CombinedMoves::Cancelled() => pop_final_move(&mut nodes),
                    CombinedMoves::Collapsed(r#move) => Some(r#move),
                    CombinedMoves::Separate(move1, move2) => {
                        match mod_move(move2, mod_n, mod_offset) {
                            Some(move2) => {
                                nodes.push(move1.into());
                                Some(move2)
                            }
                            None => Some(move1),
                        }
                    }
                }
            } else {
                mod_move(new_move, mod_n, mod_offset)
            }
        } else {
            if let Some(pending_move) = maybe_pending_move {
                nodes.push(pending_move.into());
            }
            nodes.push(new_node);
            None
        }
    }
    if let Some(pending_move) = maybe_pending_move {
        nodes.push(pending_move.into());
    }
    Alg { nodes }
}

fn axis(r#move: &Move) -> u8 {
    match r#move.quantum.family.chars().next() {
        Some('R' | 'L') => 0,
        Some('U' | 'D') => 1,
        Some('F' | 'B') => 2,
        _ => panic!("expected a face or wide move"),
    }
}

/// Like `collapse_adjacent_moves`, but also merges across commuting moves.
pub fn collapse_same_axis_moves(alg: Alg, mod_n: i32, mod_offset: i32) -> Alg {
    let mut nodes = Vec::<AlgNode>::new();
    for node in alg.nodes {
        let AlgNode::MoveNode(mut new_move) = node else {
            nodes.push(node);
            continue;
        };
        let same = nodes
            .iter()
            .enumerate()
            .rev()
            .map_while(|(i, n)| match n {
                AlgNode::MoveNode(m) if axis(m) == axis(&new_move) => Some((i, m)),
                _ => None,
            })
            .find(|(_, m)| m.quantum == new_move.quantum)
            .map(|(i, m)| (i, m.amount));

        if let Some((i, amount)) = same {
            new_move.amount += amount;
            match mod_move(new_move, mod_n, mod_offset) {
                Some(merged) => nodes[i] = merged.into(),
                None => {
                    nodes.remove(i);
                }
            }
        } else if let Some(new_move) = mod_move(new_move, mod_n, mod_offset) {
            nodes.push(new_move.into());
        }
    }
    Alg { nodes }
}

#[test]
fn collapse_same_axis_test() {
    use cubing::alg::parse_alg;

    for (input, expected) in [
        ("R L R2", "R' L"),
        ("U R L R' U", "U L U"),
        ("U R R' U", "U2"),
        ("Rw R Rw", "Rw2 R"),
    ] {
        let alg = input.parse::<Alg>().unwrap();
        assert_eq!(
            collapse_same_axis_moves(alg, 4, -1),
            expected.parse::<Alg>().unwrap()
        );
    }
    let _ = parse_alg!("");
}

#[test]
fn collapse_test() {
    use cubing::alg::parse_alg;

    assert_eq!(
        collapse_adjacent_moves(
            parse_alg!(
                "R' U' F R2 D U B D U' L' B2 U' F F2 D' B2 D' L2 D' R2 B2 R2 F2 U' B2 D' R' U' F"
            )
            .to_owned(),
            4,
            -1
        ),
        *parse_alg!(
            "R' U' F R2 D U B D U' L' B2 U' F' D' B2 D' L2 D' R2 B2 R2 F2 U' B2 D' R' U' F"
        )
    );

    assert_eq!(
        collapse_adjacent_moves(parse_alg!("R F F' R").to_owned(), 4, -1),
        *parse_alg!("R2")
    );

    assert_eq!(
        collapse_adjacent_moves(parse_alg!("R F F2 F R").to_owned(), 4, -1),
        *parse_alg!("R2")
    );

    assert_eq!(
        collapse_adjacent_moves(parse_alg!("U D2 R4 D6' U").to_owned(), 4, -1),
        *parse_alg!("U2")
    );

    assert_eq!(
        collapse_adjacent_moves(parse_alg!("R F F2 . F R").to_owned(), 4, -1),
        *parse_alg!("R F' . F R")
    );

    assert_eq!(
        collapse_adjacent_moves(parse_alg!("R F F2 R").to_owned(), 5, -2),
        *parse_alg!("R F2' R")
    );
}
