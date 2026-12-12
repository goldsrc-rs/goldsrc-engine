//! Skeletal rig, bone hierarchy, hitboxes, attachments, controllers, and RLE animation sequence decoding.

use zerocopy::FromBytes;

use crate::error::FormatError;
use crate::ir::{
    AnimEventData, AttachmentData, BoneControllerData, BoneData, HitboxData, SequenceData,
    SkeletalRig,
};

use super::StudioMdlDecoder;
use super::header::{
    MdlAttachment, MdlBBox, MdlBone, MdlBoneController, MdlEvent, MdlHeader, MdlSequenceDesc,
    null_terminated_ascii,
};

impl StudioMdlDecoder {
    #[allow(clippy::unused_self, clippy::too_many_lines)]
    pub(super) fn decode_rig_internal(
        &self,
        bytes: &[u8],
        header: &MdlHeader,
    ) -> Result<SkeletalRig, FormatError> {
        // Bones
        let bone_start = header.bone_index as usize;
        let bone_len = (header.num_bones as usize) * core::mem::size_of::<MdlBone>();
        if bone_start + bone_len > bytes.len() {
            return Err(FormatError::BufferTooSmall {
                expected: bone_start + bone_len,
                got: bytes.len(),
            });
        }
        let bones_slice = &bytes[bone_start..bone_start + bone_len];
        let raw_bones =
            <[MdlBone]>::ref_from_bytes(bones_slice).map_err(|_| FormatError::MalformedData {
                location: "mdl bones",
                reason: "misaligned or invalid bone table".into(),
            })?;

        let mut bones = Vec::with_capacity(raw_bones.len());
        for b in raw_bones {
            let bone_name = null_terminated_ascii(&b.name);
            let local_matrix = compute_bone_matrix(
                [b.value[0], b.value[1], b.value[2]],
                [b.value[3], b.value[4], b.value[5]],
            );
            bones.push(BoneData {
                name: bone_name,
                parent_index: b.parent,
                flags: b.flags,
                local_matrix,
            });
        }

        // Hitboxes
        let mut hitboxes = Vec::new();
        if header.num_hitboxes > 0 {
            let hb_start = header.hitbox_index as usize;
            let hb_len = (header.num_hitboxes as usize) * core::mem::size_of::<MdlBBox>();
            if hb_start + hb_len <= bytes.len() {
                let hb_slice = &bytes[hb_start..hb_start + hb_len];
                if let Ok(raw_hitboxes) = <[MdlBBox]>::ref_from_bytes(hb_slice) {
                    hitboxes.reserve(raw_hitboxes.len());
                    for hb in raw_hitboxes {
                        hitboxes.push(HitboxData {
                            bone_index: hb.bone,
                            hit_group: hb.group,
                            bbmin: hb.bbmin,
                            bbmax: hb.bbmax,
                        });
                    }
                }
            }
        }

        // Attachments
        let mut attachments = Vec::new();
        if header.num_attachments > 0 {
            let att_start = header.attachment_index as usize;
            let att_len = (header.num_attachments as usize) * core::mem::size_of::<MdlAttachment>();
            if att_start + att_len <= bytes.len() {
                let att_slice = &bytes[att_start..att_start + att_len];
                if let Ok(raw_atts) = <[MdlAttachment]>::ref_from_bytes(att_slice) {
                    attachments.reserve(raw_atts.len());
                    for att in raw_atts {
                        attachments.push(AttachmentData {
                            name: null_terminated_ascii(&att.name),
                            bone_index: att.bone,
                            origin: att.org,
                            vectors: att.vectors,
                        });
                    }
                }
            }
        }

        // Controllers
        let mut controllers = Vec::new();
        if header.num_bone_controllers > 0 {
            let ctrl_start = header.bone_controller_index as usize;
            let ctrl_len =
                (header.num_bone_controllers as usize) * core::mem::size_of::<MdlBoneController>();
            if ctrl_start + ctrl_len <= bytes.len() {
                let ctrl_slice = &bytes[ctrl_start..ctrl_start + ctrl_len];
                if let Ok(raw_ctrls) = <[MdlBoneController]>::ref_from_bytes(ctrl_slice) {
                    controllers.reserve(raw_ctrls.len());
                    for c in raw_ctrls {
                        controllers.push(BoneControllerData {
                            bone_index: c.bone,
                            motion_type: c.motion_type,
                            start: c.start,
                            end: c.end,
                            rest: c.rest,
                            index: c.index,
                        });
                    }
                }
            }
        }

        // Sequences
        let mut sequences = Vec::new();
        if header.num_sequences > 0 {
            let seq_start = header.sequence_index as usize;
            let seq_len = (header.num_sequences as usize) * core::mem::size_of::<MdlSequenceDesc>();
            if seq_start + seq_len <= bytes.len() {
                let seq_slice = &bytes[seq_start..seq_start + seq_len];
                if let Ok(raw_seqs) = <[MdlSequenceDesc]>::ref_from_bytes(seq_slice) {
                    sequences.reserve(raw_seqs.len());
                    for s in raw_seqs {
                        let label = null_terminated_ascii(&s.label);

                        // Decode events
                        let mut events = Vec::new();
                        if s.num_events > 0 && s.event_index > 0 {
                            let ev_start = s.event_index as usize;
                            let ev_len = (s.num_events as usize) * core::mem::size_of::<MdlEvent>();
                            if ev_start + ev_len <= bytes.len()
                                && let Ok(raw_events) = <[MdlEvent]>::ref_from_bytes(
                                    &bytes[ev_start..ev_start + ev_len],
                                )
                            {
                                events.reserve(raw_events.len());
                                for ev in raw_events {
                                    events.push(AnimEventData {
                                        frame: ev.frame,
                                        event: ev.event,
                                        event_type: ev.event_type,
                                        options: null_terminated_ascii(&ev.options),
                                    });
                                }
                            }
                        }

                        // Sample center blend plus full multi-blend grid (e.g. 9-way player aim pitch/yaw)
                        let (bone_matrices, blend_bone_matrices) =
                            sample_sequence_bone_matrices_with_blends(bytes, raw_bones, s);

                        sequences.push(SequenceData {
                            name: label,
                            fps: s.fps,
                            flags: s.flags,
                            activity: s.activity,
                            act_weight: s.act_weight,
                            frame_count: s.num_frames.max(0) as u32,
                            events,
                            bbmin: s.bbmin,
                            bbmax: s.bbmax,
                            blend_count: s.num_blends.clamp(0, i32::from(u8::MAX)) as u8,
                            bone_matrices,
                            blend_bone_matrices,
                        });
                    }
                }
            }
        }

        Ok(SkeletalRig {
            bones,
            hitboxes,
            attachments,
            controllers,
            sequences,
        })
    }
}

