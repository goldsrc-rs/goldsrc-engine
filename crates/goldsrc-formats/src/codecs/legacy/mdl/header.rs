//! Raw StudioModel binary structures, constants, and string helpers.

use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout};

/// Studio MDL magic bytes ("IDST").
pub const MDL_MAGIC: [u8; 4] = *b"IDST";

/// Studio MDL supported format version (GoldSrc v10).
pub const MDL_VERSION: u32 = 10;

/// Studio texture flag: transparent / alpha masked (e.g. `{` prefix).
pub const STUDIO_NF_MASKED: i32 = 0x0040;

/// Header structure of a GoldSrc StudioModel file (`studiohdr_t`, 244 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlHeader {
    pub magic: [u8; 4],
    pub version: u32,
    pub name: [u8; 64],
    pub length: u32,
    pub eye_position: [f32; 3],
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub bbmin: [f32; 3],
    pub bbmax: [f32; 3],
    pub flags: u32,
    pub num_bones: u32,
    pub bone_index: u32,
    pub num_bone_controllers: u32,
    pub bone_controller_index: u32,
    pub num_hitboxes: u32,
    pub hitbox_index: u32,
    pub num_sequences: u32,
    pub sequence_index: u32,
    pub num_seq_groups: u32,
    pub seq_group_index: u32,
    pub num_textures: u32,
    pub texture_index: u32,
    pub texture_data_index: u32,
    pub num_skin_ref: u32,
    pub num_skin_families: u32,
    pub skin_index: u32,
    pub num_body_parts: u32,
    pub body_part_index: u32,
    pub num_attachments: u32,
    pub attachment_index: u32,
    pub sound_table: i32,
    pub sound_index: i32,
    pub sound_groups: i32,
    pub sound_group_index: i32,
    pub num_transitions: i32,
    pub transition_index: i32,
}

const _: () = assert!(core::mem::size_of::<MdlHeader>() == 244);

/// Raw bone record (`mstudiobone_t`, 112 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlBone {
    pub name: [u8; 32],
    pub parent: i32,
    pub flags: i32,
    pub bone_controller: [i32; 6],
    pub value: [f32; 6],
    pub scale: [f32; 6],
}

const _: () = assert!(core::mem::size_of::<MdlBone>() == 112);

/// Raw bone controller (`mstudiobonecontroller_t`, 24 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlBoneController {
    pub bone: i32,
    pub motion_type: i32,
    pub start: f32,
    pub end: f32,
    pub rest: i32,
    pub index: i32,
}

const _: () = assert!(core::mem::size_of::<MdlBoneController>() == 24);

/// Raw hitbox bounding box (`mstudiobbox_t`, 32 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlBBox {
    pub bone: i32,
    pub group: i32,
    pub bbmin: [f32; 3],
    pub bbmax: [f32; 3],
}

const _: () = assert!(core::mem::size_of::<MdlBBox>() == 32);

/// Raw attachment descriptor (`mstudioattachment_t`, 88 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlAttachment {
    pub name: [u8; 32],
    pub type_flags: i32,
    pub bone: i32,
    pub org: [f32; 3],
    pub vectors: [[f32; 3]; 3],
}

const _: () = assert!(core::mem::size_of::<MdlAttachment>() == 88);

/// Raw animation sequence descriptor (`mstudioseqdesc_t`, 176 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlSequenceDesc {
    pub label: [u8; 32],
    pub fps: f32,
    pub flags: i32,
    pub activity: i32,
    pub act_weight: i32,
    pub num_events: i32,
    pub event_index: i32,
    pub num_frames: i32,
    pub num_pivots: i32,
    pub pivot_index: i32,
    pub motion_type: i32,
    pub motion_bone: i32,
    pub linear_movement: [f32; 3],
    pub automove_pos_index: i32,
    pub automove_angle_index: i32,
    pub bbmin: [f32; 3],
    pub bbmax: [f32; 3],
    pub num_blends: i32,
    pub anim_index: i32,
    pub blend_type: [i32; 2],
    pub blend_start: [f32; 2],
    pub blend_end: [f32; 2],
    pub blend_parent: i32,
    pub seq_group: i32,
    pub entry_node: i32,
    pub exit_node: i32,
    pub node_flags: i32,
    pub next_seq: i32,
}

const _: () = assert!(core::mem::size_of::<MdlSequenceDesc>() == 176);

/// Raw sequence event (`mstudioevent_t`, 76 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlEvent {
    pub frame: i32,
    pub event: i32,
    pub event_type: i32,
    pub options: [u8; 64],
}

const _: () = assert!(core::mem::size_of::<MdlEvent>() == 76);

/// Raw body part descriptor (`mstudiobodyparts_t`, 76 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlBodyPart {
    pub name: [u8; 64],
    pub num_models: i32,
    pub base: i32,
    pub model_index: i32,
}

const _: () = assert!(core::mem::size_of::<MdlBodyPart>() == 76);

/// Raw submodel descriptor (`mstudiomodel_t`, 112 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlModel {
    pub name: [u8; 64],
    pub model_type: i32,
    pub bounding_radius: f32,
    pub num_mesh: i32,
    pub mesh_index: i32,
    pub num_verts: i32,
    pub vert_info_index: i32,
    pub vert_index: i32,
    pub num_norms: i32,
    pub norm_info_index: i32,
    pub norm_index: i32,
    pub num_groups: i32,
    pub group_index: i32,
}

const _: () = assert!(core::mem::size_of::<MdlModel>() == 112);

/// Raw mesh descriptor (`mstudiomesh_t`, 20 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlMesh {
    pub num_tris: i32,
    pub tri_index: i32,
    pub skin_ref: i32,
    pub num_norms: i32,
    pub norm_index: i32,
}

const _: () = assert!(core::mem::size_of::<MdlMesh>() == 20);

/// Raw texture descriptor (`mstudiotexture_t`, 80 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, KnownLayout, Immutable)]
pub struct MdlTexture {
    pub name: [u8; 64],
    pub flags: i32,
    pub width: i32,
    pub height: i32,
    pub index: i32,
}

const _: () = assert!(core::mem::size_of::<MdlTexture>() == 80);

/// Helper to decode null-terminated ASCII string from byte slice.
pub(super) fn null_terminated_ascii(bytes: &[u8]) -> String {
    let len = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..len]).into_owned()
}
