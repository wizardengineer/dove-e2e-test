//! Monsters: kinds, stats and a simple chase AI.

use std::collections::HashSet;

use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::core::{Dir, Map, Pos};

/// How many tiles a monster keeps between itself and `avoid` when spawning.
const MIN_SPAWN_DISTANCE: i32 = 6;
/// Chance that a sleeping monster shuffles to a neighbouring tile.
const WANDER_CHANCE: f64 = 0.25;
/// Spawn weight of each kind on the first level, weakest first.
const KIND_BASE_WEIGHT: [i32; 4] = [8, 4, 2, 1];
/// How much each kind's spawn weight grows per level of depth.
const KIND_GROWTH: [i32; 4] = [0, 1, 2, 3];

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MonsterKind {
    Rat,
    Goblin,
    Orc,
    Troll,
}

impl MonsterKind {
    /// Every kind, weakest first.
    pub const ALL: [MonsterKind; 4] = [
        MonsterKind::Rat,
        MonsterKind::Goblin,
        MonsterKind::Orc,
        MonsterKind::Troll,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MonsterKind::Rat => "rat",
            MonsterKind::Goblin => "goblin",
            MonsterKind::Orc => "orc",
            MonsterKind::Troll => "troll",
        }
    }

    pub fn glyph(self) -> char {
        match self {
            MonsterKind::Rat => 'r',
            MonsterKind::Goblin => 'g',
            MonsterKind::Orc => 'o',
            MonsterKind::Troll => 'T',
        }
    }

    /// Hit points at full health.
    pub fn base_hp(self) -> i32 {
        match self {
            MonsterKind::Rat => 3,
            MonsterKind::Goblin => 6,
            MonsterKind::Orc => 9,
            MonsterKind::Troll => 15,
        }
    }

    /// Attack power.
    pub fn base_attack(self) -> i32 {
        match self {
            MonsterKind::Rat => 1,
            MonsterKind::Goblin => 2,
            MonsterKind::Orc => 3,
            MonsterKind::Troll => 5,
        }
    }
}

/// Spawn weights of the four kinds at `depth`, weakest first.
fn kind_weights(depth: u32) -> [i32; 4] {
    // A depth this large is unreachable in play; capping it keeps the numbers
    // well inside `i32`.
    let depth = depth.min(50) as i32;
    std::array::from_fn(|kind| KIND_BASE_WEIGHT[kind] + depth * KIND_GROWTH[kind])
}

/// Picks a kind, stronger ones becoming more likely as `depth` grows.
fn kind_for_depth(depth: u32, rng: &mut ChaCha8Rng) -> MonsterKind {
    let weights = kind_weights(depth);
    let total: i32 = weights.iter().sum();
    let mut roll = rng.gen_range(0..total);
    for (kind, weight) in MonsterKind::ALL.iter().zip(weights.iter()) {
        if roll < *weight {
            return *kind;
        }
        roll -= weight;
    }
    *MonsterKind::ALL.last().unwrap_or(&MonsterKind::Rat)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Monster {
    pub pos: Pos,
    pub kind: MonsterKind,
    pub hp: i32,
    pub max_hp: i32,
    pub attack: i32,
    /// Set once the monster has seen the player; it keeps chasing afterwards.
    pub awake: bool,
}

impl Monster {
    /// A monster of `kind` at full health.
    pub fn new(kind: MonsterKind, pos: Pos) -> Self {
        let hp = kind.base_hp();
        Self {
            pos,
            kind,
            hp,
            max_hp: hp,
            attack: kind.base_attack(),
            awake: false,
        }
    }

    pub fn name(&self) -> &'static str {
        self.kind.name()
    }

    pub fn glyph(&self) -> char {
        self.kind.glyph()
    }

    pub fn is_dead(&self) -> bool {
        self.hp <= 0
    }

    /// Applies damage; hit points never drop below zero.
    pub fn take_damage(&mut self, damage: i32) {
        self.hp = (self.hp - damage.max(0)).max(0);
    }
}

