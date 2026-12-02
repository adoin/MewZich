//! ChKSz domain logic. No GPUI, audio device, or platform credential dependencies.
pub mod api;
pub mod dsp;
pub mod identity;
pub mod lyrics;
pub mod models;
pub mod paths;
pub mod plugins;

pub use api::{ApiClient, ApiError, ApiKey, Quota};
pub use models::{Platform, Quality, ResolvedTrack, Track};
