//! A drawn template: a recipe (what Claude or a person writes) answering a generator's
//! [`TemplateRequest`] (step 7 of docs/design/world-generators.md). The recipe is untrusted data:
//! it is expanded under the same caps as a node's (`expand`), must fill exactly the box the
//! request names, and the request's doors must be open (the door cell and the cell above it are
//! air), so a drawn building can always be walked into. The result is a checked
//! [`vox_core::generator::Template`], ready to be saved as a template folder.

use crate::expand::{ExpandError, expand};
use crate::node::{Footprint, Kind, Node};
use vox_art::palette::Palette;
use vox_core::generator::{
    AnchorKind, GroundPolicy, Template, TemplateRequest, template_from_cells,
};

/// Draws `request` from `recipe` (JSON text, world scale, `size` equal to the request's box).
/// `palette` names the materials the recipe may use, which are block names. `seed` makes the
/// recipe's random choices reproducible. Every problem is returned as a sentence, for the drawer to
/// read and try again.
pub fn draw_template(
    request: &TemplateRequest,
    name: &str,
    recipe: &str,
    palette: &Palette,
    seed: u64,
    ground: GroundPolicy,
) -> Result<Template, Vec<String>> {
    let sides = request.size.map(|s| u16::try_from(s).unwrap_or(0));
    let mut node = Node::new(1, Kind::House, Footprint::new([0, 0, 0], sides));
    node.recipe = Some(recipe.to_string());
    node.seed = seed;
    let cells = expand(&node, palette).map_err(|e| match e {
        ExpandError::Invalid(list) => list,
        ExpandError::TooBig { cells } => {
            vec![format!("the recipe builds {cells} blocks, over the cap")]
        }
    })?;
    if cells.is_empty() {
        return Err(vec!["the recipe builds nothing".into()]);
    }
    let solid: std::collections::HashSet<[i32; 3]> = cells.iter().map(|(at, _)| *at).collect();
    let blocked: Vec<String> = request
        .anchors
        .iter()
        .filter(|a| matches!(a.kind, AnchorKind::Door | AnchorKind::Corridor | AnchorKind::Spawn))
        .filter(|a| solid.contains(&a.at) || solid.contains(&[a.at[0], a.at[1] + 1, a.at[2]]))
        .map(|a| format!("the {:?} anchor {:?} at {:?} is blocked: its cell and the one above it must be air", a.kind, a.name, a.at))
        .collect();
    if !blocked.is_empty() {
        return Err(blocked);
    }
    template_from_cells(
        name,
        request.size,
        &cells,
        request.anchors.clone(),
        vec![request.tag.clone()],
        ground,
    )
    .map_err(|e| vec![e.0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::generator::{Anchor, Facing};

    const PALETTE: &str = r#"{ "version": 1, "materials": [
        { "name": "brick", "colours": [[150, 70, 50, 255]] },
        { "name": "wood", "colours": [[90, 50, 20, 255], [140, 90, 40, 255]] } ] }"#;
    /// A hollow brick box 10 by 6 by 8 with a gable roof and a door cut at x 4 to 5 in the front wall.
    const HOUSE: &str = r#"{ "version": 1, "scale": "world", "seed": 1, "size": [10, 12, 8], "ops": [
        { "box": { "from": [0, 0, 0], "to": [9, 5, 7], "mat": "brick", "tone": 0, "hollow": true } },
        { "roof": { "over": [0, 0, 9, 7], "at_y": 6, "style": "gable", "along_x": true, "mat": "wood", "tone": 0 } },
        { "cut": { "from": [4, 0, 0], "to": [5, 2, 0] } } ] }"#;

    fn request(door_at: [i32; 3]) -> TemplateRequest {
        TemplateRequest {
            generator: "city".into(),
            role: "house".into(),
            tag: "town_house".into(),
            size: [10, 12, 8],
            anchors: vec![Anchor {
                name: "front".into(),
                kind: AnchorKind::Door,
                at: door_at,
                facing: Facing::North,
            }],
            count: 3,
            about: "a house".into(),
        }
    }

    #[test]
    fn a_recipe_answers_a_request_with_a_checked_template() {
        let p = Palette::from_json(PALETTE).unwrap();
        let t = draw_template(
            &request([4, 0, 0]),
            "town_drawn",
            HOUSE,
            &p,
            7,
            GroundPolicy::Pad,
        )
        .unwrap();
        assert_eq!(
            (t.spec.size, t.spec.tags.clone(), t.spec.palette.len()),
            ([10, 12, 8], vec!["town_house".to_string()], 2)
        );
        assert_eq!(t.cells().len(), 482);
    }

    #[test]
    fn a_blocked_door_a_wrong_size_and_an_empty_recipe_are_refused_with_reasons() {
        let p = Palette::from_json(PALETTE).unwrap();
        // the door anchor in a wall
        let why =
            draw_template(&request([0, 1, 3]), "t", HOUSE, &p, 7, GroundPolicy::Pad).unwrap_err();
        assert!(why[0].contains("blocked"), "{why:?}");
        // a recipe for another size
        let mut small = request([4, 0, 0]);
        small.size = [8, 12, 8];
        assert!(
            draw_template(&small, "t", HOUSE, &p, 7, GroundPolicy::Pad).unwrap_err()[0]
                .contains("size")
        );
        // nothing built
        let none =
            r#"{ "version": 1, "scale": "world", "seed": 1, "size": [10, 12, 8], "ops": [] }"#;
        assert_eq!(
            draw_template(&request([4, 0, 0]), "t", none, &p, 7, GroundPolicy::Pad).unwrap_err(),
            vec!["the recipe builds nothing".to_string()]
        );
        // not JSON at all
        assert!(
            draw_template(
                &request([4, 0, 0]),
                "t",
                "make me a house",
                &p,
                7,
                GroundPolicy::Pad
            )
            .is_err()
        );
    }
}
