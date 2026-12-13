//! Tetromino shapes and SRS wall-kick data.

/// The seven tetrominoes.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum PieceKind {
    I,
    O,
    T,
    S,
    Z,
    J,
    L,
}

pub const ALL_KINDS: [PieceKind; 7] = [
    PieceKind::I,
    PieceKind::O,
    PieceKind::T,
    PieceKind::S,
    PieceKind::Z,
    PieceKind::J,
    PieceKind::L,
];

/// Spawn box position: the 4x4 box is placed so that every piece lands in
/// the middle of the 10 wide playfield. Spawn row is the first visible row.
pub const SPAWN_X: i8 = 3;
pub const SPAWN_Y: i8 = 2;
pub const SPAWN_ROT: u8 = 0;

impl PieceKind {
    pub fn color(self) -> &'static str {
        match self {
            PieceKind::I => "#22d3ee",
            PieceKind::O => "#facc15",
            PieceKind::T => "#a855f7",
            PieceKind::S => "#22c55e",
            PieceKind::Z => "#ef4444",
            PieceKind::J => "#3b82f6",
            PieceKind::L => "#f97316",
        }
    }

    /// Cells of the piece in its spawn (rotation 0) orientation, expressed in a
    /// 4x4 box with the origin at the top left.
    const fn base(self) -> [(i8, i8); 4] {
        match self {
            PieceKind::I => [(0, 1), (1, 1), (2, 1), (3, 1)],
            PieceKind::O => [(1, 0), (2, 0), (1, 1), (2, 1)],
            PieceKind::T => [(1, 0), (0, 1), (1, 1), (2, 1)],
            PieceKind::S => [(1, 0), (2, 0), (0, 1), (1, 1)],
            PieceKind::Z => [(0, 0), (1, 0), (1, 1), (2, 1)],
            PieceKind::J => [(0, 0), (0, 1), (1, 1), (2, 1)],
            PieceKind::L => [(2, 0), (0, 1), (1, 1), (2, 1)],
        }
    }

    /// Cells of the piece for one of the four rotation states (0 = spawn,
    /// each step is a clockwise quarter turn) in the same 4x4 box.
    pub const fn cells(self, rot: u8) -> [(i8, i8); 4] {
        let mut cells = self.base();
        if matches!(self, PieceKind::O) {
            return cells;
        }
        // I turns inside its 4x4 box, the rest around the centre of a 3x3 box.
        let n: i8 = if matches!(self, PieceKind::I) { 4 } else { 3 };
        let mut turns = rot & 3;
        while turns > 0 {
            let mut i = 0;
            while i < 4 {
                let (x, y) = cells[i];
                cells[i] = (n - 1 - y, x);
                i += 1;
            }
            turns -= 1;
        }
        cells
    }
}

/// SRS wall kicks for a rotation `from` -> `to`, in the usual (x, y-up)
/// convention. The caller flips y for the screen grid.
pub fn kicks(kind: PieceKind, from: u8, to: u8) -> &'static [(i8, i8)] {
    if matches!(kind, PieceKind::O) {
        return &[(0, 0)];
    }
    if matches!(kind, PieceKind::I) {
        return match (from, to) {
            (0, 1) => &[(0, 0), (-2, 0), (1, 0), (-2, -1), (1, 2)],
            (1, 0) => &[(0, 0), (2, 0), (-1, 0), (2, 1), (-1, -2)],
            (1, 2) => &[(0, 0), (-1, 0), (2, 0), (-1, 2), (2, -1)],
            (2, 1) => &[(0, 0), (1, 0), (-2, 0), (1, -2), (-2, 1)],
            (2, 3) => &[(0, 0), (2, 0), (-1, 0), (2, 1), (-1, -2)],
            (3, 2) => &[(0, 0), (-2, 0), (1, 0), (-2, -1), (1, 2)],
            (3, 0) => &[(0, 0), (1, 0), (-2, 0), (1, -2), (-2, 1)],
            (0, 3) => &[(0, 0), (-1, 0), (2, 0), (-1, 2), (2, -1)],
            _ => &[(0, 0)],
        };
    }
    match (from, to) {
        (0, 1) => &[(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)],
        (1, 0) => &[(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
        (1, 2) => &[(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
        (2, 1) => &[(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)],
        (2, 3) => &[(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)],
        (3, 2) => &[(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
        (3, 0) => &[(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
        (0, 3) => &[(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)],
        _ => &[(0, 0)],
    }
}
