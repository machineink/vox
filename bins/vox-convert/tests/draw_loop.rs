//! The loop of step 7 closes: a city with no templates asks for them, a recipe answers the first
//! request, the drawn template is saved as a folder and read back with the others, and the next
//! city uses it where it fits and asks for fewer.

use vox_art::palette::Palette;
use vox_core::generator::{City, CityParams, GroundPolicy, TemplateRequest};
use vox_format::template::{TemplateFolder, load_pools};

const PALETTE: &str = r#"{ "version": 1, "materials": [
    { "name": "bricks", "colours": [[150, 70, 50, 255]] },
    { "name": "planks", "colours": [[90, 50, 20, 255], [140, 90, 40, 255]] } ] }"#;

/// A recipe for a box of `size` with a gable roof and a door cut where the request's door is.
fn recipe(ask: &TemplateRequest) -> String {
    let [w, h, d] = ask.size;
    let door = ask.anchors[0].at;
    format!(
        r#"{{ "version": 1, "scale": "world", "seed": 1, "size": [{w}, {h}, {d}], "ops": [
            {{ "box": {{ "from": [0, 0, 0], "to": [{}, 4, {}], "mat": "bricks", "tone": 0, "hollow": true }} }},
            {{ "roof": {{ "over": [0, 0, {}, {}], "at_y": 5, "style": "gable", "along_x": true, "mat": "planks", "tone": 0 }} }},
            {{ "cut": {{ "from": [{}, 1, {}], "to": [{}, 2, {}] }} }} ] }}"#,
        w - 1,
        d - 1,
        w - 1,
        d - 1,
        door[0],
        door[2],
        door[0],
        door[2]
    )
}

#[test]
fn a_recipe_answers_a_request_and_the_next_city_uses_the_template() {
    let params = CityParams {
        pool: "drawn".into(),
        ..Default::default()
    };
    let empty = City::new(&params, Default::default());
    let asks = empty.requests();
    assert!(!asks.is_empty());
    // the most wanted request
    let best = asks.iter().max_by_key(|a| a.count).unwrap().clone();
    assert!(best.size[1] >= 7, "tall enough for a roof: {best:?}");

    let palette = Palette::from_json(PALETTE).unwrap();
    let t = vox_graph::draw_template(
        &best,
        "drawn_best",
        &recipe(&best),
        &palette,
        3,
        GroundPolicy::Pad,
    )
    .unwrap_or_else(|why| panic!("{why:?}"));

    // saved in a templates folder and read back with the pools
    let dir = std::env::temp_dir().join(format!("vox-draw-loop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("drawn_best")).unwrap();
    t.write_dir(&dir.join("drawn_best")).unwrap();
    let pools = load_pools(&dir);
    assert_eq!(
        pools.tagged(&best.tag).len(),
        1,
        "the pool finds the drawn template under its tag"
    );
    let back = vox_core::generator::Template::read_dir(&dir.join("drawn_best")).unwrap();
    assert_eq!(back.spec.size, best.size);

    // the city that has it draws it where it fits, and asks for fewer of its own
    let city = City::new(&params, pools);
    let from_pool = city
        .plan()
        .buildings
        .iter()
        .filter(|b| !b.procedural)
        .count();
    assert!(from_pool > 0, "the drawn template was used");
    assert!(
        city.requests().iter().map(|r| r.count).sum::<u32>()
            < asks.iter().map(|r| r.count).sum::<u32>()
    );
    let _ = std::fs::remove_dir_all(&dir);
}
