//! The versioned binary asset container (D-032).
//!
//! Layout: an 8-byte header, then a `postcard`-encoded body.
//!
//! | Bytes | Field |
//! |---|---|
//! | 0..4 | magic `b"ENGA"` |
//! | 4..6 | asset kind (`u16`, little-endian) |
//! | 6..8 | format version of that kind (`u16`, little-endian) |
//! | 8.. | body |
//!
//! Each asset kind versions independently. Readers accept every version they
//! know and upgrade old bodies in [`read_mesh`]; files from a newer engine are
//! rejected with a clear error instead of being misread.

use serde::Serialize;

use crate::light::LightBake;
use crate::mesh::Mesh;

pub const MAGIC: [u8; 4] = *b"ENGA";
const HEADER_LEN: usize = 8;

/// What a file contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum AssetKind {
    Mesh = 1,
    /// Baked light for some meshes (D-108).
    LightBake = 2,
}

impl AssetKind {
    fn from_u16(v: u16) -> Option<Self> {
        match v {
            1 => Some(Self::Mesh),
            2 => Some(Self::LightBake),
            _ => None,
        }
    }

    /// The version this build writes.
    pub const fn current_version(self) -> u16 {
        match self {
            // 2: meshes carry baked light (D-109).
            Self::Mesh => 2,
            // 2: a bake can carry a grid of light (D-110).
            Self::LightBake => 2,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("not an engine asset file (bad magic)")]
    BadMagic,
    #[error("file is truncated")]
    Truncated,
    #[error("unknown asset kind {0}")]
    UnknownKind(u16),
    #[error("expected a {expected:?} file, found {found:?}")]
    WrongKind {
        expected: AssetKind,
        found: AssetKind,
    },
    #[error("{kind:?} format version {version} is newer than this build supports ({supported})")]
    TooNew {
        kind: AssetKind,
        version: u16,
        supported: u16,
    },
    #[error("corrupt asset body")]
    Body(#[from] postcard::Error),
}

/// Encodes a mesh in the current format.
pub fn write_mesh(mesh: &Mesh) -> Result<Vec<u8>, FormatError> {
    write(AssetKind::Mesh, mesh)
}

/// Decodes a mesh, upgrading older format versions.
pub fn read_mesh(bytes: &[u8]) -> Result<Mesh, FormatError> {
    let (version, body) = read_header(bytes, AssetKind::Mesh)?;
    match version {
        1 => Ok(upgrade_mesh_v1(postcard::from_bytes(body)?)),
        2 => Ok(postcard::from_bytes(body)?),
        _ => unreachable!("read_header rejects unknown versions"),
    }
}

/// A mesh as version 1 wrote it: no baked light.
#[derive(serde::Deserialize)]
struct MeshV1 {
    vertices: Vec<crate::mesh::Vertex>,
    indices: Vec<u16>,
    bounds: crate::mesh::Aabb,
}

fn upgrade_mesh_v1(m: MeshV1) -> Mesh {
    Mesh {
        vertices: m.vertices,
        indices: m.indices,
        bounds: m.bounds,
        light: Vec::new(),
        lods: Vec::new(),
    }
}

/// Encodes a light bake in the current format.
pub fn write_light_bake(bake: &LightBake) -> Result<Vec<u8>, FormatError> {
    write(AssetKind::LightBake, bake)
}

/// Decodes a light bake, upgrading older format versions.
pub fn read_light_bake(bytes: &[u8]) -> Result<LightBake, FormatError> {
    let (version, body) = read_header(bytes, AssetKind::LightBake)?;
    match version {
        1 => {
            let v1: LightBakeV1 = postcard::from_bytes(body)?;
            Ok(LightBake {
                key: v1.key,
                meshes: v1.meshes,
                grid: None,
            })
        }
        2 => Ok(postcard::from_bytes(body)?),
        _ => unreachable!("read_header rejects unknown versions"),
    }
}

/// A light bake as version 1 wrote it: no grid.
#[derive(serde::Deserialize, Serialize)]
struct LightBakeV1 {
    key: u64,
    meshes: Vec<Vec<crate::light::VertexLight>>,
}

fn write<T: Serialize>(kind: AssetKind, body: &T) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::with_capacity(HEADER_LEN);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&(kind as u16).to_le_bytes());
    out.extend_from_slice(&kind.current_version().to_le_bytes());
    Ok(postcard::to_extend(body, out)?)
}

