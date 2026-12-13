//! Dungeon generation: binary space partitioning into rooms joined by
//! corridors.

use rand::Rng;
use rand_chacha::ChaCha8Rng;

use crate::core::{Map, Pos, Rect, Tile, MAP_H, MAP_W};

/// Smallest room that can be carved, in tiles.
const MIN_ROOM_W: i32 = 4;
const MIN_ROOM_H: i32 = 3;
/// Largest room that can be carved, in tiles.
const MAX_ROOM_W: i32 = 12;
const MAX_ROOM_H: i32 = 8;
/// Smallest partition that holds a room plus one tile of wall on either side.
const MIN_LEAF_W: i32 = MIN_ROOM_W + 2;
const MIN_LEAF_H: i32 = MIN_ROOM_H + 2;
/// How many rooms a level aims for, within what the contract allows.
const MIN_ROOMS: usize = 5;
const MAX_ROOMS: usize = 12;
/// How often generation is retried if a layout stops dividing too early.
const MAX_ATTEMPTS: usize = 8;

/// One node of the partition tree. A leaf holds a room; an inner node splits
/// its region into two children, whose subtrees a corridor joins.
struct Node {
    region: Rect,
    left: Option<usize>,
    right: Option<usize>,
    /// Index into `Map::rooms` for a leaf, `None` for an inner node.
    room: Option<usize>,
}

/// Generates a complete dungeon level.
///
/// Contract:
/// - The map is `core::MAP_W` x `core::MAP_H`, all cells initially `Tile::Wall`.
/// - Between 5 and 12 rectangular rooms (each at least 4x3) are carved as
///   `Tile::Floor`, separated from each other by at least one wall tile; the
///   outer border stays solid wall.
/// - Every room center is reachable from every other one through floor tiles,
///   and so is the stairs tile.
/// - Exactly one `Tile::StairsDown` is placed on a floor tile of the room
///   farthest (by center distance) from the room where the player starts
///   (`rooms[0]`, the first entry in the returned `rooms` list).
/// - Generation is driven entirely by `rng`: the same rng state yields the
///   same map.
pub fn generate(rng: &mut ChaCha8Rng) -> Map {
    let mut map = generate_once(rng);
    let mut attempts = 1;
    while map.rooms.len() < MIN_ROOMS && attempts < MAX_ATTEMPTS {
        map = generate_once(rng);
        attempts += 1;
    }
    map
}

/// One attempt at a level: rotate, carve and connect until it works.
fn generate_once(rng: &mut ChaCha8Rng) -> Map {
    let mut map = Map::new(MAP_W, MAP_H);
    let mut nodes = vec![Node {
        region: Rect::new(1, 1, MAP_W - 2, MAP_H - 2),
        left: None,
        right: None,
        room: None,
    }];

    // Divide the level into partitions, one room each, until the target is met.
    let target = rng.gen_range(MIN_ROOMS..=MAX_ROOMS);
    loop {
        let leaves: Vec<usize> = (0..nodes.len())
            .filter(|&index| nodes[index].left.is_none() && nodes[index].right.is_none())
            .collect();
        if leaves.len() >= target {
            break;
        }
        let splittable: Vec<usize> = leaves
            .into_iter()
            .filter(|&index| can_split(nodes[index].region))
            .collect();
        if splittable.is_empty() {
            break;
        }
        let pick = splittable[rng.gen_range(0..splittable.len())];
        split(&mut nodes, pick, rng);
    }

    // Carve one room into every leaf, in the tree's deterministic leaf order.
    for index in 0..nodes.len() {
        if nodes[index].left.is_some() || nodes[index].right.is_some() {
            continue;
        }
        let region = nodes[index].region;
        let w = rng.gen_range(MIN_ROOM_W..=(region.w - 2).min(MAX_ROOM_W));
        let h = rng.gen_range(MIN_ROOM_H..=(region.h - 2).min(MAX_ROOM_H));
        let x = region.x + 1 + rng.gen_range(0..=(region.w - 2 - w));
        let y = region.y + 1 + rng.gen_range(0..=(region.h - 2 - h));
        let room = Rect::new(x, y, w, h);
        carve_room(&mut map, room);
        nodes[index].room = Some(map.rooms.len());
        map.rooms.push(room);
    }

    // Join the two subtrees of every inner node, deepest first, so each
    // subtree is already connected when its sibling is attached.
    for index in (0..nodes.len()).rev() {
        let (Some(left), Some(right)) = (nodes[index].left, nodes[index].right) else {
            continue;
        };
        let left_rooms = rooms_under(&nodes, left);
        let right_rooms = rooms_under(&nodes, right);
        if left_rooms.is_empty() || right_rooms.is_empty() {
            continue;
        }
        let from = left_rooms[rng.gen_range(0..left_rooms.len())];
        let to = right_rooms[rng.gen_range(0..right_rooms.len())];
        let a = map.rooms[from].center();
        let b = map.rooms[to].center();
        carve_corridor(&mut map, a, b, rng.gen_bool(0.5));
    }

    place_stairs(&mut map);
    map
}

