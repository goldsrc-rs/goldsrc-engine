//! Property-based fuzzing tests for legacy GoldSrc binary format decoders.

use goldsrc_formats::codecs::legacy::{
    Bsp30Decoder, SpriteDecoder, StudioMdlDecoder, Wad3Decoder, decode_tga,
};
use goldsrc_formats::{AssetDecoder, SkeletalRig, StudioModel};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn fuzz_all_legacy_decoders_never_panic(data in prop::collection::vec(any::<u8>(), 0..4096)) {
        let _ = Bsp30Decoder.decode(&data);
        let _ = Wad3Decoder.decode(&data);
        let _ = SpriteDecoder.decode(&data);
        let _: Result<StudioModel, _> = StudioMdlDecoder.decode(&data);
        let _: Result<SkeletalRig, _> = StudioMdlDecoder.decode(&data);
        let _ = decode_tga(&data);
    }

    #[test]
    fn fuzz_bsp30_with_valid_magic_and_hostile_lumps(
        lump_bytes in prop::collection::vec(any::<u8>(), 0..512)
    ) {
        let mut buf = Vec::with_capacity(4 + lump_bytes.len());
        buf.extend_from_slice(&30i32.to_le_bytes());
        buf.extend_from_slice(&lump_bytes);
        let _ = Bsp30Decoder.decode(&buf);
    }
}

#[test]
fn bsp30_lump_bounds_overflow_returns_explicit_error() {
    // BSP30 header is 4 bytes version (30) + 15 lumps * 8 bytes (offset: i32, length: i32) = 124 bytes.
    let mut buf = vec![0u8; 124];
    buf[0..4].copy_from_slice(&30i32.to_le_bytes());
    // Set LUMP_ENTITIES (index 0) offset = -1 (0xFFFF_FFFF) and length = 16 -> overflows usize::checked_add.
    buf[4..8].copy_from_slice(&(-1i32).to_le_bytes());
    buf[8..12].copy_from_slice(&16i32.to_le_bytes());

    let res = Bsp30Decoder.decode(&buf);
    assert!(res.is_err(), "overflowing lump bounds must return Err");
}
