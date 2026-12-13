//! Game rules: gravity, locking, SRS rotation, hold, scoring and levels.

use crate::board::Board;
use crate::piece::{self, PieceKind, ALL_KINDS, SPAWN_X, SPAWN_Y};
use crate::rng::Rng;

/// Seconds a piece may rest on the stack before it locks.
pub const LOCK_DELAY: f64 = 0.5;
const MAX_LOCK_RESETS: u32 = 15;
const DAS: f64 = 0.15;
const ARR: f64 = 0.04;
const SOFT_DROP_INTERVAL: f64 = 0.035;
const PREVIEW_COUNT: usize = 5;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Phase {
    Playing,
    Paused,
    GameOver,
}

#[derive(Copy, Clone, Debug)]
pub struct ActivePiece {
    pub kind: PieceKind,
    pub rot: u8,
    pub x: i8,
    pub y: i8,
}

pub struct Game {
    board: Board,
    active: Option<ActivePiece>,
    hold: Option<PieceKind>,
    hold_used: bool,
    queue: Vec<PieceKind>,
    bag: Vec<PieceKind>,
    rng: Rng,
    score: u32,
    lines: u32,
    level: u32,
    phase: Phase,
    drop_timer: f64,
    lock_timer: f64,
    lock_resets: u32,
    soft_drop: bool,
    left_held: bool,
    right_held: bool,
    das_dir: i8,
    das_timer: f64,
}

