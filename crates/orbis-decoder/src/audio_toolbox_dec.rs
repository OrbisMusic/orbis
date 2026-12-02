// Calls AudioToolbox and CoreFoundation through FFI.
#![allow(unsafe_code)]

#[cfg(not(target_os = "macos"))]
use crate::{Error, Result};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct AudioToolboxInfo {
    pub sample_rate: u32,
    pub channels: u32,
    pub bits_per_channel: u32,
    pub frame_count: i64,
}

#[cfg(target_os = "macos")]
mod mac {
    use super::AudioToolboxInfo;
    use crate::{Error, Result};
    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    type OSStatus = i32;
    type ExtAudioFileRef = *mut c_void;
    type CFURLRef = *const c_void;

    const K_EXT_AUDIO_FILE_PROP_FILE_DATA_FORMAT: u32 = u32::from_be_bytes(*b"ffmt");
    const K_EXT_AUDIO_FILE_PROP_FILE_LENGTH_FRAMES: u32 = u32::from_be_bytes(*b"#frm");
    const K_EXT_AUDIO_FILE_PROP_CLIENT_DATA_FORMAT: u32 = u32::from_be_bytes(*b"cfmt");
    const K_AUDIO_FORMAT_LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");
    const K_AUDIO_FORMAT_FLAG_IS_FLOAT: u32 = 1 << 0;
    const K_AUDIO_FORMAT_FLAG_IS_PACKED: u32 = 1 << 3;
    const K_AUDIO_FILE_END_OF_FILE_ERROR: OSStatus = -39; // a read past the end, not a failure

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct AudioStreamBasicDescription {
        sample_rate: f64,
        format_id: u32,
        format_flags: u32,
        bytes_per_packet: u32,
        frames_per_packet: u32,
        bytes_per_frame: u32,
        channels_per_frame: u32,
        bits_per_channel: u32,
        reserved: u32,
    }

    #[repr(C)]
    struct AudioBuffer {
        num_channels: u32,
        data_byte_size: u32,
        data: *mut c_void,
    }

