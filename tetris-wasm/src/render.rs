//! Canvas 2D rendering, written in Rust through web-sys.

use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::board::{COLS, HIDDEN, ROWS};
use crate::game::{Game, Phase};
use crate::piece::{PieceKind, SPAWN_ROT};

pub const CANVAS_W: f64 = 652.0;
pub const CANVAS_H: f64 = 688.0;

const CELL: f64 = 30.0;
const BOARD_X: f64 = 176.0;
const BOARD_Y: f64 = 44.0;
const BOARD_W: f64 = COLS as f64 * CELL;
const BOARD_H: f64 = (ROWS - HIDDEN) as f64 * CELL;
const VISIBLE_ROWS: usize = ROWS - HIDDEN;

const LEFT_X: f64 = 24.0;
const SIDE_W: f64 = 132.0;
const HOLD_Y: f64 = 64.0;
const HOLD_H: f64 = 112.0;
const NEXT_X: f64 = 496.0;
const NEXT_Y: f64 = 64.0;
const NEXT_H: f64 = 530.0;
const PREVIEW_CELL: f64 = 20.0;

const BG: &str = "#0b0e14";
const PANEL: &str = "#121826";
const PANEL_LINE: &str = "#202b40";
const GRID: &str = "rgba(148, 170, 205, 0.06)";
const TEXT_DIM: &str = "#6f7f99";
const TEXT: &str = "#e6edf7";
const ACCENT: &str = "#57d8ff";

pub struct Renderer {
    ctx: CanvasRenderingContext2d,
}

