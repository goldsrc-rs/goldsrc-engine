//! Embedded/external textures, skin families, bodyparts, submodels, and triangle command decoding.

use zerocopy::FromBytes;

use crate::error::FormatError;
use crate::ir::{StudioBodyPart, StudioMesh, StudioSubModel, StudioTexture, StudioVertex};

use super::StudioMdlDecoder;
use super::header::{
    MdlBodyPart, MdlHeader, MdlMesh, MdlModel, MdlTexture, STUDIO_NF_MASKED, null_terminated_ascii,
};

impl StudioMdlDecoder {
    #[allow(clippy::unused_self, clippy::too_many_lines)]
    pub(super) fn decode_textures_internal(
        &self,
        bytes: &[u8],
        header: &MdlHeader,
        external_textures: Option<&[u8]>,
    ) -> Result<(Vec<StudioTexture>, Vec<Vec<u16>>), FormatError> {
        let (tex_bytes, tex_header) = if header.num_textures > 0 {
            (bytes, header)
        } else if let Some(ext) = external_textures {
            let (ext_hdr, _) =
                MdlHeader::ref_from_prefix(ext).map_err(|_| FormatError::BufferTooSmall {
                    expected: core::mem::size_of::<MdlHeader>(),
                    got: ext.len(),
                })?;
            (ext, ext_hdr)
        } else {
            return Ok((Vec::new(), Vec::new()));
        };

        let num_tex = tex_header.num_textures as usize;
        let tex_start = tex_header.texture_index as usize;
        let tex_meta_len = num_tex
            .checked_mul(core::mem::size_of::<MdlTexture>())
            .ok_or_else(|| FormatError::CorruptedData("mdl texture table size overflow".into()))?;
        let tex_meta_end = tex_start.checked_add(tex_meta_len).ok_or_else(|| {
            FormatError::CorruptedData("mdl texture table offset overflow".into())
        })?;

        if tex_meta_end > tex_bytes.len() {
            return Err(FormatError::BufferTooSmall {
                expected: tex_meta_end,
                got: tex_bytes.len(),
            });
        }

        let raw_tex_slice = &tex_bytes[tex_start..tex_meta_end];
        let raw_textures = <[MdlTexture]>::ref_from_bytes(raw_tex_slice).map_err(|_| {
            FormatError::MalformedData {
                location: "mdl textures",
                reason: "invalid texture lump header".into(),
            }
        })?;

        let mut textures = Vec::with_capacity(num_tex);
        for t in raw_textures {
            let tex_name = null_terminated_ascii(&t.name);
            let width = t.width.max(0) as usize;
            let height = t.height.max(0) as usize;
            if width > 4096 || height > 4096 {
                return Err(FormatError::CorruptedData(format!(
                    "mdl texture dimensions {width}x{height} exceed limit of 4096"
                )));
            }
            let pixel_count = width.checked_mul(height).ok_or_else(|| {
                FormatError::CorruptedData("mdl texture dimension overflow".into())
            })?;
            let tex_base = t.index.max(0) as usize;
            let pal_offset = tex_base.checked_add(pixel_count).ok_or_else(|| {
                FormatError::CorruptedData("mdl texture palette offset overflow".into())
            })?;
            let pal_end = pal_offset.checked_add(768).ok_or_else(|| {
                FormatError::CorruptedData("mdl texture palette end overflow".into())
            })?;

            if pal_end > tex_bytes.len() {
                return Err(FormatError::BufferTooSmall {
                    expected: pal_end,
                    got: tex_bytes.len(),
                });
            }

            let index_data = &tex_bytes[tex_base..pal_offset];
            let palette = &tex_bytes[pal_offset..pal_end];

            let is_masked = (t.flags & STUDIO_NF_MASKED) != 0;
            let rgba_len = pixel_count.checked_mul(4).ok_or_else(|| {
                FormatError::CorruptedData("mdl texture rgba buffer overflow".into())
            })?;
            let mut rgba_pixels = Vec::with_capacity(rgba_len);

            for &idx in index_data {
                let pal_idx = (idx as usize) * 3;
                let red = palette[pal_idx];
                let green = palette[pal_idx + 1];
                let blue = palette[pal_idx + 2];
                let alpha = if is_masked && idx == 255 { 0 } else { 255 };
                rgba_pixels.extend_from_slice(&[red, green, blue, alpha]);
            }

            textures.push(StudioTexture {
                name: tex_name,
                flags: t.flags as u32,
                width: width as u32,
                height: height as u32,
                rgba_pixels,
            });
        }

        // Skin families
        let mut skin_families = Vec::new();
        if tex_header.num_skin_families > 0 && tex_header.num_skin_ref > 0 {
            let num_fam = tex_header.num_skin_families as usize;
            let num_ref = tex_header.num_skin_ref as usize;
            let total_skins = num_fam.checked_mul(num_ref).ok_or_else(|| {
                FormatError::CorruptedData("mdl skin family table overflow".into())
            })?;
            let skin_start = tex_header.skin_index as usize;
            let skin_bytes_len = total_skins
                .checked_mul(core::mem::size_of::<i16>())
                .ok_or_else(|| FormatError::CorruptedData("mdl skin bytes size overflow".into()))?;
            let skin_end = skin_start
                .checked_add(skin_bytes_len)
                .ok_or_else(|| FormatError::CorruptedData("mdl skin offset overflow".into()))?;

            if skin_end <= tex_bytes.len() {
                let skin_slice = &tex_bytes[skin_start..skin_end];
                if let Ok(raw_skins) = <[i16]>::ref_from_bytes(skin_slice) {
                    for fam_idx in 0..num_fam {
                        let fam_start = fam_idx * num_ref;
                        let fam_slice = &raw_skins[fam_start..fam_start + num_ref];
                        skin_families.push(fam_slice.iter().map(|&s| s.max(0) as u16).collect());
                    }
                }
            }
        }

        Ok((textures, skin_families))
    }

