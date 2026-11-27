use orbis_types::AudioTargetInfo;

#[cfg(target_os = "macos")]
pub(crate) mod ffi {
    use std::ffi::c_void;

    pub type OSStatus = i32;
    pub type AudioObjectID = u32;
    pub type AudioObjectPropertySelector = u32;
    pub type AudioObjectPropertyScope = u32;
    pub type AudioObjectPropertyElement = u32;

    pub const K_AUDIO_OBJECT_SYSTEM_OBJECT: AudioObjectID = 1;
    pub const K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL: AudioObjectPropertyScope = u32::from_be_bytes(*b"glob");
    pub const K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT: AudioObjectPropertyScope = u32::from_be_bytes(*b"outp");
    pub const K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN: AudioObjectPropertyElement = 0;

    pub const K_AUDIO_HARDWARE_PROP_DEVICES: AudioObjectPropertySelector = u32::from_be_bytes(*b"dev#");
    pub const K_AUDIO_HARDWARE_PROP_DEFAULT_OUTPUT: AudioObjectPropertySelector = u32::from_be_bytes(*b"dOut");
    pub const K_AUDIO_OBJECT_PROP_NAME: AudioObjectPropertySelector = u32::from_be_bytes(*b"lnam");
    pub const K_AUDIO_DEVICE_PROP_STREAMS: AudioObjectPropertySelector = u32::from_be_bytes(*b"stm#");
    pub const K_AUDIO_DEVICE_PROP_NOMINAL_RATE: AudioObjectPropertySelector = u32::from_be_bytes(*b"nsrt");
    pub const K_AUDIO_DEVICE_PROP_AVAIL_RATES: AudioObjectPropertySelector = u32::from_be_bytes(*b"nsr#");
    pub const K_AUDIO_DEVICE_PROP_HOG_MODE: AudioObjectPropertySelector = u32::from_be_bytes(*b"oink");
    pub const K_AUDIO_STREAM_PROP_AVAIL_PHYS_FORMATS: AudioObjectPropertySelector = u32::from_be_bytes(*b"pfta");

    pub const K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER: u32 = 1 << 2;
    pub const K_AUDIO_FORMAT_FLAG_IS_NON_MIXABLE: u32 = 1 << 6;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct AudioObjectPropertyAddress {
        pub selector: AudioObjectPropertySelector,
        pub scope: AudioObjectPropertyScope,
        pub element: AudioObjectPropertyElement,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct AudioValueRange {
        pub min: f64,
        pub max: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct AudioStreamBasicDescription {
        pub sample_rate: f64,
        pub format_id: u32,
        pub format_flags: u32,
        pub bytes_per_packet: u32,
        pub frames_per_packet: u32,
        pub bytes_per_frame: u32,
        pub channels_per_frame: u32,
        pub bits_per_channel: u32,
        pub reserved: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct AudioStreamRangedDescription {
        pub format: AudioStreamBasicDescription,
        pub rate_range: AudioValueRange,
    }

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        pub fn AudioObjectGetPropertyDataSize(
            in_object: AudioObjectID,
            in_addr: *const AudioObjectPropertyAddress,
            in_qual_size: u32,
            in_qual: *const c_void,
            out_size: *mut u32,
        ) -> OSStatus;
        pub fn AudioObjectGetPropertyData(
            in_object: AudioObjectID,
            in_addr: *const AudioObjectPropertyAddress,
            in_qual_size: u32,
            in_qual: *const c_void,
            io_size: *mut u32,
            out_data: *mut c_void,
        ) -> OSStatus;
        pub fn AudioObjectSetPropertyData(
            in_object: AudioObjectID,
            in_addr: *const AudioObjectPropertyAddress,
            in_qual_size: u32,
            in_qual: *const c_void,
            in_size: u32,
            in_data: *const c_void,
        ) -> OSStatus;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        pub fn CFStringGetCString(
            s: *const c_void,
            buf: *mut u8,
            buf_size: isize,
            encoding: u32,
        ) -> u8;
        pub fn CFRelease(cf: *const c_void);
    }

    pub fn addr(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress { selector, scope, element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN }
    }

    pub fn read_device_name(dev_id: AudioObjectID) -> Option<String> {
        let a = addr(K_AUDIO_OBJECT_PROP_NAME, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let mut cf_str: *const c_void = std::ptr::null();
        let mut sz = std::mem::size_of::<*const c_void>() as u32;
        let st = unsafe {
            AudioObjectGetPropertyData(dev_id, &a, 0, std::ptr::null(), &mut sz, (&mut cf_str as *mut *const c_void).cast())
        };
        if st != 0 || cf_str.is_null() {
            return None;
        }
        let mut buf = [0_u8; 256];
        let ok = unsafe { CFStringGetCString(cf_str, buf.as_mut_ptr(), buf.len() as isize, 0x0800_0100) };
        unsafe { CFRelease(cf_str) };
        if ok == 0 {
            return None;
        }
        let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..nul]).into_owned())
    }

