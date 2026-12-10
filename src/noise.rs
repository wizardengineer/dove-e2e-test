//! Dependency-free Perlin noise used for terrain, caves and tree placement.

pub struct Noise {
    perm: [u8; 512],
}

impl Noise {
    pub fn new(seed: u64) -> Self {
        let mut p = [0u8; 256];
        for (i, v) in p.iter_mut().enumerate() {
            *v = i as u8;
        }
        let mut s = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407)
            | 1;
        for i in (1..256).rev() {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let j = (s % (i as u64 + 1)) as usize;
            p.swap(i, j);
        }
        let mut perm = [0u8; 512];
        for i in 0..512 {
            perm[i] = p[i & 255];
        }
        Self { perm }
    }

    fn fade(t: f32) -> f32 {
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    fn lerp(a: f32, b: f32, t: f32) -> f32 {
        a + (b - a) * t
    }

    fn grad2(hash: u8, x: f32, y: f32) -> f32 {
        match hash & 7 {
            0 => x + y,
            1 => -x + y,
            2 => x - y,
            3 => -x - y,
            4 => x,
            5 => -x,
            6 => y,
            _ => -y,
        }
    }

    fn grad3(hash: u8, x: f32, y: f32, z: f32) -> f32 {
        match hash & 15 {
            0 => x + y,
            1 => -x + y,
            2 => x - y,
            3 => -x - y,
            4 => x + z,
            5 => -x + z,
            6 => x - z,
            7 => -x - z,
            8 => y + z,
            9 => -y + z,
            10 => y - z,
            11 => -y - z,
            12 => x + y,
            13 => -x + y,
            14 => -y + z,
            _ => -x - z,
        }
    }

    pub fn perlin2(&self, x: f32, y: f32) -> f32 {
        let xf = x.floor();
        let yf = y.floor();
        let xi = (xf as i32 & 255) as usize;
        let yi = (yf as i32 & 255) as usize;
        let fx = x - xf;
        let fy = y - yf;
        let u = Self::fade(fx);
        let v = Self::fade(fy);

        let a = self.perm[xi] as usize + yi;
        let b = self.perm[xi + 1] as usize + yi;
        let aa = self.perm[a];
        let ab = self.perm[a + 1];
        let ba = self.perm[b];
        let bb = self.perm[b + 1];

        let x1 = Self::lerp(
            Self::grad2(aa, fx, fy),
            Self::grad2(ba, fx - 1.0, fy),
            u,
        );
        let x2 = Self::lerp(
            Self::grad2(ab, fx, fy - 1.0),
            Self::grad2(bb, fx - 1.0, fy - 1.0),
            u,
        );
        Self::lerp(x1, x2, v) * 1.4
    }

    pub fn perlin3(&self, x: f32, y: f32, z: f32) -> f32 {
        let xf = x.floor();
        let yf = y.floor();
        let zf = z.floor();
        let xi = (xf as i32 & 255) as usize;
        let yi = (yf as i32 & 255) as usize;
        let zi = (zf as i32 & 255) as usize;
        let fx = x - xf;
        let fy = y - yf;
        let fz = z - zf;
        let u = Self::fade(fx);
        let v = Self::fade(fy);
        let w = Self::fade(fz);

        let a = self.perm[xi] as usize + yi;
        let b = self.perm[xi + 1] as usize + yi;
        let aa = self.perm[a] as usize + zi;
        let ab = self.perm[a + 1] as usize + zi;
        let ba = self.perm[b] as usize + zi;
        let bb = self.perm[b + 1] as usize + zi;

        let g000 = self.perm[aa];
        let g100 = self.perm[ba];
        let g010 = self.perm[ab];
        let g110 = self.perm[bb];
        let g001 = self.perm[aa + 1];
        let g101 = self.perm[ba + 1];
        let g011 = self.perm[ab + 1];
        let g111 = self.perm[bb + 1];

        let x00 = Self::lerp(
            Self::grad3(g000, fx, fy, fz),
            Self::grad3(g100, fx - 1.0, fy, fz),
            u,
        );
        let x10 = Self::lerp(
            Self::grad3(g010, fx, fy - 1.0, fz),
            Self::grad3(g110, fx - 1.0, fy - 1.0, fz),
            u,
        );
        let x01 = Self::lerp(
            Self::grad3(g001, fx, fy, fz - 1.0),
            Self::grad3(g101, fx - 1.0, fy, fz - 1.0),
            u,
        );
        let x11 = Self::lerp(
            Self::grad3(g011, fx, fy - 1.0, fz - 1.0),
            Self::grad3(g111, fx - 1.0, fy - 1.0, fz - 1.0),
            u,
        );
        let y0 = Self::lerp(x00, x10, v);
        let y1 = Self::lerp(x01, x11, v);
        Self::lerp(y0, y1, w)
    }

    pub fn fbm2(&self, x: f32, y: f32, octaves: u32, lacunarity: f32, gain: f32) -> f32 {
        let mut amp = 1.0;
        let mut freq = 1.0;
        let mut sum = 0.0;
        let mut norm = 0.0;
        for _ in 0..octaves {
            sum += self.perlin2(x * freq, y * freq) * amp;
            norm += amp;
            amp *= gain;
            freq *= lacunarity;
        }
        sum / norm
    }
}

/// Deterministic 2D hash, used for tree placement and small random decisions.
pub fn hash2(x: i32, z: i32, seed: u64) -> u64 {
    let mut h = (x as i64 as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ seed;
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    h
}
