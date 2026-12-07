//! The circuit solver's view of a world and its rules (moved verbatim from world.rs, G2 B6).

use super::*;

/// The solver's view of a world: each block, its wetness and its charge, as the states hold them.
pub(super) struct CircuitView<'a> {
    pub(super) world: &'a vox_core::world::World,
}

impl circuit::Grid for CircuitView<'_> {
    fn block(&self, c: [i32; 3]) -> u16 {
        self.world.get(c)
    }
    fn wet(&self, c: [i32; 3]) -> u16 {
        self.world.state(c, Kind::Wet)
    }
    fn charged(&self, c: [i32; 3]) -> u16 {
        self.world.state(c, Kind::Charged)
    }
}

/// What one scan of the world finds for the circuit tick (`circuit_parts`), every list in cell order.
pub(super) struct CircuitScan {
    pub(super) sources: Vec<[i32; 3]>,
    pub(super) sinks: Vec<[i32; 3]>,
    /// plate cells: (cell, whether it is pressed, the id of its other state)
    pub(super) plates: Vec<([i32; 3], bool, u16)>,
    /// pressed button cells: (cell, the id of its released state)
    pub(super) buttons: Vec<([i32; 3], u16)>,
    pub(super) sensors: Vec<[i32; 3]>,
}

/// The circuits file a world reads when it has none: no parts.
pub(super) const NO_CIRCUITS: &str = r#"{"version": 1, "conducts_tag": "conducts", "parts": []}"#;

/// The circuit's rules for a world, and the palette ids the tick scans for (every part but
/// conductors, which nothing lists). `merged` is the base file with the signed packs' parts in
/// (`signed_packs::merged_circuits`), or None for `cfg.circuits_json` alone. A base file that does
/// not read is logged and the world runs with no parts, so a bad file cannot stop it. Parts from
/// packs that do not check refuse the open, since the pack's own parts would be lost silently.
/// `data/blocks.json` names no conducting blocks, so none is passed.
pub(super) fn circuit_rules_for(cfg: &Config, merged: Option<&str>) -> Result<(circuit::Rules, Vec<u16>), String> {
    let rules = match merged {
        Some(text) => circuit::Rules::from_json(text, &cfg.palette, &[])
            .map_err(|why| format!("{}: circuits: the packs' parts do not check: {why}", cfg.name))?,
        None => {
            let text = cfg.circuits_json.as_deref().unwrap_or(NO_CIRCUITS);
            circuit::Rules::from_json(text, &cfg.palette, &[]).unwrap_or_else(|why| {
                tracing::warn!("{}: circuits: {why}; the world runs with no circuit parts", cfg.name);
                circuit::Rules::from_json(NO_CIRCUITS, &[], &[]).expect("the empty circuits file reads")
            })
        }
    };
    let scan = (1..=cfg.palette.len())
        .filter_map(|i| u16::try_from(i).ok())
        .filter(|&id| rules.part(id).is_some_and(|p| !matches!(p.kind, circuit::PartKind::Conductor)))
        .collect();
    Ok((rules, scan))
}