/// Places a level's monsters.
///
/// Contract: `3 + depth.min(7)` monsters, never starting within 6 tiles
/// (Chebyshev) of `avoid`, never on `Tile::StairsDown`, never two on the same
/// tile, and stronger kinds become more likely with depth. All start asleep.
pub fn spawn(map: &Map, avoid: Pos, depth: u32, rng: &mut ChaCha8Rng) -> Vec<Monster> {
    let count = 3 + depth.min(7) as usize;
    // `floor_positions` holds no stairs, so nothing can land on them.
    let mut candidates: Vec<Pos> = map
        .floor_positions()
        .into_iter()
        .filter(|pos| pos.chebyshev(avoid) >= MIN_SPAWN_DISTANCE)
        .collect();

    let mut monsters = Vec::with_capacity(count);
    for _ in 0..count {
        if candidates.is_empty() {
            break;
        }
        let index = rng.gen_range(0..candidates.len());
        let pos = candidates.swap_remove(index);
        monsters.push(Monster::new(kind_for_depth(depth, rng), pos));
    }
    monsters
}

/// What a monster does in one turn.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Move(Pos),
    Attack,
    Wait,
}

/// The eight tiles around `pos`.
fn neighbours(pos: Pos) -> impl Iterator<Item = Pos> {
    Dir::ALL.into_iter().map(move |dir| {
        let (dx, dy) = dir.delta();
        pos.offset(dx, dy)
    })
}

