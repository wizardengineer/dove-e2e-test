//! Field of view.

use crate::core::{Map, Pos};

/// The eight octants of the scan, as `(xx, xy, yx, yy)`.
///
/// Row `dy` and column `dx` of a scan cover the tile
/// `origin + (dx * xx + dy * xy, dx * yx + dy * yy)`, with `dx` running from
/// `dy` to 0 in each row. Each transform sweeps one cardinal direction and the
/// diagonal next to it; together the eight cover every direction once.
const OCTANTS: [(i32, i32, i32, i32); 8] = [
    (1, 0, 0, -1),
    (0, 1, -1, 0),
    (0, -1, -1, 0),
    (-1, 0, 0, -1),
    (-1, 0, 0, 1),
    (0, -1, 1, 0),
    (0, 1, 1, 0),
    (1, 0, 0, 1),
];

/// Returns a visibility mask indexed by `Map::idx` for every tile of `map`
/// (`map.tiles.len()` entries).
///
/// A tile is `true` when the player standing at `origin` can see it within
/// `radius` tiles (Chebyshev distance), using symmetric shadowcasting through
/// wall tiles: walls themselves are visible, but they block everything behind
/// them. The map border blocks sight, and `origin` is always visible.
pub fn compute(map: &Map, origin: Pos, radius: i32) -> Vec<bool> {
    let mut mask = vec![false; map.tiles.len()];
    if let Some(index) = map.idx(origin) {
        if let Some(slot) = mask.get_mut(index) {
            *slot = true;
        }
    }

    if radius <= 0 {
        return mask;
    }

    // Off-map tiles block sight, so a radius wider than the map reveals
    // nothing more; clamping it keeps the scan short.
    let radius = radius.min(map.width.max(map.height).max(0).saturating_add(2));
    for octant in OCTANTS {
        cast_octant(map, origin, radius, &mut mask, 1, 1.0, 0.0, octant);
    }
    mask
}

