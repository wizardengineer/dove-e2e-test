//! Voxel world: terrain generation, chunk storage, streaming and remeshing.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use crate::blocks::Block;
use crate::mesh::{build_mesh, ChunkView, MeshData};
use crate::noise::{hash2, Noise};

pub const CHUNK_W: i32 = 16;
pub const CHUNK_H: i32 = 128;
pub const CHUNK_AREA: usize = (CHUNK_W * CHUNK_W) as usize;
pub const CHUNK_VOL: usize = CHUNK_AREA * CHUNK_H as usize;
pub const SEA_LEVEL: i32 = 44;
pub const RENDER_DISTANCE: i32 = 8;
pub const GENERATE_DISTANCE: i32 = RENDER_DISTANCE + 1;

#[inline]
pub fn block_index(x: i32, y: i32, z: i32) -> usize {
    (y * CHUNK_W * CHUNK_W + z * CHUNK_W + x) as usize
}

#[inline]
pub fn chunk_of(wx: i32, wz: i32) -> (i32, i32) {
    (wx.div_euclid(CHUNK_W), wz.div_euclid(CHUNK_W))
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub struct Terrain {
    seed: u64,
    continent: Noise,
    hills: Noise,
    ridges: Noise,
    forest: Noise,
    caves_a: Noise,
    caves_b: Noise,
}

struct Tree {
    base_y: i32,
    trunk: i32,
    seed: u64,
}

impl Terrain {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            continent: Noise::new(seed ^ 0x1111_2222_3333_4444),
            hills: Noise::new(seed ^ 0x5555_6666_7777_8888),
            ridges: Noise::new(seed ^ 0x9999_aaaa_bbbb_cccc),
            forest: Noise::new(seed ^ 0xdddd_eeee_ffff_0000),
            caves_a: Noise::new(seed ^ 0x0123_4567_89ab_cdef),
            caves_b: Noise::new(seed ^ 0xfedc_ba98_7654_3210),
        }
    }

    pub fn height_at(&self, wx: i32, wz: i32) -> i32 {
        let x = wx as f32;
        let z = wz as f32;
        let continent = self.continent.fbm2(x * 0.0055, z * 0.0055, 5, 2.0, 0.5) * 0.5 + 0.5;
        let hills = self.hills.fbm2(x * 0.02, z * 0.02, 4, 2.0, 0.5) * 0.5 + 0.5;
        let ridge = 1.0 - self.ridges.fbm2(x * 0.008, z * 0.008, 3, 2.0, 0.5).abs();
        let mountain = smoothstep(0.60, 0.88, continent);
        let height = 32.0 + continent * 24.0 + hills * 4.0 + mountain * ridge * ridge * 30.0;
        (height as i32).clamp(2, CHUNK_H - 6)
    }

    fn top_block(&self, height: i32) -> Block {
        if height <= SEA_LEVEL + 1 {
            Block::Sand
        } else if height > 68 {
            Block::Snow
        } else {
            Block::Grass
        }
    }

    fn cave(&self, wx: i32, y: i32, wz: i32) -> bool {
        let a = self
            .caves_a
            .perlin3(wx as f32 * 0.045, y as f32 * 0.06, wz as f32 * 0.045);
        let b = self
            .caves_b
            .perlin3(wx as f32 * 0.045, y as f32 * 0.06, wz as f32 * 0.045);
        a * a + b * b < 0.02
    }

    fn tree_at(&self, wx: i32, wz: i32) -> Option<Tree> {
        let hsh = hash2(wx, wz, self.seed ^ 0x5eed_5eed_5eed_5eed);
        let density = self.forest.fbm2(wx as f32 * 0.05, wz as f32 * 0.05, 2, 2.0, 0.5);
        let chance = if density > 0.1 { 55 } else { 240 };
        if hsh % chance != 0 {
            return None;
        }
        let mine = hash2(wx, wz, self.seed ^ 0xabcd_abcd_abcd_abcd);
        for dz in -2..=2 {
            for dx in -2..=2 {
                if (dx != 0 || dz != 0)
                    && hash2(wx + dx, wz + dz, self.seed ^ 0xabcd_abcd_abcd_abcd) > mine
                {
                    return None;
                }
            }
        }
        let height = self.height_at(wx, wz);
        if height <= SEA_LEVEL + 1 || height > 66 {
            return None;
        }
        let trunk = 4 + ((hsh >> 8) % 3) as i32;
        Some(Tree {
            base_y: height + 1,
            trunk,
            seed: hsh,
        })
    }

    pub fn generate(&self, cx: i32, cz: i32) -> Vec<u8> {
        let mut blocks = vec![Block::Air as u8; CHUNK_VOL];
        let x0 = cx * CHUNK_W;
        let z0 = cz * CHUNK_W;

        let mut heights = [[0i32; CHUNK_W as usize]; CHUNK_W as usize];
        for lz in 0..CHUNK_W {
            for lx in 0..CHUNK_W {
                heights[lz as usize][lx as usize] = self.height_at(x0 + lx, z0 + lz);
            }
        }

        for lz in 0..CHUNK_W {
            for lx in 0..CHUNK_W {
                let height = heights[lz as usize][lx as usize];
                let wx = x0 + lx;
                let wz = z0 + lz;
                let top = self.top_block(height);
                for y in 0..CHUNK_H {
                    let block = if y == 0 {
                        Block::Bedrock
                    } else if y < height - 3 {
                        Block::Stone
                    } else if y < height {
                        Block::Dirt
                    } else if y == height {
                        top
                    } else if y <= SEA_LEVEL {
                        Block::Water
                    } else {
                        Block::Air
                    };
                    blocks[block_index(lx, y, lz)] = block as u8;
                }
                for y in 4..height {
                    if self.cave(wx, y, wz) {
                        blocks[block_index(lx, y, lz)] = Block::Air as u8;
                    }
                }
            }
        }

        // Trees are stamped from a margin around the chunk so canopies cross borders seamlessly.
        for tz in (z0 - 3)..(z0 + CHUNK_W + 3) {
            for tx in (x0 - 3)..(x0 + CHUNK_W + 3) {
                if let Some(tree) = self.tree_at(tx, tz) {
                    self.stamp_tree(&mut blocks, tx - x0, tree, tz - z0);
                }
            }
        }

        blocks
    }

    fn stamp_tree(&self, blocks: &mut [u8], lx: i32, tree: Tree, lz: i32) {
        let top = tree.base_y + tree.trunk - 1;
        for dy in -3..=1 {
            let y = top + dy;
            if y < 0 || y >= CHUNK_H {
                continue;
            }
            let radius: i32 = if dy == -3 || dy == 1 { 1 } else { 2 };
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if dx.abs() == radius && dz.abs() == radius {
                        let corner = hash2(
                            dx * 37 + dy * 11,
                            dz * 53 + 7,
                            tree.seed ^ 0x1234_5678,
                        ) % 2
                            == 0;
                        if corner {
                            continue;
                        }
                    }
                    if dx == 0 && dz == 0 && dy <= 0 {
                        continue;
                    }
                    let x = lx + dx;
                    let z = lz + dz;
                    if !(0..CHUNK_W).contains(&x) || !(0..CHUNK_W).contains(&z) {
                        continue;
                    }
                    let idx = block_index(x, y, z);
                    if blocks[idx] == Block::Air as u8 {
                        blocks[idx] = Block::Leaves as u8;
                    }
                }
            }
        }
        for dy in 0..tree.trunk {
            let y = tree.base_y + dy;
            if y >= CHUNK_H || !(0..CHUNK_W).contains(&lx) || !(0..CHUNK_W).contains(&lz) {
                break;
            }
            blocks[block_index(lx, y, lz)] = Block::Log as u8;
        }
    }
}