    #[allow(clippy::unused_self, clippy::too_many_lines)]
    pub(super) fn decode_body_parts_internal(
        &self,
        bytes: &[u8],
        header: &MdlHeader,
        textures: &[StudioTexture],
        skin_families: &[Vec<u16>],
    ) -> Result<Vec<StudioBodyPart>, FormatError> {
        let num_parts = header.num_body_parts as usize;
        if num_parts == 0 {
            return Ok(Vec::new());
        }

        let bp_start = header.body_part_index as usize;
        let bp_len = num_parts * core::mem::size_of::<MdlBodyPart>();
        if bp_start + bp_len > bytes.len() {
            return Err(FormatError::BufferTooSmall {
                expected: bp_start + bp_len,
                got: bytes.len(),
            });
        }

        let raw_bp_slice = &bytes[bp_start..bp_start + bp_len];
        let raw_bodyparts = <[MdlBodyPart]>::ref_from_bytes(raw_bp_slice).map_err(|_| {
            FormatError::MalformedData {
                location: "mdl bodyparts",
                reason: "invalid bodypart array".into(),
            }
        })?;

        let mut body_parts = Vec::with_capacity(num_parts);

        for bp in raw_bodyparts {
            let bp_name = null_terminated_ascii(&bp.name);
            let num_models = bp.num_models.max(0) as usize;
            let mut submodels = Vec::with_capacity(num_models);

            for m_idx in 0..num_models {
                let model_offset =
                    bp.model_index as usize + m_idx * core::mem::size_of::<MdlModel>();
                if model_offset + core::mem::size_of::<MdlModel>() > bytes.len() {
                    return Err(FormatError::BufferTooSmall {
                        expected: model_offset + core::mem::size_of::<MdlModel>(),
                        got: bytes.len(),
                    });
                }

                let (raw_m, _) =
                    MdlModel::ref_from_prefix(&bytes[model_offset..]).map_err(|_| {
                        FormatError::MalformedData {
                            location: "mdl model",
                            reason: "invalid submodel struct".into(),
                        }
                    })?;

                let model_name = null_terminated_ascii(&raw_m.name);
                let num_verts = raw_m.num_verts.max(0) as usize;
                let num_norms = raw_m.num_norms.max(0) as usize;

                // Vertices
                let vert_bytes_start = raw_m.vert_index as usize;
                let vert_bytes_len = num_verts * 12; // 3 * f32
                if vert_bytes_start + vert_bytes_len > bytes.len() {
                    return Err(FormatError::BufferTooSmall {
                        expected: vert_bytes_start + vert_bytes_len,
                        got: bytes.len(),
                    });
                }
                let raw_verts_slice = &bytes[vert_bytes_start..vert_bytes_start + vert_bytes_len];
                let verts = <[[f32; 3]]>::ref_from_bytes(raw_verts_slice).map_err(|_| {
                    FormatError::MalformedData {
                        location: "mdl vertices",
                        reason: "misaligned vertex coordinates".into(),
                    }
                })?;

                // Normals
                let norm_bytes_start = raw_m.norm_index as usize;
                let norm_bytes_len = num_norms * 12;
                if norm_bytes_start + norm_bytes_len > bytes.len() {
                    return Err(FormatError::BufferTooSmall {
                        expected: norm_bytes_start + norm_bytes_len,
                        got: bytes.len(),
                    });
                }
                let raw_norms_slice = &bytes[norm_bytes_start..norm_bytes_start + norm_bytes_len];
                let norms = <[[f32; 3]]>::ref_from_bytes(raw_norms_slice).map_err(|_| {
                    FormatError::MalformedData {
                        location: "mdl normals",
                        reason: "misaligned normal coordinates".into(),
                    }
                })?;

                // Bone bindings
                let vert_bone_start = raw_m.vert_info_index as usize;
                if vert_bone_start + num_verts > bytes.len() {
                    return Err(FormatError::BufferTooSmall {
                        expected: vert_bone_start + num_verts,
                        got: bytes.len(),
                    });
                }
                let vert_bones = &bytes[vert_bone_start..vert_bone_start + num_verts];

                // Meshes
                let num_mesh = raw_m.num_mesh.max(0) as usize;
                let mesh_start = raw_m.mesh_index as usize;
                let mesh_meta_len = num_mesh * core::mem::size_of::<MdlMesh>();
                if mesh_start + mesh_meta_len > bytes.len() {
                    return Err(FormatError::BufferTooSmall {
                        expected: mesh_start + mesh_meta_len,
                        got: bytes.len(),
                    });
                }

                let raw_mesh_slice = &bytes[mesh_start..mesh_start + mesh_meta_len];
                let raw_meshes = <[MdlMesh]>::ref_from_bytes(raw_mesh_slice).map_err(|_| {
                    FormatError::MalformedData {
                        location: "mdl mesh",
                        reason: "invalid mesh table".into(),
                    }
                })?;

                let mut meshes = Vec::with_capacity(num_mesh);
                for mesh in raw_meshes {
                    let skin_ref = mesh.skin_ref.max(0) as usize;
                    let tex_idx = skin_families
                        .first()
                        .and_then(|fam| fam.get(skin_ref).copied())
                        .map_or(skin_ref, |idx| idx as usize);
                    let (tex_w, tex_h) = textures.get(tex_idx).map_or((1.0, 1.0), |tex| {
                        (tex.width.max(1) as f32, tex.height.max(1) as f32)
                    });

                    let tri_cmd_start = mesh.tri_index as usize;
                    let (mesh_verts, mesh_indices) = decode_triangle_commands(
                        bytes,
                        tri_cmd_start,
                        verts,
                        norms,
                        vert_bones,
                        tex_w,
                        tex_h,
                    )?;

                    meshes.push(StudioMesh {
                        skin_ref,
                        vertices: mesh_verts,
                        indices: mesh_indices,
                    });
                }

                submodels.push(StudioSubModel {
                    name: model_name,
                    meshes,
                });
            }

            body_parts.push(StudioBodyPart {
                name: bp_name,
                models: submodels,
                base: bp.base,
            });
        }

        Ok(body_parts)
    }
}

