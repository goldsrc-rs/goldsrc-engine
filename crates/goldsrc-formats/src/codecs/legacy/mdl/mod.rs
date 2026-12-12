//! GoldSrc StudioModel (`.mdl`) binary parser and IR converter.
//!
//! Replicates 1-to-1 parsing logic from `ReHLDS`, `HLSDK`, and `Xash3D FWGS`.
//! Supports:
//! - Magic validation (`IDST`, version 10).
//! - Skeletal bones hierarchy (`mstudiobone_t`), default poses and parent chains.
//! - Hitboxes (`mstudiobbox_t`), attachments (`mstudioattachment_t`), bone controllers (`mstudiobonecontroller_t`).
//! - Animation sequences (`mstudioseqdesc_t`), events (`mstudioevent_t`), and RLE compressed frame decoding (`mstudioanim_t`).
//! - Submodels and bodyparts (`mstudiobodyparts_t`, `mstudiomodel_t`).
//! - OpenGL triangle fans and strips (`mstudiomesh_t`, `short *ptricmds`) converted to canonical index buffers.
//! - Paletted 8-bit embedded textures (`mstudiotexture_t`) converted to 32-bit RGBA8 with optional external `T.mdl` support.

mod bones_seq;
mod header;
mod mesh_skin;
#[cfg(test)]
mod tests;

pub use header::{
    MDL_MAGIC, MDL_VERSION, MdlAttachment, MdlBBox, MdlBodyPart, MdlBone, MdlBoneController,
    MdlEvent, MdlHeader, MdlMesh, MdlModel, MdlSequenceDesc, MdlTexture, STUDIO_NF_MASKED,
};

use zerocopy::FromBytes;

use crate::codecs::AssetDecoder;
use crate::error::FormatError;
use crate::ir::{SkeletalRig, StudioModel};

use header::null_terminated_ascii;

/// Decodes Studio MDL models into canonical `SkeletalRig` or full `StudioModel`.
#[derive(Debug, Default, Clone, Copy)]
pub struct StudioMdlDecoder;

impl StudioMdlDecoder {
    /// Decodes a full `StudioModel` from raw file bytes, with optional external texture file bytes.
    pub fn decode_model_with_textures(
        &self,
        bytes: &[u8],
        external_textures: Option<&[u8]>,
    ) -> Result<StudioModel, FormatError> {
        let (header, _) =
            MdlHeader::ref_from_prefix(bytes).map_err(|_| FormatError::BufferTooSmall {
                expected: core::mem::size_of::<MdlHeader>(),
                got: bytes.len(),
            })?;

        if header.magic != MDL_MAGIC {
            return Err(FormatError::InvalidMagic {
                expected: MDL_MAGIC.to_vec(),
                got: header.magic.to_vec(),
            });
        }

        if header.version != MDL_VERSION {
            return Err(FormatError::UnsupportedVersion {
                expected: MDL_VERSION,
                got: header.version,
            });
        }

        let name = null_terminated_ascii(&header.name);

        // 1. Bones & Rig
        let rig = self.decode_rig_internal(bytes, header)?;

        // 2. Textures
        let (textures, skin_families) =
            self.decode_textures_internal(bytes, header, external_textures)?;

        // 3. Body parts & Submodels
        let body_parts =
            self.decode_body_parts_internal(bytes, header, &textures, &skin_families)?;

        Ok(StudioModel {
            name,
            eye_position: header.eye_position,
            min: header.min,
            max: header.max,
            bbmin: header.bbmin,
            bbmax: header.bbmax,
            flags: header.flags,
            rig,
            body_parts,
            textures,
            skin_families,
        })
    }
}

impl<'a> AssetDecoder<'a, SkeletalRig> for StudioMdlDecoder {
    fn decode(&self, bytes: &'a [u8]) -> Result<SkeletalRig, FormatError> {
        let (header, _) =
            MdlHeader::ref_from_prefix(bytes).map_err(|_| FormatError::BufferTooSmall {
                expected: core::mem::size_of::<MdlHeader>(),
                got: bytes.len(),
            })?;

        if header.magic != MDL_MAGIC {
            return Err(FormatError::InvalidMagic {
                expected: MDL_MAGIC.to_vec(),
                got: header.magic.to_vec(),
            });
        }

        if header.version != MDL_VERSION {
            return Err(FormatError::UnsupportedVersion {
                expected: MDL_VERSION,
                got: header.version,
            });
        }

        self.decode_rig_internal(bytes, header)
    }
}

impl<'a> AssetDecoder<'a, StudioModel> for StudioMdlDecoder {
    fn decode(&self, bytes: &'a [u8]) -> Result<StudioModel, FormatError> {
        self.decode_model_with_textures(bytes, None)
    }
}
