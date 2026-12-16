//! The server's state changes and a chunk's arriving states, as the client takes them in: which
//! changes the confirmed view keeps, the fire lights a burning cell gets, and whether a chunk's
//! states must be meshed again.

use super::*;

/// Apply the server's state changes to the confirmed world. A change is kept only when its chunk is
/// held: a state for a chunk this client doesn't hold has nothing to sit on, and the chunk's own
/// states come with the chunk when it arrives. A cell past the world's bounds is kept too: on a
/// planet tile the ground there is the neighbouring tile's, streamed and drawn like the rest (the
/// server refuses edits there, not the states). Returns each kept change as (cell, kind, value
/// before, value after); a kind this build doesn't know is skipped.
pub(super) fn apply_state_changes(view: &mut View, changes: &[vox_core::state::StateChange]) -> Vec<(vox_core::world::Cell, vox_core::state::Kind, u16, u16)> {
    let mut applied = Vec::new();
    for ch in changes {
        let Some(kind) = vox_core::state::Kind::from_u8(ch.kind) else { continue };
        if view.confirmed.chunk(ChunkKey::of(ch.cell)).is_none() {
            continue;
        }
        let old = view.confirmed.state(ch.cell, kind);
        view.confirmed.apply_state_change(ch);
        applied.push((ch.cell, kind, old, view.confirmed.state(ch.cell, kind)));
    }
    applied
}

/// A cell's light for its burning state: a fire light while it burns; put out, the light its block
/// is (`block_light`, none for a plain block), so a lamp stays one.
pub(super) fn set_burning_light(lights: &mut HashMap<[i32; 3], LightKind>, cell: vox_core::world::Cell, burning: bool, block_light: Option<LightKind>) {
    lights.remove(&cell);
    if burning {
        lights.insert(cell, LightKind::Fire);
    } else if let Some(k) = block_light {
        lights.insert(cell, k);
    }
}

/// Whether any of these applied changes is a burning state.
pub(super) fn burns_in(applied: &[(vox_core::world::Cell, vox_core::state::Kind, u16, u16)]) -> bool {
    applied.iter().any(|&(_, kind, _, _)| kind == vox_core::state::Kind::Burning)
}

/// What a chunk's arriving states mean: its burning cells (the fire lights) and whether its mesh
/// must show them (any char, snow, wet or charged).
pub(super) fn arrival_marks(s: &vox_core::state::ChunkStates, key: ChunkKey) -> (Vec<vox_core::world::Cell>, bool) {
    let mut fire = Vec::new();
    let mut remesh = false;
    for (idx, kind, value) in s.iter() {
        match kind {
            vox_core::state::Kind::Burning if value > 0 => fire.push(crate::fire_draw::cell_of(key, idx)),
            vox_core::state::Kind::Char | vox_core::state::Kind::Snow | vox_core::state::Kind::Wet | vox_core::state::Kind::Charged if value > 0 => remesh = true,
            _ => {}
        }
    }
    (fire, remesh)
}