impl Game {
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            board: Board::new(),
            active: None,
            hold: None,
            hold_used: false,
            queue: Vec::new(),
            bag: Vec::new(),
            rng: Rng::new(seed),
            score: 0,
            lines: 0,
            level: 1,
            phase: Phase::Playing,
            drop_timer: 0.0,
            lock_timer: 0.0,
            lock_resets: 0,
            soft_drop: false,
            left_held: false,
            right_held: false,
            das_dir: 0,
            das_timer: 0.0,
        };
        game.refill_queue();
        game.spawn_next();
        game
    }

    // ---------------------------------------------------------------- state

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn active(&self) -> Option<ActivePiece> {
        self.active
    }

    pub fn hold_piece(&self) -> Option<PieceKind> {
        self.hold
    }

    /// Upcoming pieces, nearest first (at least five).
    pub fn queue(&self) -> &[PieceKind] {
        &self.queue
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn score(&self) -> u32 {
        self.score
    }

    pub fn level(&self) -> u32 {
        self.level
    }

    pub fn lines(&self) -> u32 {
        self.lines
    }

    /// Row the active piece would land on if dropped straight down.
    pub fn ghost_y(&self) -> Option<i8> {
        let piece = self.active?;
        let mut y = piece.y;
        while self.board.fits(piece.kind, piece.rot, piece.x, y + 1) {
            y += 1;
        }
        Some(y)
    }

    // ------------------------------------------------------------ simulation

    pub fn update(&mut self, dt: f64) {
        if self.phase != Phase::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        self.update_das(dt);
        self.update_gravity(dt);
        self.update_lock(dt);
    }

    fn update_das(&mut self, dt: f64) {
        if self.das_dir == 0 {
            return;
        }
        self.das_timer -= dt;
        while self.das_timer <= 0.0 {
            self.das_timer += ARR;
            if !self.shift(self.das_dir) {
                self.das_timer = 0.0;
                break;
            }
        }
    }

    fn update_gravity(&mut self, dt: f64) {
        let interval = if self.soft_drop {
            SOFT_DROP_INTERVAL
        } else {
            self.gravity_interval()
        };
        self.drop_timer += dt;
        while self.drop_timer >= interval {
            self.drop_timer -= interval;
            if !self.step_down(self.soft_drop) {
                self.drop_timer = 0.0;
                break;
            }
        }
    }

    fn update_lock(&mut self, dt: f64) {
        let Some(piece) = self.active else { return };
        if self.board.fits(piece.kind, piece.rot, piece.x, piece.y + 1) {
            self.lock_timer = 0.0;
            return;
        }
        self.lock_timer += dt;
        if self.lock_timer >= LOCK_DELAY {
            self.lock_piece();
        }
    }

    /// Seconds per gravity step for the current level (the guideline curve).
    fn gravity_interval(&self) -> f64 {
        let level = self.level as f64;
        let seconds = (0.8 - (level - 1.0) * 0.007).powf(level - 1.0);
        seconds.max(0.02)
    }

    fn step_down(&mut self, award: bool) -> bool {
        let Some(piece) = self.active else {
            return false;
        };
        if self.board.fits(piece.kind, piece.rot, piece.x, piece.y + 1) {
            if let Some(p) = self.active.as_mut() {
                p.y += 1;
            }
            self.lock_timer = 0.0;
            if award {
                self.score += 1;
            }
            true
        } else {
            false
        }
    }

    fn shift(&mut self, dx: i8) -> bool {
        if self.phase != Phase::Playing {
            return false;
        }
        let Some(piece) = self.active else {
            return false;
        };
        let x = piece.x + dx;
        if !self.board.fits(piece.kind, piece.rot, x, piece.y) {
            return false;
        }
        if let Some(p) = self.active.as_mut() {
            p.x = x;
        }
        self.after_move();
        true
    }

    /// Reset the lock delay after a move or rotation, up to a capped number of
    /// resets per piece so a piece cannot be held above the stack forever.
    fn after_move(&mut self) {
        if self.lock_resets >= MAX_LOCK_RESETS {
            return;
        }
        let Some(piece) = self.active else { return };
        let grounded = !self.board.fits(piece.kind, piece.rot, piece.x, piece.y + 1);
        if grounded {
            self.lock_timer = 0.0;
            self.lock_resets += 1;
        }
    }

    fn lock_piece(&mut self) {
        let Some(piece) = self.active else { return };
        self.board.lock(piece.kind, piece.rot, piece.x, piece.y);
        self.active = None;
        let cleared = self.board.clear_lines();
        self.apply_clear(cleared);
        self.spawn_next();
    }

    fn apply_clear(&mut self, cleared: u32) {
        if cleared == 0 {
            return;
        }
        self.score += line_score(cleared, self.level);
        self.lines += cleared;
        self.level = 1 + self.lines / 10;
    }

    fn spawn_next(&mut self) {
        let kind = self.take_next();
        self.spawn(kind);
    }

    fn spawn(&mut self, kind: PieceKind) {
        self.hold_used = false;
        self.lock_timer = 0.0;
        self.lock_resets = 0;
        self.drop_timer = 0.0;
        if self.board.fits(kind, piece::SPAWN_ROT, SPAWN_X, SPAWN_Y) {
            self.active = Some(ActivePiece {
                kind,
                rot: piece::SPAWN_ROT,
                x: SPAWN_X,
                y: SPAWN_Y,
            });
        } else {
            self.active = None;
            self.phase = Phase::GameOver;
        }
    }

    // ----------------------------------------------------------- piece queue

    fn refill_queue(&mut self) {
        while self.queue.len() <= PREVIEW_COUNT {
            if self.bag.is_empty() {
                self.bag = ALL_KINDS.to_vec();
                let len = self.bag.len();
                for i in (1..len).rev() {
                    let j = self.rng.below(i + 1);
                    self.bag.swap(i, j);
                }
            }
            self.queue.push(self.bag.pop().expect("bag refilled above"));
        }
    }

    fn take_next(&mut self) -> PieceKind {
        let kind = self.queue.remove(0);
        self.refill_queue();
        kind
    }

    // -------------------------------------------------------------- actions

    /// Rotate the active piece: `dir` is +1 clockwise, -1 counter-clockwise.
    pub fn rotate(&mut self, dir: i8) {
        if self.phase != Phase::Playing {
            return;
        }
        let Some(piece) = self.active else { return };
        let from = piece.rot;
        let to = ((from as i8 + dir).rem_euclid(4)) as u8;
        for &(dx, dy_up) in piece::kicks(piece.kind, from, to) {
            let x = piece.x + dx;
            let y = piece.y - dy_up;
            if self.board.fits(piece.kind, to, x, y) {
                self.active = Some(ActivePiece {
                    kind: piece.kind,
                    rot: to,
                    x,
                    y,
                });
                self.after_move();
                return;
            }
        }
    }

    pub fn hard_drop(&mut self) {
        if self.phase != Phase::Playing {
            return;
        }
        let Some(piece) = self.active else { return };
        let mut dropped = 0;
        while self
            .board
            .fits(piece.kind, piece.rot, piece.x, piece.y + dropped + 1)
        {
            dropped += 1;
        }
        if let Some(p) = self.active.as_mut() {
            p.y += dropped;
        }
        self.score += 2 * dropped as u32;
        self.lock_piece();
    }

    pub fn hold(&mut self) {
        if self.phase != Phase::Playing || self.hold_used {
            return;
        }
        let Some(active) = self.active else { return };
        let incoming = match self.hold.replace(active.kind) {
            Some(kind) => kind,
            None => self.take_next(),
        };
        self.spawn(incoming);
        self.hold_used = true;
    }

    pub fn toggle_pause(&mut self) {
        self.phase = match self.phase {
            Phase::Playing => Phase::Paused,
            Phase::Paused => Phase::Playing,
            Phase::GameOver => Phase::GameOver,
        };
    }

    pub fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Self::new(seed);
    }

    // ---------------------------------------------------------------- input

    pub fn key_down(&mut self, code: &str) {
        match code {
            "ArrowLeft" | "KeyA" => self.press_horizontal(-1),
            "ArrowRight" | "KeyD" => self.press_horizontal(1),
            "ArrowDown" | "KeyS" => self.soft_drop = true,
            "ArrowUp" | "KeyX" | "KeyW" => self.rotate(1),
            "KeyZ" => self.rotate(-1),
            "KeyC" => self.hold(),
            "Space" => self.hard_drop(),
            "KeyP" | "Escape" => self.toggle_pause(),
            "Enter" => {
                if self.phase == Phase::GameOver {
                    self.restart();
                }
            }
            _ => {}
        }
    }

    pub fn key_up(&mut self, code: &str) {
        match code {
            "ArrowLeft" | "KeyA" => {
                self.left_held = false;
                self.release_horizontal();
            }
            "ArrowRight" | "KeyD" => {
                self.right_held = false;
                self.release_horizontal();
            }
            "ArrowDown" | "KeyS" => self.soft_drop = false,
            _ => {}
        }
    }

    pub fn clear_input(&mut self) {
        self.left_held = false;
        self.right_held = false;
        self.soft_drop = false;
        self.das_dir = 0;
        self.das_timer = 0.0;
    }

    fn press_horizontal(&mut self, dir: i8) {
        if dir < 0 {
            self.left_held = true;
        } else {
            self.right_held = true;
        }
        self.das_dir = dir;
        self.das_timer = DAS;
        self.shift(dir);
    }

    fn release_horizontal(&mut self) {
        self.das_dir = if self.left_held {
            -1
        } else if self.right_held {
            1
        } else {
            0
        };
        self.das_timer = DAS;
    }
}