/// Decodes OpenGL triangle strips and fans into standard triangles.
fn decode_triangle_commands(
    bytes: &[u8],
    mut offset: usize,
    verts: &[[f32; 3]],
    norms: &[[f32; 3]],
    vert_bones: &[u8],
    tex_w: f32,
    tex_h: f32,
) -> Result<(Vec<StudioVertex>, Vec<u32>), FormatError> {
    let mut mesh_vertices = Vec::new();
    let mut mesh_indices = Vec::new();

    let inv_w = 1.0 / tex_w;
    let inv_h = 1.0 / tex_h;

    while offset + 2 <= bytes.len() {
        let cmd = i16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
        offset += 2;
        if cmd == 0 {
            break;
        }

        let is_fan = cmd < 0;
        let count = cmd.unsigned_abs() as usize;

        let required_bytes = count * 8; // 4 * i16
        if offset + required_bytes > bytes.len() {
            return Err(FormatError::BufferTooSmall {
                expected: offset + required_bytes,
                got: bytes.len(),
            });
        }

        let run_start_idx = mesh_vertices.len() as u32;

        for _ in 0..count {
            let v_idx = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]) as usize;
            let n_idx = u16::from_le_bytes([bytes[offset + 2], bytes[offset + 3]]) as usize;
            let s = f32::from(i16::from_le_bytes([bytes[offset + 4], bytes[offset + 5]]));
            let t = f32::from(i16::from_le_bytes([bytes[offset + 6], bytes[offset + 7]]));
            offset += 8;

            let pos = *verts.get(v_idx).unwrap_or(&[0.0, 0.0, 0.0]);
            let normal = *norms.get(n_idx).unwrap_or(&[0.0, 0.0, 1.0]);
            let bone_idx = u16::from(*vert_bones.get(v_idx).unwrap_or(&0));
            let uv = [s * inv_w, t * inv_h];

            mesh_vertices.push(StudioVertex {
                position: pos,
                normal,
                uv,
                bone_index: bone_idx,
            });
        }

        if is_fan {
            // Triangle fan: (v0, v1, v2), (v0, v2, v3), ...
            for k in 1..count.saturating_sub(1) {
                mesh_indices.push(run_start_idx);
                mesh_indices.push(run_start_idx + (k as u32));
                mesh_indices.push(run_start_idx + (k as u32) + 1);
            }
        } else {
            // Triangle strip: alternating winding order
            for k in 0..count.saturating_sub(2) {
                let (first, second) = if k % 2 == 0 {
                    (run_start_idx + (k as u32), run_start_idx + (k as u32) + 1)
                } else {
                    (run_start_idx + (k as u32) + 1, run_start_idx + (k as u32))
                };
                mesh_indices.push(first);
                mesh_indices.push(second);
                mesh_indices.push(run_start_idx + (k as u32) + 2);
            }
        }
    }

    Ok((mesh_vertices, mesh_indices))
}
