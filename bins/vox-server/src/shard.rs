//! Which worlds a shard of a `vox-host` serves, as the world server sees them: a `vox-host` started
//! with `--shard n --shards N` holds only the worlds `vox_core::shard::shard_of` places on `n`, so a
//! neighbour on another shard is not dialled here (`neighbours::plan`) and its edges are not read from
//! this host's files (`read_offline`). Without a shard every world is ours.

/// A host's shard: `(n, N, R)`, this shard's number, the shard count and the region size in tiles
/// (`vox_core::shard::shard_of`). None: not sharded.
pub type Shard = (u32, u32, u32);

/// Is the world `id` one this host's shard holds? Always true when not sharded.
pub(crate) fn owned(id: &str, shard: Option<Shard>) -> bool {
    match shard {
        None => true,
        Some((n, shards, region)) => vox_core::shard::shard_of(id, shards, region) == n,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neighbours::{Target, plan};

    /// A tile id that `shard_of` places on `shard` (out of two, with regions of 16 tiles).
    fn tile_on(shard: u32) -> String {
        (0..64)
            .flat_map(|i| (0..64).map(move |j| format!("atlas-home-{i}-{j}")))
            .find(|id| vox_core::shard::shard_of(id, 2, 16) == shard)
            .expect("a tile on that shard")
    }

    #[test]
    fn unsharded_owns_everything() {
        assert!(owned("yard", None));
        assert!(owned(&tile_on(1), None));
    }

    #[test]
    fn a_shard_owns_only_its_own_worlds() {
        let (mine, theirs) = (tile_on(1), tile_on(0));
        assert!(owned(&mine, Some((1, 2, 16))));
        assert!(!owned(&theirs, Some((1, 2, 16))));
    }

    /// A neighbour on another shard gets no link target, and so is not dialled from here; one on
    /// this shard is still planned.
    #[test]
    fn plan_leaves_out_a_foreign_neighbour() {
        let (mine, theirs) = (tile_on(1), tile_on(0));
        let tiles = vec![mine.clone(), theirs.clone()];
        let shard = Some((1, 2, 16));
        let got = plan(&tiles, &[], "ws://127.0.0.1:7790", true, shard);
        assert_eq!(got, vec![Target { id: Some(mine.clone()), status: None, link: format!("ws://127.0.0.1:7790/w/{mine}/link") }]);
        // the same tiles with no shard: both are planned, as before
        assert_eq!(plan(&tiles, &[], "ws://127.0.0.1:7790", true, None).len(), 2);
        // a doorway to a world on another shard is left out too: `yard` is not a tile, so shard 0
        let urls = vec!["/w/yard/ws".to_string()];
        assert!(plan(&[], &urls, "ws://127.0.0.1:7790", true, shard).is_empty());
        assert_eq!(plan(&[], &urls, "ws://127.0.0.1:7790", true, None).len(), 1);
    }
}
