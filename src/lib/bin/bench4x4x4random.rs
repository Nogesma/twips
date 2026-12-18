use std::time::Instant;

use twips::scramble::{derive_scramble_for_event, DerivationSeed, Event};

fn main() {
    let derivation_seed = DerivationSeed::from_thread_rng();
    println!("Seed: {derivation_seed}");

    let now = Instant::now();

    let scramble =
        derive_scramble_for_event(Event::Cube4x4x4Speedsolving, derivation_seed).unwrap();

    println!("({:?}) {scramble}", now.elapsed());
}
