//! Block levels as sets: when a level becomes the show's set, read it, mesh it and put it in
//! place, with a sky behind.

use bevy::prelude::*;

use crate::blocks::{Blocks, LevelRoot, MeshPart, Meshes, PartMaterials, insert_part, level_path, load_level_world, mesh_world};

/// A level that just became the set: read it, mesh it, put it in place (with a sky behind).
pub fn build(
    blocks: Res<Blocks>,
    added: Query<(Entity, &LevelRoot), Added<LevelRoot>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut av: ResMut<crate::Avatar>,
    mut commands: Commands,
) {
    for (e, root) in &added {
        let Some(pal) = blocks.palette.as_ref() else {
            av.status = blocks.status.clone();
            continue;
        };
        let cells = level_path(&root.0)
            .ok_or_else(|| format!("no level called {}", root.0))
            .and_then(|p| std::fs::read_to_string(&p).map_err(|e| e.to_string()))
            // held as chunks, not a map of every block: levels are big at quarter-metre blocks
            .and_then(|t| load_level_world(&t, pal, None));
        let cells = match cells {
            Ok(c) => c,
            Err(err) => {
                crate::note!("[blocks] level {}: {err}", root.0);
                av.status = format!("Level {}: {err}", root.0);
                continue;
            }
        };
        let Meshes { opaque, glass: clear, water, flame } = mesh_world(&cells, pal, &blocks.rects, &blocks.materials);
        crate::note!("[blocks] level {}: {} blocks, {} faces", root.0, cells.count(), opaque.faces() + clear.faces() + water.faces());
        commands.entity(e).with_children(|c| {
            let parts = PartMaterials::of(&blocks);
            let mut solid = c.spawn(Name::new("level"));
            insert_part(&mut solid, &parts, &mut meshes, MeshPart::Solid, opaque);
            if clear.faces() > 0 {
                let mut e = c.spawn(Name::new("level glass"));
                insert_part(&mut e, &parts, &mut meshes, MeshPart::Glass, clear);
            }
            if water.faces() > 0 {
                let mut e = c.spawn(Name::new("level water"));
                insert_part(&mut e, &parts, &mut meshes, MeshPart::Water, water);
            }
            if flame.faces() > 0 {
                let mut e = c.spawn(Name::new("level fire"));
                insert_part(&mut e, &parts, &mut meshes, MeshPart::Flame, flame);
            }
            // a sky: a big gradient far behind, lit by nothing
            c.spawn((
                Mesh3d(meshes.add(crate::blocks::sky_mesh())),
                MeshMaterial3d(mats.add(StandardMaterial { unlit: true, base_color: Color::WHITE, ..default() })),
                Transform::from_xyz(0.0, 4.0, -30.0),
                crate::bevel::NoBevel,
                Name::new("sky"),
            ));
        });
    }
}

