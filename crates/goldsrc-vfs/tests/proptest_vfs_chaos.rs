//! Property-based chaos and security tests for `goldsrc-vfs` CAS pools and path sandboxing.

use std::fs;

use goldsrc_vfs::{VfsError, VfsResolver};
use proptest::prelude::*;
use tempfile::tempdir;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn fuzz_corrupted_cas_pool_headers_return_clean_err(
        data in prop::collection::vec(any::<u8>(), 0..2048)
    ) {
        let dir = tempdir().expect("create tempdir");
        let pool_path = dir.path().join("pool.flb");
        fs::write(&pool_path, &data).expect("write fuzzed pool.flb");

        let mut vfs = VfsResolver::new();
        let res = vfs.mount_cas_pool(&pool_path);
        prop_assert!(res.is_err(), "corrupted/truncated pool.flb must fail cleanly");
    }

    #[test]
    fn fuzz_path_traversal_never_escapes_sandbox(
        prefix in prop::sample::select(vec![
            "../",
            "..\\",
            "../../etc/",
            "/",
            "\\",
            "C:/",
            "D:\\",
            "sprites/../../",
            "CON",
            "NUL",
            "aux.spr",
            "hud\0.spr",
        ]),
        suffix in "[a-zA-Z0-9_./\\\\:-]{0,32}"
    ) {
        let dir = tempdir().expect("create tempdir");
        let mut vfs = VfsResolver::new();
        vfs.mount("valve.test", dir.path(), 100).expect("mount tempdir");

        let candidate = format!("{prefix}{suffix}");
        let res = vfs.open_asset(&candidate);
        prop_assert!(
            matches!(res, Err(VfsError::PathTraversal { .. } | VfsError::FileNotFound(_))),
            "unexpected result for path {candidate:?}: {res:?}"
        );
    }

    #[test]
    fn fuzz_cas_lookup_missing_hash_returns_not_found(hash in any::<u64>()) {
        let vfs = VfsResolver::new();
        let res = vfs.open_cas_asset(hash);
        prop_assert!(matches!(res, Err(VfsError::FileNotFound(_))));
    }
}
