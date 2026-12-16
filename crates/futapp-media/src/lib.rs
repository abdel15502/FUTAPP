//! FUTAPP media services: image info/EXIF, audio playback (rodio), playlists, history.

pub mod image_info;
pub mod library;
pub mod player;

pub use image_info::{image_info, ImageInfo};
pub use library::{MediaLibrary, Playlist, TrackInfo};
pub use player::{AudioPlayer, NowPlaying, PlayerState};