/// Computes a column-major 4x4 matrix from GoldSrc Euler angles (radians) and origin.
pub(super) fn compute_bone_matrix(origin: [f32; 3], angles: [f32; 3]) -> [f32; 16] {
    let q = angle_to_quaternion(angles);
    quaternion_to_matrix(q, origin)
}

/// GoldSrc AngleQuaternion conversion (`r_studio.cpp`).
fn angle_to_quaternion(angles: [f32; 3]) -> [f32; 4] {
    let angle_z = angles[2] * 0.5;
    let sy = angle_z.sin();
    let cy = angle_z.cos();

    let angle_y = angles[1] * 0.5;
    let sp = angle_y.sin();
    let cp = angle_y.cos();

    let angle_x = angles[0] * 0.5;
    let sr = angle_x.sin();
    let cr = angle_x.cos();

    [
        sr * cp * cy - cr * sp * sy, // x
        cr * sp * cy + sr * cp * sy, // y
        cr * cp * sy - sr * sp * cy, // z
        cr * cp * cy + sr * sp * sy, // w
    ]
}

/// GoldSrc QuaternionMatrix conversion (`r_studio.cpp`) into 4x4 column-major matrix.
fn quaternion_to_matrix(q: [f32; 4], pos: [f32; 3]) -> [f32; 16] {
    let [qx, qy, qz, qw] = q;

    let m00 = 1.0 - 2.0 * qy * qy - 2.0 * qz * qz;
    let m10 = 2.0 * qx * qy + 2.0 * qw * qz;
    let m20 = 2.0 * qx * qz - 2.0 * qw * qy;

    let m01 = 2.0 * qx * qy - 2.0 * qw * qz;
    let m11 = 1.0 - 2.0 * qx * qx - 2.0 * qz * qz;
    let m21 = 2.0 * qy * qz + 2.0 * qw * qx;

    let m02 = 2.0 * qx * qz + 2.0 * qw * qy;
    let m12 = 2.0 * qy * qz - 2.0 * qw * qx;
    let m22 = 1.0 - 2.0 * qx * qx - 2.0 * qy * qy;

    [
        m00, m10, m20, 0.0, // column 0
        m01, m11, m21, 0.0, // column 1
        m02, m12, m22, 0.0, // column 2
        pos[0], pos[1], pos[2], 1.0, // column 3 (translation)
    ]
}

/// Multiplies two 4x4 column-major affine matrices (`a * b`).
pub(super) fn multiply_4x4(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0; 16];
    for col in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0;
            for k in 0..4 {
                sum += a[k * 4 + row] * b[col * 4 + k];
            }
            out[col * 4 + row] = sum;
        }
    }
    out
}

