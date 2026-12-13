//! Drawing the game with crossterm.

use std::io;

use crossterm::cursor::MoveTo;
use crossterm::queue;
use crossterm::style::{Color, Print, ResetColor, SetForegroundColor};

use crate::core::{Pos, Tile, MAP_H, MAP_W};
use crate::game::{Game, Mode, PLAYER_GLYPH};
use crate::items::ItemKind;
use crate::monsters::MonsterKind;

/// A blank cell: a space in the terminal's default colour.
const BLANK: Cell = Cell {
    ch: ' ',
    fg: Color::Reset,
};

/// Shown on its own when the terminal cannot fit the layout.
const TOO_SMALL: &str = "Terminal too small";

/// The controls summary on the bottom line.
const HELP_BAR: &str =
    "[hjkl/yubn] move  . wait  g get  > stairs  i inventory  S save  ? help  Q quit";

/// One character cell of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
}

/// Draws frames, writing only the cells that changed since the last frame.
pub struct Renderer {
    cols: u16,
    rows: u16,
    previous: Vec<Cell>,
}

impl Renderer {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols,
            rows,
            previous: Vec::new(),
        }
    }

    /// Called when the terminal is resized; forces a repaint of every cell.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.cols = cols;
        self.rows = rows;
        self.previous.clear();
    }

    /// Draws the current frame of `game` to `out`.
    pub fn render(&mut self, out: &mut impl io::Write, game: &Game) -> io::Result<()> {
        let frame = compose(game, self.cols, self.rows);
        let repaint_all = self.previous.len() != frame.len();
        let cols = usize::from(self.cols).max(1);

        for (index, cell) in frame.iter().enumerate() {
            if !repaint_all && self.previous.get(index) == Some(cell) {
                continue;
            }
            let x = (index % cols) as u16;
            let y = (index / cols) as u16;
            queue!(
                out,
                MoveTo(x, y),
                SetForegroundColor(cell.fg),
                Print(cell.ch)
            )?;
        }

        queue!(out, ResetColor)?;
        out.flush()?;
        self.previous = frame;
        Ok(())
    }
}

/// The whole screen as `cols * rows` cells in row-major order. This is what
/// `Renderer::render` draws, and its pure form makes rendering testable.
pub fn compose(game: &Game, cols: u16, rows: u16) -> Vec<Cell> {
    let cols = i32::from(cols);
    let rows = i32::from(rows);
    let mut cells = vec![BLANK; (cols.max(0) as usize) * (rows.max(0) as usize)];

    if cols < MAP_W || rows < MAP_H + 4 {
        put_text(&mut cells, cols, rows, Pos::new(0, 0), TOO_SMALL, Color::White);
        return cells;
    }

    draw_map(&mut cells, cols, rows, game);
    draw_status(&mut cells, cols, rows, game);
    draw_messages(&mut cells, cols, rows, game);
    put_text(
        &mut cells,
        cols,
        rows,
        Pos::new(0, MAP_H + 3),
        HELP_BAR,
        Color::DarkGrey,
    );

    match game.mode {
        Mode::Playing => {}
        Mode::Inventory => draw_inventory(&mut cells, cols, rows, game),
        Mode::Help => draw_help(&mut cells, cols, rows),
        Mode::Dead => draw_dead(&mut cells, cols, rows, game),
    }

    cells
}

/// Writes one character if it falls on the screen.
fn set_cell(cells: &mut [Cell], cols: i32, rows: i32, x: i32, y: i32, ch: char, fg: Color) {
    if x < 0 || y < 0 || x >= cols || y >= rows {
        return;
    }
    if let Some(cell) = cells.get_mut((y * cols + x) as usize) {
        *cell = Cell { ch, fg };
    }
}

/// Writes `text` starting at `origin`, clipped to the screen. Returns the
/// column just past the last character.
fn put_text(cells: &mut [Cell], cols: i32, rows: i32, origin: Pos, text: &str, fg: Color) -> i32 {
    let mut x = origin.x;
    for ch in text.chars() {
        set_cell(cells, cols, rows, x, origin.y, ch, fg);
        x += 1;
    }
    x
}

/// Whether `pos` falls inside the map area of the layout.
fn in_map_area(pos: Pos) -> bool {
    pos.x >= 0 && pos.y >= 0 && pos.x < MAP_W && pos.y < MAP_H
}

