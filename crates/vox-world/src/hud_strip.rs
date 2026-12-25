//! The strip down the right edge of the pixel HUD (docs/design/combat.md, items): the weapon in
//! your hand, the ammo you wear with how many are in the bag, up to four healing stacks and your
//! coins, from the bag the server last sent, so any view shows what you carry without a screen.
//! It is a column at the right edge, not a row along the bottom, so it stays clear of the centred
//! hotbar, its hearts and its hint row on a 1280 px screen. It shows only in a world with damage.
//! [`Action::QuickUse`] drinks the first healing item.
//! The server decides every use; this only shows the bag and asks.

use bevy::prelude::*;
use vox_core::gear::{Gearbook, Slot};
use vox_core::item::Items;

use crate::{
    client::WorldClient,
    hud::{FRAME, HudIdle},
    input::{
        Action, Actions, UiMode,
        hints::{Hint, HintStyle, hint_node, pixel_shadow},
    },
    items::{InventoryView, heals, name_of},
};

#[derive(Component)]
struct StripRoot;

/// One cell of the strip: 0 the weapon, 1 the ammo, then the potions, then the coins.
#[derive(Component)]
struct StripCell(usize);

/// The key hint for [`Action::QuickUse`], shown with the potions.
#[derive(Component)]
struct StripHint;

/// Most healing stacks the strip shows; the cells are the weapon, the ammo and these.
const STRIP_POTIONS: usize = 4;
/// The cell that holds the coins, after the potions.
const COIN_CELL: usize = 2 + STRIP_POTIONS;
const STRIP_CELLS: usize = COIN_CELL + 1;

/// The bag's items that heal, in bag order, one entry per item with the total held.
fn healing_stacks<'a>(inv: &'a InventoryView, gear: &Gearbook) -> Vec<(&'a str, u32)> {
    let mut out: Vec<(&str, u32)> = Vec::new();
    for s in inv.bag.iter().filter(|s| heals(gear, &s.id)) {
        match out.iter_mut().find(|(id, _)| *id == s.id) {
            Some((_, n)) => *n = n.saturating_add(s.count),
            None => out.push((&s.id, s.count)),
        }
    }
    out
}

/// What [`Action::QuickUse`] drinks: the first healing item in the bag.
pub fn first_potion<'a>(inv: &'a InventoryView, gear: &Gearbook) -> Option<&'a str> {
    healing_stacks(inv, gear).first().map(|(id, _)| *id)
}

/// The strip's cells as text, `None` for an empty one: the weapon in hand, the ammo worn with how
/// many are in the bag, then up to [`STRIP_POTIONS`] healing stacks with their counts, then the
/// coins.
pub fn strip_text(inv: &InventoryView, items: &Items, gear: &Gearbook) -> [Option<String>; STRIP_CELLS] {
    let name = |id: &str| name_of(items, id);
    let worn = |slot: Slot| inv.equipped.iter().find(|(c, _)| *c == slot.code()).map(|(_, id)| id.as_str());
    let held = |id: &str| inv.bag.iter().filter(|s| s.id == id).fold(0u32, |n, s| n.saturating_add(s.count));
    let mut cells: [Option<String>; STRIP_CELLS] = Default::default();
    cells[0] = worn(Slot::Weapon).map(name);
    cells[1] = worn(Slot::Ammo).map(|id| format!("{} x{}", name(id), held(id)));
    for (cell, (id, n)) in cells[2..COIN_CELL].iter_mut().zip(healing_stacks(inv, gear)) {
        *cell = Some(format!("{} x{n}", name(id)));
    }
    cells[COIN_CELL] = Some(format!("Coins: {}", inv.coins));
    cells
}

/// Whether the strip shows: while playing in a world with damage (the server has sent a health)
/// and a bag has arrived, not behind a menu or an idle-hidden HUD.
pub fn strip_visible(playing: bool, mode: &UiMode, idle_hidden: bool, damage: bool, has_bag: bool) -> bool {
    playing && *mode == UiMode::Game && !idle_hidden && damage && has_bag
}

/// Whether [`Action::QuickUse`] works now: the same rule as [`strip_visible`] without its HUD parts
/// (the key works while the HUD is idle-hidden): playing in the game view in a world with damage
/// (the server has sent a health), and the key went down this frame. The caller still needs a
/// bag with a healing item.
pub fn quick_use_allowed(playing: bool, mode: &UiMode, damage: bool, pressed: bool) -> bool {
    playing && *mode == UiMode::Game && damage && pressed
}

fn spawn_strip(mut commands: Commands, style: Res<HintStyle>) {
    let font = TextFont { font: style.font.clone().into(), font_size: bevy::text::FontSize::Px(16.0), ..default() };
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, right: Val::Px(14.0), bottom: Val::Px(14.0), flex_direction: FlexDirection::Column, align_items: AlignItems::End, row_gap: Val::Px(4.0), ..default() },
            Pickable::IGNORE,
            StripRoot,
            Visibility::Hidden,
        ))
        .with_children(|row| {
            for i in 0..STRIP_CELLS {
                row.spawn((
                    Text::new(""),
                    font.clone(),
                    TextColor(Color::srgb(0.98, 0.98, 1.0)),
                    pixel_shadow(),
                    Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)), border_radius: BorderRadius::all(Val::Px(6.0)), ..default() },
                    BackgroundColor(FRAME),
                    StripCell(i),
                    Pickable::IGNORE,
                    Visibility::Hidden,
                ));
            }
            row.spawn((hint_node(), Hint::new(Action::QuickUse), StripHint, Visibility::Hidden));
        });
}

/// What [`strip`] last worked out: the bag it was worked out from and the text of each cell, so a
/// frame with the same bag builds no strings.
#[derive(Default)]
struct StripCache {
    bag: Option<InventoryView>,
    text: [Option<String>; STRIP_CELLS],
}

