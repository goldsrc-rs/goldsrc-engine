//! # GoldSrc Formats & Simulation IR
//!
//! Canonical Intermediate Representation (IR) types shared across asset codecs,
//! physics kernels, networking prediction, engine API, and FFI boundaries.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub mod collision;
pub mod compact;
pub mod lightmap;
pub mod mesh;
pub mod model;
pub mod physics;
pub mod skeleton;
pub mod texture;

pub use collision::{
    BrushEntityCollision, ClipNode, CollisionHull, CollisionModel, CollisionPlane, SOLID_BBOX,
    SOLID_BSP, SOLID_NOT, SOLID_SLIDEBOX, SOLID_TRIGGER,
};
pub use compact::{RelPtr, pack_u6, pack_u14, u6, u14};
pub use lightmap::{DynamicLightStyles, LightmapAtlas};
pub use mesh::{MeshBuffer, SubMesh, Vertex};
pub use model::{
    ModelIr, StudioBodyPart, StudioMesh, StudioModel, StudioSubModel, StudioTexture, StudioVertex,
};
pub use physics::{
    BUNNYJUMP_MAX_SPEED_FACTOR, BoundsIr, CONTENTS_EMPTY, CONTENTS_LADDER, CONTENTS_LAVA,
    CONTENTS_SLIME, CONTENTS_SOLID, CONTENTS_WATER, FIXED_DT, FL_DUCKING, FL_ONGROUND, FL_ONTRAIN,
    FL_WATERJUMP, HULL_DUCKING, HULL_LARGE, HULL_POINT, HULL_STANDING, IN_ALT1, IN_ATTACK,
    IN_ATTACK2, IN_BACK, IN_CANCEL, IN_DUCK, IN_FORWARD, IN_JUMP, IN_LEFT, IN_MOVELEFT,
    IN_MOVERIGHT, IN_RELOAD, IN_RIGHT, IN_RUN, IN_SCORE, IN_SPEED, IN_USE, IN_WALK, JUMP_IMPULSE,
    KinematicsIr, LadderContact, MAX_CLIMB_SPEED, MoveType, MoveVars, PLAYER_DUCKING_MULTIPLIER,
    PLAYER_HULL_MAX_DUCKING, PLAYER_HULL_MAX_STANDING, PLAYER_HULL_MIN_DUCKING,
    PLAYER_HULL_MIN_STANDING, PlayerCmd, PlayerState, STOP_EPSILON, SUBTICK_HZ, TIME_TO_DUCK,
    TraceResult, VEC_VIEW_DUCKING, VEC_VIEW_STANDING,
};
pub use skeleton::{
    AnimEventData, AttachmentData, BoneControllerData, BoneData, BoneTransformKeyframe, HitboxData,
    SequenceData, SkeletalRig, SkeletonIr,
};
pub use texture::{
    AtlasRegion, MipLevel, TextureAtlas, TextureDescriptor, TextureFormat, TextureIr,
    generate_rgba8_mipmaps,
};
