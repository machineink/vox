//! Answers a template request with a recipe (step 7 of docs/design/world-generators.md): the
//! recipe is expanded under the usual caps, must fill the request's box and keep its doors open
//! (`vox_graph::draw_template`), and the checked template is written as a folder.
//!
//! `cargo run -p vox-convert --example draw -- requests.json <n> recipe.json palette.json out/<name> [seed]`
//!
//! `n` is the request's place in the file `--example requests` wrote; `palette.json` is a
//! `vox_art::Palette` whose material names are block names; the folder's name is the template's.
//! Problems are printed one to a line and the exit code is 1, so a drawer can read them and try again.

use vox_core::generator::{GroundPolicy, TemplateRequest};
use vox_format::template::TemplateFolder;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 5 {
        eprintln!(
            "usage: draw <requests.json> <n> <recipe.json> <palette.json> <out folder> [seed]"
        );
        std::process::exit(2);
    }
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{p}: {e}"));
    let asks: Vec<TemplateRequest> =
        serde_json::from_str(&read(&a[0])).unwrap_or_else(|e| panic!("{}: {e}", a[0]));
    let n: usize = a[1].parse().unwrap_or_else(|_| panic!("n is a number"));
    let ask = asks
        .get(n)
        .unwrap_or_else(|| panic!("no request {n}: the file has {}", asks.len()));
    let palette = vox_art::palette::Palette::from_json(&read(&a[3]))
        .unwrap_or_else(|e| panic!("{}: {e}", a[3]));
    let seed: u64 = a.get(5).and_then(|s| s.parse().ok()).unwrap_or(1);
    let out = std::path::Path::new(&a[4]);
    let name = out.file_name().and_then(|s| s.to_str()).unwrap_or("drawn");
    match vox_graph::draw_template(ask, name, &read(&a[2]), &palette, seed, GroundPolicy::Pad) {
        Ok(t) => {
            std::fs::create_dir_all(out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
            t.write_dir(out)
                .unwrap_or_else(|e| panic!("{}: {e}", out.display()));
            println!(
                "{}: {} tagged {:?}, {} blocks",
                out.display(),
                t.spec.name,
                t.spec.tags,
                t.cells().len()
            );
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{p}");
            }
            std::process::exit(1);
        }
    }
}
