//! The game state and turn loop. Rendering and keyboard handling live
//! elsewhere; everything here is headless and testable.

use std::collections::HashSet;

use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::core::{
    Command, Dir, Map, Pos, Tile, FOV_RADIUS, INVENTORY_SLOTS, MAP_H, MAP_W, MAX_MESSAGES,
};
use crate::dungeon;
use crate::fov;
use crate::items::{self, Inventory, Item, ItemKind};
use crate::monsters::{self, Action, Monster};
use crate::save;

/// The character used to draw the player.
pub const PLAYER_GLYPH: char = '@';

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Player {
    pub pos: Pos,
    pub hp: i32,
    pub max_hp: i32,
    pub attack: i32,
}

impl Player {
    pub fn new(pos: Pos) -> Self {
        Self {
            pos,
            hp: 20,
            max_hp: 20,
            attack: 4,
        }
    }

    pub fn is_dead(&self) -> bool {
        self.hp <= 0
    }
}

/// What the UI is showing on top of the map.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Playing,
    Inventory,
    Help,
    Dead,
}

/// Everything that makes up a run. Fully serialisable so it can be saved.
#[derive(Debug, Serialize, Deserialize)]
pub struct Game {
    pub map: Map,
    pub player: Player,
    pub monsters: Vec<Monster>,
    pub items: Vec<Item>,
    pub inventory: Inventory,
    /// Tiles the player can see right now; indexed by `Map::idx`.
    pub fov: Vec<bool>,
    /// Tiles the player has ever seen; indexed by `Map::idx`.
    pub seen: Vec<bool>,
    pub messages: Vec<String>,
    pub depth: u32,
    pub gold: u32,
    pub mode: Mode,
    pub turn: u64,
    pub rng: ChaCha8Rng,
}

impl Game {
    /// A fresh game at depth 1.
    pub fn new(rng: ChaCha8Rng) -> Self {
        let mut game = Self {
            map: Map::new(MAP_W, MAP_H),
            player: Player::new(Pos::new(1, 1)),
            monsters: Vec::new(),
            items: Vec::new(),
            inventory: Inventory::default(),
            fov: vec![false; (MAP_W * MAP_H) as usize],
            seen: vec![false; (MAP_W * MAP_H) as usize],
            messages: Vec::new(),
            depth: 0,
            gold: 0,
            mode: Mode::Playing,
            turn: 0,
            rng,
        };
        game.new_level(1);
        game
    }

    /// Builds the map and population for `depth` and puts the player at its start.
    fn new_level(&mut self, depth: u32) {
        self.depth = depth;
        self.map = dungeon::generate(&mut self.rng);
        self.monsters.clear();
        self.items.clear();
        self.mode = Mode::Playing;

        let start = self
            .map
            .rooms
            .first()
            .expect("the dungeon generator must produce rooms")
            .center();
        self.player.pos = start;
        self.monsters = monsters::spawn(&self.map, start, depth, &mut self.rng);
        self.items = items::spawn(&self.map, start, depth, &mut self.rng);

        let size = (self.map.width * self.map.height).max(0) as usize;
        self.fov = vec![false; size];
        self.seen = vec![false; size];
        self.compute_fov();

        if depth == 1 {
            self.message("You enter the dungeon. Find the stairs (>) and descend.");
        } else {
            self.message(&format!("You descend to depth {depth}."));
        }
    }

    /// Applies a command. Returns false when the game should exit.
    pub fn handle(&mut self, command: Command) -> bool {
        if command == Command::Quit {
            return false;
        }
        match self.mode {
            Mode::Dead => return false,
            Mode::Help => {
                self.mode = Mode::Playing;
                return true;
            }
            Mode::Inventory => {
                match command {
                    Command::Use(number) => self.use_item(number),
                    Command::ToggleInventory | Command::Cancel => self.mode = Mode::Playing,
                    Command::Save => self.save_game(),
                    _ => {}
                }
                return true;
            }
            Mode::Playing => {}
        }

        match command {
            Command::Move(dir) => self.try_move(dir),
            Command::Wait => self.end_turn(),
            Command::Pickup => self.pickup(),
            Command::Descend => self.descend(),
            Command::ToggleInventory => self.mode = Mode::Inventory,
            Command::Help => self.mode = Mode::Help,
            Command::Save => self.save_game(),
            Command::Cancel => return false,
            Command::Quit => return false,
            Command::Use(_) | Command::Unknown => {}
        }
        true
    }

    /// Whether the player can see `pos` right now.
    pub fn visible(&self, pos: Pos) -> bool {
        self.map
            .idx(pos)
            .map_or(false, |index| self.fov.get(index).copied().unwrap_or(false))
    }

    /// Appends a message to the log, keeping only the newest ones.
    pub fn message(&mut self, text: &str) {
        self.messages.push(text.to_string());
        if self.messages.len() > MAX_MESSAGES {
            let excess = self.messages.len() - MAX_MESSAGES;
            self.messages.drain(0..excess);
        }
    }

    fn try_move(&mut self, dir: Dir) {
        let (dx, dy) = dir.delta();
        let target = self.player.pos.offset(dx, dy);

        if let Some(index) = self
            .monsters
            .iter()
            .position(|monster| monster.pos == target && !monster.is_dead())
        {
            self.attack_monster(index);
            self.end_turn();
            return;
        }

        if !self.map.is_walkable(target) {
            return;
        }

        self.player.pos = target;

        if self.map.get(target) == Some(Tile::StairsDown) {
            self.message("You stand on stairs leading down. Press > to descend.");
        }
        if let Some(kind) = self
            .items
            .iter()
            .find(|item| item.pos == target)
            .map(|item| item.kind)
        {
            self.message(&format!("You see {} here. Press g to pick it up.", kind.name()));
        }

        self.end_turn();
    }