struct ChunkEntry {
    blocks: Option<Arc<Vec<u8>>>,
    version: u64,
    gen_requested: bool,
    mesh_dirty: bool,
    mesh_in_flight: bool,
    has_mesh: bool,
}

impl ChunkEntry {
    fn pending() -> Self {
        Self {
            blocks: None,
            version: 0,
            gen_requested: false,
            mesh_dirty: false,
            mesh_in_flight: false,
            has_mesh: false,
        }
    }
}

struct GenDone {
    cx: i32,
    cz: i32,
    blocks: Vec<u8>,
}

struct MeshJob {
    cx: i32,
    cz: i32,
    version: u64,
    blocks: Arc<Vec<u8>>,
    west: Option<Arc<Vec<u8>>>,
    east: Option<Arc<Vec<u8>>>,
    north: Option<Arc<Vec<u8>>>,
    south: Option<Arc<Vec<u8>>>,
}

struct MeshDone {
    cx: i32,
    cz: i32,
    version: u64,
    mesh: MeshData,
}

struct Pool<J> {
    senders: Vec<Sender<J>>,
    next: usize,
}

impl<J> Pool<J> {
    fn send(&mut self, job: J) {
        if self.senders.is_empty() {
            return;
        }
        let index = self.next % self.senders.len();
        self.next = self.next.wrapping_add(1);
        let _ = self.senders[index].send(job);
    }
}

