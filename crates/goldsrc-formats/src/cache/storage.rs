//! Content-Addressable Storage (CAS) for pre-compiled asset blobs.

use std::fs::{File, create_dir_all};
use std::path::{Path, PathBuf};

use silicon_kit::CpuCaps;
use silicon_kit::crc32::crc32c_with_caps;

use crate::codecs::AssetDecoder;
use crate::codecs::modern::{RawBlobDecoder, encode_raw_blob};
use crate::error::FormatError;
use crate::ir::{LightmapAtlas, MeshBuffer, MipLevel, TextureDescriptor, TextureFormat};

const LEVEL_MAGIC: [u8; 8] = *b"GHLVL\x01\x00\x00";

/// Local filesystem cache backed by BLAKE3 content addressing and `memmap2` zero-copy reads.
#[derive(Debug, Clone)]
pub struct AssetCache {
    cache_dir: PathBuf,
}

impl AssetCache {
    /// Initializes an asset cache in the given directory.
    pub fn new(cache_dir: impl Into<PathBuf>) -> Self {
        Self {
            cache_dir: cache_dir.into(),
        }
    }

    /// Computes the BLAKE3 content hash of arbitrary input bytes.
    #[inline(always)]
    #[must_use]
    pub fn hash(bytes: &[u8]) -> blake3::Hash {
        blake3::hash(bytes)
    }

    /// Computes hardware-accelerated CRC32-C checksum using `silicon-kit` [`CpuCaps`].
    #[inline]
    #[must_use]
    pub fn checksum_crc32c(bytes: &[u8]) -> u32 {
        crc32c_with_caps(bytes, CpuCaps::detect())
    }

    /// Looks up a cached mesh buffer by its source content hash.
    ///
    /// If present on disk, memory-maps the file via `memmap2` and decodes in $O(1)$ time.
    #[must_use]
    pub fn lookup_mesh(&self, hash: &blake3::Hash) -> Option<MeshBuffer> {
        let path = self.blob_path(hash, "ghbsp");
        let mmap = Self::mmap_file(&path)?;

        let decoder = RawBlobDecoder;
        match decoder.decode(&mmap) {
            Ok(mesh) => Some(mesh),
            Err(err) => {
                tracing::warn!(
                    target: "goldhub::formats::cache",
                    ?err,
                    path = %path.display(),
                    "Corrupt cache blob detected, bypassing cache"
                );
                None
            }
        }
    }

    /// Stores a compiled mesh buffer into the cache atomically using a temporary file.
    pub fn store_mesh(&self, hash: &blake3::Hash, mesh: &MeshBuffer) -> Result<(), FormatError> {
        let path = self.blob_path(hash, "ghbsp");
        if path.exists() {
            return Ok(());
        }
        let encoded = encode_raw_blob(mesh);
        self.write_atomic(&path, hash, &encoded)
    }

    /// Looks up a full compiled BSP level (mesh, textures, lightmap atlas, skyname) via `Mmap`.
    #[must_use]
    pub fn lookup_bsp_level(
        &self,
        hash: &blake3::Hash,
    ) -> Option<(
        MeshBuffer,
        Vec<TextureDescriptor>,
        LightmapAtlas,
        Option<String>,
    )> {
        let path = self.blob_path(hash, "ghlvl");
        let mmap = Self::mmap_file(&path)?;
        decode_level_blob(&mmap)
    }

    /// Stores a full compiled BSP level atomically with a hardware CRC32-C integrity trailer.
    pub fn store_bsp_level(
        &self,
        hash: &blake3::Hash,
        mesh: &MeshBuffer,
        textures: &[TextureDescriptor],
        atlas: &LightmapAtlas,
        sky_name: Option<&str>,
    ) -> Result<(), FormatError> {
        let path = self.blob_path(hash, "ghlvl");
        if path.exists() {
            return Ok(());
        }
        let encoded = encode_level_blob(mesh, textures, atlas, sky_name);
        self.write_atomic(&path, hash, &encoded)
    }

    /// Looks up a cached `.ghmdl` (`FlatMesh`) blob via `memmap2::Mmap`.
    #[must_use]
    pub fn lookup_mdl_mmap(&self, hash: &blake3::Hash) -> Option<memmap2::Mmap> {
        let path = self.blob_path(hash, "ghmdl");
        Self::mmap_file(&path)
    }

