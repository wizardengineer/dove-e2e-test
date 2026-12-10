//! End-to-end tests for a whole game: generation, movement, combat, items,
//! descending, saving and drawing.

use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crossterm::event::{KeyCode, KeyModifiers};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

use rust_roguelike::core::{Command, Dir, Pos, Tile, INVENTORY_SLOTS, MAP_H, MAP_W};
use rust_roguelike::game::{Game, Mode, PLAYER_GLYPH};
use rust_roguelike::input;
use rust_roguelike::items::{Item, ItemKind};
use rust_roguelike::monsters::{Monster, MonsterKind};
use rust_roguelike::render::{self, Renderer};
use rust_roguelike::save;

fn game(seed: u64) -> Game {
    Game::new(ChaCha8Rng::seed_from_u64(seed))
}

/// A bare floor patch with no monsters or items, for controlled scenarios.
fn empty_room(game: &mut Game, floor: &[(i32, i32)]) {
    game.monsters.clear();
    game.items.clear();
    for &(x, y) in floor {
        game.map.set(Pos::new(x, y), Tile::Floor);
    }
}

fn temp_path(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("roguelike-{tag}-{}-{nanos}.json", std::process::id()))
}

#[test]
fn a_new_game_is_playable() {
    let game = game(1);
    assert_eq!(game.map.width, MAP_W);
    assert_eq!(game.map.height, MAP_H);
    assert!(!game.map.rooms.is_empty());
    assert_eq!(game.depth, 1);
    assert!(game.map.is_walkable(game.player.pos));
    assert!(game.map.rooms[0].contains(game.player.pos));
    assert!(!game.monsters.is_empty());
    assert!(!game.items.is_empty());
    assert_eq!(game.fov.len(), game.map.tiles.len());
    assert_eq!(game.seen.len(), game.map.tiles.len());
    assert!(game.visible(game.player.pos));
    assert_eq!(game.mode, Mode::Playing);
    assert!(game.monsters.iter().all(|m| !m.is_dead()));
    // A monster may wake during generation if it is visible from the start room.
    assert!(game.monsters.iter().all(|m| !m.awake || game.visible(m.pos)));
}

#[test]
fn generation_is_deterministic_for_a_seed() {
    let a = game(7);
    let b = game(7);
    assert_eq!(a.map.tiles, b.map.tiles);
    assert_eq!(a.map.rooms, b.map.rooms);
    assert_eq!(a.player.pos, b.player.pos);
    let pos = |list: &[Monster]| list.iter().map(|m| (m.kind, m.pos)).collect::<Vec<_>>();
    assert_eq!(pos(&a.monsters), pos(&b.monsters));
    let items = |list: &[Item]| list.iter().map(|i| (i.kind, i.pos)).collect::<Vec<_>>();
    assert_eq!(items(&a.items), items(&b.items));
}

#[test]
fn walking_into_walls_is_blocked() {
    let mut game = game(2);
    empty_room(&mut game, &[(1, 1), (2, 1)]);
    game.map.set(Pos::new(1, 2), Tile::Wall);
    game.player.pos = Pos::new(1, 1);

    assert!(game.handle(Command::Move(Dir::S)));
    assert_eq!(game.player.pos, Pos::new(1, 1));

    assert!(game.handle(Command::Move(Dir::E)));
    assert_eq!(game.player.pos, Pos::new(2, 1));
}

#[test]
fn walking_into_a_monster_attacks_it() {
    let mut game = game(3);
    game.monsters.clear();
    game.items.clear();
    game.map.set(Pos::new(5, 5), Tile::Floor);
    game.map.set(Pos::new(6, 5), Tile::Floor);
    game.player.pos = Pos::new(5, 5);
    game.monsters.push(Monster::new(MonsterKind::Troll, Pos::new(6, 5)));
    let max_hp = game.monsters[0].hp;

    game.handle(Command::Move(Dir::E));

    assert_eq!(game.player.pos, Pos::new(5, 5));
    assert_eq!(game.monsters.len(), 1);
    assert!(game.monsters[0].hp < max_hp, "the troll should take damage");
    assert!(game.messages.iter().any(|m| m.contains("hit the troll")));
}