    pub fn read_nominal_rate(dev_id: AudioObjectID) -> u32 {
        let a = addr(K_AUDIO_DEVICE_PROP_NOMINAL_RATE, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let mut rate = 48_000.0_f64;
        let mut sz = std::mem::size_of::<f64>() as u32;
        let _ = unsafe { AudioObjectGetPropertyData(dev_id, &a, 0, std::ptr::null(), &mut sz, (&mut rate as *mut f64).cast()) };
        rate.round().max(8_000.0) as u32
    }

    pub fn output_streams(dev_id: AudioObjectID) -> Vec<AudioObjectID> {
        let a = addr(K_AUDIO_DEVICE_PROP_STREAMS, K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT);
        let mut sz = 0_u32;
        if unsafe { AudioObjectGetPropertyDataSize(dev_id, &a, 0, std::ptr::null(), &mut sz) } != 0 || sz == 0 {
            return Vec::new();
        }
        let count = sz as usize / std::mem::size_of::<AudioObjectID>();
        let mut ids = vec![0_u32; count];
        if unsafe { AudioObjectGetPropertyData(dev_id, &a, 0, std::ptr::null(), &mut sz, ids.as_mut_ptr().cast()) } != 0 {
            return Vec::new();
        }
        ids
    }

    pub fn probe_integer_stream(streams: &[AudioObjectID]) -> bool {
        let a = addr(K_AUDIO_STREAM_PROP_AVAIL_PHYS_FORMATS, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        for &sid in streams {
            let mut sz = 0_u32;
            if unsafe { AudioObjectGetPropertyDataSize(sid, &a, 0, std::ptr::null(), &mut sz) } != 0 || sz == 0 {
                continue;
            }
            let n = sz as usize / std::mem::size_of::<AudioStreamRangedDescription>();
            let mut descs = vec![AudioStreamRangedDescription::default(); n];
            if unsafe { AudioObjectGetPropertyData(sid, &a, 0, std::ptr::null(), &mut sz, descs.as_mut_ptr().cast()) } == 0 {
                if descs.iter().any(|d| {
                    let fl = d.format.format_flags;
                    (fl & K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER) != 0 && (fl & K_AUDIO_FORMAT_FLAG_IS_NON_MIXABLE) != 0
                }) {
                    return true;
                }
            }
        }
        false
    }

    pub fn read_supported_rates(dev_id: AudioObjectID) -> Vec<u32> {
        let a = addr(K_AUDIO_DEVICE_PROP_AVAIL_RATES, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let mut sz = 0_u32;
        if unsafe { AudioObjectGetPropertyDataSize(dev_id, &a, 0, std::ptr::null(), &mut sz) } != 0 || sz == 0 {
            return vec![44_100, 48_000];
        }
        let n = sz as usize / std::mem::size_of::<AudioValueRange>();
        let mut ranges = vec![AudioValueRange::default(); n];
        if unsafe { AudioObjectGetPropertyData(dev_id, &a, 0, std::ptr::null(), &mut sz, ranges.as_mut_ptr().cast()) } != 0 {
            return vec![44_100, 48_000];
        }
        let std_rates = [44_100_u32, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000];
        let mut out: Vec<u32> = std_rates
            .into_iter()
            .filter(|&r| ranges.iter().any(|rg| f64::from(r) >= rg.min - 1.0 && f64::from(r) <= rg.max + 1.0))
            .collect();
        if out.is_empty() {
            out.push(read_nominal_rate(dev_id));
        }
        out
    }

    pub fn default_output_device_id() -> Option<AudioObjectID> {
        let a = addr(K_AUDIO_HARDWARE_PROP_DEFAULT_OUTPUT, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let mut id: AudioObjectID = 0;
        let mut sz = std::mem::size_of::<AudioObjectID>() as u32;
        let st = unsafe { AudioObjectGetPropertyData(K_AUDIO_OBJECT_SYSTEM_OBJECT, &a, 0, std::ptr::null(), &mut sz, (&mut id as *mut u32).cast()) };
        if st == 0 && id != 0 { Some(id) } else { None }
    }
}

/// Enumerates real macOS CoreAudio output devices with integer-mode & DoP capability detection.
#[cfg(target_os = "macos")]
pub fn list_output_devices() -> Vec<AudioTargetInfo> {
    use ffi::*;
    let a = addr(K_AUDIO_HARDWARE_PROP_DEVICES, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
    let mut sz = 0_u32;
    if unsafe { AudioObjectGetPropertyDataSize(K_AUDIO_OBJECT_SYSTEM_OBJECT, &a, 0, std::ptr::null(), &mut sz) } != 0 || sz == 0 {
        return vec![AudioTargetInfo::default()];
    }
    let count = sz as usize / std::mem::size_of::<AudioObjectID>();
    let mut dev_ids = vec![0_u32; count];
    if unsafe { AudioObjectGetPropertyData(K_AUDIO_OBJECT_SYSTEM_OBJECT, &a, 0, std::ptr::null(), &mut sz, dev_ids.as_mut_ptr().cast()) } != 0 {
        return vec![AudioTargetInfo::default()];
    }
    let mut targets = Vec::new();
    for id in dev_ids {
        let streams = output_streams(id);
        if streams.is_empty() {
            continue;
        }
        let name = read_device_name(id).unwrap_or_else(|| format!("CoreAudio Device #{id}"));
        let nominal_rate = read_nominal_rate(id);
        let supported_rates = read_supported_rates(id);
        let integer_mode = probe_integer_stream(&streams);
        let dop_capable = supported_rates.contains(&176_400) || supported_rates.contains(&352_800);
        targets.push(AudioTargetInfo {
            id: id.to_string(),
            name,
            nominal_rate,
            supported_rates,
            exclusive_hog: false,
            integer_mode,
            dop_capable,
            resync_delay_ms: 50,
        });
    }
    if targets.is_empty() {
        targets.push(AudioTargetInfo::default());
    }
    targets
}

#[cfg(not(target_os = "macos"))]
pub fn list_output_devices() -> Vec<AudioTargetInfo> {
    vec![AudioTargetInfo::default()]
}

#[cfg(target_os = "macos")]
pub fn default_output_target() -> AudioTargetInfo {
    let devices = list_output_devices();
    if let Some(def_id) = ffi::default_output_device_id() {
        let id_str = def_id.to_string();
        if let Some(found) = devices.iter().find(|d| d.id == id_str) {
            return found.clone();
        }
    }
    devices.into_iter().next().unwrap_or_default()
}

#[cfg(not(target_os = "macos"))]
pub fn default_output_target() -> AudioTargetInfo {
    AudioTargetInfo::default()
}