/// Scans one octant from row `row` down, between the slopes `start` and `end`.
///
/// Recurses into a child scan behind every run of blocking tiles, which is how
/// a wall's shadow narrows with distance.
fn cast_octant(
    map: &Map,
    origin: Pos,
    radius: i32,
    mask: &mut [bool],
    row: i32,
    start: f64,
    end: f64,
    octant: (i32, i32, i32, i32),
) {
    // The beam is empty once its slopes have crossed.
    if start < end {
        return;
    }

    let (xx, xy, yx, yy) = octant;
    let mut start = start;
    let mut blocked = false;
    let mut dy = -row;

    while dy >= -radius {
        let mut new_start = start;
        let mut dx = dy - 1;
        while dx <= 0 {
            dx += 1;
            let l_slope = (f64::from(dx) - 0.5) / (f64::from(dy) + 0.5);
            let r_slope = (f64::from(dx) + 0.5) / (f64::from(dy) - 0.5);

            if start < r_slope {
                continue;
            }
            if end > l_slope {
                break;
            }

            let pos = Pos::new(
                origin.x + dx * xx + dy * xy,
                origin.y + dx * yx + dy * yy,
            );
            if let Some(index) = map.idx(pos) {
                if let Some(slot) = mask.get_mut(index) {
                    *slot = true;
                }
            }

            let opaque = map.blocks_sight(pos);
            if blocked {
                if opaque {
                    // Still inside the wall's shadow: keep it dark.
                    new_start = r_slope;
                    continue;
                }
                blocked = false;
                start = new_start;
            } else if opaque && dy > -radius {
                // A wall starts a shadow; scan the beam beside it.
                blocked = true;
                cast_octant(map, origin, radius, mask, -dy + 1, start, l_slope, octant);
                new_start = r_slope;
            }
        }

        if blocked {
            // Every tile of this row blocks, so every row behind it is dark.
            break;
        }
        dy -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Tile, FOV_RADIUS};

    /// A map of open floor with no walls at all.
    fn open_map(width: i32, height: i32) -> Map {
        let mut map = Map::new(width, height);
        for y in 0..height {
            for x in 0..width {
                map.set(Pos::new(x, y), Tile::Floor);
            }
        }
        map
    }

    fn visible(mask: &[bool], map: &Map, pos: Pos) -> bool {
        map.idx(pos)
            .and_then(|index| mask.get(index).copied())
            .unwrap_or(false)
    }

    #[test]
    fn mask_has_one_entry_per_tile() {
        let map = open_map(30, 20);
        let mask = compute(&map, Pos::new(10, 10), FOV_RADIUS);
        assert_eq!(mask.len(), map.tiles.len());
    }

    #[test]
    fn origin_is_always_visible() {
        // A map of solid wall: the origin still shows up.
        let map = Map::new(12, 12);
        let origin = Pos::new(6, 6);
        let mask = compute(&map, origin, FOV_RADIUS);
        assert!(visible(&mask, &map, origin));
    }

    #[test]
    fn origin_off_the_map_lights_nothing_and_does_not_panic() {
        let map = open_map(12, 12);
        let mask = compute(&map, Pos::new(-4, 30), FOV_RADIUS);
        assert_eq!(mask.len(), map.tiles.len());
        assert!(mask.iter().all(|visible| !visible));
    }

    #[test]
    fn radius_zero_sees_only_the_origin() {
        let map = open_map(20, 20);
        let origin = Pos::new(10, 10);
        for radius in [0, -3] {
            let mask = compute(&map, origin, radius);
            assert!(visible(&mask, &map, origin));
            assert_eq!(mask.iter().filter(|visible| **visible).count(), 1);
        }
    }

    #[test]
    fn open_floor_is_visible_within_radius() {
        let map = open_map(41, 41);
        let origin = Pos::new(20, 20);
        let mask = compute(&map, origin, 6);
        for pos in [
            Pos::new(21, 20),
            Pos::new(23, 20),
            Pos::new(20, 16),
            Pos::new(18, 19),
            Pos::new(24, 24),
            Pos::new(25, 15),
            Pos::new(26, 20),
            Pos::new(20, 26),
        ] {
            assert!(visible(&mask, &map, pos), "{pos:?} should be visible");
        }
    }

    #[test]
    fn radius_limit_is_chebyshev_distance() {
        let map = open_map(41, 41);
        let origin = Pos::new(20, 20);
        let mask = compute(&map, origin, 5);
        // Exactly at the radius, in a straight line and on the diagonal.
        assert!(visible(&mask, &map, Pos::new(20, 25)));
        assert!(visible(&mask, &map, Pos::new(25, 25)));
        assert!(visible(&mask, &map, Pos::new(15, 15)));
        // One tile further out.
        assert!(!visible(&mask, &map, Pos::new(20, 26)));
        assert!(!visible(&mask, &map, Pos::new(26, 26)));
        assert!(!visible(&mask, &map, Pos::new(14, 14)));
    }

    #[test]
    fn walls_within_radius_are_visible() {
        let mut map = open_map(21, 21);
        let origin = Pos::new(10, 10);
        let walls = [Pos::new(13, 10), Pos::new(10, 6), Pos::new(7, 13)];
        for wall in walls {
            map.set(wall, Tile::Wall);
        }
        let mask = compute(&map, origin, FOV_RADIUS);
        for wall in walls {
            assert!(visible(&mask, &map, wall), "{wall:?} should be visible");
        }
    }

    #[test]
    fn wall_hides_the_tiles_behind_it() {
        let mut map = open_map(41, 25);
        let origin = Pos::new(6, 12);
        for y in 0..25 {
            map.set(Pos::new(10, y), Tile::Wall);
        }
        let mask = compute(&map, origin, FOV_RADIUS);

        assert!(visible(&mask, &map, Pos::new(9, 12)), "floor in front");
        assert!(visible(&mask, &map, Pos::new(10, 12)), "the wall itself");
        assert!(!visible(&mask, &map, Pos::new(11, 12)), "right behind it");
        assert!(!visible(&mask, &map, Pos::new(12, 12)), "further behind it");
    }

    #[test]
    fn a_closed_room_only_reveals_its_own_floor() {
        let mut map = open_map(21, 21);
        let origin = Pos::new(10, 10);
        for y in 8..=12 {
            for x in 8..=12 {
                let tile = if x == 9 || x == 11 || y == 9 || y == 11 {
                    Tile::Wall
                } else {
                    Tile::Floor
                };
                map.set(Pos::new(x, y), tile);
            }
        }
        let mask = compute(&map, origin, FOV_RADIUS);
        assert!(visible(&mask, &map, Pos::new(10, 9)));
        assert!(!visible(&mask, &map, Pos::new(10, 13)));
        assert!(!visible(&mask, &map, Pos::new(13, 10)));
    }
}