#[test]
fn awake_monsters_strike_back() {
    let mut game = game(4);
    game.monsters.clear();
    game.items.clear();
    game.map.set(Pos::new(5, 5), Tile::Floor);
    game.map.set(Pos::new(6, 5), Tile::Floor);
    game.player.pos = Pos::new(5, 5);
    game.player.hp = 20;
    let mut troll = Monster::new(MonsterKind::Troll, Pos::new(6, 5));
    troll.awake = true;
    game.monsters.push(troll);

    game.handle(Command::Wait);

    assert!(game.player.hp < 20, "the awake troll should attack");
    assert!(game.messages.iter().any(|m| m.contains("hits you")));
}

#[test]
fn items_can_be_picked_up_and_used() {
    let mut game = game(5);
    empty_room(&mut game, &[(10, 10)]);
    game.player.pos = Pos::new(10, 10);
    game.player.hp = 10;
    game.items.push(Item::new(ItemKind::HealthPotion, game.player.pos));

    game.handle(Command::Pickup);
    assert!(game.items.is_empty());
    assert_eq!(game.inventory.len(), 1);

    game.handle(Command::ToggleInventory);
    assert_eq!(game.mode, Mode::Inventory);
    game.handle(Command::Use(1));

    assert_eq!(game.mode, Mode::Playing);
    assert!(game.inventory.is_empty());
    assert!(game.player.hp > 10);
}

#[test]
fn the_pack_holds_at_most_nine_items() {
    let mut game = game(21);
    game.monsters.clear();
    game.items.clear();
    game.map.set(Pos::new(3, 3), Tile::Floor);
    game.player.pos = Pos::new(3, 3);
    for _ in 0..INVENTORY_SLOTS + 1 {
        game.items
            .push(Item::new(ItemKind::StrengthTonic, game.player.pos));
    }

    for _ in 0..INVENTORY_SLOTS {
        game.handle(Command::Pickup);
    }
    assert_eq!(game.inventory.len(), INVENTORY_SLOTS);
    assert_eq!(game.items.len(), 1);

    game.handle(Command::Pickup);
    assert_eq!(game.inventory.len(), INVENTORY_SLOTS);
    assert_eq!(game.items.len(), 1, "the extra tonic stays on the floor");
    assert!(game.messages.iter().any(|m| m.contains("pack is full")));
}

#[test]
fn using_an_empty_slot_is_harmless() {
    let mut game = game(6);
    game.handle(Command::ToggleInventory);
    assert_eq!(game.mode, Mode::Inventory);
    assert!(game.handle(Command::Use(3)));
    assert_eq!(game.mode, Mode::Inventory);
    assert!(game.messages.iter().any(|m| m.contains("No such item")));
}

#[test]
fn stairs_lead_to_the_next_depth() {
    let mut game = game(8);
    let stairs = game.map.stairs().expect("the generator places stairs");
    game.player.pos = stairs;
    assert_eq!(game.map.get(stairs), Some(Tile::StairsDown));

    assert!(game.handle(Command::Descend));

    assert_eq!(game.depth, 2);
    assert_eq!(game.player.pos, game.map.rooms[0].center());
    assert!(game.map.is_walkable(game.player.pos));
    assert!(game.monsters.len() >= 3);
}

#[test]
fn descending_without_stairs_only_warns() {
    let mut game = game(9);
    game.monsters.clear();
    game.handle(Command::Descend);
    assert_eq!(game.depth, 1);
    assert!(game.messages.iter().any(|m| m.contains("no stairs")));
}

#[test]
fn save_and_load_roundtrip() {
    let mut game = game(11);
    game.player.hp = 13;
    game.gold = 42;
    game.inventory.add(ItemKind::StrengthTonic);
    game.messages.push("a marker message".to_string());
    let path = temp_path("roundtrip");

    save::save_to(&game, &path).expect("saving works");
    let loaded = save::load_from(&path)
        .expect("loading works")
        .expect("the save exists");

    assert_eq!(loaded.depth, game.depth);
    assert_eq!(loaded.player.pos, game.player.pos);
    assert_eq!(loaded.player.hp, game.player.hp);
    assert_eq!(loaded.gold, game.gold);
    assert_eq!(loaded.inventory.items, game.inventory.items);
    assert_eq!(loaded.messages, game.messages);
    assert_eq!(loaded.map.tiles, game.map.tiles);
    assert_eq!(loaded.map.rooms, game.map.rooms);
    assert_eq!(loaded.monsters.len(), game.monsters.len());
    assert_eq!(loaded.depth, 1);

    std::fs::remove_file(&path).ok();
}