fn read_header(bytes: &[u8], expected: AssetKind) -> Result<(u16, &[u8]), FormatError> {
    if bytes.len() < HEADER_LEN {
        return Err(FormatError::Truncated);
    }
    if bytes[0..4] != MAGIC {
        return Err(FormatError::BadMagic);
    }
    let kind_raw = u16::from_le_bytes([bytes[4], bytes[5]]);
    let found = AssetKind::from_u16(kind_raw).ok_or(FormatError::UnknownKind(kind_raw))?;
    if found != expected {
        return Err(FormatError::WrongKind { expected, found });
    }
    let version = u16::from_le_bytes([bytes[6], bytes[7]]);
    let supported = found.current_version();
    if version > supported {
        return Err(FormatError::TooNew {
            kind: found,
            version,
            supported,
        });
    }
    Ok((version, &bytes[HEADER_LEN..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::cuboid;
    use engine_core::math::Vec3;

    fn sample() -> Mesh {
        cuboid(Vec3::new(1.0, 2.0, 3.0), 2)
    }

    #[test]
    fn light_bake_round_trips_and_is_not_a_mesh() {
        let mut grid = crate::light::LightGrid::covering(Vec3::ZERO, Vec3::ONE, 0.5);
        grid.levels[4] = [9; 8];
        grid.open[5] = false;
        let bake = LightBake {
            key: 42,
            meshes: vec![vec![[1, 2, 3, 4, 5, 6, 7, 8]; 3], vec![]],
            grid: Some(grid),
        };
        let bytes = write_light_bake(&bake).unwrap();
        assert_eq!(read_light_bake(&bytes).unwrap(), bake);
        assert!(matches!(
            read_mesh(&bytes),
            Err(FormatError::WrongKind { .. })
        ));
    }

    /// A version 1 bake (before the grid) still reads, with no grid.
    #[test]
    fn a_version_1_light_bake_reads_without_a_grid() {
        let v1 = LightBakeV1 {
            key: 7,
            meshes: vec![vec![[3; 8]; 2]],
        };
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&(AssetKind::LightBake as u16).to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        let bytes = postcard::to_extend(&v1, bytes).unwrap();
        let bake = read_light_bake(&bytes).unwrap();
        assert_eq!((bake.key, bake.meshes, bake.grid), (7, v1.meshes, None));
    }

    /// A version 1 file (before baked light) still reads, unbaked.
    #[test]
    fn a_version_1_mesh_reads_without_light() {
        #[derive(Serialize)]
        struct V1<'a> {
            vertices: &'a [crate::mesh::Vertex],
            indices: &'a [u16],
            bounds: crate::mesh::Aabb,
        }
        let mesh = sample();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&(AssetKind::Mesh as u16).to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        let bytes = postcard::to_extend(
            &V1 {
                vertices: &mesh.vertices,
                indices: &mesh.indices,
                bounds: mesh.bounds,
            },
            bytes,
        )
        .unwrap();
        let read = read_mesh(&bytes).unwrap();
        assert_eq!(read, mesh);
        assert!(!read.is_baked());
    }

    #[test]
    fn a_baked_mesh_round_trips() {
        let mut mesh = sample();
        mesh.light = vec![[9; crate::LIGHT_CHANNELS]; mesh.vertices.len()];
        let read = read_mesh(&write_mesh(&mesh).unwrap()).unwrap();
        assert!(read.is_baked());
        assert_eq!(read, mesh);
    }

    #[test]
    fn mesh_round_trips() {
        let mesh = sample();
        let bytes = write_mesh(&mesh).unwrap();
        assert_eq!(&bytes[0..4], b"ENGA");
        assert_eq!(read_mesh(&bytes).unwrap(), mesh);
    }

    #[test]
    fn rejects_bad_magic_and_truncation() {
        let mut bytes = write_mesh(&sample()).unwrap();
        assert!(matches!(
            read_mesh(&bytes[..5]),
            Err(FormatError::Truncated)
        ));
        bytes[0] = b'X';
        assert!(matches!(read_mesh(&bytes), Err(FormatError::BadMagic)));
    }

    #[test]
    fn rejects_newer_version() {
        let mut bytes = write_mesh(&sample()).unwrap();
        bytes[6..8].copy_from_slice(&99u16.to_le_bytes());
        let err = read_mesh(&bytes).unwrap_err();
        assert!(
            matches!(
                err,
                FormatError::TooNew {
                    version: 99,
                    supported: 2,
                    ..
                }
            ),
            "{err}"
        );
    }

    #[test]
    fn rejects_unknown_kind() {
        let mut bytes = write_mesh(&sample()).unwrap();
        bytes[4..6].copy_from_slice(&500u16.to_le_bytes());
        assert!(matches!(
            read_mesh(&bytes),
            Err(FormatError::UnknownKind(500))
        ));
    }

    #[test]
    fn rejects_corrupt_body() {
        let bytes = write_mesh(&sample()).unwrap();
        assert!(matches!(read_mesh(&bytes[..20]), Err(FormatError::Body(_))));
    }
}
