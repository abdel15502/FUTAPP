//! FUTAPP file engine: drives, directory listing, file operations, hashing, search.

pub mod drives;
pub mod hash;
pub mod listdir;
pub mod ops;
pub mod props;
pub mod search;
pub mod thumbs;

pub use drives::{list_drive_details, list_drives, refresh_drives_db, DriveDetails};
pub use hash::{quick_hash_candidates, sha256_file};
pub use listdir::{list_dir, DirListing};
pub use ops::{
    copy_path, delete_paths, move_path, new_file, new_folder, rename_path, CancelFlag, ProgressFn,
};
pub use props::{file_properties, Properties};
pub use search::{search_files, SearchQuery};
