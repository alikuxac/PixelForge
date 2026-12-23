use crate::{
    Cel, EngineError, MAX_CEL_PIXELS, MAX_HISTORY_BYTES, MAX_LAYER_NAME_CHARS, Point, Rgba,
    validate_dimensions,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum TerrainMode {
    #[default]
    CornersAndSides,
    Sides,
    Corners,
}

impl TerrainMode {
    pub const fn enables(self, bit: u8) -> bool {
        match self {
            Self::CornersAndSides => bit < 9,
            Self::Sides => matches!(bit, 1 | 3 | 4 | 5 | 7),
            Self::Corners => matches!(bit, 0 | 2 | 4 | 6 | 8),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Terrain {
    pub name: String,
    pub color: Rgba,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tile {
    pub pixels: Vec<Rgba>,
    pub terrain: [i16; 9],
    pub name: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileCell {
    pub tile: u32,
    pub flip_x: bool,
    pub flip_y: bool,
    pub transpose: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainSample {
    pub tile: u32,
    pub bit: u8,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tilemap {
    pub tile_size: [u32; 2],
    pub columns: u32,
    pub rows: u32,
    pub offset: [i32; 2],
    pub tiles: Vec<Tile>,
    pub cells: Vec<Option<TileCell>>,
    pub terrains: Vec<Terrain>,
    pub terrain_mode: TerrainMode,
}

impl Tilemap {
    pub fn new(canvas: [u32; 2], tile_size: [u32; 2]) -> Result<Self, EngineError> {
        validate_dimensions(canvas[0], canvas[1], Point::default())?;
        validate_dimensions(tile_size[0], tile_size[1], Point::default())
            .map_err(|_| EngineError::InvalidTilemap)?;
        let columns = canvas[0].div_ceil(tile_size[0]);
        let rows = canvas[1].div_ceil(tile_size[1]);
        if (columns as usize * rows as usize).saturating_mul(size_of::<Option<TileCell>>())
            > MAX_HISTORY_BYTES
        {
            return Err(EngineError::HistoryLimit);
        }
        Ok(Self {
            tile_size,
            columns,
            rows,
            offset: [0, 0],
            tiles: Vec::new(),
            cells: vec![None; columns as usize * rows as usize],
            terrains: Vec::new(),
            terrain_mode: TerrainMode::default(),
        })
    }

    pub fn validate(&self, canvas: [u32; 2]) -> Result<(), EngineError> {
        validate_dimensions(canvas[0], canvas[1], Point::default())?;
        let [tw, th] = self.tile_size;
        let tile_pixels = validate_dimensions(tw, th, Point::default())
            .map_err(|_| EngineError::InvalidTilemap)?;
        let cells = u64::from(self.columns) * u64::from(self.rows);
        let width = u64::from(self.columns) * u64::from(tw);
        let height = u64::from(self.rows) * u64::from(th);
        if cells == 0
            || cells > MAX_CEL_PIXELS as u64
            || cells as usize != self.cells.len()
            || width > i32::MAX as u64
            || height > i32::MAX as u64
            || i64::from(self.offset[0]) + width as i64 > i64::from(i32::MAX) + 1
            || i64::from(self.offset[1]) + height as i64 > i64::from(i32::MAX) + 1
            || self.tiles.len().saturating_mul(tile_pixels) > MAX_CEL_PIXELS
            || self.terrains.len() > i16::MAX as usize + 1
            || self
                .terrains
                .iter()
                .any(|terrain| !valid_name(&terrain.name))
            || self.tiles.iter().any(|tile| {
                tile.pixels.len() != tile_pixels
                    || !valid_name(&tile.name)
                    || tile.terrain.iter().any(|&terrain| {
                        terrain < -1 || (terrain >= 0 && terrain as usize >= self.terrains.len())
                    })
            })
            || self
                .cells
                .iter()
                .flatten()
                .any(|cell| cell.tile as usize >= self.tiles.len() || (cell.transpose && tw != th))
        {
            return Err(EngineError::InvalidTilemap);
        }
        if self.heap_bytes() > MAX_HISTORY_BYTES {
            return Err(EngineError::HistoryLimit);
        }
        Ok(())
    }

    pub fn render(&self, canvas: [u32; 2]) -> Result<Cel, EngineError> {
        self.validate(canvas)?;
        let mut cel = Cel::new(canvas[0], canvas[1], Point::default())?;
        let [tw, th] = self.tile_size;
        for y in 0..canvas[1] {
            for x in 0..canvas[0] {
                let point = Point::new(x as i32, y as i32);
                let Some([cx, cy]) = self.cell_at(point) else {
                    continue;
                };
                let Some(cell) = self.cells[(cy * self.columns + cx) as usize] else {
                    continue;
                };
                let mut sx = (i64::from(point.x) - i64::from(self.offset[0])) as u32 % tw;
                let mut sy = (i64::from(point.y) - i64::from(self.offset[1])) as u32 % th;
                if cell.flip_x {
                    sx = tw - 1 - sx;
                }
                if cell.flip_y {
                    sy = th - 1 - sy;
                }
                if cell.transpose {
                    std::mem::swap(&mut sx, &mut sy);
                }
                cel.pixels[(y * canvas[0] + x) as usize] =
                    self.tiles[cell.tile as usize].pixels[(sy * tw + sx) as usize];
            }
        }
        Ok(cel)
    }

    pub fn cell_at(&self, point: Point) -> Option<[u32; 2]> {
        let [tw, th] = self.tile_size;
        if tw == 0 || th == 0 {
            return None;
        }
        let x = i64::from(point.x) - i64::from(self.offset[0]);
        let y = i64::from(point.y) - i64::from(self.offset[1]);
        if x < 0 || y < 0 {
            return None;
        }
        let column = x / i64::from(tw);
        let row = y / i64::from(th);
        (column < i64::from(self.columns) && row < i64::from(self.rows))
            .then_some([column as u32, row as u32])
    }

    pub fn tile_at(&self, point: Point) -> Option<TileCell> {
        let [x, y] = self.cell_at(point)?;
        self.cells
            .get((u64::from(y) * u64::from(self.columns) + u64::from(x)) as usize)
            .copied()
            .flatten()
    }

    pub fn terrain_sample(&self, point: Point) -> Option<TerrainSample> {
        let cell = self.tile_at(point)?;
        if cell.tile as usize >= self.tiles.len() {
            return None;
        }
        let [tw, th] = self.tile_size;
        let mut x = ((i64::from(point.x) - i64::from(self.offset[0])) % i64::from(tw)) as u32;
        let mut y = ((i64::from(point.y) - i64::from(self.offset[1])) % i64::from(th)) as u32;
        if cell.flip_x {
            x = tw - 1 - x;
        }
        if cell.flip_y {
            y = th - 1 - y;
        }
        if cell.transpose {
            std::mem::swap(&mut x, &mut y);
        }
        let bit = ((u64::from(y) * 3 / u64::from(th)) * 3 + u64::from(x) * 3 / u64::from(tw)) as u8;
        self.terrain_mode.enables(bit).then_some(TerrainSample {
            tile: cell.tile,
            bit,
        })
    }

    pub(crate) fn same_tileset(&self, other: &Self) -> bool {
        self.tile_size == other.tile_size
            && self.tiles == other.tiles
            && self.terrains == other.terrains
            && self.terrain_mode == other.terrain_mode
    }

    pub(crate) fn same_image(&self, other: &Self) -> bool {
        self.tile_size == other.tile_size
            && self.columns == other.columns
            && self.rows == other.rows
            && self.offset == other.offset
            && self.cells == other.cells
            && self.tiles.len() == other.tiles.len()
            && self
                .tiles
                .iter()
                .zip(&other.tiles)
                .all(|(a, b)| a.pixels == b.pixels)
    }

    pub(crate) fn heap_bytes(&self) -> usize {
        self.cells.len() * size_of::<Option<TileCell>>()
            + self.tiles.len() * size_of::<Tile>()
            + self
                .tiles
                .iter()
                .map(|tile| tile.pixels.len() * size_of::<Rgba>() + tile.name.len())
                .sum::<usize>()
            + self.terrains.len() * size_of::<Terrain>()
            + self
                .terrains
                .iter()
                .map(|terrain| terrain.name.len())
                .sum::<usize>()
    }
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= MAX_LAYER_NAME_CHARS
}
