//! Virtual asset source SPI contract.

/// Abstract asset loader interface.
pub trait AssetSource {
    /// Loads raw byte content for a designated virtual file path.
    fn load_bytes(&self, path: &str) -> Option<&[u8]>;
}