#[test]
fn loading_a_missing_file_is_not_an_error() {
    let path = temp_path("missing");
    let loaded = save::load_from(&path).expect("missing is fine");
    assert!(loaded.is_none());
    assert!(!path.exists());
}

#[test]
fn dying_ends_the_game() {
    let mut game = game(12);
    game.monsters.clear();
    game.items.clear();
    game.map.set(Pos::new(5, 5), Tile::Floor);
    game.map.set(Pos::new(6, 5), Tile::Floor);
    game.player.pos = Pos::new(5, 5);
    game.player.hp = 1;
    let mut troll = Monster::new(MonsterKind::Troll, Pos::new(6, 5));
    troll.awake = true;
    game.monsters.push(troll);

    game.handle(Command::Wait);

    assert_eq!(game.mode, Mode::Dead);
    assert!(!game.handle(Command::Wait), "dead games quit on any key");
}

#[test]
fn a_random_walk_keeps_the_state_consistent() {
    let mut game = game(13);
    let mut rng = ChaCha8Rng::seed_from_u64(99);
    use rand::Rng;
    for _ in 0..200 {
        let dir = Dir::ALL[rng.gen_range(0..Dir::ALL.len())];
        game.handle(Command::Move(dir));
        assert!(game.map.is_walkable(game.player.pos));
        assert_eq!(game.fov.len(), game.map.tiles.len());
        if game.mode == Mode::Dead {
            break;
        }
    }
}

#[test]
fn rendering_shows_the_player_and_status() {
    let game = game(14);
    let cols = MAP_W as u16;
    let rows = MAP_H as u16 + 4;
    let screen = render::compose(&game, cols, rows);
    assert_eq!(screen.len(), cols as usize * rows as usize);

    let at = |col: u16, row: u16| screen[row as usize * cols as usize + col as usize];
    assert_eq!(at(game.player.pos.x as u16, game.player.pos.y as u16).ch, PLAYER_GLYPH);

    let status: String = screen[MAP_H as usize * cols as usize..]
        .iter()
        .take(cols as usize * 4)
        .map(|cell| cell.ch)
        .collect();
    assert!(status.contains("HP"));
    assert!(status.contains("Depth"));

    let mut out: Vec<u8> = Vec::new();
    let mut renderer = Renderer::new(cols, rows);
    renderer.render(&mut out, &game).expect("drawing to a buffer works");
    assert!(!out.is_empty());
}

#[test]
fn rendering_marks_visible_stairs() {
    let mut game = game(15);
    game.fov = vec![true; game.map.tiles.len()];
    game.seen = vec![true; game.map.tiles.len()];
    let stairs = game.map.stairs().expect("stairs exist");
    let cols = MAP_W as u16;
    let screen = render::compose(&game, cols, MAP_H as u16 + 4);
    let cell = screen[stairs.y as usize * cols as usize + stairs.x as usize];
    assert_eq!(cell.ch, '>');
}

#[test]
fn key_mapping_reaches_the_game() {
    assert_eq!(
        input::command_for_key(KeyCode::Char('h'), KeyModifiers::NONE),
        Command::Move(Dir::W)
    );
    assert_eq!(
        input::command_for_key(KeyCode::Char('S'), KeyModifiers::SHIFT),
        Command::Save
    );
    assert_eq!(
        input::command_for_key(KeyCode::Char('c'), KeyModifiers::CONTROL),
        Command::Quit
    );
    assert_eq!(input::command_for_key(KeyCode::Esc, KeyModifiers::NONE), Command::Cancel);

    let mut game = game(16);
    let before = game.player.pos;
    game.handle(input::command_for_key(KeyCode::Char('k'), KeyModifiers::NONE));
    assert_eq!(game.turn, 1);
    let _ = before;
}

#[test]
fn io_errors_do_not_panic_the_renderer() {
    struct Failing;
    impl io::Write for Failing {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(io::ErrorKind::Other, "closed"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let game = game(17);
    let mut renderer = Renderer::new(MAP_W as u16, MAP_H as u16 + 4);
    assert!(renderer.render(&mut Failing, &game).is_err());
}
