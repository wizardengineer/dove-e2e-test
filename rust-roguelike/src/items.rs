//! Items, their effects and the player's inventory.

use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::core::{Map, Pos, Tile};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    HealthPotion,
    StrengthTonic,
    ScrollOfBlink,
    Gold,
}

impl ItemKind {
    /// Every kind that can lie on the dungeon floor.
    pub const ALL: [ItemKind; 4] = [
        ItemKind::HealthPotion,
        ItemKind::StrengthTonic,
        ItemKind::ScrollOfBlink,
        ItemKind::Gold,
    ];

    /// Kinds that go into the inventory when picked up.
    pub const CONSUMABLES: [ItemKind; 3] = [
        ItemKind::HealthPotion,
        ItemKind::StrengthTonic,
        ItemKind::ScrollOfBlink,
    ];

    pub fn glyph(self) -> char {
        match self {
            ItemKind::HealthPotion | ItemKind::StrengthTonic => '!',
            ItemKind::ScrollOfBlink => '?',
            ItemKind::Gold => '$',
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ItemKind::HealthPotion => "health potion",
            ItemKind::StrengthTonic => "strength tonic",
            ItemKind::ScrollOfBlink => "scroll of blink",
            ItemKind::Gold => "gold",
        }
    }

    /// One line shown in the inventory overlay.
    pub fn description(self) -> &'static str {
        match self {
            ItemKind::HealthPotion => "Restores 8 HP.",
            ItemKind::StrengthTonic => "Permanently raises attack by 1.",
            ItemKind::ScrollOfBlink => "Teleports you to a random spot.",
            ItemKind::Gold => "A handful of coins.",
        }
    }

    pub fn is_consumable(self) -> bool {
        !matches!(self, ItemKind::Gold)
    }
}

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub pos: Pos,
    pub kind: ItemKind,
}

impl Item {
    pub fn new(kind: ItemKind, pos: Pos) -> Self {
        Self { pos, kind }
    }
}

/// How many items a level of `depth` holds.
fn item_count(depth: u32) -> usize {
    2 + depth.min(4) as usize
}

/// A weighted item kind: 40% health potions, 30% gold, 15% tonics, 15% scrolls.
fn random_kind(rng: &mut ChaCha8Rng) -> ItemKind {
    let roll: u32 = rng.gen_range(0..100);
    match roll {
        0..=39 => ItemKind::HealthPotion,
        40..=69 => ItemKind::Gold,
        70..=84 => ItemKind::StrengthTonic,
        _ => ItemKind::ScrollOfBlink,
    }
}

/// Places a level's items.
///
/// Contract: `2 + depth.min(4)` items, never starting within 4 tiles
/// (Chebyshev) of `avoid`, never on `Tile::StairsDown`, never two on the same
/// tile. The mix is roughly 40% health potions, 30% gold, 15% strength tonics
/// and 15% scrolls of blink.
pub fn spawn(map: &Map, avoid: Pos, depth: u32, rng: &mut ChaCha8Rng) -> Vec<Item> {
    let mut candidates: Vec<Pos> = map
        .floor_positions()
        .into_iter()
        .filter(|pos| map.get(*pos) == Some(Tile::Floor))
        .filter(|pos| pos.chebyshev(avoid) >= 4)
        .collect();

    let wanted = item_count(depth).min(candidates.len());
    let mut items = Vec::with_capacity(wanted);

    for _ in 0..wanted {
        let index = rng.gen_range(0..candidates.len());
        let pos = candidates.swap_remove(index);
        items.push(Item::new(random_kind(rng), pos));
    }

    items
}

/// The player's backpack. Gold is tracked separately and never goes in here.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Inventory {
    pub items: Vec<ItemKind>,
}

impl Inventory {
    /// Adds a consumable; returns false when `kind` is not a consumable.
    pub fn add(&mut self, kind: ItemKind) -> bool {
        if !kind.is_consumable() {
            return false;
        }
        self.items.push(kind);
        true
    }

