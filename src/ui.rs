//! Screen-space hotbar, crosshair and selection outline geometry.

use crate::blocks::Block;
use crate::render::{LineVertex, UiVertex};

const WHITE_LAYER: u32 = 12;
const FULL_UV: [[f32; 2]; 2] = [[0.0, 0.0], [1.0, 1.0]];
const ICON_UV: [[f32; 2]; 2] = [[0.03, 0.03], [0.97, 0.97]];

#[allow(clippy::too_many_arguments)]
fn quad(
    out: &mut Vec<UiVertex>,
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    layer: u32,
    uv: [[f32; 2]; 2],
    color: [f32; 4],
) {
    let x0 = x / width * 2.0 - 1.0;
    let x1 = (x + w) / width * 2.0 - 1.0;
    let y0 = 1.0 - y / height * 2.0;
    let y1 = 1.0 - (y + h) / height * 2.0;
    let [u0, v0] = uv[0];
    let [u1, v1] = uv[1];
    let corners = [
        [x0, y0, u0, v0],
        [x1, y0, u1, v0],
        [x1, y1, u1, v1],
        [x0, y0, u0, v0],
        [x1, y1, u1, v1],
        [x0, y1, u0, v1],
    ];
    for [px, py, u, v] in corners {
        out.push(UiVertex {
            pos: [px, py],
            uv: [u, v],
            layer,
            color,
        });
    }
}

pub fn build_ui(
    out: &mut Vec<UiVertex>,
    width: f32,
    height: f32,
    hotbar: &[Block; 9],
    selected: usize,
    underwater: bool,
    scale: f32,
) {
    out.clear();
    if width <= 0.0 || height <= 0.0 {
        return;
    }

    if underwater {
        quad(
            out,
            width,
            height,
            0.0,
            0.0,
            width,
            height,
            WHITE_LAYER,
            FULL_UV,
            [0.06, 0.22, 0.42, 0.32],
        );
    }

    let slot = 44.0 * scale;
    let gap = 4.0 * scale;
    let total = slot * 9.0 + gap * 8.0;
    let x0 = (width - total) * 0.5;
    let y0 = height - slot - 14.0 * scale;
    for (i, block) in hotbar.iter().enumerate() {
        let x = x0 + i as f32 * (slot + gap);
        let border = if i == selected {
            [1.0, 1.0, 1.0, 0.95]
        } else {
            [0.10, 0.10, 0.12, 0.85]
        };
        quad(out, width, height, x, y0, slot, slot, WHITE_LAYER, FULL_UV, border);
        let inset = 2.0 * scale;
        let bg = if i == selected {
            [0.30, 0.30, 0.34, 0.85]
        } else {
            [0.06, 0.06, 0.08, 0.72]
        };
        quad(
            out,
            width,
            height,
            x + inset,
            y0 + inset,
            slot - inset * 2.0,
            slot - inset * 2.0,
            WHITE_LAYER,
            FULL_UV,
            bg,
        );
        let icon = slot * 0.66;
        quad(
            out,
            width,
            height,
            x + (slot - icon) * 0.5,
            y0 + (slot - icon) * 0.5,
            icon,
            icon,
            block.tiles()[1],
            ICON_UV,
            [1.0, 1.0, 1.0, 1.0],
        );
    }

    let cx = width * 0.5;
    let cy = height * 0.5;
    let arm = 9.0 * scale;
    let thick = 1.2 * scale;
    let shadow = thick * 2.4;
    quad(out, width, height, cx - arm, cy - shadow * 0.5, arm * 2.0, shadow, WHITE_LAYER, FULL_UV, [0.0, 0.0, 0.0, 0.5]);
    quad(out, width, height, cx - shadow * 0.5, cy - arm, shadow, arm * 2.0, WHITE_LAYER, FULL_UV, [0.0, 0.0, 0.0, 0.5]);
    quad(out, width, height, cx - arm, cy - thick * 0.5, arm * 2.0, thick, WHITE_LAYER, FULL_UV, [1.0, 1.0, 1.0, 0.9]);
    quad(out, width, height, cx - thick * 0.5, cy - arm, thick, arm * 2.0, WHITE_LAYER, FULL_UV, [1.0, 1.0, 1.0, 0.9]);
}

pub fn push_block_outline(out: &mut Vec<LineVertex>, block: (i32, i32, i32)) {
    let e = 0.004;
    let x0 = block.0 as f32 - e;
    let y0 = block.1 as f32 - e;
    let z0 = block.2 as f32 - e;
    let x1 = block.0 as f32 + 1.0 + e;
    let y1 = block.1 as f32 + 1.0 + e;
    let z1 = block.2 as f32 + 1.0 + e;
    let corners = [
        [x0, y0, z0],
        [x1, y0, z0],
        [x0, y1, z0],
        [x1, y1, z0],
        [x0, y0, z1],
        [x1, y0, z1],
        [x0, y1, z1],
        [x1, y1, z1],
    ];
    let edges = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let color = [0.02, 0.02, 0.02, 0.9];
    for (a, b) in edges {
        out.push(LineVertex {
            pos: corners[a],
            color,
        });
        out.push(LineVertex {
            pos: corners[b],
            color,
        });
    }
}