impl Renderer {
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, JsValue> {
        let dpr = web_sys::window()
            .map(|window| window.device_pixel_ratio())
            .unwrap_or(1.0)
            .max(1.0);
        canvas.set_width((CANVAS_W * dpr).round() as u32);
        canvas.set_height((CANVAS_H * dpr).round() as u32);
        let ctx = canvas
            .get_context("2d")?
            .ok_or_else(|| JsValue::from_str("2d canvas context unavailable"))?
            .dyn_into::<CanvasRenderingContext2d>()?;
        ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0)?;
        Ok(Self { ctx })
    }

    pub fn draw(&self, game: &Game) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        ctx.set_fill_style_str(BG);
        ctx.fill_rect(0.0, 0.0, CANVAS_W, CANVAS_H);

        self.title();
        self.draw_board(game)?;
        self.draw_hold(game)?;
        self.draw_next(game)?;
        self.draw_stats(game)?;
        self.draw_overlay(game)?;
        Ok(())
    }

    fn title(&self) {
        let _ = self.text("TETRIS", LEFT_X, 27.0, 20.0, TEXT, "left", "700");
        let _ = self.text(
            "RUST · WASM",
            CANVAS_W - LEFT_X,
            27.0,
            10.0,
            TEXT_DIM,
            "right",
            "600",
        );
    }

    fn draw_board(&self, game: &Game) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        ctx.set_fill_style_str("#070a10");
        self.round_rect(
            BOARD_X - 6.0,
            BOARD_Y - 6.0,
            BOARD_W + 12.0,
            BOARD_H + 12.0,
            12.0,
        );
        ctx.fill();
        ctx.set_stroke_style_str(PANEL_LINE);
        ctx.set_line_width(1.5);
        ctx.stroke();

        ctx.set_stroke_style_str(GRID);
        ctx.set_line_width(1.0);
        ctx.begin_path();
        for col in 0..=COLS {
            let x = BOARD_X + col as f64 * CELL;
            ctx.move_to(x, BOARD_Y);
            ctx.line_to(x, BOARD_Y + BOARD_H);
        }
        for row in 0..=VISIBLE_ROWS {
            let y = BOARD_Y + row as f64 * CELL;
            ctx.move_to(BOARD_X, y);
            ctx.line_to(BOARD_X + BOARD_W, y);
        }
        ctx.stroke();

        for row in HIDDEN..ROWS {
            for col in 0..COLS {
                if let Some(kind) = game.board().get(col as i8, row as i8) {
                    self.block(
                        BOARD_X + col as f64 * CELL,
                        BOARD_Y + (row - HIDDEN) as f64 * CELL,
                        CELL,
                        kind,
                        1.0,
                    )?;
                }
            }
        }

        if let Some(piece) = game.active() {
            let ghost_y = game.ghost_y().unwrap_or(piece.y);
            if ghost_y != piece.y {
                for (cx, cy) in piece.kind.cells(piece.rot) {
                    let ghost_row = ghost_y + cy;
                    if ghost_row >= HIDDEN as i8 {
                        self.ghost(
                            BOARD_X + (piece.x + cx) as f64 * CELL,
                            BOARD_Y + (ghost_row - HIDDEN as i8) as f64 * CELL,
                            CELL,
                            piece.kind,
                        )?;
                    }
                }
            }
            for (cx, cy) in piece.kind.cells(piece.rot) {
                let row = piece.y + cy;
                if row >= HIDDEN as i8 {
                    self.block(
                        BOARD_X + (piece.x + cx) as f64 * CELL,
                        BOARD_Y + (row - HIDDEN as i8) as f64 * CELL,
                        CELL,
                        piece.kind,
                        1.0,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn draw_hold(&self, game: &Game) -> Result<(), JsValue> {
        self.panel(LEFT_X, HOLD_Y, SIDE_W, HOLD_H);
        self.text(
            "HOLD",
            LEFT_X + SIDE_W / 2.0,
            HOLD_Y + 22.0,
            11.0,
            TEXT_DIM,
            "center",
            "600",
        )?;
        if let Some(kind) = game.hold_piece() {
            self.preview(kind, LEFT_X + SIDE_W / 2.0, HOLD_Y + 68.0)?;
        }
        Ok(())
    }

    fn draw_next(&self, game: &Game) -> Result<(), JsValue> {
        self.panel(NEXT_X, NEXT_Y, SIDE_W, NEXT_H);
        self.text(
            "NEXT",
            NEXT_X + SIDE_W / 2.0,
            NEXT_Y + 22.0,
            11.0,
            TEXT_DIM,
            "center",
            "600",
        )?;
        for (index, kind) in game.queue().iter().take(5).enumerate() {
            self.preview(
                *kind,
                NEXT_X + SIDE_W / 2.0,
                NEXT_Y + 72.0 + index as f64 * 96.0,
            )?;
        }
        Ok(())
    }

    fn draw_stats(&self, game: &Game) -> Result<(), JsValue> {
        let stats = [
            ("SCORE", game.score().to_string()),
            ("LEVEL", game.level().to_string()),
            ("LINES", game.lines().to_string()),
        ];
        for (index, (label, value)) in stats.iter().enumerate() {
            let y = 220.0 + index as f64 * 92.0;
            self.panel(LEFT_X, y, SIDE_W, 76.0);
            self.text(
                label,
                LEFT_X + 14.0,
                y + 22.0,
                11.0,
                TEXT_DIM,
                "left",
                "600",
            )?;
            self.text(value, LEFT_X + 14.0, y + 51.0, 22.0, TEXT, "left", "700")?;
        }
        Ok(())
    }

    fn draw_overlay(&self, game: &Game) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        let (heading, detail, color) = match game.phase() {
            Phase::Playing => return Ok(()),
            Phase::Paused => ("PAUSED", "press P to resume", ACCENT),
            Phase::GameOver => ("GAME OVER", "press ENTER to restart", "#ff6b6b"),
        };
        ctx.set_fill_style_str("rgba(4, 6, 10, 0.72)");
        self.round_rect(
            BOARD_X - 6.0,
            BOARD_Y - 6.0,
            BOARD_W + 12.0,
            BOARD_H + 12.0,
            12.0,
        );
        ctx.fill();
        self.text(
            heading,
            BOARD_X + BOARD_W / 2.0,
            BOARD_Y + BOARD_H / 2.0 - 16.0,
            30.0,
            color,
            "center",
            "700",
        )?;
        self.text(
            detail,
            BOARD_X + BOARD_W / 2.0,
            BOARD_Y + BOARD_H / 2.0 + 22.0,
            13.0,
            TEXT_DIM,
            "center",
            "500",
        )?;
        Ok(())
    }

    /// A piece centred on (`cx`, `cy`) at spawn orientation.
    fn preview(&self, kind: PieceKind, cx: f64, cy: f64) -> Result<(), JsValue> {
        let cells = kind.cells(SPAWN_ROT);
        let min_x = cells.iter().map(|cell| cell.0).min().unwrap_or(0);
        let max_x = cells.iter().map(|cell| cell.0).max().unwrap_or(0);
        let min_y = cells.iter().map(|cell| cell.1).min().unwrap_or(0);
        let max_y = cells.iter().map(|cell| cell.1).max().unwrap_or(0);
        let width = (max_x - min_x + 1) as f64 * PREVIEW_CELL;
        let height = (max_y - min_y + 1) as f64 * PREVIEW_CELL;
        let origin_x = cx - width / 2.0;
        let origin_y = cy - height / 2.0;
        for (x, y) in cells {
            self.block(
                origin_x + (x - min_x) as f64 * PREVIEW_CELL,
                origin_y + (y - min_y) as f64 * PREVIEW_CELL,
                PREVIEW_CELL,
                kind,
                1.0,
            )?;
        }
        Ok(())
    }

    fn block(&self, x: f64, y: f64, size: f64, kind: PieceKind, alpha: f64) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        let gap = (size * 0.06).max(1.0);
        let side = size - gap * 2.0;
        let radius = (size * 0.18).min(6.0);

        ctx.set_global_alpha(alpha);
        self.round_rect(x + gap, y + gap, side, side, radius);
        ctx.set_fill_style_str(kind.color());
        ctx.fill();

        ctx.set_global_alpha(alpha * 0.30);
        ctx.set_fill_style_str("#ffffff");
        self.round_rect(
            x + gap + side * 0.12,
            y + gap + side * 0.10,
            side * 0.76,
            side * 0.22,
            (size * 0.10).min(4.0),
        );
        ctx.fill();

        ctx.set_global_alpha(alpha * 0.20);
        ctx.set_fill_style_str("#000000");
        self.round_rect(
            x + gap + side * 0.12,
            y + gap + side * 0.72,
            side * 0.76,
            side * 0.16,
            (size * 0.08).min(3.0),
        );
        ctx.fill();

        ctx.set_global_alpha(1.0);
        Ok(())
    }

    fn ghost(&self, x: f64, y: f64, size: f64, kind: PieceKind) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        let gap = (size * 0.06).max(1.0);
        let side = size - gap * 2.0;
        self.round_rect(x + gap, y + gap, side, side, (size * 0.18).min(6.0));
        ctx.set_global_alpha(0.16);
        ctx.set_fill_style_str(kind.color());
        ctx.fill();
        ctx.set_global_alpha(0.55);
        ctx.set_stroke_style_str(kind.color());
        ctx.set_line_width(1.5);
        ctx.stroke();
        ctx.set_global_alpha(1.0);
        Ok(())
    }

    fn panel(&self, x: f64, y: f64, width: f64, height: f64) {
        let ctx = &self.ctx;
        ctx.set_fill_style_str(PANEL);
        self.round_rect(x, y, width, height, 10.0);
        ctx.fill();
        ctx.set_stroke_style_str(PANEL_LINE);
        ctx.set_line_width(1.0);
        ctx.stroke();
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        value: &str,
        x: f64,
        y: f64,
        size: f64,
        color: &str,
        align: &str,
        weight: &str,
    ) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        ctx.set_font(&format!(
            "{weight} {size}px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace"
        ));
        ctx.set_text_align(align);
        ctx.set_text_baseline("middle");
        ctx.set_fill_style_str(color);
        ctx.fill_text(value, x, y)?;
        Ok(())
    }

    fn round_rect(&self, x: f64, y: f64, width: f64, height: f64, radius: f64) {
        let ctx = &self.ctx;
        let radius = radius.min(width / 2.0).min(height / 2.0);
        ctx.begin_path();
        ctx.move_to(x + radius, y);
        ctx.line_to(x + width - radius, y);
        ctx.quadratic_curve_to(x + width, y, x + width, y + radius);
        ctx.line_to(x + width, y + height - radius);
        ctx.quadratic_curve_to(x + width, y + height, x + width - radius, y + height);
        ctx.line_to(x + radius, y + height);
        ctx.quadratic_curve_to(x, y + height, x, y + height - radius);
        ctx.line_to(x, y + radius);
        ctx.quadratic_curve_to(x, y, x + radius, y);
        ctx.close_path();
    }
}