/// Line-clear score for a clear at `level` (guideline values).
pub fn line_score(lines: u32, level: u32) -> u32 {
    let base = match lines {
        1 => 100,
        2 => 300,
        3 => 500,
        4 => 800,
        _ => 0,
    };
    base * level
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{COLS, ROWS};
    use std::collections::HashSet;

    fn game_with_piece(kind: PieceKind) -> Game {
        let mut game = Game::new(0x1234_5678);
        game.board = Board::new();
        game.phase = Phase::Playing;
        game.active = Some(ActivePiece {
            kind,
            rot: 0,
            x: SPAWN_X,
            y: 8,
        });
        game
    }

    #[test]
    fn seven_bag_deals_each_piece_once_per_bag() {
        let mut game = Game::new(42);
        let mut first_bag = HashSet::new();
        first_bag.insert(game.active().expect("spawned piece").kind);
        for _ in 0..6 {
            first_bag.insert(game.take_next());
        }
        assert_eq!(first_bag.len(), 7);

        let mut second_bag = HashSet::new();
        for _ in 0..7 {
            second_bag.insert(game.take_next());
        }
        assert_eq!(second_bag.len(), 7);
    }

    #[test]
    fn line_clear_removes_the_row_and_drops_the_rest() {
        let mut board = Board::new();
        let bottom = ROWS as i8 - 1;
        for x in 0..COLS as i8 {
            board.set(x, bottom, Some(PieceKind::I));
        }
        board.set(0, bottom - 1, Some(PieceKind::O));

        assert_eq!(board.clear_lines(), 1);
        assert_eq!(board.get(0, bottom), Some(PieceKind::O));
        assert!(board.get(1, bottom).is_none());
        assert!(board.get(0, bottom - 1).is_none());
    }

    #[test]
    fn line_scores_scale_with_level() {
        assert_eq!(line_score(0, 9), 0);
        assert_eq!(line_score(1, 1), 100);
        assert_eq!(line_score(2, 2), 600);
        assert_eq!(line_score(3, 4), 2000);
        assert_eq!(line_score(4, 3), 2400);
    }

    #[test]
    fn ten_lines_advance_a_level() {
        let mut game = Game::new(7);
        game.apply_clear(4);
        game.apply_clear(4);
        assert_eq!(game.level(), 1);
        game.apply_clear(2);
        assert_eq!(game.lines(), 10);
        assert_eq!(game.level(), 2);
    }

    #[test]
    fn t_piece_rotation_matches_srs() {
        let mut cells = PieceKind::T.cells(1).to_vec();
        cells.sort();
        assert_eq!(cells, vec![(1, 0), (1, 1), (1, 2), (2, 1)]);
    }

    #[test]
    fn i_piece_rotation_stays_in_its_4x4_box() {
        let mut cells = PieceKind::I.cells(1).to_vec();
        cells.sort();
        assert_eq!(cells, vec![(2, 0), (2, 1), (2, 2), (2, 3)]);
    }

    #[test]
    fn i_piece_kicks_off_the_left_wall() {
        // In R state the I piece hugs the left wall at x = -2; turning
        // clockwise needs the +2 SRS kick to fit again.
        let mut game = game_with_piece(PieceKind::I);
        game.active = Some(ActivePiece {
            kind: PieceKind::I,
            rot: 1,
            x: -2,
            y: 8,
        });
        game.rotate(1);
        let piece = game.active.expect("piece still active");
        assert_eq!(piece.rot, 2);
        assert_eq!(piece.x, 0);
        assert_eq!(piece.y, 8);
    }

    #[test]
    fn hold_can_only_be_swapped_once_per_piece() {
        let mut game = game_with_piece(PieceKind::T);
        game.hold();
        assert_eq!(game.hold_piece(), Some(PieceKind::T));
        let after_swap = game.active.expect("piece active").kind;
        game.hold();
        assert_eq!(game.hold_piece(), Some(PieceKind::T));
        assert_eq!(game.active.expect("piece active").kind, after_swap);
    }

    #[test]
    fn hard_drop_locks_the_piece_at_the_floor() {
        let mut game = game_with_piece(PieceKind::O);
        game.hard_drop();
        assert!(game.active.is_some());
        assert_eq!(game.board().get(4, ROWS as i8 - 1), Some(PieceKind::O));
        assert_eq!(game.board().get(5, ROWS as i8 - 1), Some(PieceKind::O));
    }

    #[test]
    fn held_direction_repeats_after_the_das_delay() {
        let mut game = game_with_piece(PieceKind::T);
        game.active = Some(ActivePiece {
            kind: PieceKind::T,
            rot: 0,
            x: 5,
            y: 8,
        });
        game.key_down("ArrowLeft");
        let after_press = game.active().expect("active").x;
        assert_eq!(after_press, 4);

        game.update(0.1);
        assert_eq!(game.active().expect("active").x, after_press);
        game.update(0.1);
        assert!(game.active().expect("active").x < after_press);
        game.key_up("ArrowLeft");
    }

    #[test]
    fn a_resting_piece_locks_after_the_lock_delay() {
        let floor = ROWS as i8 - 2;
        let mut game = game_with_piece(PieceKind::O);
        game.active = Some(ActivePiece {
            kind: PieceKind::O,
            rot: 0,
            x: 3,
            y: floor,
        });

        for _ in 0..4 {
            game.update(0.1);
        }
        assert!(game.board().get(4, floor + 1).is_none());

        for _ in 0..3 {
            game.update(0.1);
        }
        assert_eq!(game.board().get(4, floor + 1), Some(PieceKind::O));
        assert_eq!(game.board().get(5, floor + 1), Some(PieceKind::O));
    }

    #[test]
    fn locking_into_a_full_field_ends_the_game() {
        let mut game = Game::new(5);
        game.board = Board::new();
        for x in 0..COLS as i8 {
            game.board.set(x, 2, Some(PieceKind::I));
            game.board.set(x, 3, Some(PieceKind::I));
        }
        game.spawn_next();
        assert_eq!(game.phase(), Phase::GameOver);
        assert!(game.active().is_none());
    }

    #[test]
    fn clearing_two_rows_scores_a_double() {
        let mut game = game_with_piece(PieceKind::I);
        game.board = Board::new();
        for row in [ROWS as i8 - 2, ROWS as i8 - 1] {
            for x in 0..COLS as i8 - 1 {
                game.board.set(x, row, Some(PieceKind::T));
            }
        }
        game.active = Some(ActivePiece {
            kind: PieceKind::I,
            rot: 1,
            x: 7,
            y: 0,
        });
        game.hard_drop();

        assert_eq!(game.lines(), 2);
        // 18 cells hard dropped (2 each), plus a double at level 1.
        assert_eq!(game.score(), 18 * 2 + 300);
        assert!(game.board().get(0, ROWS as i8 - 1).is_none());
    }

    #[test]
    fn soft_drop_awards_one_point_per_cell() {
        let mut game = game_with_piece(PieceKind::O);
        game.active = Some(ActivePiece {
            kind: PieceKind::O,
            rot: 0,
            x: 3,
            y: 2,
        });
        game.key_down("ArrowDown");
        for _ in 0..10 {
            game.update(0.05);
        }
        game.key_up("ArrowDown");

        let dropped = (game.active().expect("still falling").y - 2) as u32;
        assert!(dropped > 0);
        assert_eq!(game.score(), dropped);
    }

    #[test]
    fn gravity_interval_follows_the_level_curve() {
        let mut game = Game::new(3);
        assert!((game.gravity_interval() - 1.0).abs() < 1e-9);
        game.level = 2;
        assert!((game.gravity_interval() - 0.793).abs() < 1e-9);
        game.level = 10;
        assert!(game.gravity_interval() < 0.1);
    }
}
