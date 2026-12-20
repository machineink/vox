//! The item messages ([`ToClient::Inventory`](super::ToClient::Inventory),
//! [`ToClient::Drops`](super::ToClient::Drops) and the item actions of
//! [`ToServer`](super::ToServer)) and the checks their receivers run. Part of [`super`], kept
//! apart for its size.

use serde::{Deserialize, Serialize};

/// Most stacks in one [`ToClient::Inventory`](super::ToClient::Inventory)'s bag. The receiver's cap: a longer bag is refused whole.
pub const MAX_BAG_STACKS: usize = 32;
/// Most changes in one [`ToClient::Drops`](super::ToClient::Drops). The receiver's cap: a longer list is refused whole.
pub const MAX_DROP_CHANGES: usize = 64;
/// Most equipped slots in one [`ToClient::Inventory`](super::ToClient::Inventory).
pub const MAX_EQUIPPED: usize = 16;
/// Longest item id, in bytes.
pub const MAX_ITEM_ID: usize = 32;

/// A stack of one kind of item in a player's bag.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ItemStack {
    pub id: String,
    pub count: u32,
}

/// A change to the items lying in the world. A drop is seen by the players near it; `drop` is its
/// id in this world.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum DropChange {
    /// a drop comes into view (or is made)
    Appear { drop: u32, item: String, count: u16, at: [f32; 3] },
    /// a drop was picked up, timed out or went out of view
    Gone { drop: u32 },
}

/// Whether an item id is well formed: 1 to [`MAX_ITEM_ID`] bytes of `[a-z0-9_]`. The receivers of
/// [`ToServer::EquipItem`](super::ToServer::EquipItem), `UseItem` and `DropItem` check their `item` with it.
pub fn sane_item_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ITEM_ID && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Whether a [`ToClient::Inventory`](super::ToClient::Inventory) is one to use: at most
/// [`MAX_BAG_STACKS`] stacks, each with a well formed id and a count above zero, and at most
/// [`MAX_EQUIPPED`] equipped items with well formed ids. (`coins` is any number.) One that fails is refused whole.
pub fn sane_inventory(bag: &[ItemStack], equipped: &[(u8, String)]) -> bool {
    bag.len() <= MAX_BAG_STACKS
        && bag.iter().all(|s| sane_item_id(&s.id) && s.count > 0)
        && equipped.len() <= MAX_EQUIPPED
        && equipped.iter().all(|(_, id)| sane_item_id(id))
}

/// Whether a [`ToClient::Drops`](super::ToClient::Drops) is one to use: at most
/// [`MAX_DROP_CHANGES`] changes, each `Appear` with a well formed item id, a count above zero
/// and finite coordinates. One that fails is refused whole.
pub fn sane_drops(v: &[DropChange]) -> bool {
    v.len() <= MAX_DROP_CHANGES
        && v.iter().all(|c| match c {
            DropChange::Appear { item, count, at, .. } => sane_item_id(item) && *count > 0 && at.iter().all(|x| x.is_finite()),
            DropChange::Gone { .. } => true,
        })
}
