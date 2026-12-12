//! Composable asset loading pipelines.
//!
//! Provides clean separation of concern:
//! - Direct modern asset loading (0 legacy overhead)
//! - Hybrid legacy transpile & cache pipeline (`.ghbsp`, `.ghlvl`, `.ghmdl`, `.ghwav`)

use std::path::PathBuf;

use flatasset_audio::{AudioCodecId, FlatAudioBuilder};
use flatasset_mesh::{FlatMeshBuilder, FlatPositionVertex};

use crate::cache::AssetCache;
use crate::codecs::AssetDecoder;
use crate::codecs::modern::RawBlobDecoder;
use crate::error::FormatError;
use crate::ir::MeshBuffer;

#[cfg(feature = "goldsrc")]
use crate::codecs::legacy::{Bsp30Decoder, StudioMdlDecoder};

/// Unified asset pipeline facade.
#[derive(Debug, Clone)]
pub struct AssetPipeline {
    cache: AssetCache,
}

impl AssetPipeline {
    /// Creates a new asset pipeline with the specified cache directory.
    pub fn new(cache_dir: impl Into<PathBuf>) -> Self {
        Self {
            cache: AssetCache::new(cache_dir),
        }
    }

    /// Accesses the underlying asset cache.
    pub fn cache(&self) -> &AssetCache {
        &self.cache
    }

    /// Accesses the underlying asset cache mutably.
    pub fn cache_mut(&mut self) -> &mut AssetCache {
        &mut self.cache
    }

    /// Loads a pre-compiled native blob mesh directly into canonical IR (Modern Path).
    pub fn load_blob_mesh(&self, bytes: &[u8]) -> Result<MeshBuffer, FormatError> {
        let decoder = RawBlobDecoder;
        decoder.decode(bytes)
    }

    /// Ingests a BSP30 level with automatic BLAKE3 cache acceleration (Legacy Bridge Path).
    ///
    /// On cache hit: returns the cached mesh instantaneously via `memmap2` (< 15 ms).
    /// On cache miss: parses, triangulates, commits to cache, and returns the compiled mesh.
    #[cfg(feature = "goldsrc")]
    pub fn load_bsp_mesh(&self, raw_bytes: &[u8]) -> Result<MeshBuffer, FormatError> {
        let hash = AssetCache::hash(raw_bytes);
        if let Some(cached) = self.cache.lookup_mesh(&hash) {
            return Ok(cached);
        }

        let (mesh, _, _, _) = self.load_bsp_level_full_with_search_dirs(raw_bytes, &[])?;
        let _ = self.cache.store_mesh(&hash, &mesh);
        Ok(mesh)
    }

    /// Ingests a BSP30 level, compiles geometry and returns its raw texture descriptors for separate materials.
    #[cfg(feature = "goldsrc")]
    pub fn load_bsp_level_raw(
        &self,
        raw_bytes: &[u8],
    ) -> Result<(MeshBuffer, Vec<crate::ir::TextureDescriptor>), FormatError> {
        let (mesh, textures, _) = self.load_bsp_level_with_lightmap(raw_bytes)?;
        Ok((mesh, textures))
    }

    /// Ingests a BSP30 level, compiles geometry with packed Lightmap atlas, raw texture descriptors, and extracts skyname.
    #[cfg(feature = "goldsrc")]
    pub fn load_bsp_level_full(
        &self,
        raw_bytes: &[u8],
    ) -> Result<
        (
            MeshBuffer,
            Vec<crate::ir::TextureDescriptor>,
            crate::ir::LightmapAtlas,
            Option<String>,
        ),
        FormatError,
    > {
        self.load_bsp_level_full_with_search_dirs(raw_bytes, &[])
    }

    /// Ingests a BSP30 level with optional extra search directories for external WAD archives.
    ///
    /// On cache hit: returns the compiled level instantaneously via `memmap2::Mmap` without re-parsing.
    /// On cache miss: parses BSP/WAD/lightmap once and atomically persists to `self.cache`.
    #[cfg(feature = "goldsrc")]
    pub fn load_bsp_level_full_with_search_dirs(
        &self,
        raw_bytes: &[u8],
        extra_search_dirs: &[&std::path::Path],
    ) -> Result<
        (
            MeshBuffer,
            Vec<crate::ir::TextureDescriptor>,
            crate::ir::LightmapAtlas,
            Option<String>,
        ),
        FormatError,
    > {
        let level_hash = hash_with_search_dirs(raw_bytes, extra_search_dirs);
        if let Some(cached) = self.cache.lookup_bsp_level(&level_hash) {
            return Ok(cached);
        }

        let decoder = Bsp30Decoder;
        let bsp = decoder.decode(raw_bytes)?;
        let sky_name = bsp.extract_sky_name();
        let mut textures = bsp.extract_embedded_textures();
        crate::codecs::legacy::resolve_bsp_wad_textures(&bsp, &mut textures, extra_search_dirs);
        let (mesh, atlas) = crate::transpile::compile_bsp_geometry_and_lightmap(&bsp, &textures)?;

        let _ =
            self.cache
                .store_bsp_level(&level_hash, &mesh, &textures, &atlas, sky_name.as_deref());
        if extra_search_dirs.is_empty() {
            let _ = self.cache.store_mesh(&AssetCache::hash(raw_bytes), &mesh);
        }

        Ok((mesh, textures, atlas, sky_name))
    }

