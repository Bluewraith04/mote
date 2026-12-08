//! Reads manifests, packs and unpacks package archives, keeps the package cache, and loads the packages of a build.

mod archive;
mod cache;
mod graph;
mod libraries;
mod manifest;
mod native;
mod package;
mod standard;
mod store;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod toml;

pub use archive::{pack, unpack, unpack_tar_gz, Packed, MAX_BYTES, MAX_ENTRIES};
pub use cache::{default_home, hash, Cache};
pub use graph::{build, Graph, PackageModules};
pub use libraries::{core_names, core_packages, packages_in};
pub use manifest::{is_name, Dependency, Manifest, PackageError, Requirement, Source, Version, DEFAULT_ENTRY};
pub use native::{archive_file, host_triple, library_file, linked_libraries, Library, LinkedLibraries, Location};
pub use package::{is_reserved, shown, Package, Packages, SourceFile, RESERVED};
pub use standard::{default_mote_std, standard};
pub use store::{archive_name, ArchiveName, Cached, Lock, Locked, Store, LOCK_FILE};
