//! The playfield: 22 rows, the top two hidden above the visible area.

use crate::piece::PieceKind;

pub const COLS: usize = 10;
pub const ROWS: usize = 22;
pub const HIDDEN: usize = 2;

#[derive(Clone)]
pub struct Board {
    cells: [[Option<PieceKind>; COLS]; ROWS],
}

impl Board {
    pub fn new() -> Self {
        Self {
            cells: [[None; COLS]; ROWS],
        }
    }

    pub fn get(&self, x: i8, y: i8) -> Option<PieceKind> {
        if x < 0 || y < 0 || x >= COLS as i8 || y >= ROWS as i8 {
            return None;
        }
        self.cells[y as usize][x as usize]
    }

    pub fn set(&mut self, x: i8, y: i8, kind: Option<PieceKind>) {
        if x < 0 || y < 0 || x >= COLS as i8 || y >= ROWS as i8 {
            return;
        }
        self.cells[y as usize][x as usize] = kind;
    }

    /// Can `kind` sit at (`x`, `y`) with rotation `rot` without overlapping
    /// the walls, the floor or a locked cell?
    pub fn fits(&self, kind: PieceKind, rot: u8, x: i8, y: i8) -> bool {
        kind.cells(rot).iter().all(|&(cx, cy)| {
            let bx = x + cx;
            let by = y + cy;
            bx >= 0
                && bx < COLS as i8
                && by >= 0
                && by < ROWS as i8
                && self.cells[by as usize][bx as usize].is_none()
        })
    }

    pub fn lock(&mut self, kind: PieceKind, rot: u8, x: i8, y: i8) {
        for (cx, cy) in kind.cells(rot) {
            self.set(x + cx, y + cy, Some(kind));
        }
    }

    /// Remove every full row, drop the rows above it down, and return how many
    /// rows were cleared.
    pub fn clear_lines(&mut self) -> u32 {
        let mut cleared = 0;
        let mut dst = ROWS;
        for src in (0..ROWS).rev() {
            if self.cells[src].iter().all(|cell| cell.is_some()) {
                cleared += 1;
            } else {
                dst -= 1;
                self.cells[dst] = self.cells[src];
            }
        }
        for row in self.cells.iter_mut().take(dst) {
            *row = [None; COLS];
        }
        cleared
    }
}