/// Decides a monster's action.
///
/// `visible` is the player's field of view mask (indexed by `Map::idx`).
/// A sleeping monster never attacks: it may wander one step or wait. An awake
/// monster attacks when adjacent to the player and otherwise steps towards the
/// player along a walkable, unoccupied tile. `occupied` holds every monster's
/// tile plus the player's.
pub fn choose_action(
    monster: &Monster,
    player: Pos,
    map: &Map,
    visible: &[bool],
    occupied: &HashSet<Pos>,
    rng: &mut ChaCha8Rng,
) -> Action {
    // The mask is the player's field of view: a monster whose own tile is lit
    // is in sight, which wakes it even before the game marked it awake.
    let monster_in_view = map
        .idx(monster.pos)
        .and_then(|index| visible.get(index).copied())
        .unwrap_or(false);
    let awake = monster.awake || monster_in_view;

    let free = |pos: Pos| pos != player && map.is_walkable(pos) && !occupied.contains(&pos);

    if awake {
        if monster.pos.chebyshev(player) <= 1 {
            return Action::Attack;
        }
        let distance = monster.pos.chebyshev(player);
        let steps: Vec<Pos> = neighbours(monster.pos)
            .filter(|&pos| pos.chebyshev(player) < distance && free(pos))
            .collect();
        if steps.is_empty() {
            return Action::Wait;
        }
        let index = rng.gen_range(0..steps.len());
        return Action::Move(steps[index]);
    }

    // Asleep and unable to see the player: it may shuffle about, never attack.
    let steps: Vec<Pos> = neighbours(monster.pos).filter(|&pos| free(pos)).collect();
    if steps.is_empty() || !rng.gen_bool(WANDER_CHANCE) {
        return Action::Wait;
    }
    let index = rng.gen_range(0..steps.len());
    Action::Move(steps[index])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Tile;
    use rand::SeedableRng;

    fn open_map(width: i32, height: i32) -> Map {
        let mut map = Map::new(width, height);
        for y in 0..height {
            for x in 0..width {
                map.set(Pos::new(x, y), Tile::Floor);
            }
        }
        map
    }

    fn unseen(map: &Map) -> Vec<bool> {
        vec![false; map.tiles.len()]
    }

    fn seen(map: &Map, pos: Pos) -> Vec<bool> {
        let mut mask = unseen(map);
        if let Some(index) = map.idx(pos) {
            mask[index] = true;
        }
        mask
    }

    fn occupied(monster: Pos, player: Pos) -> HashSet<Pos> {
        let mut set = HashSet::new();
        set.insert(monster);
        set.insert(player);
        set
    }

    #[test]
    fn kinds_carry_their_own_stats() {
        let expected = [
            (MonsterKind::Rat, "rat", 'r', 3, 1),
            (MonsterKind::Goblin, "goblin", 'g', 6, 2),
            (MonsterKind::Orc, "orc", 'o', 9, 3),
            (MonsterKind::Troll, "troll", 'T', 15, 5),
        ];

        assert_eq!(
            MonsterKind::ALL,
            [expected[0].0, expected[1].0, expected[2].0, expected[3].0]
        );

        for (kind, name, glyph, hp, attack) in expected {
            assert_eq!(kind.name(), name);
            assert_eq!(kind.glyph(), glyph);
            assert_eq!(kind.base_hp(), hp);
            assert_eq!(kind.base_attack(), attack);
        }

        let names: HashSet<&str> = MonsterKind::ALL.iter().map(|kind| kind.name()).collect();
        let glyphs: HashSet<char> = MonsterKind::ALL.iter().map(|kind| kind.glyph()).collect();
        let hits: HashSet<i32> = MonsterKind::ALL.iter().map(|kind| kind.base_hp()).collect();
        let attacks: HashSet<i32> = MonsterKind::ALL.iter().map(|kind| kind.base_attack()).collect();
        assert_eq!(names.len(), 4);
        assert_eq!(glyphs.len(), 4);
        assert_eq!(hits.len(), 4);
        assert_eq!(attacks.len(), 4);
    }

    #[test]
    fn a_new_monster_has_full_health_and_sleeps() {
        for kind in MonsterKind::ALL {
            let monster = Monster::new(kind, Pos::new(3, 4));
            assert_eq!(monster.pos, Pos::new(3, 4));
            assert_eq!(monster.hp, kind.base_hp());
            assert_eq!(monster.max_hp, kind.base_hp());
            assert_eq!(monster.attack, kind.base_attack());
            assert!(!monster.awake);
            assert!(!monster.is_dead());
            assert_eq!(monster.name(), kind.name());
            assert_eq!(monster.glyph(), kind.glyph());
        }
    }

    #[test]
    fn damage_never_pushes_health_below_zero() {
        let mut monster = Monster::new(MonsterKind::Rat, Pos::new(0, 0));
        monster.take_damage(1);
        assert_eq!(monster.hp, 2);
        assert!(!monster.is_dead());
        monster.take_damage(2);
        assert_eq!(monster.hp, 0);
        assert!(monster.is_dead());
        monster.take_damage(10);
        assert_eq!(monster.hp, 0);
        assert!(monster.is_dead());

        // A troll survives a hit that kills a rat.
        let mut troll = Monster::new(MonsterKind::Troll, Pos::new(0, 0));
        troll.take_damage(14);
        assert_eq!(troll.hp, 1);
        assert!(!troll.is_dead());
    }

    #[test]
    fn spawn_places_the_documented_number() {
        let mut map = open_map(40, 25);
        map.set(Pos::new(38, 23), Tile::StairsDown);
        let avoid = Pos::new(2, 2);

        for depth in [1u32, 5, 12] {
            for seed in 0..5u64 {
                let mut rng = ChaCha8Rng::seed_from_u64(seed);
                let monsters = spawn(&map, avoid, depth, &mut rng);
                let expected = 3 + depth.min(7) as usize;
                assert_eq!(monsters.len(), expected, "depth {depth} seed {seed}");
            }
        }
    }

    #[test]
    fn spawn_keeps_its_promises() {
        let mut map = open_map(40, 25);
        let stairs = Pos::new(30, 20);
        map.set(stairs, Tile::StairsDown);
        let avoid = Pos::new(4, 4);

        for depth in [1u32, 5] {
            for seed in 0..5u64 {
                let mut rng = ChaCha8Rng::seed_from_u64(seed);
                let monsters = spawn(&map, avoid, depth, &mut rng);
                let mut taken = HashSet::new();

                for monster in &monsters {
                    let pos = monster.pos;
                    assert!(map.is_walkable(pos), "depth {depth} seed {seed}: {pos:?}");
                    assert_ne!(map.get(pos), Some(Tile::StairsDown));
                    assert!(
                        pos.chebyshev(avoid) >= 6,
                        "depth {depth} seed {seed}: {pos:?} is too close to {avoid:?}"
                    );
                    assert!(taken.insert(pos), "{pos:?} holds two monsters");
                    assert!(!monster.awake);
                    assert_eq!(monster.hp, monster.kind.base_hp());
                    assert_eq!(monster.attack, monster.kind.base_attack());
                }
            }
        }
    }

    #[test]
    fn spawn_is_deterministic_for_a_seed() {
        let map = open_map(40, 25);
        let avoid = Pos::new(2, 2);

        let mut first_rng = ChaCha8Rng::seed_from_u64(99);
        let first = spawn(&map, avoid, 4, &mut first_rng);
        let mut second_rng = ChaCha8Rng::seed_from_u64(99);
        let second = spawn(&map, avoid, 4, &mut second_rng);

        assert_eq!(first.len(), second.len());
        for (a, b) in first.iter().zip(second.iter()) {
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.kind, b.kind);
        }

        // A different seed gives a different level population.
        let mut third_rng = ChaCha8Rng::seed_from_u64(100);
        let third = spawn(&map, avoid, 4, &mut third_rng);
        assert!(first
            .iter()
            .zip(third.iter())
            .any(|(a, b)| a.pos != b.pos || a.kind != b.kind));
    }

    #[test]
    fn deeper_levels_favour_stronger_kinds() {
        // Expected kind tier (0 rat .. 3 troll) of a spawn on each depth.
        let expected_tier = |depth: u32| {
            let weights = kind_weights(depth);
            let total: i32 = weights.iter().sum();
            let weighted: i32 = weights
                .iter()
                .enumerate()
                .map(|(tier, weight)| tier as i32 * weight)
                .sum();
            f64::from(weighted) / f64::from(total)
        };

        let mut last = expected_tier(1);
        for depth in [2u32, 3, 5, 10, 25] {
            let tier = expected_tier(depth);
            assert!(tier > last, "depth {depth} should be tougher than {}", depth - 1);
            last = tier;
        }

        // No kind ever becomes less likely than on the first level.
        let first = kind_weights(1);
        for depth in [2u32, 5, 10, 25] {
            let weights = kind_weights(depth);
            for (kind, (now, then)) in weights.iter().zip(first.iter()).enumerate() {
                assert!(now >= then, "kind {kind} got rarer at depth {depth}");
            }
        }
    }

    #[test]
    fn awake_monster_adjacent_to_the_player_attacks() {
        let map = open_map(20, 20);
        let player = Pos::new(6, 6);
        let mut rng = ChaCha8Rng::seed_from_u64(1);

        for offset in [Pos::new(1, 0), Pos::new(-1, 1), Pos::new(0, -1), Pos::new(-1, -1)] {
            let pos = Pos::new(player.x + offset.x, player.y + offset.y);
            let mut monster = Monster::new(MonsterKind::Goblin, pos);
            monster.awake = true;
            assert_eq!(
                choose_action(&monster, player, &map, &unseen(&map), &occupied(pos, player), &mut rng),
                Action::Attack
            );
        }
    }

    #[test]
    fn seeing_only_the_players_tile_does_not_wake_a_monster() {
        let map = open_map(20, 20);
        let player = Pos::new(6, 6);
        let pos = Pos::new(7, 7);
        let monster = Monster::new(MonsterKind::Orc, pos);
        let action = choose_action(
            &monster,
            player,
            &map,
            &seen(&map, player),
            &occupied(pos, player),
            &mut ChaCha8Rng::seed_from_u64(4),
        );
        assert_ne!(action, Action::Attack, "a sleeping monster must not attack");
    }

    #[test]
    fn a_monster_that_sees_the_player_wakes_up() {
        let map = open_map(20, 20);
        let player = Pos::new(6, 6);
        let pos = Pos::new(7, 7);
        let monster = Monster::new(MonsterKind::Orc, pos);
        assert!(!monster.awake);
        let action = choose_action(
            &monster,
            player,
            &map,
            &seen(&map, pos),
            &occupied(pos, player),
            &mut ChaCha8Rng::seed_from_u64(2),
        );
        assert_eq!(action, Action::Attack);
    }

    #[test]
    fn an_awake_monster_steps_closer() {
        let map = open_map(30, 30);
        let player = Pos::new(20, 20);
        let mut rng = ChaCha8Rng::seed_from_u64(3);

        for start in [Pos::new(4, 4), Pos::new(20, 10), Pos::new(26, 26), Pos::new(9, 20)] {
            let mut monster = Monster::new(MonsterKind::Rat, start);
            monster.awake = true;
            let action = choose_action(
                &monster,
                player,
                &map,
                &unseen(&map),
                &occupied(start, player),
                &mut rng,
            );
            match action {
                Action::Move(target) => {
                    assert!(map.is_walkable(target));
                    assert!(target.chebyshev(start) == 1);
                    assert!(
                        target.chebyshev(player) < start.chebyshev(player),
                        "{target:?} is not closer to the player than {start:?}"
                    );
                    assert_ne!(target, player);
                }
                other => panic!("expected a step towards the player, got {other:?}"),
            }
        }
    }

    #[test]
    fn a_boxed_in_monster_waits() {
        let mut map = open_map(21, 21);
        let start = Pos::new(10, 10);
        for pos in neighbours(start) {
            map.set(pos, Tile::Wall);
        }
        let player = Pos::new(20, 20);
        let mut monster = Monster::new(MonsterKind::Troll, start);
        monster.awake = true;

        for seed in 0..20u64 {
            assert_eq!(
                choose_action(
                    &monster,
                    player,
                    &map,
                    &unseen(&map),
                    &occupied(start, player),
                    &mut ChaCha8Rng::seed_from_u64(seed),
                ),
                Action::Wait
            );
        }
    }

    #[test]
    fn a_sleeping_monster_never_attacks() {
        let map = open_map(40, 30);
        let start = Pos::new(2, 2);
        let player = Pos::new(30, 25);
        let monster = Monster::new(MonsterKind::Rat, start);
        let mask = unseen(&map);
        let mut rng = ChaCha8Rng::seed_from_u64(11);
        let mut moves = 0;

        for _ in 0..400 {
            match choose_action(&monster, player, &map, &mask, &occupied(start, player), &mut rng) {
                Action::Attack => panic!("a sleeping monster attacked"),
                Action::Move(target) => {
                    moves += 1;
                    assert_eq!(target.chebyshev(start), 1);
                    assert!(map.is_walkable(target));
                    assert_ne!(target, player);
                }
                Action::Wait => {}
            }
        }

        // It does wander sometimes (a fixed seed makes this deterministic).
        assert!(moves > 0, "a sleeping monster never wandered");
    }

    #[test]
    fn wandering_avoids_tiles_held_by_others() {
        let map = open_map(10, 10);
        let start = Pos::new(5, 5);
        let player = Pos::new(8, 8);
        let monster = Monster::new(MonsterKind::Goblin, start);
        let mask = unseen(&map);

        // Every neighbour but one is taken by monsters, and the player holds
        // one of the others.
        let mut taken = occupied(start, player);
        for pos in neighbours(start) {
            if pos != Pos::new(4, 4) {
                taken.insert(pos);
            }
        }

        let mut rng = ChaCha8Rng::seed_from_u64(5);
        for _ in 0..100 {
            match choose_action(&monster, player, &map, &mask, &taken, &mut rng) {
                Action::Move(target) => assert_eq!(target, Pos::new(4, 4)),
                Action::Wait => {}
                Action::Attack => panic!("a sleeping monster attacked"),
            }
        }
    }
}
