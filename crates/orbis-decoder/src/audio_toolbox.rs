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
    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    type OSStatus = i32;
    type ExtAudioFileRef = *mut c_void;
    type CFURLRef = *const c_void;
    type CFAllocatorRef = *const c_void;

    const K_EXT_AUDIO_FILE_PROP_FILE_DATA_FORMAT: u32 = u32::from_be_bytes(*b"ffmt");
    const K_EXT_AUDIO_FILE_PROP_FILE_LENGTH_FRAMES: u32 = u32::from_be_bytes(*b"#frm");

    #[repr(C)]
    #[derive(Default)]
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

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(
            allocator: CFAllocatorRef,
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
        fn ExtAudioFileDispose(in_file: ExtAudioFileRef) -> OSStatus;
    }

    /// Probes any Apple-supported audio format (ALAC, AAC, FLAC, WAV, AIFF, CAF, MP3) via `ExtAudioFile`.
    pub fn probe(path: &Path) -> Option<AudioToolboxInfo> {
        let bytes = path.as_os_str().as_bytes();
        if bytes.is_empty() {
            return None;
        }
        unsafe {
            let url = CFURLCreateFromFileSystemRepresentation(
                std::ptr::null(),
                bytes.as_ptr(),
                bytes.len() as isize,
                0,
            );
            if url.is_null() {
                return None;
            }
            let mut file_ref: ExtAudioFileRef = std::ptr::null_mut();
            let status = ExtAudioFileOpenURL(url, &mut file_ref);
            CFRelease(url);
            if status != 0 || file_ref.is_null() {
                return None;
            }
            let mut asbd = AudioStreamBasicDescription::default();
            let mut asbd_sz = std::mem::size_of::<AudioStreamBasicDescription>() as u32;
            let s1 = ExtAudioFileGetProperty(
                file_ref,
                K_EXT_AUDIO_FILE_PROP_FILE_DATA_FORMAT,
                &mut asbd_sz,
                (&mut asbd as *mut AudioStreamBasicDescription).cast(),
            );
            let mut frames = 0_i64;
            let mut frames_sz = std::mem::size_of::<i64>() as u32;
            let _ = ExtAudioFileGetProperty(
                file_ref,
                K_EXT_AUDIO_FILE_PROP_FILE_LENGTH_FRAMES,
                &mut frames_sz,
                (&mut frames as *mut i64).cast(),
            );
            ExtAudioFileDispose(file_ref);
            if s1 != 0
                || !asbd.sample_rate.is_finite()
                || !(8_000.0..=768_000.0).contains(&asbd.sample_rate)
            {
                return None;
            }
            Some(AudioToolboxInfo {
                sample_rate: asbd.sample_rate.round() as u32,
                channels: asbd.channels_per_frame.max(1),
                bits_per_channel: if asbd.bits_per_channel == 0 {
                    16
                } else {
                    asbd.bits_per_channel
                },
                frame_count: frames.max(0),
            })
        }
    }
}

#[cfg(target_os = "macos")]
pub fn probe_native_audio(path: &Path) -> Option<AudioToolboxInfo> {
    mac::probe(path)
}

#[cfg(not(target_os = "macos"))]
pub fn probe_native_audio(_path: &Path) -> Option<AudioToolboxInfo> {
    None
}
