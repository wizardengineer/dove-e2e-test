//! Face-culled chunk meshing.

use crate::blocks::Block;
use crate::world::{block_index, CHUNK_H, CHUNK_W};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub layer: u32,
    pub _pad: u32,
}

#[derive(Default)]
pub struct MeshData {
    pub solid_vertices: Vec<Vertex>,
    pub solid_indices: Vec<u32>,
    pub water_vertices: Vec<Vertex>,
    pub water_indices: Vec<u32>,
}

/// A chunk plus its four horizontal neighbours. Missing neighbours are treated
/// as opaque so boundary faces are not emitted into ungenerated space.
pub struct ChunkView<'a> {
    pub blocks: &'a [u8],
    pub west: Option<&'a [u8]>,
    pub east: Option<&'a [u8]>,
    pub north: Option<&'a [u8]>,
    pub south: Option<&'a [u8]>,
}

impl<'a> ChunkView<'a> {
    pub fn at(&self, x: i32, y: i32, z: i32) -> Block {
        if y < 0 {
            return Block::Bedrock;
        }
        if y >= CHUNK_H {
            return Block::Air;
        }
        if (0..CHUNK_W).contains(&x) && (0..CHUNK_W).contains(&z) {
            return Block::from_raw(self.blocks[block_index(x, y, z)]);
        }
        if (0..CHUNK_W).contains(&z) {
            if x < 0 {
                if let Some(b) = self.west {
                    return Block::from_raw(b[block_index(x + CHUNK_W, y, z)]);
                }
            } else if let Some(b) = self.east {
                return Block::from_raw(b[block_index(x - CHUNK_W, y, z)]);
            }
            return Block::Bedrock;
        }
        if (0..CHUNK_W).contains(&x) {
            if z < 0 {
                if let Some(b) = self.north {
                    return Block::from_raw(b[block_index(x, y, z + CHUNK_W)]);
                }
            } else if let Some(b) = self.south {
                return Block::from_raw(b[block_index(x, y, z - CHUNK_W)]);
            }
        }
        Block::Bedrock
    }
}

struct Face {
    offset: [i32; 3],
    normal: [f32; 3],
    corners: [[f32; 3]; 4],
    uv: [[f32; 2]; 4],
    tile: usize,
}

const SIDE_UV: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
const TOP_UV: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// Faces are wound counter-clockwise seen from outside (wgpu front face is CCW).
const FACES: [Face; 6] = [
    Face {
        offset: [1, 0, 0],
        normal: [1.0, 0.0, 0.0],
        corners: [[1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]],
        uv: SIDE_UV,
        tile: 1,
    },
    Face {
        offset: [-1, 0, 0],
        normal: [-1.0, 0.0, 0.0],
        corners: [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]],
        uv: SIDE_UV,
        tile: 1,
    },
    Face {
        offset: [0, 1, 0],
        normal: [0.0, 1.0, 0.0],
        corners: [[0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
        uv: TOP_UV,
        tile: 0,
    },
    Face {
        offset: [0, -1, 0],
        normal: [0.0, -1.0, 0.0],
        corners: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]],
        uv: TOP_UV,
        tile: 2,
    },
    Face {
        offset: [0, 0, 1],
        normal: [0.0, 0.0, 1.0],
        corners: [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]],
        uv: SIDE_UV,
        tile: 1,
    },
    Face {
        offset: [0, 0, -1],
        normal: [0.0, 0.0, -1.0],
        corners: [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]],
        uv: SIDE_UV,
        tile: 1,
    },
];

fn face_visible(block: Block, neighbour: Block) -> bool {
    match block {
        Block::Air => false,
        Block::Water => matches!(neighbour, Block::Air | Block::Glass),
        Block::Glass => matches!(neighbour, Block::Air | Block::Water),
        _ => !neighbour.is_opaque(),
    }
}

