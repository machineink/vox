//! The world's block ids as this app's: the palette map a Welcome or a pack change builds, and
//! which ids are liquid and how full each water block is. Moved out of `client/mod.rs` as is.

/// The map from server ids to this app's palette ids (index 0 is air). A base name this app
/// lacks falls back to stone, as it always has. A hole, and a pack block this palette lacks, take
/// the missing block, so a pack block is never drawn as stone; stone stands in only for
/// a palette with no missing block (the base set).
pub(super) fn remap_of(names: &[String], local: &crate::blocks::Palette) -> Vec<u16> {
    // one index for the whole list: `Palette::id` scans every def, and a world with packs has up
    // to about 16k names (this runs on the main thread in the browser)
    let index = local.index();
    let stone = index.get("stone").copied().unwrap_or(1);
    let missing = local.missing().unwrap_or(stone);
    let id = |n: &String| {
        if n.is_empty() {
            return missing;
        }
        index.get(n.as_str()).copied().unwrap_or(if n.contains(':') { missing } else { stone })
    };
    std::iter::once(0).chain(names.iter().map(id)).collect()
}

/// Which server ids are liquid or flame, by id (index 0 is air).
pub(super) fn liquid_of(names: &[String], local: &crate::blocks::Palette) -> Vec<bool> {
    let index = local.index();
    std::iter::once(false)
        .chain(names.iter().map(|n| index.get(n.as_str()).and_then(|i| local.def(*i)).is_some_and(|d| d.liquid || d.flame)))
        .collect()
}

/// Each server id's water level, by id (index 0 is air); see [`WorldClient::water_level`].
pub(super) fn water_level_of(names: &[String], local: &crate::blocks::Palette) -> Vec<u8> {
    let index = local.index();
    std::iter::once(0)
        .chain(names.iter().map(|n| index.get(n.as_str()).and_then(|i| local.def(*i)).map_or(0, crate::blocks::water_level)))
        .collect()
}

/// The world's palette ids as this app's ids, by name, with air (0) first. A name this app does
/// not have becomes stone, so the block shows up instead of vanishing.
#[cfg(test)]
pub(crate) fn remap_palette(local: &crate::blocks::Palette, names: &[String]) -> Vec<u16> {
    remap_of(names, local)
}