    fn attack_monster(&mut self, index: usize) {
        let damage = self.roll_damage(self.player.attack);
        let name = self.monsters[index].name();
        self.monsters[index].take_damage(damage);
        if self.monsters[index].is_dead() {
            self.monsters.remove(index);
            self.message(&format!("You slay the {name}."));
        } else {
            self.message(&format!("You hit the {name} for {damage} damage."));
        }
    }

    fn pickup(&mut self) {
        let Some(index) = self
            .items
            .iter()
            .position(|item| item.pos == self.player.pos)
        else {
            self.message("There is nothing here to pick up.");
            return;
        };

        let kind = self.items[index].kind;
        if kind.is_consumable() && self.inventory.len() >= INVENTORY_SLOTS {
            self.message("Your pack is full.");
            return;
        }

        let item = self.items.remove(index);
        match item.kind {
            ItemKind::Gold => {
                let amount = 10 + self.depth * 5;
                self.gold += amount;
                self.message(&format!("You pick up {amount} gold."));
            }
            kind => {
                self.inventory.add(kind);
                self.message(&format!("You pick up {}.", kind.name()));
            }
        }
        self.end_turn();
    }

    fn descend(&mut self) {
        if self.map.get(self.player.pos) != Some(Tile::StairsDown) {
            self.message("There are no stairs here.");
            return;
        }
        let depth = self.depth + 1;
        self.new_level(depth);
    }

    fn use_item(&mut self, number: u8) {
        let Some(index) = usize::from(number)
            .checked_sub(1)
            .filter(|&index| index < self.inventory.len())
        else {
            self.message("No such item.");
            return;
        };

        let kind = self.inventory.items[index];
        if kind == ItemKind::HealthPotion && self.player.hp >= self.player.max_hp {
            self.message("Your health is already full.");
            return;
        }
        let kind = self.inventory.remove(index).unwrap_or(kind);
        match kind {
            ItemKind::HealthPotion => {
                let healed = (self.player.max_hp - self.player.hp).clamp(0, 8);
                self.player.hp += healed;
                self.message(&format!(
                    "You drink the health potion and recover {healed} HP."
                ));
            }
            ItemKind::StrengthTonic => {
                self.player.attack += 1;
                self.message("You feel stronger! (+1 attack)");
            }
            ItemKind::ScrollOfBlink => {
                self.blink();
                self.message("The scroll crumbles; the dungeon blinks around you.");
            }
            ItemKind::Gold => {
                self.gold += 10;
                self.message("You pocket the gold.");
            }
        }
        self.mode = Mode::Playing;
        self.end_turn();
    }

    /// Teleports the player to a random free floor tile.
    fn blink(&mut self) {
        let candidates: Vec<Pos> = self
            .map
            .floor_positions()
            .into_iter()
            .filter(|pos| *pos != self.player.pos && !self.monsters.iter().any(|m| m.pos == *pos))
            .collect();
        if candidates.is_empty() {
            return;
        }
        let index = self.rng.gen_range(0..candidates.len());
        self.player.pos = candidates[index];
    }

    fn save_game(&mut self) {
        match save::save(self) {
            Ok(()) => self.message("Game saved."),
            Err(err) => self.message(&format!("Could not save the game: {err}")),
        }
    }

    /// Ends the player's turn: monsters act, then the field of view updates.
    fn end_turn(&mut self) {
        self.turn += 1;
        // Monsters act on what the player can see from the new position.
        self.compute_fov();
        self.monsters_turn();
        if self.player.is_dead() {
            self.mode = Mode::Dead;
            self.message("You die... Press any key to exit.");
            self.compute_fov();
            return;
        }
        self.compute_fov();
    }

    fn monsters_turn(&mut self) {
        let player_pos = self.player.pos;
        let mut occupied: HashSet<Pos> = self.monsters.iter().map(|monster| monster.pos).collect();
        occupied.insert(player_pos);

        for index in 0..self.monsters.len() {
            let action = {
                let monster = &self.monsters[index];
                let map = &self.map;
                let visible = &self.fov;
                monsters::choose_action(monster, player_pos, map, visible, &occupied, &mut self.rng)
            };

            match action {
                Action::Move(target) => {
                    if self.map.is_walkable(target) && !occupied.contains(&target) {
                        occupied.remove(&self.monsters[index].pos);
                        self.monsters[index].pos = target;
                        occupied.insert(target);
                    }
                }
                Action::Attack => {
                    let attack = self.monsters[index].attack;
                    let name = self.monsters[index].name();
                    let damage = self.roll_damage(attack);
                    self.player.hp -= damage;
                    self.message(&format!("The {name} hits you for {damage} damage."));
                    if self.player.is_dead() {
                        break;
                    }
                }
                Action::Wait => {}
            }
        }
    }

    fn roll_damage(&mut self, attack: i32) -> i32 {
        let roll: i32 = self.rng.gen_range(-1..=2);
        (attack + roll).max(1)
    }

    /// Recomputes what the player sees and wakes monsters that are in sight.
    fn compute_fov(&mut self) {
        self.fov = fov::compute(&self.map, self.player.pos, FOV_RADIUS);
        for (seen, visible) in self.seen.iter_mut().zip(self.fov.iter()) {
            if *visible {
                *seen = true;
            }
        }

        let map = &self.map;
        let visible = &self.fov;
        for monster in &mut self.monsters {
            if map
                .idx(monster.pos)
                .map_or(false, |index| visible.get(index).copied().unwrap_or(false))
            {
                monster.awake = true;
            }
        }
    }
}
