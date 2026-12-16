//! A top-down picture of a generated world folder, as a PPM: the generator preview for authors
//! (docs/design/world-generators.md, step 6).
//!
//! `cargo run -p vox-convert --example preview -- data/worlds/town /tmp/town.ppm [step]`

use vox_format::level::Level;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(folder), Some(out)) = (args.first(), args.get(1)) else {
        eprintln!("usage: preview <world folder> <out.ppm> [step]");
        std::process::exit(2);
    };
    let step = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
    let result = Level::read_dir(std::path::Path::new(folder))
        .map_err(|e| e.to_string())
        .and_then(|level| {
            let pools = vox_format::template::load_pools(
                &std::path::Path::new(folder).join("../../templates"),
            );
            level.preview_ppm(&pools, step).map_err(|e| e.to_string())
        });
    match result {
        Ok((bytes, [w, h])) => {
            std::fs::write(out, bytes).unwrap_or_else(|e| panic!("{out}: {e}"));
            println!("{out}: {w} x {h}");
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