fn tile_color(tile: Tile) -> Color {
    match tile {
        Tile::StairsDown => Color::Yellow,
        Tile::Wall | Tile::Floor => Color::White,
    }
}

fn item_color(kind: ItemKind) -> Color {
    match kind {
        ItemKind::HealthPotion => Color::Red,
        ItemKind::StrengthTonic => Color::Magenta,
        ItemKind::ScrollOfBlink => Color::Cyan,
        ItemKind::Gold => Color::Yellow,
    }
}

fn monster_color(kind: MonsterKind) -> Color {
    match kind {
        MonsterKind::Rat => Color::Grey,
        MonsterKind::Goblin => Color::Green,
        MonsterKind::Orc => Color::Yellow,
        MonsterKind::Troll => Color::Red,
    }
}

/// Draws the map, then the items, monsters and player that stand on it.
fn draw_map(cells: &mut [Cell], cols: i32, rows: i32, game: &Game) {
    let map = &game.map;
    let width = map.width.min(MAP_W);
    let height = map.height.min(MAP_H);

    for y in 0..height {
        for x in 0..width {
            let pos = Pos::new(x, y);
            let (Some(tile), Some(index)) = (map.get(pos), map.idx(pos)) else {
                continue;
            };
            if !game.seen.get(index).copied().unwrap_or(false) {
                continue;
            }
            let (ch, fg) = if game.visible(pos) {
                (tile.glyph(), tile_color(tile))
            } else {
                (tile.glyph(), Color::DarkGrey)
            };
            set_cell(cells, cols, rows, x, y, ch, fg);
        }
    }

    for item in &game.items {
        if !in_map_area(item.pos) || !game.visible(item.pos) {
            continue;
        }
        set_cell(
            cells,
            cols,
            rows,
            item.pos.x,
            item.pos.y,
            item.kind.glyph(),
            item_color(item.kind),
        );
    }

    for monster in &game.monsters {
        if !in_map_area(monster.pos) || !game.visible(monster.pos) {
            continue;
        }
        set_cell(
            cells,
            cols,
            rows,
            monster.pos.x,
            monster.pos.y,
            monster.glyph(),
            monster_color(monster.kind),
        );
    }

    // The player always stands somewhere the player can see.
    if in_map_area(game.player.pos) {
        set_cell(
            cells,
            cols,
            rows,
            game.player.pos.x,
            game.player.pos.y,
            PLAYER_GLYPH,
            Color::White,
        );
    }
}

/// Draws depth, hit points, attack, gold and turn count on the status line.
fn draw_status(cells: &mut [Cell], cols: i32, rows: i32, game: &Game) {
    let y = MAP_H;
    let player = &game.player;
    let ratio = if player.max_hp > 0 {
        f64::from(player.hp) / f64::from(player.max_hp)
    } else {
        0.0
    };
    let hp_color = if ratio > 0.6 {
        Color::Green
    } else if ratio > 0.3 {
        Color::Yellow
    } else {
        Color::Red
    };

    let mut x = put_text(
        cells,
        cols,
        rows,
        Pos::new(0, y),
        &format!("Depth {}", game.depth),
        Color::Cyan,
    );
    x = put_text(
        cells,
        cols,
        rows,
        Pos::new(x, y),
        &format!("  HP {}/{}", player.hp, player.max_hp),
        hp_color,
    );
    x = put_text(
        cells,
        cols,
        rows,
        Pos::new(x, y),
        &format!("  Atk {}", player.attack),
        Color::White,
    );
    x = put_text(
        cells,
        cols,
        rows,
        Pos::new(x, y),
        &format!("  Gold {}", game.gold),
        Color::Yellow,
    );
    put_text(
        cells,
        cols,
        rows,
        Pos::new(x, y),
        &format!("  Turn {}", game.turn),
        Color::White,
    );
}

/// Shows the last two messages; the older one is dim.
fn draw_messages(cells: &mut [Cell], cols: i32, rows: i32, game: &Game) {
    let count = game.messages.len();
    if count >= 2 {
        if let Some(text) = game.messages.get(count - 2) {
            put_text(
                cells,
                cols,
                rows,
                Pos::new(0, MAP_H + 1),
                text,
                Color::DarkGrey,
            );
        }
    }
    if let Some(text) = game.messages.last() {
        put_text(
            cells,
            cols,
            rows,
            Pos::new(0, MAP_H + 2),
            text,
            Color::White,
        );
    }
}