    /// Stores a compiled `.ghmdl` (`FlatMesh`) blob atomically.
    pub fn store_mdl_blob(&self, hash: &blake3::Hash, flm_bytes: &[u8]) -> Result<(), FormatError> {
        let path = self.blob_path(hash, "ghmdl");
        if path.exists() {
            return Ok(());
        }
        self.write_atomic(&path, hash, flm_bytes)
    }

    /// Looks up a cached `.ghwav` (`FlatAudio`) blob via `memmap2::Mmap`.
    #[must_use]
    pub fn lookup_wav_mmap(&self, hash: &blake3::Hash) -> Option<memmap2::Mmap> {
        let path = self.blob_path(hash, "ghwav");
        Self::mmap_file(&path)
    }

    /// Stores a compiled `.ghwav` (`FlatAudio`) blob atomically.
    pub fn store_wav_blob(&self, hash: &blake3::Hash, fls_bytes: &[u8]) -> Result<(), FormatError> {
        let path = self.blob_path(hash, "ghwav");
        if path.exists() {
            return Ok(());
        }
        self.write_atomic(&path, hash, fls_bytes)
    }

    #[allow(unsafe_code)]
    fn mmap_file(path: &Path) -> Option<memmap2::Mmap> {
        if !path.exists() {
            return None;
        }
        let file = File::open(path).ok()?;
        // SAFETY: Cache files are written atomically via temp-file rename and are immutable once published.
        unsafe { memmap2::Mmap::map(&file).ok() }
    }

    fn write_atomic(
        &self,
        path: &Path,
        hash: &blake3::Hash,
        bytes: &[u8],
    ) -> Result<(), FormatError> {
        if let Some(parent) = path.parent() {
            create_dir_all(parent)?;
        }

        let hex = hash.to_hex();
        let tmp_path = self
            .cache_dir
            .join(format!("{hex}.tmp.{}", std::process::id()));

        std::fs::write(&tmp_path, bytes)?;

        if let Err(err) = std::fs::rename(&tmp_path, path) {
            let _ = std::fs::remove_file(&tmp_path);
            if !path.exists() {
                tracing::warn!(
                    target: "goldhub::formats::cache",
                    ?err,
                    path = %path.display(),
                    "Failed to persist asset cache blob"
                );
                return Err(FormatError::Io(err));
            }
        }
        Ok(())
    }

    fn blob_path(&self, hash: &blake3::Hash, ext: &str) -> PathBuf {
        let hex = hash.to_hex();
        self.cache_dir.join(format!("{hex}.{ext}"))
    }
}

fn push_bytes_lp(out: &mut Vec<u8>, slice: &[u8]) {
    out.extend_from_slice(&(slice.len() as u32).to_le_bytes());
    out.extend_from_slice(slice);
}

fn read_u32(cur: &mut &[u8]) -> Option<u32> {
    if cur.len() < 4 {
        return None;
    }
    let (head, tail) = cur.split_at(4);
    *cur = tail;
    Some(u32::from_le_bytes([head[0], head[1], head[2], head[3]]))
}

fn read_bytes_lp<'a>(cur: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = read_u32(cur)? as usize;
    if cur.len() < len {
        return None;
    }
    let (head, tail) = cur.split_at(len);
    *cur = tail;
    Some(head)
}

fn format_to_u8(fmt: TextureFormat) -> u8 {
    match fmt {
        TextureFormat::Rgba8Unorm => 0,
        TextureFormat::Bc1Rgba => 1,
        TextureFormat::Bc3Rgba => 2,
        TextureFormat::Bc5Rg => 3,
        TextureFormat::Bc7Rgba => 4,
    }
}

fn u8_to_format(tag: u8) -> Option<TextureFormat> {
    match tag {
        0 => Some(TextureFormat::Rgba8Unorm),
        1 => Some(TextureFormat::Bc1Rgba),
        2 => Some(TextureFormat::Bc3Rgba),
        3 => Some(TextureFormat::Bc5Rg),
        4 => Some(TextureFormat::Bc7Rgba),
        _ => None,
    }
}

