//! The WebAssembly side of the planet's determinism check (`tools/dev/wasm_golden.sh`). It is built
//! as a `cdylib` for `wasm32-unknown-unknown` (the `[[example]]` entry in `Cargo.toml`), with no
//! imports and no wasm-bindgen. `golden(i)` returns hash `i` of
//! `vox_core::planet::golden(7, [64, 32])`: 0 continent, 1 map, 2 climate, 3 column, 4 sky, 5 water,
//! 6 chunks. These are the same planet and hashes `planet_golden_native` prints.

use std::sync::OnceLock;

static HASHES: OnceLock<[u64; 7]> = OnceLock::new();

/// Hash `i` of the golden planet, `i` in 0..7. Any other `i` gives `u64::MAX`, so a caller that
/// asks for too many gets a value that matches nothing.
#[unsafe(no_mangle)]
pub extern "C" fn golden(i: u32) -> u64 {
    let hashes = HASHES.get_or_init(|| vox_core::planet::golden(7, [64, 32]));
    hashes.get(i as usize).copied().unwrap_or(u64::MAX)
}
