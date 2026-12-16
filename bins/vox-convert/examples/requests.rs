//! The templates a generated world would like and does not have (step 7 of
//! docs/design/world-generators.md): the places its generator drew itself because no template in
//! the pool fitted, as JSON requests (`vox_core::generator::TemplateRequest`) for whoever draws
//! them: a person, or Claude through the refinement path of docs/design/planet-graph.md. Nothing
//! here calls a model.
//!
//! `cargo run -p vox-convert --example requests -- data/worlds/town [out.json]`
//!
//! Answer one with `--example draw` and put the folder it writes under `data/templates`.

use vox_core::generator::TemplateRequest;
use vox_format::level::{Generator, Level};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(folder) = args.first() else {
        eprintln!("usage: requests <world folder> [out.json]");
        std::process::exit(2);
    };
    let level =
        Level::read_dir(std::path::Path::new(folder)).unwrap_or_else(|e| panic!("{folder}: {e}"));
    let pools =
        vox_format::template::load_pools(&std::path::Path::new(folder).join("../../templates"));
    let asks: Vec<TemplateRequest> = match &level.file.generator {
        Some(Generator::City(p)) => vox_core::generator::City::new(p, pools).requests(),
        Some(Generator::Dungeon(p)) => vox_core::generator::Dungeon::new(p, pools).requests(),
        _ => {
            eprintln!("{folder}: only a city or a dungeon asks for templates");
            std::process::exit(1);
        }
    };
    let json = serde_json::to_string_pretty(&asks).expect("requests are JSON");
    match args.get(1) {
        Some(out) => {
            std::fs::write(out, json).unwrap_or_else(|e| panic!("{out}: {e}"));
            println!("{out}: {} requests", asks.len());
        }
        None => println!("{json}"),
    }
}
