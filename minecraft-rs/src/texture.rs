//! Procedural 16-layer block texture array with mipmaps.
//!
//! Layers (must match `blocks.rs`):
//! 0 grass top, 1 grass side, 2 dirt, 3 stone, 4 sand, 5 log side, 6 log top,
//! 7 leaves, 8 planks, 9 glass, 10 water, 11 snow, 12 white, 13 bedrock.

pub const TILE: u32 = 64;
pub const LAYERS: u32 = 16;

pub fn generate() -> Vec<Vec<u8>> {
    let mut base = vec![0u8; (TILE * TILE * LAYERS * 4) as usize];
    for layer in 0..LAYERS {
        for y in 0..TILE {
            for x in 0..TILE {
                let c = pixel(layer, x, y);
                let idx = (((layer * TILE + y) * TILE + x) * 4) as usize;
                base[idx] = to_u8(c[0]);
                base[idx + 1] = to_u8(c[1]);
                base[idx + 2] = to_u8(c[2]);
                base[idx + 3] = to_u8(c[3]);
            }
        }
    }
    mips(base)
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn hash01(x: u32, y: u32, seed: u32) -> f32 {
    let mut n = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0x00ff_ffff) as f32 / 16_777_215.0
}

fn vnoise(x: f32, y: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let fx = x - xi as f32;
    let fy = y - yi as f32;
    let u = fx * fx * (3.0 - 2.0 * fx);
    let v = fy * fy * (3.0 - 2.0 * fy);
    let h00 = hash01(xi as u32, yi as u32, seed);
    let h10 = hash01((xi + 1) as u32, yi as u32, seed);
    let h01 = hash01(xi as u32, (yi + 1) as u32, seed);
    let h11 = hash01((xi + 1) as u32, (yi + 1) as u32, seed);
    let a = h00 + (h10 - h00) * u;
    let b = h01 + (h11 - h01) * u;
    a + (b - a) * v
}

fn tint(base: [f32; 3], f: f32) -> [f32; 4] {
    [base[0] * f, base[1] * f, base[2] * f, 1.0]
}

fn pixel(layer: u32, x: u32, y: u32) -> [f32; 4] {
    let xf = x as f32;
    let yf = y as f32;
    match layer {
        0 => grass_top(xf, yf),
        1 => grass_side(xf, yf),
        2 => dirt(xf, yf),
        3 => stone(xf, yf),
        4 => sand(xf, yf),
        5 => log_side(xf, yf),
        6 => log_top(xf, yf),
        7 => leaves(xf, yf),
        8 => planks(xf, yf),
        9 => glass(xf, yf),
        10 => water(xf, yf),
        11 => snow(xf, yf),
        13 => bedrock(xf, yf),
        _ => [1.0, 1.0, 1.0, 1.0],
    }
}

fn grass_top(x: f32, y: f32) -> [f32; 4] {
    let n = vnoise(x * 0.25, y * 0.25, 11);
    let mut f = 0.88 + n * 0.26;
    let r = hash01(x as u32, y as u32, 12);
    if r > 0.94 {
        f *= 0.78;
    } else if r < 0.05 {
        f *= 1.12;
    }
    tint([0.30, 0.58, 0.20], f)
}

fn grass_side(x: f32, y: f32) -> [f32; 4] {
    let edge = 10.0 + vnoise(x * 0.5, 0.0, 21) * 7.0;
    if y < edge {
        let n = vnoise(x * 0.3, y * 0.3, 22);
        tint([0.28, 0.54, 0.18], 0.85 + n * 0.3)
    } else {
        dirt(x, y)
    }
}

fn dirt(x: f32, y: f32) -> [f32; 4] {
    let n = vnoise(x * 0.22, y * 0.22, 31);
    let r = hash01(x as u32, y as u32, 32);
    let mut f = 0.86 + n * 0.24;
    if r > 0.92 {
        f *= 0.8;
    }
    tint([0.45, 0.33, 0.22], f)
}

fn stone(x: f32, y: f32) -> [f32; 4] {
    let n = vnoise(x * 0.18, y * 0.18, 41);
    let vein = vnoise(x * 0.6, y * 0.6, 42);
    let mut f = 0.82 + n * 0.3;
    if vein < 0.16 {
        f *= 0.85;
    }
    tint([0.50, 0.50, 0.53], f)
}

fn sand(x: f32, y: f32) -> [f32; 4] {
    let n = vnoise(x * 0.5, y * 0.5, 51);
    let mut f = 0.94 + n * 0.12;
    if hash01(x as u32, y as u32, 52) < 0.04 {
        f *= 0.85;
    }
    tint([0.84, 0.79, 0.57], f)
}

