use super::*;
const STONE: u16 = 1;
fn solid(id: u16) -> bool { id == STONE }
fn emit(_: u16) -> u8 { 0 }

/// Not a test of behaviour: the measurement the design's ten-second target rests on.
/// `cargo test -p vox-core column_cost -- --ignored --nocapture`
#[test]
#[ignore]
fn one_planet_column() {
    let w = planet_tile();
    let keys: Vec<ChunkKey> = (-2..1).map(|ky| ChunkKey([0, ky, 0])).collect();
    let t = std::time::Instant::now();
    let mut o1 = LightMap::default();
    sky_pass(&w, &solid, &keys, &mut o1);
    println!("  sky_pass: {:?}", t.elapsed());
    let t2 = std::time::Instant::now();
    block_pass(&w, &emit, &solid, &keys, &mut o1);
    println!("  block_pass: {:?}", t2.elapsed());
    let t = std::time::Instant::now();
    let mut out = LightMap::default();
    light_column(&w, &solid, &emit, (0, 0), &|_| false, &mut out);
    let one = t.elapsed();
    println!("one column of a planet tile: {one:?}");
    println!("1,089 columns (a 128 m view): {:?}", one * 1089);
}

/// A planet tile's bounds, with ground round y = 0.
fn planet_tile() -> World {
    let b = Bounds { lo: [-512, -512, -512], hi: [512, 8192, 512] };
    let mut w = World::new(b, 8);
    for x in 0..CHUNK {
        for z in 0..CHUNK {
            for y in -40..((x * 7 + z * 3) % 9) {
                w.set([x, y, z], STONE);
            }
        }
    }
    w
}

/// One column, lit five times over, so the number is not one cold run. Prints each run and the
/// fastest, which is the figure to compare between builds (the seeding loop is what `vox-lo1.31`
/// changed). `cargo test --release -p vox-core column_cost -- --ignored --nocapture`
#[test]
#[ignore]
fn one_planet_column_best_of_five() {
    let w = planet_tile();
    let mut best = std::time::Duration::MAX;
    for run in 1..=5 {
        let t = std::time::Instant::now();
        let mut out = LightMap::default();
        light_column(&w, &solid, &emit, (0, 0), &|_| false, &mut out);
        let one = t.elapsed();
        println!("  run {run}: {one:?}");
        best = best.min(one);
    }
    println!("one column of a planet tile, best of 5: {best:?}");
}
