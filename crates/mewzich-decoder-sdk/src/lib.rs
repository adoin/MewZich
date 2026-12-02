//! MewZich native decoder ABI v1. No Rust layout crosses the dynamic-library boundary.
//! All pointers remain owned by their creator. Metadata strings must be immutable,
//! NUL-terminated UTF-8 valid until library unload. Functions must not unwind.
use std::{
    ffi::{c_char, c_void},
    io,
};

pub const ABI_VERSION: u32 = 1;
pub const ENTRY_POINT: &[u8] = b"mewzich_decoder_v1\0";
pub const F32_INTERLEAVED: u16 = 1;
pub const HEADER_SIZE: usize = 32;
pub const MAX_CHUNK_SAMPLES: usize = 8192;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct StreamInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: u16,
    /// Zero means unknown, otherwise the total number of frames (not samples).
    pub total_frames: u64,
}
impl StreamInfo {
    pub fn valid(&self) -> bool {
        (8000..=768_000).contains(&self.sample_rate)
            && (1..=32).contains(&self.channels)
            && self.sample_format == F32_INTERLEAVED
    }
    pub fn duration_ms(&self) -> Option<u64> {
        (self.total_frames > 0 && self.sample_rate > 0)
            .then(|| self.total_frames.saturating_mul(1000) / u64::from(self.sample_rate))
    }
    pub fn chunk_samples(&self) -> usize {
        let channels = usize::from(self.channels).max(1);
        (MAX_CHUNK_SAMPLES / channels) * channels
    }
    pub fn to_header(self) -> io::Result<[u8; HEADER_SIZE]> {
        if !self.valid() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid PCM stream info",
            ));
        }
        let mut bytes = [0; HEADER_SIZE];
        bytes[..8].copy_from_slice(b"MZPCM001");
        bytes[8..12].copy_from_slice(&self.sample_rate.to_le_bytes());
        bytes[12..14].copy_from_slice(&self.channels.to_le_bytes());
        bytes[14..16].copy_from_slice(&self.sample_format.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.total_frames.to_le_bytes());
        Ok(bytes)
    }
    pub fn from_header(bytes: [u8; HEADER_SIZE]) -> io::Result<Self> {
        if &bytes[..8] != b"MZPCM001" || bytes[24..].iter().any(|v| *v != 0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid decoder protocol",
            ));
        }
        let info = Self {
            sample_rate: u32::from_le_bytes(bytes[8..12].try_into().map_err(io::Error::other)?),
            channels: u16::from_le_bytes(bytes[12..14].try_into().map_err(io::Error::other)?),
            sample_format: u16::from_le_bytes(bytes[14..16].try_into().map_err(io::Error::other)?),
            total_frames: u64::from_le_bytes(bytes[16..24].try_into().map_err(io::Error::other)?),
        };
        if !info.valid() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported PCM parameters",
            ));
        }
        Ok(info)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AbiHeader {
    pub abi_version: u32,
    pub struct_size: u32,
}
/// Export `extern "C" fn mewzich_decoder_v1() -> *const DecoderApiV1`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DecoderApiV1 {
    pub abi_version: u32,
    pub struct_size: u32,
    pub id: *const c_char,
    pub display_name: *const c_char,
    /// Comma-separated lowercase extensions, e.g. "flac,oga". Advisory only.
    pub extensions: *const c_char,
    /// Path is absolute, UTF-8, NUL-terminated; return null on error.
    pub open:
        Option<unsafe extern "C" fn(path: *const c_char, info: *mut StreamInfo) -> *mut c_void>,
    /// Write interleaved f32 samples; return sample count, 0 EOF, negative on error.
    /// A positive count must be a multiple of channels and <= capacity_samples.
    pub read: Option<
        unsafe extern "C" fn(handle: *mut c_void, output: *mut f32, capacity_samples: usize) -> i64,
    >,
    /// Seek to milliseconds from start: 0 success, negative unsupported/failure.
    pub seek: Option<unsafe extern "C" fn(handle: *mut c_void, milliseconds: u64) -> i32>,
    pub close: Option<unsafe extern "C" fn(handle: *mut c_void)>,
}
// The ABI requires immutable metadata and function pointers; mutable state lives
// exclusively in open() handles. Implementors must honor this safety contract.
unsafe impl Sync for DecoderApiV1 {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protocol_round_trips_high_resolution_audio() {
        let info = StreamInfo {
            sample_rate: 192000,
            channels: 6,
            sample_format: F32_INTERLEAVED,
            total_frames: 384000,
        };
        let read = StreamInfo::from_header(info.to_header().unwrap()).unwrap();
        assert_eq!(read.duration_ms(), Some(2000));
        assert_eq!(read.chunk_samples() % 6, 0);
        assert_eq!(read.sample_rate, 192000);
    }
    #[test]
    fn protocol_rejects_invalid_or_future_header() {
        let info = StreamInfo {
            sample_rate: 48000,
            channels: 2,
            sample_format: F32_INTERLEAVED,
            total_frames: 0,
        };
        let mut bytes = info.to_header().unwrap();
        bytes[24] = 1;
        assert!(StreamInfo::from_header(bytes).is_err());
        assert!(
            !StreamInfo {
                channels: 0,
                ..info
            }
            .valid()
        );
        assert!(
            !StreamInfo {
                sample_rate: 0,
                ..info
            }
            .valid()
        );
        assert_eq!(info.duration_ms(), None);
    }
}