    /// Removes and returns the item at `index` (0-based).
    pub fn remove(&mut self, index: usize) -> Option<ItemKind> {
        if index < self.items.len() {
            Some(self.items.remove(index))
        } else {
            None
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;

    use super::*;
    use crate::core::{MAP_H, MAP_W};

    fn open_map() -> Map {
        let mut map = Map::new(MAP_W, MAP_H);
        for tile in map.tiles.iter_mut() {
            *tile = Tile::Floor;
        }
        map
    }

    fn rng(seed: u64) -> ChaCha8Rng {
        ChaCha8Rng::seed_from_u64(seed)
    }

    #[test]
    fn glyphs_names_and_descriptions_match_the_contract() {
        assert_eq!(ItemKind::HealthPotion.glyph(), '!');
        assert_eq!(ItemKind::StrengthTonic.glyph(), '!');
        assert_eq!(ItemKind::ScrollOfBlink.glyph(), '?');
        assert_eq!(ItemKind::Gold.glyph(), '$');

        assert_eq!(ItemKind::HealthPotion.name(), "health potion");
        assert_eq!(ItemKind::StrengthTonic.name(), "strength tonic");
        assert_eq!(ItemKind::ScrollOfBlink.name(), "scroll of blink");
        assert_eq!(ItemKind::Gold.name(), "gold");

        assert_eq!(ItemKind::HealthPotion.description(), "Restores 8 HP.");
        assert_eq!(
            ItemKind::StrengthTonic.description(),
            "Permanently raises attack by 1."
        );
        assert_eq!(
            ItemKind::ScrollOfBlink.description(),
            "Teleports you to a random spot."
        );
        assert_eq!(ItemKind::Gold.description(), "A handful of coins.");
    }

    #[test]
    fn only_consumables_are_consumable() {
        assert!(!ItemKind::Gold.is_consumable());
        for kind in ItemKind::CONSUMABLES {
            assert!(kind.is_consumable());
        }
    }

    #[test]
    fn inventory_add_accepts_consumables_only() {
        let mut inventory = Inventory::default();
        assert!(inventory.add(ItemKind::HealthPotion));
        assert!(inventory.add(ItemKind::ScrollOfBlink));
        assert!(!inventory.add(ItemKind::Gold));
        assert_eq!(inventory.len(), 2);
        assert!(!inventory.is_empty());
        assert_eq!(
            inventory.items,
            vec![ItemKind::HealthPotion, ItemKind::ScrollOfBlink]
        );
    }

    #[test]
    fn inventory_remove_is_bounds_checked() {
        let mut inventory = Inventory::default();
        assert_eq!(inventory.remove(0), None);

        inventory.add(ItemKind::HealthPotion);
        inventory.add(ItemKind::StrengthTonic);
        assert_eq!(inventory.remove(0), Some(ItemKind::HealthPotion));
        assert_eq!(inventory.len(), 1);
        assert_eq!(inventory.remove(1), None);
        assert_eq!(inventory.remove(0), Some(ItemKind::StrengthTonic));
        assert!(inventory.is_empty());
    }

    #[test]
    fn item_new_keeps_kind_and_pos() {
        let item = Item::new(ItemKind::Gold, Pos::new(3, 4));
        assert_eq!(item.kind, ItemKind::Gold);
        assert_eq!(item.pos, Pos::new(3, 4));
    }

    #[test]
    fn spawn_count_follows_depth() {
        let map = open_map();
        for depth in 1..=20u32 {
            let mut rng = rng(depth as u64);
            let items = spawn(&map, Pos::new(1, 1), depth, &mut rng);
            assert_eq!(items.len(), 2 + depth.min(4) as usize, "depth {depth}");
        }
    }

    #[test]
    fn spawn_respects_distance_stairs_and_uniqueness() {
        let mut map = open_map();
        map.set(Pos::new(40, 12), Tile::StairsDown);
        let avoid = Pos::new(10, 10);
        for seed in 0..20u64 {
            let mut rng = rng(seed);
            let items = spawn(&map, avoid, 6, &mut rng);
            assert_eq!(items.len(), 6);

            let mut seen = std::collections::HashSet::new();
            for item in &items {
                assert!(item.pos.chebyshev(avoid) >= 4, "item too close: {:?}", item.pos);
                assert_eq!(map.get(item.pos), Some(Tile::Floor));
                assert_ne!(map.get(item.pos), Some(Tile::StairsDown));
                assert!(seen.insert(item.pos), "duplicate tile {:?}", item.pos);
            }
        }
    }

    #[test]
    fn spawn_is_deterministic_for_a_seed() {
        let map = open_map();
        let first = spawn(&map, Pos::new(1, 1), 5, &mut rng(42));
        let second = spawn(&map, Pos::new(1, 1), 5, &mut rng(42));
        assert_eq!(first.len(), second.len());
        for (a, b) in first.iter().zip(second.iter()) {
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.kind, b.kind);
        }
    }

    #[test]
    fn spawn_mix_is_roughly_the_documented_distribution() {
        let map = open_map();
        let mut potions = 0usize;
        let mut gold = 0usize;
        let mut tonics = 0usize;
        let mut scrolls = 0usize;
        let mut total = 0usize;

        for seed in 0..100u64 {
            let items = spawn(&map, Pos::new(1, 1), 10, &mut rng(seed));
            for item in &items {
                total += 1;
                match item.kind {
                    ItemKind::HealthPotion => potions += 1,
                    ItemKind::StrengthTonic => tonics += 1,
                    ItemKind::ScrollOfBlink => scrolls += 1,
                    ItemKind::Gold => gold += 1,
                }
            }
        }

        assert!(total > 500);
        assert!(potions > gold && gold > tonics);
        assert!(potions > total * 3 / 10, "potions: {potions} of {total}");
        assert!(scrolls < total / 4, "scrolls: {scrolls} of {total}");
        assert!(tonics > 0 && scrolls > 0);
    }

    #[test]
    fn spawn_without_room_yields_nothing() {
        let map = Map::new(MAP_W, MAP_H);
        let items = spawn(&map, Pos::new(1, 1), 10, &mut rng(1));
        assert!(items.is_empty());
    }
}