    #[repr(C)]
    struct AudioBufferList {
        num_buffers: u32,
        buffers: [AudioBuffer; 1],
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(allocator: *const c_void, buffer: *const u8, buf_len: isize, is_directory: u8) -> CFURLRef;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "AudioToolbox", kind = "framework")]
    unsafe extern "C" {
        fn ExtAudioFileOpenURL(in_url: CFURLRef, out_file: *mut ExtAudioFileRef) -> OSStatus;
        fn ExtAudioFileGetProperty(in_file: ExtAudioFileRef, prop_id: u32, io_size: *mut u32, out_data: *mut c_void) -> OSStatus;
        fn ExtAudioFileSetProperty(in_file: ExtAudioFileRef, prop_id: u32, in_size: u32, in_data: *const c_void) -> OSStatus;
        fn ExtAudioFileRead(in_file: ExtAudioFileRef, io_number_frames: *mut u32, io_data: *mut AudioBufferList) -> OSStatus;
        fn ExtAudioFileSeek(in_file: ExtAudioFileRef, in_frame_offset: i64) -> OSStatus;
        fn ExtAudioFileDispose(in_file: ExtAudioFileRef) -> OSStatus;
    }

    pub struct ExtAudioDecoder {
        file_ref: ExtAudioFileRef,
        pub src_rate: u32,
        pub(crate) read_error: Option<String>,
    }

    // SAFETY: the ExtAudioFileRef is owned by this value alone (disposed once in Drop) and is not tied to
    // the thread that opened it; one audio worker thread uses it at a time.
    unsafe impl Send for ExtAudioDecoder {}

    impl ExtAudioDecoder {
        /// Opens the file and reads its native format; `src_rate` is 0 when the file reports no sane rate.
        fn open_native(path: &Path) -> Result<(Self, AudioStreamBasicDescription)> {
            let bytes = path.as_os_str().as_bytes();
            if bytes.is_empty() {
                return Err(Error::BadPath);
            }
            // SAFETY: `bytes` is valid for `bytes.len()` bytes and is copied by CFURL (null selects the default
            // allocator); `url` is non-null-checked, released exactly once after the open; `file_ref` and the
            // property out-pointers are live locals whose sizes are passed alongside them.
            unsafe {
                let url = CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 0);
                if url.is_null() {
                    return Err(Error::BadPath);
                }
                let mut file_ref: ExtAudioFileRef = std::ptr::null_mut();
                let st = ExtAudioFileOpenURL(url, &mut file_ref);
                CFRelease(url);
                if st != 0 || file_ref.is_null() {
                    return Err(Error::AudioToolbox { call: "ExtAudioFileOpenURL", status: st });
                }
                let mut dec = Self { file_ref, src_rate: 0, read_error: None };
                let mut asbd = AudioStreamBasicDescription::default();
                let mut sz = std::mem::size_of::<AudioStreamBasicDescription>() as u32;
                let s1 =
                    ExtAudioFileGetProperty(file_ref, K_EXT_AUDIO_FILE_PROP_FILE_DATA_FORMAT, &mut sz, (&mut asbd as *mut AudioStreamBasicDescription).cast());
                if s1 == 0 && asbd.sample_rate.is_finite() && (8_000.0..=768_000.0).contains(&asbd.sample_rate) {
                    dec.src_rate = asbd.sample_rate.round() as u32;
                }
                Ok((dec, asbd))
            }
        }

        /// Native format of any Apple-supported file (ALAC, AAC, FLAC, WAV, AIFF, CAF, MP3).
        pub fn probe(path: &Path) -> Option<AudioToolboxInfo> {
            let (dec, asbd) = Self::open_native(path).ok()?;
            if dec.src_rate == 0 {
                return None;
            }
            let mut frames = 0_i64;
            let mut frames_sz = std::mem::size_of::<i64>() as u32;
            // SAFETY: `dec.file_ref` is open (owned by `dec`); `frames` is a live i64 and `frames_sz` its size.
            let _ =
                unsafe { ExtAudioFileGetProperty(dec.file_ref, K_EXT_AUDIO_FILE_PROP_FILE_LENGTH_FRAMES, &mut frames_sz, (&mut frames as *mut i64).cast()) };
            Some(AudioToolboxInfo {
                sample_rate: dec.src_rate,
                channels: asbd.channels_per_frame.max(1),
                bits_per_channel: if asbd.bits_per_channel == 0 { 16 } else { asbd.bits_per_channel },
                frame_count: frames.max(0),
            })
        }

        pub fn open(path: &Path, out_rate: u32) -> Result<Self> {
            let out_rate = out_rate.clamp(8_000, 768_000);
            let (mut dec, _) = Self::open_native(path)?;
            if dec.src_rate == 0 {
                dec.src_rate = out_rate;
            }
            let client_asbd = AudioStreamBasicDescription {
                sample_rate: f64::from(out_rate),
                format_id: K_AUDIO_FORMAT_LINEAR_PCM,
                format_flags: K_AUDIO_FORMAT_FLAG_IS_FLOAT | K_AUDIO_FORMAT_FLAG_IS_PACKED,
                bytes_per_packet: 8,
                frames_per_packet: 1,
                bytes_per_frame: 8,
                channels_per_frame: 2,
                bits_per_channel: 32,
                reserved: 0,
            };
            // SAFETY: `dec.file_ref` is open; `client_asbd` is a live, correctly sized ASBD read during the call.
            let s2 = unsafe {
                ExtAudioFileSetProperty(
                    dec.file_ref,
                    K_EXT_AUDIO_FILE_PROP_CLIENT_DATA_FORMAT,
                    std::mem::size_of::<AudioStreamBasicDescription>() as u32,
                    (&client_asbd as *const AudioStreamBasicDescription).cast(),
                )
            };
            if s2 != 0 {
                return Err(Error::AudioToolbox { call: "ExtAudioFileSetProperty client format", status: s2 });
            }
            Ok(dec)
        }

        pub fn seek(&mut self, seconds: f64) -> bool {
            let safe = if seconds.is_finite() { seconds.clamp(0.0, 86_400.0 * 7.0) } else { 0.0 };
            let frame = (safe * f64::from(self.src_rate)).round() as i64;
            // SAFETY: `self.file_ref` stays open for the life of `self`.
            let ok = unsafe { ExtAudioFileSeek(self.file_ref, frame) == 0 };
            // A successful seek reads afresh: the old read error no longer holds.
            self.read_error = self.read_error.take().filter(|_| !ok);
            ok
        }

        pub fn fill_stereo(&mut self, out: &mut [f32]) -> usize {
            let max_frames = (out.len() / 2).min((u32::MAX / 8) as usize) as u32;
            let Some(byte_size) = max_frames.checked_mul(8) else {
                return 0;
            };
            if max_frames == 0 {
                return 0;
            }
            let mut frames = max_frames;
            let mut list =
                AudioBufferList { num_buffers: 1, buffers: [AudioBuffer { num_channels: 2, data_byte_size: byte_size, data: out.as_mut_ptr().cast() }] };
            // SAFETY: `self.file_ref` is open; `list` describes `out`, which is writable for `byte_size` bytes
            // (`max_frames` stereo f32 frames), and `frames` never asks for more than that.
            let st = unsafe { ExtAudioFileRead(self.file_ref, &mut frames, &mut list) };
            if st != 0 {
                if st != K_AUDIO_FILE_END_OF_FILE_ERROR {
                    self.read_error.get_or_insert_with(|| format!("AudioToolbox error {}", crate::error::status_text(st)));
                }
                return 0;
            }
            frames.min(max_frames) as usize
        }
    }

    impl Drop for ExtAudioDecoder {
        fn drop(&mut self) {
            if !self.file_ref.is_null() {
                // SAFETY: the handle is non-null, open, and nulled right after so it is disposed exactly once.
                unsafe {
                    ExtAudioFileDispose(self.file_ref);
                }
                self.file_ref = std::ptr::null_mut();
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub use mac::ExtAudioDecoder;

#[cfg(target_os = "macos")]
pub fn probe_native_audio(path: &Path) -> Option<AudioToolboxInfo> {
    ExtAudioDecoder::probe(path)
}

#[cfg(not(target_os = "macos"))]
pub fn probe_native_audio(_path: &Path) -> Option<AudioToolboxInfo> {
    None
}

#[cfg(not(target_os = "macos"))]
pub struct ExtAudioDecoder {
    pub src_rate: u32,
    pub(crate) read_error: Option<String>,
}

#[cfg(not(target_os = "macos"))]
impl ExtAudioDecoder {
    pub fn open(_path: &Path, _out_rate: u32) -> Result<Self> {
        Err(Error::NoAudioToolbox)
    }
    pub fn seek(&mut self, _seconds: f64) -> bool {
        false
    }
    pub fn fill_stereo(&mut self, _out: &mut [f32]) -> usize {
        0
    }
}