pub fn build_mesh(view: &ChunkView, origin_x: f32, origin_z: f32) -> MeshData {
    let mut mesh = MeshData::default();
    for y in 0..CHUNK_H {
        for z in 0..CHUNK_W {
            for x in 0..CHUNK_W {
                let block = view.at(x, y, z);
                if block == Block::Air {
                    continue;
                }
                let tiles = block.tiles();
                let transparent = matches!(block, Block::Water | Block::Glass);
                for face in FACES.iter() {
                    let neighbour = view.at(
                        x + face.offset[0],
                        y + face.offset[1],
                        z + face.offset[2],
                    );
                    if !face_visible(block, neighbour) {
                        continue;
                    }
                    let layer = tiles[face.tile];
                    let (vertices, indices) = if transparent {
                        (&mut mesh.water_vertices, &mut mesh.water_indices)
                    } else {
                        (&mut mesh.solid_vertices, &mut mesh.solid_indices)
                    };
                    let base = vertices.len() as u32;
                    for (i, corner) in face.corners.iter().enumerate() {
                        vertices.push(Vertex {
                            pos: [
                                origin_x + x as f32 + corner[0],
                                y as f32 + corner[1],
                                origin_z + z as f32 + corner[2],
                            ],
                            normal: face.normal,
                            uv: face.uv[i],
                            layer,
                            _pad: 0,
                        });
                    }
                    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::CHUNK_VOL;

    fn empty_chunk() -> Vec<u8> {
        vec![Block::Air as u8; CHUNK_VOL]
    }

    fn view<'a>(blocks: &'a [u8]) -> ChunkView<'a> {
        ChunkView {
            blocks,
            west: None,
            east: None,
            north: None,
            south: None,
        }
    }

    #[test]
    fn single_block_meshes_at_world_position() {
        let mut blocks = empty_chunk();
        blocks[block_index(1, 2, 3)] = Block::Stone as u8;
        let mesh = build_mesh(&view(&blocks), 32.0, 48.0);
        assert_eq!(mesh.solid_indices.len(), 36);
        assert!(mesh.solid_vertices.iter().all(|v| v.pos[0] >= 33.0
            && v.pos[0] <= 34.0
            && v.pos[2] >= 51.0
            && v.pos[2] <= 52.0
            && v.pos[1] >= 2.0
            && v.pos[1] <= 3.0));
        assert!(mesh.water_indices.is_empty());
    }

    #[test]
    fn solid_cube_meshes_surface_only() {
        let mut blocks = empty_chunk();
        for y in 5..8 {
            for z in 5..8 {
                for x in 5..8 {
                    blocks[block_index(x, y, z)] = Block::Stone as u8;
                }
            }
        }
        let mesh = build_mesh(&view(&blocks), 0.0, 0.0);
        assert_eq!(mesh.solid_indices.len(), 54 * 6);
    }

    #[test]
    fn water_and_glass_use_the_transparent_mesh() {
        let mut blocks = empty_chunk();
        blocks[block_index(4, 4, 4)] = Block::Water as u8;
        blocks[block_index(6, 4, 4)] = Block::Glass as u8;
        let mesh = build_mesh(&view(&blocks), 0.0, 0.0);
        assert!(mesh.solid_indices.is_empty());
        assert_eq!(mesh.water_indices.len(), 12 * 6);
    }

    #[test]
    fn neighbour_chunks_cull_boundary_faces() {
        let mut blocks = empty_chunk();
        blocks[block_index(15, 4, 4)] = Block::Stone as u8;
        let mut east = empty_chunk();
        east[block_index(0, 4, 4)] = Block::Stone as u8;
        let view = ChunkView {
            blocks: &blocks,
            west: None,
            east: Some(&east),
            north: None,
            south: None,
        };
        let mesh = build_mesh(&view, 0.0, 0.0);
        // The east face is hidden by the neighbouring stone, so 5 faces remain.
        assert_eq!(mesh.solid_indices.len(), 5 * 6);
    }
}
