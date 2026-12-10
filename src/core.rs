//! Constants and types shared by every part of the game.

use rand::Rng;
use serde::{Deserialize, Serialize};

/// Width of the dungeon map in tiles.
pub const MAP_W: i32 = 80;
/// Height of the dungeon map in tiles.
pub const MAP_H: i32 = 25;
/// How far the player can see, in tiles.
pub const FOV_RADIUS: i32 = 8;
/// Maximum number of messages kept in the log.
pub const MAX_MESSAGES: usize = 100;
/// How many consumables the player can carry.
pub const INVENTORY_SLOTS: usize = 9;
/// File the game saves to and loads from by default.
pub const SAVE_PATH: &str = "savegame.json";

/// A position on the map, in tiles.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
}

impl Pos {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub fn offset(self, dx: i32, dy: i32) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }

    /// Distance in king moves.
    pub fn chebyshev(self, other: Self) -> i32 {
        (self.x - other.x).abs().max((self.y - other.y).abs())
    }
}

/// What a map tile is made of.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tile {
    Wall,
    Floor,
    StairsDown,
}

impl Tile {
    /// Whether anything can stand on the tile.
    pub fn walkable(self) -> bool {
        self != Tile::Wall
    }

    /// Whether the tile stops sight.
    pub fn blocks_sight(self) -> bool {
        self == Tile::Wall
    }

    pub fn glyph(self) -> char {
        match self {
            Tile::Wall => '#',
            Tile::Floor => '.',
            Tile::StairsDown => '>',
        }
    }
}

/// An axis-aligned rectangle of tiles.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn center(self) -> Pos {
        Pos::new(self.x + self.w / 2, self.y + self.h / 2)
    }

    pub fn contains(self, pos: Pos) -> bool {
        pos.x >= self.x && pos.x < self.x + self.w && pos.y >= self.y && pos.y < self.y + self.h
    }

    /// Whether the two rectangles share at least one tile.
    pub fn intersects(self, other: Rect) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    /// A uniformly random tile of the rectangle.
    pub fn random_point(self, rng: &mut impl Rng) -> Pos {
        Pos::new(self.x + rng.gen_range(0..self.w), self.y + rng.gen_range(0..self.h))
    }
}

/// The dungeon level. `tiles` is row-major, `width * height` entries long.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Map {
    pub width: i32,
    pub height: i32,
    pub tiles: Vec<Tile>,
    /// Rooms in generation order; `rooms[0]` is where the player starts.
    pub rooms: Vec<Rect>,
}

impl Map {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            tiles: vec![Tile::Wall; (width * height).max(0) as usize],
            rooms: Vec::new(),
        }
    }

    pub fn is_in_bounds(&self, pos: Pos) -> bool {
        pos.x >= 0 && pos.y >= 0 && pos.x < self.width && pos.y < self.height
    }

    /// Index of a tile in `tiles`, if it is on the map.
    pub fn idx(&self, pos: Pos) -> Option<usize> {
        if self.is_in_bounds(pos) {
            Some((pos.y * self.width + pos.x) as usize)
        } else {
            None
        }
    }

    /// Position of a tile index.
    pub fn pos_of(&self, index: usize) -> Pos {
        let index = index as i32;
        Pos::new(index % self.width, index / self.width)
    }

    pub fn get(&self, pos: Pos) -> Option<Tile> {
        self.idx(pos).map(|index| self.tiles[index])
    }

    pub fn set(&mut self, pos: Pos, tile: Tile) {
        if let Some(index) = self.idx(pos) {
            self.tiles[index] = tile;
        }
    }

    pub fn is_walkable(&self, pos: Pos) -> bool {
        self.get(pos).map_or(false, Tile::walkable)
    }

    /// Out of bounds counts as blocking.
    pub fn blocks_sight(&self, pos: Pos) -> bool {
        self.get(pos).map_or(true, Tile::blocks_sight)
    }

    pub fn stairs(&self) -> Option<Pos> {
        (0..self.tiles.len())
            .find(|&index| self.tiles[index] == Tile::StairsDown)
            .map(|index| self.pos_of(index))
    }

    pub fn floor_positions(&self) -> Vec<Pos> {
        self.tiles
            .iter()
            .enumerate()
            .filter(|(_, tile)| **tile == Tile::Floor)
            .map(|(index, _)| self.pos_of(index))
            .collect()
    }
}

/// One of the eight movement directions.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Dir {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Dir {
    pub const ALL: [Dir; 8] = [
        Dir::N,
        Dir::NE,
        Dir::E,
        Dir::SE,
        Dir::S,
        Dir::SW,
        Dir::W,
        Dir::NW,
    ];

    pub fn delta(self) -> (i32, i32) {
        match self {
            Dir::N => (0, -1),
            Dir::NE => (1, -1),
            Dir::E => (1, 0),
            Dir::SE => (1, 1),
            Dir::S => (0, 1),
            Dir::SW => (-1, 1),
            Dir::W => (-1, 0),
            Dir::NW => (-1, -1),
        }
    }
}

/// A player command, produced by the input layer and applied by the game.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Move(Dir),
    Wait,
    Pickup,
    Descend,
    /// Use the inventory item shown under this number (1-based).
    Use(u8),
    ToggleInventory,
    Save,
    Quit,
    Help,
    /// Escape: close the current view, or quit from normal play.
    Cancel,
    Unknown,
}