fn encode_level_blob(
    mesh: &MeshBuffer,
    textures: &[TextureDescriptor],
    atlas: &LightmapAtlas,
    sky_name: Option<&str>,
) -> Vec<u8> {
    let mesh_blob = encode_raw_blob(mesh);
    let mut out = Vec::with_capacity(64 + mesh_blob.len() + atlas.rgba_bytes.len());
    out.extend_from_slice(&LEVEL_MAGIC);
    push_bytes_lp(&mut out, &mesh_blob);

    out.extend_from_slice(&atlas.width.to_le_bytes());
    out.extend_from_slice(&atlas.height.to_le_bytes());
    push_bytes_lp(&mut out, &atlas.rgba_bytes);

    match sky_name {
        Some(sky) => {
            out.push(1);
            push_bytes_lp(&mut out, sky.as_bytes());
        }
        None => out.push(0),
    }

    out.extend_from_slice(&(textures.len() as u32).to_le_bytes());
    for tex in textures {
        push_bytes_lp(&mut out, tex.name.as_bytes());
        out.push(format_to_u8(tex.format));
        out.extend_from_slice(&tex.width.to_le_bytes());
        out.extend_from_slice(&tex.height.to_le_bytes());
        out.extend_from_slice(&(tex.mips.len() as u32).to_le_bytes());
        for mip in &tex.mips {
            out.extend_from_slice(&mip.width.to_le_bytes());
            out.extend_from_slice(&mip.height.to_le_bytes());
            push_bytes_lp(&mut out, &mip.data);
        }
    }

    let crc = AssetCache::checksum_crc32c(&out);
    out.extend_from_slice(&crc.to_le_bytes());
    out
}

fn decode_level_blob(
    bytes: &[u8],
) -> Option<(
    MeshBuffer,
    Vec<TextureDescriptor>,
    LightmapAtlas,
    Option<String>,
)> {
    if bytes.len() < 12 || bytes[..8] != LEVEL_MAGIC {
        return None;
    }
    let (payload, crc_bytes) = bytes.split_at(bytes.len() - 4);
    let expected_crc = u32::from_le_bytes([crc_bytes[0], crc_bytes[1], crc_bytes[2], crc_bytes[3]]);
    if AssetCache::checksum_crc32c(payload) != expected_crc {
        return None;
    }

    let mut cur = &payload[8..];
    let mesh_bytes = read_bytes_lp(&mut cur)?;
    let mesh = RawBlobDecoder.decode(mesh_bytes).ok()?;

    let atlas_w = read_u32(&mut cur)?;
    let atlas_h = read_u32(&mut cur)?;
    let atlas_rgba = read_bytes_lp(&mut cur)?.to_vec();
    let atlas = LightmapAtlas {
        width: atlas_w,
        height: atlas_h,
        rgba_bytes: atlas_rgba,
    };

    let has_sky = *cur.first()?;
    cur = &cur[1..];
    let sky_name = if has_sky != 0 {
        let sky_bytes = read_bytes_lp(&mut cur)?;
        Some(String::from_utf8(sky_bytes.to_vec()).ok()?)
    } else {
        None
    };

    let tex_count = read_u32(&mut cur)? as usize;
    let mut textures = Vec::with_capacity(tex_count);
    for _ in 0..tex_count {
        let name_bytes = read_bytes_lp(&mut cur)?;
        let name = String::from_utf8(name_bytes.to_vec()).ok()?;
        let fmt = u8_to_format(*cur.first()?)?;
        cur = &cur[1..];
        let width = read_u32(&mut cur)?;
        let height = read_u32(&mut cur)?;
        let mip_count = read_u32(&mut cur)? as usize;
        let mut mips = Vec::with_capacity(mip_count);
        for _ in 0..mip_count {
            let mw = read_u32(&mut cur)?;
            let mh = read_u32(&mut cur)?;
            let data = read_bytes_lp(&mut cur)?.to_vec();
            mips.push(MipLevel {
                width: mw,
                height: mh,
                data,
            });
        }
        textures.push(TextureDescriptor {
            name,
            format: fmt,
            width,
            height,
            mips,
        });
    }

    Some((mesh, textures, atlas, sky_name))
}