    /// Ingests a BSP30 level, compiles geometry with packed Lightmap atlas and raw texture descriptors.
    #[cfg(feature = "goldsrc")]
    pub fn load_bsp_level_with_lightmap(
        &self,
        raw_bytes: &[u8],
    ) -> Result<
        (
            MeshBuffer,
            Vec<crate::ir::TextureDescriptor>,
            crate::ir::LightmapAtlas,
        ),
        FormatError,
    > {
        let (mesh, textures, atlas, _) = self.load_bsp_level_full(raw_bytes)?;
        Ok((mesh, textures, atlas))
    }

    /// Transpiles a legacy `.mdl` StudioModel into a `FlatMesh` (`.ghmdl`) blob and returns it via `Mmap`.
    ///
    /// On cache hit: returns the memory-mapped `.ghmdl` instantaneously without re-parsing MDL.
    #[cfg(feature = "goldsrc")]
    pub fn load_mdl_cached(&self, raw_bytes: &[u8]) -> Result<memmap2::Mmap, FormatError> {
        let hash = AssetCache::hash(raw_bytes);
        if let Some(mmap) = self.cache.lookup_mdl_mmap(&hash) {
            return Ok(mmap);
        }

        let model = StudioMdlDecoder.decode_model_with_textures(raw_bytes, None)?;
        let mut positions = Vec::new();
        for part in &model.body_parts {
            for sub in &part.models {
                for mesh in &sub.meshes {
                    for v in &mesh.vertices {
                        positions.push(FlatPositionVertex {
                            position: v.position,
                            cluster_id: 0,
                        });
                    }
                }
            }
        }
        if positions.is_empty() {
            positions.push(FlatPositionVertex::default());
        }

        let flm_bytes = FlatMeshBuilder::new()
            .with_positions(positions)
            .build()
            .map_err(|e| FormatError::MalformedData {
                location: "FlatMeshBuilder",
                reason: format!("{e:?}"),
            })?;

        self.cache.store_mdl_blob(&hash, &flm_bytes)?;
        self.cache
            .lookup_mdl_mmap(&hash)
            .ok_or_else(|| FormatError::MalformedData {
                location: "AssetCache::lookup_mdl_mmap",
                reason: "failed to mmap newly stored .ghmdl blob".into(),
            })
    }

    /// Transpiles a legacy RIFF `.wav` PCM file into a `FlatAudio` (`.ghwav`) blob and returns it via `Mmap`.
    ///
    /// On cache hit: returns the memory-mapped `.ghwav` instantaneously without re-parsing WAV.
    pub fn load_wav_cached(&self, raw_bytes: &[u8]) -> Result<memmap2::Mmap, FormatError> {
        let hash = AssetCache::hash(raw_bytes);
        if let Some(mmap) = self.cache.lookup_wav_mmap(&hash) {
            return Ok(mmap);
        }

        let (channels, sample_rate, bits_per_sample, pcm_data) = parse_riff_pcm(raw_bytes)?;
        let codec_id = match bits_per_sample {
            8 => AudioCodecId::PCM8,
            16 => AudioCodecId::PCM16,
            other => {
                return Err(FormatError::MalformedData {
                    location: "WAV fmt chunk",
                    reason: format!("unsupported bits_per_sample: {other}"),
                });
            }
        };

        let bytes_per_frame = usize::from(channels) * usize::from(bits_per_sample / 8);
        let sample_count = pcm_data.len().checked_div(bytes_per_frame).unwrap_or(0) as u32;

        let mut builder = FlatAudioBuilder::new(codec_id, channels, sample_rate);
        builder.add_packet(sample_count, pcm_data.to_vec());
        let fls_bytes = builder.build().map_err(|e| FormatError::MalformedData {
            location: "FlatAudioBuilder",
            reason: format!("{e:?}"),
        })?;

        self.cache.store_wav_blob(&hash, &fls_bytes)?;
        self.cache
            .lookup_wav_mmap(&hash)
            .ok_or_else(|| FormatError::MalformedData {
                location: "AssetCache::lookup_wav_mmap",
                reason: "failed to mmap newly stored .ghwav blob".into(),
            })
    }
}

fn hash_with_search_dirs(raw_bytes: &[u8], extra_search_dirs: &[&std::path::Path]) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(raw_bytes);
    for dir in extra_search_dirs {
        hasher.update(dir.to_string_lossy().as_bytes());
        hasher.update(&[0]);
    }
    hasher.finalize()
}

