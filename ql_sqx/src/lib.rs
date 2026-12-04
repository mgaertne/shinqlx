//! The format of the match recordings of shinqlx (`.dm_sqx`), the demo files (`.dm_91`) made from them
//! and the [scenes](scene) to look at, without Python or engine types.

extern crate alloc;

mod actions;
mod archive;
mod bits;
mod capture;
mod clock;
#[cfg(test)]
mod compatibility_tests;
mod delta;
mod demo_files;
mod error;
mod events;
mod export;
mod fields;
mod file;
pub mod findings;
mod frame_coding;
mod huffman;
mod message;
mod player_coding;
mod players;
mod prediction;
mod recorder;
pub mod scene;
pub mod sidecar;
mod state;
mod summary;
mod view;
mod writer;

pub use actions::{Damage, Input, Shot};
pub use archive::{ArchiveError, ArchiveReader, ArchiveWriter, FORMAT_VERSION, Record};
pub use capture::{CapturedEntity, Frame, Visibility};
pub use demo_files::{
    DemoFile, DemoFileError, DemoFiles, demo_file_name, file_name_part, write_demo_files,
    write_demo_files_between,
};
pub use error::DemoError;
pub use events::{GameEvent, Happening, Team, Timeline, Warmup};
pub use export::{Demo, ExportError, PrivateMessages, export_dm91, export_dm91_between, is_tell};
pub use fields::{ENTITY_FIELD_COUNT, PLAYER_FIELD_COUNT};
pub use players::{Stay, player_info, without_colors};
pub use recorder::{PovRecorder, RecordingError, RecordingStats};
pub use state::{ARRAY_LENGTH, EntityState, PlayerState, float_bits};
pub use summary::{StaySummary, Summary, summarize};
pub use view::{EntityKind, MeansOfDeath, Trajectory, TrajectoryKind, Weapon};
pub use writer::{ArchiveStats, DemoWriter, Event};
