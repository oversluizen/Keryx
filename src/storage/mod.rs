//! SQLite storage models, repository, and migrations.

#[cfg(not(target_arch = "wasm32"))]
pub mod catalog_loader;
#[cfg(not(target_arch = "wasm32"))]
pub mod production_writer;
#[cfg(not(target_arch = "wasm32"))]
pub mod repository;
#[cfg(not(target_arch = "wasm32"))]
pub mod schema_v3;
#[cfg(target_arch = "wasm32")]
mod wasm_storage_stub;

#[cfg(not(target_arch = "wasm32"))]
pub use catalog_loader::CatalogLoader;
#[cfg(not(target_arch = "wasm32"))]
pub use production_writer::{BackupRecord, ProductionDbWriter, SyncReport};
#[cfg(not(target_arch = "wasm32"))]
pub use repository::{KeryxRepository, StoredAudioZone, StoredChapter, StoredShort};
#[cfg(not(target_arch = "wasm32"))]
pub use schema_v3::migrate_to_v3;
#[cfg(target_arch = "wasm32")]
pub use wasm_storage_stub::{
    BackupRecord, CatalogLoader, KeryxRepository, ProductionDbWriter, StoredAudioZone,
    StoredChapter, StoredShort, SyncReport,
};