/// Samples bone transform matrices for every frame of a single blend index.
fn sample_blend_bone_matrices(
    bytes: &[u8],
    bones: &[MdlBone],
    seq: &MdlSequenceDesc,
    blend_idx: usize,
) -> Vec<Vec<[f32; 16]>> {
    let num_frames = seq.num_frames.max(1) as usize;
    let num_bones = bones.len();
    let blend_offset = blend_idx * num_bones * 12;
    let anim_base = (seq.anim_index as usize) + blend_offset;
    if seq.anim_index <= 0 || anim_base >= bytes.len() {
        return Vec::new();
    }
    let mut all_frame_matrices = Vec::with_capacity(num_frames);

    // Temp buffers for bone poses
    let mut local_matrices = vec![[0.0f32; 16]; num_bones];
    let mut world_matrices = vec![[0.0f32; 16]; num_bones];

    for frame in 0..num_frames {
        for (bone_idx, bone) in bones.iter().enumerate() {
            let bone_panim_offset = anim_base + bone_idx * 12; // 6 * u16
            let (pos, angles) = evaluate_bone_frame(bytes, bone_panim_offset, bone, frame);
            local_matrices[bone_idx] = compute_bone_matrix(pos, angles);
        }

        // Concatenate hierarchy (parent -> child)
        for (bone_idx, bone) in bones.iter().enumerate() {
            if bone.parent < 0 || (bone.parent as usize) >= num_bones {
                world_matrices[bone_idx] = local_matrices[bone_idx];
            } else {
                let parent_mat = &world_matrices[bone.parent as usize];
                let local_mat = &local_matrices[bone_idx];
                world_matrices[bone_idx] = multiply_4x4(parent_mat, local_mat);
            }
        }

        all_frame_matrices.push(world_matrices.clone());
    }

    all_frame_matrices
}

/// Samples center blend matrices and, when `num_blends > 1`, all blend slots (`[blend][frame][bone]`).
#[allow(clippy::type_complexity)]
fn sample_sequence_bone_matrices_with_blends(
    bytes: &[u8],
    bones: &[MdlBone],
    seq: &MdlSequenceDesc,
) -> (Vec<Vec<[f32; 16]>>, Vec<Vec<Vec<[f32; 16]>>>) {
    if seq.anim_index <= 0 || (seq.anim_index as usize) >= bytes.len() {
        return (Vec::new(), Vec::new());
    }
    let num_blends = seq.num_blends.max(1) as usize;
    let center_blend = if num_blends == 9 {
        4
    } else if num_blends > 1 {
        num_blends / 2
    } else {
        0
    };

    if num_blends <= 1 {
        let center = sample_blend_bone_matrices(bytes, bones, seq, 0);
        return (center, Vec::new());
    }

    let mut blends = Vec::with_capacity(num_blends);
    for b in 0..num_blends {
        blends.push(sample_blend_bone_matrices(bytes, bones, seq, b));
    }
    let center = blends.get(center_blend).cloned().unwrap_or_default();
    (center, blends)
}

/// Evaluates position `[x, y, z]` and angles `[xr, yr, zr]` for a single bone frame.
fn evaluate_bone_frame(
    bytes: &[u8],
    bone_panim_offset: usize,
    bone: &MdlBone,
    frame: usize,
) -> ([f32; 3], [f32; 3]) {
    let mut pos = [bone.value[0], bone.value[1], bone.value[2]];
    let mut angles = [bone.value[3], bone.value[4], bone.value[5]];

    if bone_panim_offset + 12 > bytes.len() {
        return (pos, angles);
    }

    // Read 6 channel offsets: 0..3 are pos (X, Y, Z), 3..6 are angles (XR, YR, ZR)
    let offsets_slice = &bytes[bone_panim_offset..bone_panim_offset + 12];
    if let Ok(offsets) = <[u16; 6]>::ref_from_bytes(offsets_slice) {
        // Translation channels
        for ch in 0..3 {
            if offsets[ch] != 0 {
                let track_offset = bone_panim_offset + (offsets[ch] as usize);
                if let Some(val) = evaluate_rle_track(bytes, track_offset, frame) {
                    pos[ch] = bone.value[ch] + f32::from(val) * bone.scale[ch];
                }
            }
        }
        // Rotation channels
        for (ch, angle_val) in angles.iter_mut().enumerate() {
            let angle_ch = ch + 3;
            if offsets[angle_ch] != 0 {
                let track_offset = bone_panim_offset + (offsets[angle_ch] as usize);
                if let Some(val) = evaluate_rle_track(bytes, track_offset, frame) {
                    *angle_val = bone.value[angle_ch] + f32::from(val) * bone.scale[angle_ch];
                }
            }
        }
    }

    (pos, angles)
}

/// Evaluates RLE anim value stream at frame `frame`.
fn evaluate_rle_track(bytes: &[u8], mut offset: usize, target_frame: usize) -> Option<i16> {
    let mut cur_frame = target_frame;

    while offset + 2 <= bytes.len() {
        let valid = bytes[offset] as usize;
        let total = bytes[offset + 1] as usize;
        if total == 0 {
            break;
        }

        let span_values_offset = offset + 2;
        let span_byte_len = valid * 2;
        if span_values_offset + span_byte_len > bytes.len() {
            return None;
        }

        if total <= cur_frame {
            cur_frame -= total;
            offset += 2 + span_byte_len;
        } else {
            // Target frame is inside this run
            if cur_frame < valid {
                let val_pos = span_values_offset + cur_frame * 2;
                return Some(i16::from_le_bytes([bytes[val_pos], bytes[val_pos + 1]]));
            } else if valid > 0 {
                // Repeat last valid value
                let val_pos = span_values_offset + (valid - 1) * 2;
                return Some(i16::from_le_bytes([bytes[val_pos], bytes[val_pos + 1]]));
            }
            return None;
        }
    }

    None
}
