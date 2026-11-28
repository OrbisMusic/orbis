#[cfg(not(target_os = "macos"))]
use anyhow::{Result, bail};
#[cfg(not(target_os = "macos"))]
use std::path::Path;

#[cfg(target_os = "macos")]
mod mac {
    use anyhow::{Result, bail};
    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    type OSStatus = i32;
    type ExtAudioFileRef = *mut c_void;
    type CFURLRef = *const c_void;

    const K_EXT_AUDIO_FILE_PROP_FILE_DATA_FORMAT: u32 = u32::from_be_bytes(*b"ffmt");
    const K_EXT_AUDIO_FILE_PROP_CLIENT_DATA_FORMAT: u32 = u32::from_be_bytes(*b"cfmt");
    const K_AUDIO_FORMAT_LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");
    const K_AUDIO_FORMAT_FLAG_IS_FLOAT: u32 = 1 << 0;
    const K_AUDIO_FORMAT_FLAG_IS_PACKED: u32 = 1 << 3;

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
        fn CFURLCreateFromFileSystemRepresentation(
            allocator: *const c_void,
            buffer: *const u8,
            buf_len: isize,
            is_directory: u8,
        ) -> CFURLRef;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "AudioToolbox", kind = "framework")]
    unsafe extern "C" {
        fn ExtAudioFileOpenURL(in_url: CFURLRef, out_file: *mut ExtAudioFileRef) -> OSStatus;
        fn ExtAudioFileGetProperty(
            in_file: ExtAudioFileRef,
            prop_id: u32,
            io_size: *mut u32,
            out_data: *mut c_void,
        ) -> OSStatus;
        fn ExtAudioFileSetProperty(
            in_file: ExtAudioFileRef,
            prop_id: u32,
            in_size: u32,
            in_data: *const c_void,
        ) -> OSStatus;
        fn ExtAudioFileRead(
            in_file: ExtAudioFileRef,
            io_number_frames: *mut u32,
            io_data: *mut AudioBufferList,
        ) -> OSStatus;
        fn ExtAudioFileSeek(in_file: ExtAudioFileRef, in_frame_offset: i64) -> OSStatus;
        fn ExtAudioFileDispose(in_file: ExtAudioFileRef) -> OSStatus;
    }

    pub struct ExtAudioDecoder {
        file_ref: ExtAudioFileRef,
        pub src_rate: u32,
        out_rate: u32,
    }

    // ExtAudioFileRef is owned exclusively by one audio worker thread.
    unsafe impl Send for ExtAudioDecoder {}

    impl ExtAudioDecoder {
        pub fn open(path: &Path, out_rate: u32) -> Result<Self> {
            let bytes = path.as_os_str().as_bytes();
            if bytes.is_empty() {
                bail!("empty path");
            }
            let out_rate = out_rate.clamp(8_000, 768_000);
            unsafe {
                let url = CFURLCreateFromFileSystemRepresentation(
                    std::ptr::null(),
                    bytes.as_ptr(),
                    bytes.len() as isize,
                    0,
                );
                if url.is_null() {
                    bail!("CFURL creation failed");
                }
                let mut file_ref: ExtAudioFileRef = std::ptr::null_mut();
                let st = ExtAudioFileOpenURL(url, &mut file_ref);
                CFRelease(url);
                if st != 0 || file_ref.is_null() {
                    bail!("ExtAudioFileOpenURL failed: OSStatus {st}");
                }

                let mut src_asbd = AudioStreamBasicDescription::default();
                let mut sz = std::mem::size_of::<AudioStreamBasicDescription>() as u32;
                let s1 = ExtAudioFileGetProperty(
                    file_ref,
                    K_EXT_AUDIO_FILE_PROP_FILE_DATA_FORMAT,
                    &mut sz,
                    (&mut src_asbd as *mut AudioStreamBasicDescription).cast(),
                );
                let src_rate = if s1 == 0
                    && src_asbd.sample_rate.is_finite()
                    && (8_000.0..=768_000.0).contains(&src_asbd.sample_rate)
                {
                    src_asbd.sample_rate.round() as u32
                } else {
                    out_rate
                };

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
                let s2 = ExtAudioFileSetProperty(
                    file_ref,
                    K_EXT_AUDIO_FILE_PROP_CLIENT_DATA_FORMAT,
                    std::mem::size_of::<AudioStreamBasicDescription>() as u32,
                    (&client_asbd as *const AudioStreamBasicDescription).cast(),
                );
                if s2 != 0 {
                    ExtAudioFileDispose(file_ref);
                    bail!("ExtAudioFileSetProperty client format failed: OSStatus {s2}");
                }
                Ok(Self {
                    file_ref,
                    src_rate,
                    out_rate,
                })
            }
        }

        pub fn seek(&mut self, seconds: f64) -> bool {
            let safe = if seconds.is_finite() {
                seconds.clamp(0.0, 86_400.0 * 7.0)
            } else {
                0.0
            };
            let frame = (safe * f64::from(self.src_rate)).round() as i64;
            unsafe { ExtAudioFileSeek(self.file_ref, frame) == 0 }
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
            let mut list = AudioBufferList {
                num_buffers: 1,
                buffers: [AudioBuffer {
                    num_channels: 2,
                    data_byte_size: byte_size,
                    data: out.as_mut_ptr().cast(),
                }],
            };
            let st = unsafe { ExtAudioFileRead(self.file_ref, &mut frames, &mut list) };
            if st != 0 {
                return 0;
            }
            let _ = self.out_rate;
            frames.min(max_frames) as usize
        }
    }

    impl Drop for ExtAudioDecoder {
        fn drop(&mut self) {
            if !self.file_ref.is_null() {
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

#[cfg(not(target_os = "macos"))]
pub struct ExtAudioDecoder {
    pub src_rate: u32,
}

#[cfg(not(target_os = "macos"))]
impl ExtAudioDecoder {
    pub fn open(_path: &Path, _out_rate: u32) -> Result<Self> {
        bail!("AudioToolbox is only available on macOS")
    }
    pub fn seek(&mut self, _seconds: f64) -> bool {
        false
    }
    pub fn fill_stereo(&mut self, _out: &mut [f32]) -> usize {
        0
    }
}