fn neighbours(pos: (i32, i32)) -> [(i32, i32); 4] {
    [
        (pos.0 - 1, pos.1),
        (pos.0 + 1, pos.1),
        (pos.0, pos.1 - 1),
        (pos.0, pos.1 + 1),
    ]
}

pub struct World {
    terrain: Arc<Terrain>,
    chunks: HashMap<(i32, i32), ChunkEntry>,
    gen_pool: Pool<(i32, i32)>,
    gen_rx: Receiver<GenDone>,
    mesh_pool: Pool<MeshJob>,
    mesh_rx: Receiver<MeshDone>,
    uploads: Vec<((i32, i32), MeshData)>,
    removals: Vec<(i32, i32)>,
}

impl World {
    pub fn new(seed: u64) -> Self {
        let terrain = Arc::new(Terrain::new(seed));
        let (gen_tx, gen_rx) = mpsc::channel::<GenDone>();
        let (mesh_tx, mesh_rx) = mpsc::channel::<MeshDone>();

        let cpus = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let gen_threads = (cpus / 2).clamp(2, 4);
        let mesh_threads = (cpus / 2).clamp(1, 4);

        let mut gen_pool = Pool {
            senders: Vec::new(),
            next: 0,
        };
        for _ in 0..gen_threads {
            let (tx, rx) = mpsc::channel::<(i32, i32)>();
            gen_pool.senders.push(tx);
            let terrain = terrain.clone();
            let done = gen_tx.clone();
            thread::spawn(move || {
                while let Ok((cx, cz)) = rx.recv() {
                    let blocks = terrain.generate(cx, cz);
                    if done.send(GenDone { cx, cz, blocks }).is_err() {
                        break;
                    }
                }
            });
        }

        let mut mesh_pool = Pool {
            senders: Vec::new(),
            next: 0,
        };
        for _ in 0..mesh_threads {
            let (tx, rx) = mpsc::channel::<MeshJob>();
            mesh_pool.senders.push(tx);
            let done = mesh_tx.clone();
            thread::spawn(move || {
                while let Ok(job) = rx.recv() {
                    let view = ChunkView {
                        blocks: job.blocks.as_slice(),
                        west: job.west.as_ref().map(|b| b.as_slice()),
                        east: job.east.as_ref().map(|b| b.as_slice()),
                        north: job.north.as_ref().map(|b| b.as_slice()),
                        south: job.south.as_ref().map(|b| b.as_slice()),
                    };
                    let mesh = build_mesh(
                        &view,
                        (job.cx * CHUNK_W) as f32,
                        (job.cz * CHUNK_W) as f32,
                    );
                    if done
                        .send(MeshDone {
                            cx: job.cx,
                            cz: job.cz,
                            version: job.version,
                            mesh,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }

        Self {
            terrain,
            chunks: HashMap::new(),
            gen_pool,
            gen_rx,
            mesh_pool,
            mesh_rx,
            uploads: Vec::new(),
            removals: Vec::new(),
        }
    }

    pub fn terrain_height(&self, wx: i32, wz: i32) -> i32 {
        self.terrain.height_at(wx, wz)
    }

    pub fn block_at(&self, wx: i32, wy: i32, wz: i32) -> Block {
        if wy < 0 || wy >= CHUNK_H {
            return Block::Air;
        }
        let (cx, cz) = chunk_of(wx, wz);
        let Some(entry) = self.chunks.get(&(cx, cz)) else {
            return Block::Air;
        };
        let Some(blocks) = entry.blocks.as_ref() else {
            return Block::Air;
        };
        Block::from_raw(blocks[block_index(wx - cx * CHUNK_W, wy, wz - cz * CHUNK_W)])
    }

    pub fn is_loaded(&self, wx: i32, wz: i32) -> bool {
        let (cx, cz) = chunk_of(wx, wz);
        self.chunks
            .get(&(cx, cz))
            .map_or(false, |entry| entry.blocks.is_some())
    }

    pub fn set_block(&mut self, wx: i32, wy: i32, wz: i32, block: Block) -> bool {
        if wy < 0 || wy >= CHUNK_H {
            return false;
        }
        let (cx, cz) = chunk_of(wx, wz);
        let lx = wx - cx * CHUNK_W;
        let lz = wz - cz * CHUNK_W;
        let pos = (cx, cz);
        let mut changed = false;
        if let Some(entry) = self.chunks.get_mut(&pos) {
            if let Some(blocks) = entry.blocks.as_mut() {
                let data = Arc::make_mut(blocks);
                let idx = block_index(lx, wy, lz);
                if data[idx] != block as u8 {
                    data[idx] = block as u8;
                    entry.version += 1;
                    entry.mesh_dirty = true;
                    changed = true;
                }
            }
        }
        if !changed {
            return false;
        }
        let mut affected = Vec::new();
        if lx == 0 {
            affected.push((cx - 1, cz));
        }
        if lx == CHUNK_W - 1 {
            affected.push((cx + 1, cz));
        }
        if lz == 0 {
            affected.push((cx, cz - 1));
        }
        if lz == CHUNK_W - 1 {
            affected.push((cx, cz + 1));
        }
        for n in affected {
            if let Some(entry) = self.chunks.get_mut(&n) {
                entry.version += 1;
                entry.mesh_dirty = true;
            }
        }
        true
    }

    fn neighbours_loaded(&self, pos: (i32, i32)) -> bool {
        neighbours(pos)
            .iter()
            .all(|p| self.chunks.get(p).map_or(false, |e| e.blocks.is_some()))
    }

    /// Streams chunks around `center` and returns freshly built meshes plus
    /// chunks whose GPU data should be dropped.
    pub fn update(&mut self, center: (i32, i32)) -> (Vec<((i32, i32), MeshData)>, Vec<(i32, i32)>) {
        self.uploads.clear();
        self.removals.clear();

        while let Ok(done) = self.gen_rx.try_recv() {
            let pos = (done.cx, done.cz);
            let mut applied = false;
            if let Some(entry) = self.chunks.get_mut(&pos) {
                if entry.blocks.is_none() {
                    entry.blocks = Some(Arc::new(done.blocks));
                    entry.gen_requested = false;
                    entry.mesh_dirty = true;
                    applied = true;
                }
            }
            if applied {
                for n in neighbours(pos) {
                    if let Some(entry) = self.chunks.get_mut(&n) {
                        entry.version += 1;
                        entry.mesh_dirty = true;
                    }
                }
            }
        }

        while let Ok(done) = self.mesh_rx.try_recv() {
            let pos = (done.cx, done.cz);
            let mut accept = false;
            if let Some(entry) = self.chunks.get_mut(&pos) {
                entry.mesh_in_flight = false;
                if entry.blocks.is_some() && entry.version == done.version {
                    entry.has_mesh = true;
                    entry.mesh_dirty = false;
                    accept = true;
                }
            }
            if accept {
                self.uploads.push((pos, done.mesh));
            }
        }

        let far = RENDER_DISTANCE + 3;
        let mut doomed = Vec::new();
        for &pos in self.chunks.keys() {
            if (pos.0 - center.0).abs() > far || (pos.1 - center.1).abs() > far {
                doomed.push(pos);
            }
        }
        for pos in doomed {
            if let Some(entry) = self.chunks.remove(&pos) {
                if entry.has_mesh {
                    self.removals.push(pos);
                }
            }
        }

        let radius = GENERATE_DISTANCE;
        let mut gen_list: Vec<((i32, i32), i32)> = Vec::new();
        let mut mesh_list: Vec<((i32, i32), i32)> = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let d2 = dx * dx + dz * dz;
                if d2 > radius * radius {
                    continue;
                }
                let pos = (center.0 + dx, center.1 + dz);
                match self.chunks.get(&pos) {
                    None => gen_list.push((pos, d2)),
                    Some(entry) => {
                        if entry.blocks.is_none() {
                            if !entry.gen_requested {
                                gen_list.push((pos, d2));
                            }
                        } else if d2 <= RENDER_DISTANCE * RENDER_DISTANCE
                            && !entry.mesh_in_flight
                            && (entry.mesh_dirty || !entry.has_mesh)
                        {
                            mesh_list.push((pos, d2));
                        }
                    }
                }
            }
        }
        gen_list.sort_by_key(|item| item.1);
        mesh_list.sort_by_key(|item| item.1);

        for (pos, _) in gen_list.into_iter().take(12) {
            match self.chunks.get_mut(&pos) {
                Some(entry) => {
                    if entry.gen_requested {
                        continue;
                    }
                    entry.gen_requested = true;
                }
                None => {
                    let mut entry = ChunkEntry::pending();
                    entry.gen_requested = true;
                    self.chunks.insert(pos, entry);
                }
            }
            self.gen_pool.send(pos);
        }

        for (pos, _) in mesh_list.into_iter() {
            if !self.neighbours_loaded(pos) {
                continue;
            }
            let job = {
                let Some(entry) = self.chunks.get(&pos) else {
                    continue;
                };
                let Some(blocks) = entry.blocks.clone() else {
                    continue;
                };
                MeshJob {
                    cx: pos.0,
                    cz: pos.1,
                    version: entry.version,
                    blocks,
                    west: self
                        .chunks
                        .get(&(pos.0 - 1, pos.1))
                        .and_then(|e| e.blocks.clone()),
                    east: self
                        .chunks
                        .get(&(pos.0 + 1, pos.1))
                        .and_then(|e| e.blocks.clone()),
                    north: self
                        .chunks
                        .get(&(pos.0, pos.1 - 1))
                        .and_then(|e| e.blocks.clone()),
                    south: self
                        .chunks
                        .get(&(pos.0, pos.1 + 1))
                        .and_then(|e| e.blocks.clone()),
                }
            };
            if let Some(entry) = self.chunks.get_mut(&pos) {
                entry.mesh_in_flight = true;
            }
            self.mesh_pool.send(job);
        }

        (
            std::mem::take(&mut self.uploads),
            std::mem::take(&mut self.removals),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_has_land_sea_and_caves() {
        let terrain = Terrain::new(1234);
        let mut land = 0;
        let mut sea = 0;
        for x in -80..80 {
            for z in -80..80 {
                if terrain.height_at(x, z) > SEA_LEVEL {
                    land += 1;
                } else {
                    sea += 1;
                }
            }
        }
        assert!(land > 500, "land {land}");
        assert!(sea > 500, "sea {sea}");

        let blocks = terrain.generate(0, 0);
        assert_eq!(blocks.len(), CHUNK_VOL);
        assert_eq!(blocks[0], Block::Bedrock as u8);
        assert!(blocks
            .iter()
            .any(|b| *b == Block::Stone as u8 || *b == Block::Dirt as u8));
    }

    #[test]
    fn generation_includes_water_trees_and_caves() {
        let terrain = Terrain::new(2024);

        // Find a chunk that contains sea and check it is filled with water.
        let mut sea_chunk = None;
        'search: for cx in -16..16 {
            for cz in -16..16 {
                for lz in (0..CHUNK_W).step_by(4) {
                    for lx in (0..CHUNK_W).step_by(4) {
                        if terrain.height_at(cx * CHUNK_W + lx, cz * CHUNK_W + lz) < SEA_LEVEL - 2 {
                            sea_chunk = Some((cx, cz));
                            break 'search;
                        }
                    }
                }
            }
        }
        let (sea_cx, sea_cz) = sea_chunk.expect("world should contain oceans");
        let sea = terrain.generate(sea_cx, sea_cz);
        assert!(sea.iter().any(|b| *b == Block::Water as u8));

        let mut logs = 0usize;
        let mut leaves = 0usize;
        let mut cave_air = 0usize;
        for cx in -2..2 {
            for cz in -2..2 {
                let blocks = terrain.generate(cx, cz);
                logs += blocks.iter().filter(|b| **b == Block::Log as u8).count();
                leaves += blocks.iter().filter(|b| **b == Block::Leaves as u8).count();
                for lz in 0..CHUNK_W {
                    for lx in 0..CHUNK_W {
                        let wx = cx * CHUNK_W + lx;
                        let wz = cz * CHUNK_W + lz;
                        let height = terrain.height_at(wx, wz);
                        for y in 4..height - 4 {
                            if blocks[block_index(lx, y, lz)] == Block::Air as u8 {
                                cave_air += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(logs > 0, "tree trunks: {logs}");
        assert!(leaves > logs, "leaves: {leaves}, logs: {logs}");
        assert!(cave_air > 100, "cave air blocks: {cave_air}");
    }

    #[test]
    fn chunks_generate_deterministically() {
        let terrain = Terrain::new(99);
        assert_eq!(terrain.generate(2, -3), terrain.generate(2, -3));
        assert_ne!(terrain.generate(0, 0), terrain.generate(1, 0));
    }
}