/// Whether `region` can be cut into two partitions that each hold a room.
fn can_split(region: Rect) -> bool {
    region.w >= 2 * MIN_LEAF_W || region.h >= 2 * MIN_LEAF_H
}

/// Picks the direction of a cut, preferring to cut across the longer side.
///
/// Returns `true` for a vertical cut (left and right), `false` for a
/// horizontal one (top and bottom), or `None` when the region is too small.
fn choose_axis(region: Rect, rng: &mut ChaCha8Rng) -> Option<bool> {
    let vertical = region.w >= 2 * MIN_LEAF_W;
    let horizontal = region.h >= 2 * MIN_LEAF_H;
    match (vertical, horizontal) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        (true, true) => {
            if region.w * 3 > region.h * 4 {
                Some(true)
            } else if region.h * 3 > region.w * 4 {
                Some(false)
            } else {
                Some(rng.gen_bool(0.5))
            }
        }
        (false, false) => None,
    }
}

/// Cuts the partition at `index` in two and records the children.
fn split(nodes: &mut Vec<Node>, index: usize, rng: &mut ChaCha8Rng) {
    let region = nodes[index].region;
    let Some(vertical) = choose_axis(region, rng) else {
        return;
    };
    let (first, second) = if vertical {
        let cut = rng.gen_range(MIN_LEAF_W..=region.w - MIN_LEAF_W);
        (
            Rect::new(region.x, region.y, cut, region.h),
            Rect::new(region.x + cut, region.y, region.w - cut, region.h),
        )
    } else {
        let cut = rng.gen_range(MIN_LEAF_H..=region.h - MIN_LEAF_H);
        (
            Rect::new(region.x, region.y, region.w, cut),
            Rect::new(region.x, region.y + cut, region.w, region.h - cut),
        )
    };
    let left = nodes.len();
    nodes.push(Node {
        region: first,
        left: None,
        right: None,
        room: None,
    });
    let right = nodes.len();
    nodes.push(Node {
        region: second,
        left: None,
        right: None,
        room: None,
    });
    nodes[index].left = Some(left);
    nodes[index].right = Some(right);
}

/// Every room index below `index` in the partition tree.
fn rooms_under(nodes: &[Node], index: usize) -> Vec<usize> {
    let mut found = Vec::new();
    let mut stack = vec![index];
    while let Some(current) = stack.pop() {
        if let Some(room) = nodes[current].room {
            found.push(room);
        }
        if let Some(left) = nodes[current].left {
            stack.push(left);
        }
        if let Some(right) = nodes[current].right {
            stack.push(right);
        }
    }
    found
}

/// Turns every tile of `room` into floor.
fn carve_room(map: &mut Map, room: Rect) {
    for y in room.y..room.y + room.h {
        for x in room.x..room.x + room.w {
            map.set(Pos::new(x, y), Tile::Floor);
        }
    }
}