fn log_side(x: f32, y: f32) -> [f32; 4] {
    let grain = vnoise(x * 0.9, y * 0.06, 61);
    let streaks = vnoise(x * 0.35, y * 0.35, 62);
    let mut f = 0.82 + grain * 0.3 + (streaks - 0.5) * 0.12;
    if x < 2.0 || x > 61.0 {
        f *= 0.8;
    }
    tint([0.42, 0.30, 0.18], f)
}

fn log_top(x: f32, y: f32) -> [f32; 4] {
    let dx = x - 31.5;
    let dy = y - 31.5;
    let d = (dx * dx + dy * dy).sqrt();
    if d > 26.5 {
        tint([0.34, 0.24, 0.14], 0.9 + vnoise(x * 0.7, y * 0.7, 71) * 0.25)
    } else {
        let ring = ((d * 1.5).sin() * 0.5 + 0.5).powf(1.5);
        tint([0.72, 0.57, 0.33], 0.8 + ring * 0.3)
    }
}

fn leaves(x: f32, y: f32) -> [f32; 4] {
    let n = vnoise(x * 0.35, y * 0.35, 81);
    let n2 = vnoise(x * 0.15, y * 0.15, 82);
    let mut f = 0.70 + n * 0.50 + (n2 - 0.5) * 0.25;
    if hash01(x as u32, y as u32, 83) < 0.07 {
        f *= 0.6;
    }
    tint([0.19, 0.43, 0.14], f)
}

fn planks(x: f32, y: f32) -> [f32; 4] {
    let row = (y / 16.0).floor();
    let mut f = 0.90 + vnoise(x * 0.12, y * 0.7, 91) * 0.18;
    if y % 16.0 < 1.0 {
        f *= 0.62;
    }
    let joint = (row * 23.0 + 7.0) % 64.0;
    if (x - joint).abs() < 1.0 {
        f *= 0.70;
    }
    tint([0.65, 0.50, 0.31], f)
}

fn glass(x: f32, y: f32) -> [f32; 4] {
    if x < 2.0 || y < 2.0 || x >= 62.0 || y >= 62.0 {
        [0.86, 0.93, 0.98, 0.85]
    } else if x < 5.0 || y < 5.0 || x >= 59.0 || y >= 59.0 {
        [0.78, 0.88, 0.94, 0.25]
    } else if ((x + y) - 46.0).abs() < 1.6 {
        [0.92, 0.97, 1.0, 0.30]
    } else {
        [0.75, 0.85, 0.90, 0.0]
    }
}

fn water(x: f32, y: f32) -> [f32; 4] {
    let wave = (y * 0.55 + vnoise(x * 0.18, y * 0.10, 101) * 7.0).sin() * 0.5 + 0.5;
    let f = 0.82 + wave * 0.30;
    [0.12 * f, 0.32 * f, 0.72 * f, 0.78]
}

fn snow(x: f32, y: f32) -> [f32; 4] {
    let n = vnoise(x * 0.4, y * 0.4, 111);
    let mut f = 0.96 + n * 0.06;
    if hash01(x as u32, y as u32, 112) > 0.985 {
        f = 1.0;
    }
    tint([0.92, 0.95, 0.99], f)
}

fn bedrock(x: f32, y: f32) -> [f32; 4] {
    let n = vnoise(x * 0.2, y * 0.2, 121);
    let n2 = vnoise(x * 0.5, y * 0.5, 122);
    let f = 0.55 + n * 0.9 + (n2 - 0.5) * 0.3;
    tint([0.30, 0.30, 0.33], f)
}

fn mips(base: Vec<u8>) -> Vec<Vec<u8>> {
    let mut levels = vec![base];
    let mut size = TILE;
    while size > 1 {
        let prev = levels.last().unwrap();
        let next_size = size / 2;
        let mut next = vec![0u8; (next_size * next_size * LAYERS * 4) as usize];
        for layer in 0..LAYERS {
            for y in 0..next_size {
                for x in 0..next_size {
                    let mut acc = [0u32; 4];
                    for dy in 0..2 {
                        for dx in 0..2 {
                            let src_x = x * 2 + dx;
                            let src_y = y * 2 + dy;
                            let idx =
                                (((layer * size + src_y) * size + src_x) * 4) as usize;
                            for c in 0..4 {
                                acc[c] += prev[idx + c] as u32;
                            }
                        }
                    }
                    let idx = (((layer * next_size + y) * next_size + x) * 4) as usize;
                    for c in 0..4 {
                        next[idx + c] = (acc[c] / 4) as u8;
                    }
                }
            }
        }
        levels.push(next);
        size = next_size;
    }
    levels
}
