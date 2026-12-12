//! High-performance sandboxed Zero-Copy Virtual File System (VFS) for GoldSrc.rs.

pub mod error;
pub mod resolver;

pub use error::VfsError;
pub use resolver::{MMAP_THRESHOLD_BYTES, VfsFileHandle, VfsMountLayer, VfsResolver};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_vfs_layering_and_priority_override() {
        let base_dir = tempdir().unwrap();
        let mod_dir = tempdir().unwrap();

        // Base game file: valve/title.txt -> "Half-Life"
        let base_file = base_dir.path().join("title.txt");
        fs::write(&base_file, b"Half-Life").unwrap();

        // Mod override: cstrike/title.txt -> "Counter-Strike"
        let mod_file = mod_dir.path().join("title.txt");
        fs::write(&mod_file, b"Counter-Strike").unwrap();

        // Base unique file: valve/halflife.wad -> "WAD3"
        let base_wad = base_dir.path().join("halflife.wad");
        fs::write(&base_wad, b"WAD3_BASE").unwrap();

        let mut vfs = VfsResolver::new();
        // Mount valve with priority 100
        vfs.mount("valve.hl", base_dir.path(), 100).unwrap();
        // Mount cstrike with priority 200 (overrides valve)
        vfs.mount("valve.cstrike", mod_dir.path(), 200).unwrap();

        // Check overridden asset
        let handle = vfs.open_asset("title.txt").unwrap();
        assert_eq!(handle.as_bytes(), b"Counter-Strike");

        // Check fallback to base layer
        let handle_wad = vfs.open_asset("halflife.wad").unwrap();
        assert_eq!(handle_wad.as_bytes(), b"WAD3_BASE");

        // Check non-existent file
        let err = vfs.open_asset("missing.mdl").unwrap_err();
        assert!(matches!(err, VfsError::FileNotFound(_)));
    }

    #[test]
    fn test_vfs_blocks_sandbox_escape() {
        let vfs = VfsResolver::new();

        let err = vfs.open_asset("../../../etc/shadow").unwrap_err();
        assert!(matches!(err, VfsError::PathTraversal { .. }));

        let err_abs = vfs.open_asset("/windows/system32/cmd.exe").unwrap_err();
        assert!(matches!(err_abs, VfsError::PathTraversal { .. }));

        let err_drive = vfs.open_asset("C:/windows/win.ini").unwrap_err();
        assert!(matches!(err_drive, VfsError::PathTraversal { .. }));

        let err_nul = vfs.open_asset("sprites/hud\0.spr").unwrap_err();
        assert!(matches!(err_nul, VfsError::PathTraversal { .. }));
    }

    #[test]
    fn test_vfs_downloads_isolation_and_asset_source() {
        use goldsrc_engine_api::assets::AssetSource;

        let root = tempdir().unwrap();
        fs::create_dir_all(root.path().join("valve")).unwrap();
        fs::create_dir_all(root.path().join("cstrike")).unwrap();
        fs::create_dir_all(root.path().join("cstrike_downloads")).unwrap();

        fs::write(root.path().join("valve/motd.txt"), b"valve").unwrap();
        fs::write(root.path().join("cstrike/motd.txt"), b"cstrike").unwrap();
        fs::write(root.path().join("cstrike_downloads/motd.txt"), b"dl").unwrap();

        let mut vfs_isolated = VfsResolver::new();
        vfs_isolated
            .mount_goldsrc_hierarchy(root.path(), "cstrike", false)
            .unwrap();
        assert_eq!(
            vfs_isolated.open_asset("motd.txt").unwrap().as_bytes(),
            b"cstrike"
        );

        vfs_isolated.preload("motd.txt").unwrap();
        assert_eq!(
            vfs_isolated.load_bytes("motd.txt"),
            Some(b"cstrike".as_slice())
        );
        assert_eq!(vfs_isolated.load_bytes("../motd.txt"), None);
    }

    #[test]
    fn test_vfs_mmap_large_asset() {
        let temp = tempdir().unwrap();
        let large_file_path = temp.path().join("de_dust2.bsp");

        // Create file larger than 64 KiB
        let payload = vec![0x42u8; (MMAP_THRESHOLD_BYTES + 1024) as usize];
        fs::write(&large_file_path, &payload).unwrap();

        let mut vfs = VfsResolver::new();
        vfs.mount("valve.cstrike", temp.path(), 100).unwrap();

        let handle = vfs.open_asset("de_dust2.bsp").unwrap();
        assert_eq!(handle.len(), payload.len());
        assert_eq!(handle[0], 0x42);
        assert_eq!(handle.blake3_hash(), blake3::hash(&payload));
    }

    #[test]
    fn test_vfs_mount_cas_pool() {
        let Some(pool_env) = std::env::var_os("GOLDSRC_TEST_CAS_POOL") else {
            return;
        };
        let pool_path = std::path::Path::new(&pool_env);
        if !pool_path.exists() {
            return;
        }

        let mut vfs = VfsResolver::new();
        vfs.mount_cas_pool(pool_path).unwrap();

        // Check opening a known CAS asset
        let first_entry_hash = vfs.cas_pools()[0].entries.keys().next().copied().unwrap();
        let asset = vfs.open_cas_asset(first_entry_hash).unwrap();
        assert!(!asset.is_empty());
    }
}
