//! Saving and loading games as JSON.

use std::fs;
use std::io;
use std::path::Path;

use crate::core::{INVENTORY_SLOTS, SAVE_PATH};
use crate::game::Game;

/// Writes `game` to the default save file.
pub fn save(game: &Game) -> io::Result<()> {
    save_to(game, Path::new(SAVE_PATH))
}

/// Loads the default save file, or `Ok(None)` when there is none.
pub fn load() -> io::Result<Option<Game>> {
    load_from(Path::new(SAVE_PATH))
}

/// Serialises `game` to `path` as pretty JSON.
///
/// Contract: the file is first written to a temporary file next to `path` and
/// then renamed over it, so a crash never leaves a half-written save behind.
pub fn save_to(game: &Game, path: &Path) -> io::Result<()> {
    let json = serde_json::to_string_pretty(game)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

/// Reads a game from `path`; `Ok(None)` when the file does not exist.
pub fn load_from(path: &Path) -> io::Result<Option<Game>> {
    let data = match fs::read_to_string(path) {
        Ok(data) => data,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };

    let game: Game = serde_json::from_str(&data).map_err(|err| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("could not parse save file {}: {err}", path.display()),
        )
    })?;
    validate(&game).map_err(|reason| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid save file {}: {reason}", path.display()),
        )
    })?;
    Ok(Some(game))
}

/// Rejects saves whose state would make the turn loop or the renderer panic.
fn validate(game: &Game) -> Result<(), String> {
    let map = &game.map;
    if map.width <= 0 || map.height <= 0 {
        return Err("the map has no size".to_string());
    }
    let Some(tiles) = (map.width as usize).checked_mul(map.height as usize) else {
        return Err("the map size overflows".to_string());
    };
    if map.tiles.len() != tiles {
        return Err(format!(
            "the map has {} tiles but its size is {tiles}",
            map.tiles.len()
        ));
    }
    if game.fov.len() != tiles || game.seen.len() != tiles {
        return Err("the visibility masks do not match the map".to_string());
    }
    if map.rooms.is_empty() {
        return Err("the map has no rooms".to_string());
    }
    let fits = |start: i32, len: i32, limit: i32| {
        len > 0 && start >= 0 && start.checked_add(len).map_or(false, |end| end <= limit)
    };
    if !map
        .rooms
        .iter()
        .all(|room| fits(room.x, room.w, map.width) && fits(room.y, room.h, map.height))
    {
        return Err("a room lies outside the map".to_string());
    }
    if !map.is_in_bounds(game.player.pos) {
        return Err("the player is outside the map".to_string());
    }
    if game.monsters.iter().any(|monster| !map.is_in_bounds(monster.pos)) {
        return Err("a monster is outside the map".to_string());
    }
    if game.items.iter().any(|item| !map.is_in_bounds(item.pos)) {
        return Err("an item is outside the map".to_string());
    }
    if game.inventory.len() > INVENTORY_SLOTS {
        return Err("the pack holds more items than the interface can use".to_string());
    }
    Ok(())
}

