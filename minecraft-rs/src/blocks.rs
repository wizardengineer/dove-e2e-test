//! Block types and the texture-array layer each face uses.

pub const T_GRASS_TOP: u32 = 0;
pub const T_GRASS_SIDE: u32 = 1;
pub const T_DIRT: u32 = 2;
pub const T_STONE: u32 = 3;
pub const T_SAND: u32 = 4;
pub const T_LOG_SIDE: u32 = 5;
pub const T_LOG_TOP: u32 = 6;
pub const T_LEAVES: u32 = 7;
pub const T_PLANKS: u32 = 8;
pub const T_GLASS: u32 = 9;
pub const T_WATER: u32 = 10;
pub const T_SNOW: u32 = 11;
pub const T_WHITE: u32 = 12;
pub const T_BEDROCK: u32 = 13;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Block {
    Air = 0,
    Grass,
    Dirt,
    Stone,
    Sand,
    Log,
    Leaves,
    Planks,
    Glass,
    Snow,
    Water,
    Bedrock,
}

impl Block {
    pub fn from_raw(value: u8) -> Block {
        match value {
            1 => Block::Grass,
            2 => Block::Dirt,
            3 => Block::Stone,
            4 => Block::Sand,
            5 => Block::Log,
            6 => Block::Leaves,
            7 => Block::Planks,
            8 => Block::Glass,
            9 => Block::Snow,
            10 => Block::Water,
            11 => Block::Bedrock,
            _ => Block::Air,
        }
    }

    /// Blocks that hide the faces of their neighbours.
    pub fn is_opaque(self) -> bool {
        matches!(
            self,
            Block::Grass
                | Block::Dirt
                | Block::Stone
                | Block::Sand
                | Block::Log
                | Block::Leaves
                | Block::Planks
                | Block::Snow
                | Block::Bedrock
        )
    }

    /// Blocks the player collides with.
    pub fn is_solid(self) -> bool {
        !matches!(self, Block::Air | Block::Water)
    }

    pub fn is_breakable(self) -> bool {
        !matches!(self, Block::Air | Block::Bedrock)
    }

    /// Texture-array layers for [top, side, bottom].
    pub fn tiles(self) -> [u32; 3] {
        match self {
            Block::Grass => [T_GRASS_TOP, T_GRASS_SIDE, T_DIRT],
            Block::Dirt => [T_DIRT; 3],
            Block::Stone => [T_STONE; 3],
            Block::Sand => [T_SAND; 3],
            Block::Log => [T_LOG_TOP, T_LOG_SIDE, T_LOG_TOP],
            Block::Leaves => [T_LEAVES; 3],
            Block::Planks => [T_PLANKS; 3],
            Block::Glass => [T_GLASS; 3],
            Block::Snow => [T_SNOW; 3],
            Block::Water => [T_WATER; 3],
            Block::Bedrock => [T_BEDROCK; 3],
            Block::Air => [T_WHITE; 3],
        }
    }
}

pub const HOTBAR: [Block; 9] = [
    Block::Grass,
    Block::Dirt,
    Block::Stone,
    Block::Sand,
    Block::Log,
    Block::Leaves,
    Block::Planks,
    Block::Glass,
    Block::Snow,
];