/// Joins two points with an L-shaped corridor, one axis first, then the other.
fn carve_corridor(map: &mut Map, a: Pos, b: Pos, horizontal_first: bool) {
    let (low_x, high_x) = ordered(a.x, b.x);
    let (low_y, high_y) = ordered(a.y, b.y);
    if horizontal_first {
        for x in low_x..=high_x {
            carve_floor(map, Pos::new(x, a.y));
        }
        for y in low_y..=high_y {
            carve_floor(map, Pos::new(b.x, y));
        }
    } else {
        for y in low_y..=high_y {
            carve_floor(map, Pos::new(a.x, y));
        }
        for x in low_x..=high_x {
            carve_floor(map, Pos::new(x, b.y));
        }
    }
}

/// Two values in ascending order.
fn ordered(a: i32, b: i32) -> (i32, i32) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Makes `pos` floor, leaving room interiors and the outer border untouched.
fn carve_floor(map: &mut Map, pos: Pos) {
    if pos.x <= 0 || pos.y <= 0 || pos.x >= map.width - 1 || pos.y >= map.height - 1 {
        return;
    }
    if map.get(pos) == Some(Tile::Wall) {
        map.set(pos, Tile::Floor);
    }
}

/// Puts the single way down on the room farthest from the starting room.
fn place_stairs(map: &mut Map) {
    let Some(&start_room) = map.rooms.first() else {
        return;
    };
    let start = start_room.center();
    let mut best = 0;
    let mut best_distance = 0;
    for (index, room) in map.rooms.iter().enumerate().skip(1) {
        let distance = start.chebyshev(room.center());
        if distance > best_distance {
            best_distance = distance;
            best = index;
        }
    }
    if let Some(room) = map.rooms.get(best) {
        map.set(room.center(), Tile::StairsDown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use std::collections::VecDeque;

    /// Grows `room` by `by` tiles on every side.
    fn inflate(room: Rect, by: i32) -> Rect {
        Rect::new(
            room.x - by,
            room.y - by,
            room.w + 2 * by,
            room.h + 2 * by,
        )
    }

    /// Every tile reachable from `start` by cardinal steps over walkable tiles.
    fn reachable(map: &Map, start: Pos) -> Vec<bool> {
        let mut seen = vec![false; map.tiles.len()];
        let mut queue = VecDeque::new();
        if let Some(index) = map.idx(start) {
            if map.tiles[index].walkable() {
                seen[index] = true;
                queue.push_back(start);
            }
        }
        while let Some(pos) = queue.pop_front() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = pos.offset(dx, dy);
                let Some(index) = map.idx(next) else {
                    continue;
                };
                if seen[index] || !map.tiles[index].walkable() {
                    continue;
                }
                seen[index] = true;
                queue.push_back(next);
            }
        }
        seen
    }

    #[test]
    fn dungeons_meet_the_contract() {
        for seed in 0..100u64 {
            let map = generate(&mut ChaCha8Rng::seed_from_u64(seed));

            assert_eq!(map.width, MAP_W, "seed {seed}");
            assert_eq!(map.height, MAP_H, "seed {seed}");
            assert_eq!(map.tiles.len(), (MAP_W * MAP_H) as usize, "seed {seed}");

            // The outer border is always solid wall.
            for x in 0..MAP_W {
                assert_eq!(map.get(Pos::new(x, 0)), Some(Tile::Wall), "seed {seed}");
                assert_eq!(
                    map.get(Pos::new(x, MAP_H - 1)),
                    Some(Tile::Wall),
                    "seed {seed}"
                );
            }
            for y in 0..MAP_H {
                assert_eq!(map.get(Pos::new(0, y)), Some(Tile::Wall), "seed {seed}");
                assert_eq!(
                    map.get(Pos::new(MAP_W - 1, y)),
                    Some(Tile::Wall),
                    "seed {seed}"
                );
            }

            assert!(
                map.rooms.len() >= MIN_ROOMS && map.rooms.len() <= MAX_ROOMS,
                "seed {seed}: {} rooms",
                map.rooms.len()
            );

            // Rooms are fully carved floor inside the border, at contract size.
            for (index, room) in map.rooms.iter().enumerate() {
                assert!(
                    (MIN_ROOM_W..=MAX_ROOM_W).contains(&room.w)
                        && (MIN_ROOM_H..=MAX_ROOM_H).contains(&room.h),
                    "seed {seed}: room {index} is {}x{}",
                    room.w,
                    room.h
                );
                for y in room.y..room.y + room.h {
                    for x in room.x..room.x + room.w {
                        let pos = Pos::new(x, y);
                        assert!(map.is_in_bounds(pos), "seed {seed}: room {index}");
                        assert!(
                            x > 0 && y > 0 && x < MAP_W - 1 && y < MAP_H - 1,
                            "seed {seed}: room {index} touches the border"
                        );
                        assert!(
                            matches!(
                                map.get(pos),
                                Some(Tile::Floor) | Some(Tile::StairsDown)
                            ),
                            "seed {seed}: room {index} tile {pos:?} is wall"
                        );
                    }
                }
            }

            // Rooms are separated: one tile of padding still keeps them apart.
            for i in 0..map.rooms.len() {
                for j in (i + 1)..map.rooms.len() {
                    assert!(
                        !inflate(map.rooms[i], 1).intersects(inflate(map.rooms[j], 1)),
                        "seed {seed}: rooms {i} and {j} touch"
                    );
                }
            }

            // Every room center is walkable and connected to the starting room.
            let start = map.rooms[0].center();
            assert_eq!(map.get(start), Some(Tile::Floor), "seed {seed}");
            let seen = reachable(&map, start);
            for (index, room) in map.rooms.iter().enumerate() {
                let center = room.center();
                assert!(
                    matches!(map.get(center), Some(Tile::Floor) | Some(Tile::StairsDown)),
                    "seed {seed}: room {index} center"
                );
                assert!(
                    map.idx(center).map_or(false, |idx| seen[idx]),
                    "seed {seed}: room {index} center unreachable"
                );
            }

            // Exactly one stairs, on a floor tile of the farthest room.
            let stairs: Vec<Pos> = (0..map.tiles.len())
                .filter(|&index| map.tiles[index] == Tile::StairsDown)
                .map(|index| map.pos_of(index))
                .collect();
            assert_eq!(stairs.len(), 1, "seed {seed}: {} stairs", stairs.len());
            let stairs = stairs[0];
            assert!(
                map.idx(stairs).map_or(false, |idx| seen[idx]),
                "seed {seed}: stairs unreachable"
            );
            let stairs_room = map
                .rooms
                .iter()
                .position(|room| room.contains(stairs))
                .expect("stairs must lie inside a room");
            let farthest = map
                .rooms
                .iter()
                .map(|room| start.chebyshev(room.center()))
                .max()
                .expect("at least one room");
            assert_eq!(
                start.chebyshev(map.rooms[stairs_room].center()),
                farthest,
                "seed {seed}: stairs are not in the farthest room"
            );
        }
    }

    #[test]
    fn same_seed_gives_the_same_map() {
        for seed in [0u64, 1, 7, 42, 1_234_567, u64::MAX] {
            let first = generate(&mut ChaCha8Rng::seed_from_u64(seed));
            let second = generate(&mut ChaCha8Rng::seed_from_u64(seed));
            assert_eq!(first.tiles, second.tiles, "seed {seed}");
            assert_eq!(first.rooms, second.rooms, "seed {seed}");
        }
    }

    #[test]
    fn corridors_carve_outside_rooms() {
        for seed in 0..25u64 {
            let map = generate(&mut ChaCha8Rng::seed_from_u64(seed));
            let outside = (0..map.tiles.len())
                .filter(|&index| map.tiles[index].walkable())
                .map(|index| map.pos_of(index))
                .filter(|pos| !map.rooms.iter().any(|room| room.contains(*pos)))
                .count();
            assert!(outside > 0, "seed {seed}: no corridor tiles outside rooms");
        }
    }
}