fn truncate(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Draws a bordered box centred on the map area, `lines` inside it.
fn draw_box(cells: &mut [Cell], cols: i32, rows: i32, title: &str, lines: &[(String, Color)]) {
    let content_width = lines
        .iter()
        .map(|(text, _)| text.chars().count())
        .chain(std::iter::once(title.chars().count() + 4))
        .max()
        .unwrap_or(0) as i32;
    let box_w = (content_width + 4).clamp(20, MAP_W - 2);
    let box_h = (lines.len() as i32 + 2).clamp(3, MAP_H - 1);
    let x0 = (MAP_W - box_w) / 2;
    let y0 = (MAP_H - box_h) / 2;

    for x in 0..box_w {
        let top = match x {
            0 => '┌',
            x if x == box_w - 1 => '┐',
            _ => '─',
        };
        let bottom = match x {
            0 => '└',
            x if x == box_w - 1 => '┘',
            _ => '─',
        };
        set_cell(cells, cols, rows, x0 + x, y0, top, Color::White);
        set_cell(
            cells,
            cols,
            rows,
            x0 + x,
            y0 + box_h - 1,
            bottom,
            Color::White,
        );
    }
    for y in 1..box_h - 1 {
        set_cell(cells, cols, rows, x0, y0 + y, '│', Color::White);
        set_cell(
            cells,
            cols,
            rows,
            x0 + box_w - 1,
            y0 + y,
            '│',
            Color::White,
        );
    }

    put_text(cells, cols, rows, Pos::new(x0 + 2, y0), title, Color::Yellow);

    let inner_width = (box_w - 4).max(0) as usize;
    for (index, (text, fg)) in lines.iter().enumerate() {
        let y = y0 + 1 + index as i32;
        if y >= y0 + box_h - 1 {
            break;
        }
        put_text(
            cells,
            cols,
            rows,
            Pos::new(x0 + 2, y),
            &truncate(text, inner_width),
            *fg,
        );
    }
}

fn draw_inventory(cells: &mut [Cell], cols: i32, rows: i32, game: &Game) {
    let mut lines: Vec<(String, Color)> = Vec::new();
    if game.inventory.items.is_empty() {
        lines.push(("(empty)".to_string(), Color::DarkGrey));
    } else {
        for (index, kind) in game.inventory.items.iter().enumerate() {
            lines.push((
                format!("{}) {} - {}", index + 1, kind.name(), kind.description()),
                Color::White,
            ));
        }
    }
    lines.push((String::new(), Color::Reset));
    lines.push(("1-9 use an item. i or Esc closes.".to_string(), Color::DarkGrey));
    draw_box(cells, cols, rows, "Inventory", &lines);
}

fn draw_help(cells: &mut [Cell], cols: i32, rows: i32) {
    let lines: Vec<(String, Color)> = vec![
        ("hjkl / yubn / arrows   move".to_string(), Color::White),
        ("g                       pick up an item".to_string(), Color::White),
        (">                       descend the stairs".to_string(), Color::White),
        ("i                       show the inventory".to_string(), Color::White),
        ("1-9                     use an item (in the inventory)".to_string(), Color::White),
        (". / Space               wait a turn".to_string(), Color::White),
        ("S                       save the game".to_string(), Color::White),
        ("?                       show this help".to_string(), Color::White),
        ("Q / Ctrl+C              quit".to_string(), Color::White),
        ("Esc                     close this help, or quit in play".to_string(), Color::White),
        (String::new(), Color::Reset),
        ("Press any key to close.".to_string(), Color::DarkGrey),
    ];
    draw_box(cells, cols, rows, "Help", &lines);
}

fn draw_dead(cells: &mut [Cell], cols: i32, rows: i32, game: &Game) {
    let lines: Vec<(String, Color)> = vec![
        ("GAME OVER".to_string(), Color::Red),
        (String::new(), Color::Reset),
        (format!("Depth {}", game.depth), Color::White),
        (format!("Gold {}", game.gold), Color::Yellow),
        (format!("Turns {}", game.turn), Color::White),
        (String::new(), Color::Reset),
        ("Press any key to exit.".to_string(), Color::DarkGrey),
    ];
    draw_box(cells, cols, rows, "You died", &lines);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Map;
    use crate::game::Player;
    use crate::items::{Inventory, ItemKind};
    use crate::monsters::Monster;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    const COLS: u16 = 100;
    const ROWS: u16 = 40;

    /// A game built by hand so the tests do not depend on the generator,
    /// field of view or item modules.
    fn test_game() -> Game {
        let mut map = Map::new(MAP_W, MAP_H);
        map.set(Pos::new(3, 3), Tile::Floor);
        map.set(Pos::new(4, 3), Tile::Wall);
        map.set(Pos::new(5, 3), Tile::StairsDown);

        let size = (MAP_W * MAP_H) as usize;
        let mut fov = vec![false; size];
        let mut seen = vec![false; size];
        for pos in [Pos::new(3, 3), Pos::new(4, 3), Pos::new(5, 3)] {
            if let Some(index) = map.idx(pos) {
                seen[index] = true;
                // (4, 3) has been seen but is not in the field of view now.
                fov[index] = pos != Pos::new(4, 3);
            }
        }

        Game {
            map,
            player: Player::new(Pos::new(3, 3)),
            monsters: Vec::new(),
            items: Vec::new(),
            inventory: Inventory::default(),
            fov,
            seen,
            messages: vec!["First message".to_string(), "Second message".to_string()],
            depth: 2,
            gold: 42,
            mode: Mode::Playing,
            turn: 7,
            rng: ChaCha8Rng::seed_from_u64(1),
        }
    }

    fn row_string(cells: &[Cell], cols: u16, row: i32) -> String {
        let width = usize::from(cols);
        let start = row as usize * width;
        cells[start..start + width].iter().map(|cell| cell.ch).collect()
    }

    fn screen_text(cells: &[Cell], cols: u16, rows: u16) -> String {
        (0..i32::from(rows))
            .map(|row| row_string(cells, cols, row))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn cell_at(cells: &[Cell], cols: u16, pos: Pos) -> Cell {
        cells[pos.y as usize * usize::from(cols) + pos.x as usize]
    }

    #[test]
    fn compose_has_one_cell_per_screen_cell() {
        let game = test_game();
        assert_eq!(
            compose(&game, COLS, ROWS).len(),
            usize::from(COLS) * usize::from(ROWS)
        );
    }

    #[test]
    fn player_is_drawn_white() {
        let game = test_game();
        let cells = compose(&game, COLS, ROWS);
        let cell = cell_at(&cells, COLS, game.player.pos);
        assert_eq!(cell.ch, PLAYER_GLYPH);
        assert_eq!(cell.fg, Color::White);
    }

    #[test]
    fn visible_stairs_are_drawn() {
        let game = test_game();
        let cells = compose(&game, COLS, ROWS);
        assert_eq!(cell_at(&cells, COLS, Pos::new(5, 3)).ch, '>');
    }

    #[test]
    fn status_row_shows_depth_hp_attack_gold_and_turn() {
        let game = test_game();
        let cells = compose(&game, COLS, ROWS);
        let status = row_string(&cells, COLS, MAP_H);
        assert!(status.contains("Depth 2"), "{status}");
        assert!(status.contains("HP 20/20"), "{status}");
        assert!(status.contains("Atk 4"), "{status}");
        assert!(status.contains("Gold 42"), "{status}");
        assert!(status.contains("Turn 7"), "{status}");
    }

    #[test]
    fn seen_but_not_visible_tiles_are_dim() {
        let game = test_game();
        let cells = compose(&game, COLS, ROWS);
        let cell = cell_at(&cells, COLS, Pos::new(4, 3));
        assert_eq!(cell.ch, '#');
        assert_eq!(cell.fg, Color::DarkGrey);
    }

    #[test]
    fn unseen_tiles_are_blank() {
        let game = test_game();
        let cells = compose(&game, COLS, ROWS);
        let cell = cell_at(&cells, COLS, Pos::new(20, 10));
        assert_eq!(cell.ch, ' ');
        assert_eq!(cell.fg, Color::Reset);
    }

    #[test]
    fn monster_outside_the_fov_is_not_drawn() {
        let mut game = test_game();
        // (4, 3) is a wall the player has seen but cannot see now.
        game.monsters.push(Monster {
            pos: Pos::new(4, 3),
            kind: MonsterKind::Rat,
            hp: 3,
            max_hp: 3,
            attack: 1,
            awake: false,
        });
        let cells = compose(&game, COLS, ROWS);
        let cell = cell_at(&cells, COLS, Pos::new(4, 3));
        assert_eq!(cell.ch, '#');
        assert_eq!(cell.fg, Color::DarkGrey);
    }

    #[test]
    fn messages_are_shown_with_the_older_one_dim() {
        let game = test_game();
        let cells = compose(&game, COLS, ROWS);
        let older = row_string(&cells, COLS, MAP_H + 1);
        let newest = row_string(&cells, COLS, MAP_H + 2);
        assert!(older.starts_with("First message"), "{older}");
        assert!(newest.starts_with("Second message"), "{newest}");
        assert_eq!(
            cell_at(&cells, COLS, Pos::new(0, MAP_H + 1)).fg,
            Color::DarkGrey
        );
        assert_eq!(
            cell_at(&cells, COLS, Pos::new(0, MAP_H + 2)).fg,
            Color::White
        );
    }

    #[test]
    fn help_bar_is_always_shown() {
        let game = test_game();
        let cells = compose(&game, COLS, ROWS);
        let bar = row_string(&cells, COLS, MAP_H + 3);
        assert!(bar.starts_with(HELP_BAR), "{bar}");
    }

    #[test]
    fn inventory_overlay_lists_items() {
        let mut game = test_game();
        game.inventory.items.push(ItemKind::HealthPotion);
        game.mode = Mode::Inventory;
        let cells = compose(&game, COLS, ROWS);
        let text = screen_text(&cells, COLS, ROWS);
        assert!(text.contains(ItemKind::HealthPotion.name()), "{text}");
        assert!(
            text.contains(ItemKind::HealthPotion.description()),
            "{text}"
        );
        assert!(text.contains("1)"), "{text}");
    }

    #[test]
    fn inventory_overlay_reports_an_empty_pack() {
        let mut game = test_game();
        game.mode = Mode::Inventory;
        let cells = compose(&game, COLS, ROWS);
        let text = screen_text(&cells, COLS, ROWS);
        assert!(text.contains("(empty)"), "{text}");
    }

    #[test]
    fn dead_overlay_reports_the_run() {
        let mut game = test_game();
        game.mode = Mode::Dead;
        game.player.hp = 0;
        let cells = compose(&game, COLS, ROWS);
        let text = screen_text(&cells, COLS, ROWS);
        assert!(text.contains("GAME OVER"), "{text}");
        assert!(text.contains("Press any key to exit."), "{text}");
        assert!(text.contains("Depth 2"), "{text}");
        assert!(text.contains("Gold 42"), "{text}");
        assert!(text.contains("Turns 7"), "{text}");
    }

    #[test]
    fn too_small_terminal_shows_one_line() {
        let game = test_game();
        let cells = compose(&game, 20, 5);
        assert_eq!(cells.len(), 20 * 5);
        let row = row_string(&cells, 20, 0);
        assert!(row.starts_with(TOO_SMALL), "{row}");
        for cell in cells.iter().skip(20) {
            assert_eq!(*cell, BLANK);
        }
    }

    #[test]
    fn minimum_size_still_renders_the_game() {
        let game = test_game();
        let cols = MAP_W as u16;
        let rows = (MAP_H + 4) as u16;
        let cells = compose(&game, cols, rows);
        assert_eq!(cell_at(&cells, cols, game.player.pos).ch, PLAYER_GLYPH);
    }

    #[test]
    fn render_writes_the_player_and_repaints_only_changes() {
        let game = test_game();
        let mut renderer = Renderer::new(COLS, ROWS);

        let mut first = Vec::new();
        renderer.render(&mut first, &game).expect("render to a buffer");
        assert!(first.contains(&b'@'));

        let mut second = Vec::new();
        renderer.render(&mut second, &game).expect("render to a buffer");
        assert!(!second.contains(&b'@'), "an unchanged frame repaints no cells");

        renderer.resize(COLS, ROWS);
        let mut third = Vec::new();
        renderer.render(&mut third, &game).expect("render to a buffer");
        assert!(third.contains(&b'@'), "a resize repaints every cell");
    }
}