/// The weapon, ammo, potions and coins you carry, down the right edge, from the bag the server
/// last sent. Each cell shows only while it has something in it. The text is rebuilt only when
/// the bag changes.
#[allow(clippy::type_complexity)]
fn strip(
    w: Res<WorldClient>,
    mode: Res<UiMode>,
    idle: Res<HudIdle>,
    mut cache: Local<StripCache>,
    mut root: Query<&mut Visibility, (With<StripRoot>, Without<StripCell>, Without<StripHint>)>,
    mut cells: Query<(&StripCell, &mut Text, &mut Visibility), Without<StripHint>>,
    mut hint: Query<&mut Visibility, (With<StripHint>, Without<StripCell>)>,
) {
    let playing = w.active() && w.ready && !w.watch;
    let inv = w.items.inventory.as_ref();
    let on = strip_visible(playing, &mode, idle.hidden, w.health.is_some(), inv.is_some());
    if cache.bag.as_ref() != inv {
        cache.bag = inv.cloned();
        cache.text = inv.map(|i| strip_text(i, crate::items::items(), crate::items::gearbook())).unwrap_or_default();
    }
    let text = &cache.text;
    for mut v in &mut root {
        set_if(&mut v, on);
    }
    for (cell, mut t, mut v) in &mut cells {
        let line = text.get(cell.0).and_then(|l| l.as_deref());
        set_if(&mut v, line.is_some());
        if let Some(l) = line.filter(|l| t.0 != *l) {
            t.0 = l.to_string();
        }
    }
    for mut v in &mut hint {
        set_if(&mut v, text[2].is_some());
    }
}

fn set_if(v: &mut Visibility, show: bool) {
    let want = if show { Visibility::Inherited } else { Visibility::Hidden };
    if *v != want {
        *v = want;
    }
}

/// Drinks the first healing potion in the bag when [`Action::QuickUse`] is pressed. The server
/// decides whether it works (a full heart row, an empty stack).
fn quick_use(actions: Res<Actions>, mode: Res<UiMode>, w: Res<WorldClient>) {
    let playing = w.active() && w.ready && !w.watch;
    if !quick_use_allowed(playing, &mode, w.health.is_some(), actions.just_pressed(Action::QuickUse)) {
        return;
    }
    if let Some(id) = w.items.inventory.as_ref().and_then(|i| first_potion(i, crate::items::gearbook())) {
        w.use_item(id);
    }
}

/// Draws the strip and reads the potion key.
pub struct StripPlugin;

impl Plugin for StripPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_strip).add_systems(Update, (strip, quick_use));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bag_view() -> InventoryView {
        use vox_core::wire::ItemStack;
        let stack = |id: &str, count| ItemStack { id: id.into(), count };
        InventoryView {
            coins: 0,
            bag: vec![stack("apple", 3), stack("healing_potion", 2), stack("arrow", 12), stack("healing_potion", 1)],
            equipped: vec![(Slot::Weapon.code(), "hunting_bow".into()), (Slot::Ammo.code(), "arrow".into())],
        }
    }

    #[test]
    fn hud_strip_text_names_the_weapon_the_ammo_count_and_the_potions() {
        let cells = strip_text(&bag_view(), crate::items::items(), crate::items::gearbook());
        assert_eq!(cells[0].as_deref(), Some("Hunting bow"));
        assert_eq!(cells[1].as_deref(), Some("Arrow x12"));
        assert_eq!(cells[2].as_deref(), Some("Healing potion x3"), "two stacks of one item are one cell");
        assert!(cells[3..COIN_CELL].iter().all(Option::is_none));
        assert_eq!(cells[COIN_CELL].as_deref(), Some("Coins: 0"));
    }

    #[test]
    fn hud_strip_text_is_empty_for_an_empty_bag() {
        let cells = strip_text(&InventoryView { coins: 12, ..default() }, crate::items::items(), crate::items::gearbook());
        assert!(cells[..COIN_CELL].iter().all(Option::is_none));
        assert_eq!(cells[COIN_CELL].as_deref(), Some("Coins: 12"));
    }

    #[test]
    fn hud_first_potion_is_the_first_healing_item_in_the_bag() {
        assert_eq!(first_potion(&bag_view(), crate::items::gearbook()), Some("healing_potion"));
        assert_eq!(first_potion(&InventoryView::default(), crate::items::gearbook()), None);
    }

    #[test]
    fn hud_strip_shows_only_in_a_world_with_damage_and_a_bag() {
        let g = UiMode::Game;
        assert!(strip_visible(true, &g, false, true, true));
        assert!(!strip_visible(true, &g, false, false, true), "no damage in this world");
        assert!(!strip_visible(true, &g, false, true, false), "no bag yet");
        assert!(!strip_visible(true, &UiMode::Menu, false, true, true));
        assert!(!strip_visible(true, &g, true, true, true));
        assert!(!strip_visible(false, &g, false, true, true));
    }

    #[test]
    fn hud_quick_use_needs_the_game_view_a_world_with_damage_and_the_key() {
        let g = UiMode::Game;
        assert!(quick_use_allowed(true, &g, true, true));
        assert!(!quick_use_allowed(true, &g, true, false), "key not pressed");
        assert!(!quick_use_allowed(true, &g, false, true), "no damage in this world");
        assert!(!quick_use_allowed(true, &UiMode::Menu, true, true), "behind a menu");
        assert!(!quick_use_allowed(false, &g, true, true), "not playing (watching, not ready)");
    }

    #[test]
    fn hud_strip_queries_do_not_conflict() {
        let mut world = World::new();
        let mut sys = IntoSystem::into_system(strip);
        sys.initialize(&mut world);
    }
}