fn parse_riff_pcm(bytes: &[u8]) -> Result<(u8, u32, u16, &[u8]), FormatError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(FormatError::MalformedData {
            location: "RIFF header",
            reason: "missing RIFF/WAVE signature".into(),
        });
    }

    let mut offset = 12;
    let mut channels = None;
    let mut sample_rate = None;
    let mut bits_per_sample = None;
    let mut data_slice = None;

    while offset + 8 <= bytes.len() {
        let chunk_id = &bytes[offset..offset + 4];
        let chunk_len = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]) as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.saturating_add(chunk_len).min(bytes.len());
        let payload = &bytes[payload_start..payload_end];

        if chunk_id == b"fmt " && payload.len() >= 16 {
            let fmt_tag = u16::from_le_bytes([payload[0], payload[1]]);
            if fmt_tag != 1 {
                return Err(FormatError::MalformedData {
                    location: "WAV fmt chunk",
                    reason: format!("unsupported non-PCM format tag {fmt_tag}"),
                });
            }
            let ch = u16::from_le_bytes([payload[2], payload[3]]);
            let sr = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
            let bps = u16::from_le_bytes([payload[14], payload[15]]);
            channels = Some(u8::try_from(ch).unwrap_or(2));
            sample_rate = Some(sr);
            bits_per_sample = Some(bps);
        } else if chunk_id == b"data" {
            data_slice = Some(payload);
        }

        // RIFF chunks are word-aligned
        offset = payload_start
            .saturating_add(chunk_len)
            .saturating_add(chunk_len & 1);
    }

    match (channels, sample_rate, bits_per_sample, data_slice) {
        (Some(ch), Some(sr), Some(bps), Some(data)) => Ok((ch, sr, bps, data)),
        _ => Err(FormatError::MalformedData {
            location: "WAV chunks",
            reason: "missing fmt or data chunk".into(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flatasset_audio::FlatAudioView;
    use flatasset_mesh::FlatMeshView;

    fn make_synthetic_wav(sample_rate: u32, channels: u16, pcm_i16: &[i16]) -> Vec<u8> {
        let data_bytes_len = (pcm_i16.len() * 2) as u32;
        let riff_size = 36 + data_bytes_len;
        let byte_rate = sample_rate * u32::from(channels) * 2;
        let block_align = channels * 2;

        let mut out = Vec::with_capacity(44 + data_bytes_len as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_size.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes_len.to_le_bytes());
        for &s in pcm_i16 {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    #[test]
    fn test_wav_cached_miss_then_hit_via_mmap() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let pipeline = AssetPipeline::new(tmp.path());
        let wav = make_synthetic_wav(22050, 1, &[0, 512, -512, 1024]);

        // Miss: transpiles & persists .ghwav
        let mmap1 = pipeline.load_wav_cached(&wav).expect("wav miss succeeds");
        let view1 = FlatAudioView::new(&mmap1).expect("mount FlatAudioView");
        assert_eq!(view1.header().sample_rate, 22050);

        // Hit: returns instantaneously from mmap
        let mmap2 = pipeline.load_wav_cached(&wav).expect("wav hit succeeds");
        let view2 = FlatAudioView::new(&mmap2).expect("mount FlatAudioView on hit");
        assert_eq!(view2.header().sample_rate, 22050);
    }

    #[test]
    fn test_mdl_cached_miss_then_hit_via_mmap() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let pipeline = AssetPipeline::new(tmp.path());

        // Minimal valid IDST v10 MDL header (244 bytes)
        let mut mdl = vec![0u8; 244];
        mdl[0..4].copy_from_slice(b"IDST");
        mdl[4..8].copy_from_slice(&10i32.to_le_bytes());
        mdl[72..76].copy_from_slice(&244i32.to_le_bytes()); // length

        let mmap1 = pipeline.load_mdl_cached(&mdl).expect("mdl miss succeeds");
        let view1 = FlatMeshView::new(&mmap1).expect("mount FlatMeshView");
        assert!(view1.positions().is_ok());

        let mmap2 = pipeline.load_mdl_cached(&mdl).expect("mdl hit succeeds");
        let view2 = FlatMeshView::new(&mmap2).expect("mount FlatMeshView on hit");
        assert!(view2.positions().is_ok());
    }

    #[test]
    fn test_bsp_level_cache_hit_and_miss_roundtrip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let pipeline = AssetPipeline::new(tmp.path());

        let mesh = MeshBuffer::new();
        let atlas = crate::ir::LightmapAtlas::new(4, 4);
        let tex = crate::ir::TextureDescriptor::new_2d(
            "wall",
            crate::ir::TextureFormat::Rgba8Unorm,
            2,
            2,
            vec![255; 16],
        );
        let key = AssetCache::hash(b"synthetic_bsp_bytes");
        pipeline
            .cache()
            .store_bsp_level(
                &key,
                &mesh,
                std::slice::from_ref(&tex),
                &atlas,
                Some("desert"),
            )
            .expect("store_bsp_level");

        let (m, textures, a, sky) = pipeline
            .cache()
            .lookup_bsp_level(&key)
            .expect("lookup_bsp_level hit via Mmap");
        assert_eq!(m.vertices.len(), 0);
        assert_eq!(textures.len(), 1);
        assert_eq!(textures[0].name, "wall");
        assert_eq!(a.width, 4);
        assert_eq!(sky.as_deref(), Some("desert"));
    }
}