/// Whether the default save file exists.
pub fn exists() -> bool {
    Path::new(SAVE_PATH).exists()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    use super::*;
    use crate::core::{Map, Pos, Rect, Tile, MAP_H, MAP_W};
    use crate::game::{Mode, Player};
    use crate::items::{Inventory, Item, ItemKind};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// A unique save path under the system temp directory.
    fn temp_path() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "rust-roguelike-save-test-{}-{n}.json",
            std::process::id()
        ))
    }

    fn cleanup(path: &Path) {
        let _ = fs::remove_file(path);
        let _ = fs::remove_file(path.with_extension("json.tmp"));
    }

    fn fixture(depth: u32) -> Game {
        let mut map = Map::new(MAP_W, MAP_H);
        for tile in map.tiles.iter_mut() {
            *tile = Tile::Floor;
        }
        map.set(Pos::new(3, 3), Tile::StairsDown);
        map.rooms.push(Rect::new(1, 1, MAP_W - 2, MAP_H - 2));

        let mut inventory = Inventory::default();
        inventory.add(ItemKind::HealthPotion);
        inventory.add(ItemKind::ScrollOfBlink);

        Game {
            map,
            player: Player::new(Pos::new(2, 2)),
            monsters: Vec::new(),
            items: vec![Item::new(ItemKind::Gold, Pos::new(5, 5))],
            inventory,
            fov: vec![false; (MAP_W * MAP_H) as usize],
            seen: vec![false; (MAP_W * MAP_H) as usize],
            messages: vec!["You enter the dungeon.".to_string(), "A rat squeaks.".to_string()],
            depth,
            gold: 42,
            mode: Mode::Inventory,
            turn: 17,
            rng: ChaCha8Rng::seed_from_u64(9),
        }
    }

    #[test]
    fn roundtrip_preserves_the_game() {
        let path = temp_path();
        let game = fixture(3);
        save_to(&game, &path).expect("saving should succeed");

        let loaded = load_from(&path)
            .expect("loading should succeed")
            .expect("the save file should exist");

        assert_eq!(loaded.depth, game.depth);
        assert_eq!(loaded.gold, game.gold);
        assert_eq!(loaded.mode, game.mode);
        assert_eq!(loaded.turn, game.turn);
        assert_eq!(loaded.messages, game.messages);
        assert_eq!(loaded.inventory.items, game.inventory.items);
        assert_eq!(loaded.items.len(), game.items.len());
        assert_eq!(loaded.items[0].pos, game.items[0].pos);
        assert_eq!(loaded.items[0].kind, game.items[0].kind);

        assert_eq!(loaded.player.pos, game.player.pos);
        assert_eq!(loaded.player.hp, game.player.hp);
        assert_eq!(loaded.player.max_hp, game.player.max_hp);
        assert_eq!(loaded.player.attack, game.player.attack);

        assert_eq!(loaded.map.width, game.map.width);
        assert_eq!(loaded.map.height, game.map.height);
        assert_eq!(loaded.map.tiles, game.map.tiles);
        assert_eq!(loaded.map.rooms, game.map.rooms);
        assert_eq!(loaded.fov, game.fov);
        assert_eq!(loaded.seen, game.seen);

        cleanup(&path);
    }

    #[test]
    fn roundtrip_writes_pretty_json() {
        let path = temp_path();
        let game = fixture(1);
        save_to(&game, &path).expect("saving should succeed");

        let text = fs::read_to_string(&path).expect("the save file should be readable");
        assert!(text.contains('\n'), "pretty JSON spans lines");
        assert!(text.contains("\"depth\""));

        cleanup(&path);
    }

    #[test]
    fn missing_file_loads_as_none() {
        let path = temp_path();
        assert!(!path.exists());
        match load_from(&path) {
            Ok(None) => {}
            other => panic!("expected Ok(None), got {other:?}"),
        }
    }

    #[test]
    fn a_semantically_invalid_save_is_rejected() {
        let path = temp_path();
        let mut value = serde_json::to_value(fixture(1)).expect("the fixture serialises");
        value["map"]["width"] = serde_json::json!(0);
        fs::write(&path, serde_json::to_vec(&value).expect("json"))
            .expect("writing the test file should succeed");

        let err = load_from(&path).expect_err("a zero-width map must fail");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);

        cleanup(&path);
    }

    #[test]
    fn corrupt_json_is_an_invalid_data_error() {
        let path = temp_path();
        fs::write(&path, "{ this is not a game ").expect("writing the test file should succeed");

        let err = load_from(&path).expect_err("corrupt JSON must fail");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);

        cleanup(&path);
    }

    #[test]
    fn save_replaces_an_existing_file_and_leaves_no_temp() {
        let path = temp_path();
        let first = fixture(1);
        save_to(&first, &path).expect("the first save should succeed");
        assert!(path.exists());
        assert!(!path.with_extension("json.tmp").exists());

        let mut second = fixture(2);
        second.gold = 500;
        save_to(&second, &path).expect("the second save should succeed");
        assert!(!path.with_extension("json.tmp").exists());

        let loaded = load_from(&path)
            .expect("loading should succeed")
            .expect("the save file should exist");
        assert_eq!(loaded.depth, 2);
        assert_eq!(loaded.gold, 500);

        cleanup(&path);
    }

    #[test]
    fn failed_save_into_a_missing_directory_reports_an_error() {
        let dir = temp_path().join("nested");
        let path = dir.join("save.json");
        let err = save_to(&fixture(1), &path).expect_err("the directory does not exist");
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        cleanup(&path);
    }
}
