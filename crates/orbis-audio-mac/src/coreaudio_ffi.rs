// CoreAudio HAL and CoreFoundation declarations.
#![allow(unsafe_code)]

#[cfg(target_os = "macos")]
use std::ffi::c_void;

#[cfg(target_os = "macos")]
pub type OSStatus = i32;
#[cfg(target_os = "macos")]
pub type AudioObjectID = u32;
#[cfg(target_os = "macos")]
pub type AudioObjectPropertySelector = u32;
#[cfg(target_os = "macos")]
pub type AudioObjectPropertyScope = u32;
#[cfg(target_os = "macos")]
pub type AudioObjectPropertyElement = u32;

#[cfg(target_os = "macos")]
pub const K_AUDIO_OBJECT_SYSTEM_OBJECT: AudioObjectID = 1;
#[cfg(target_os = "macos")]
pub const K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL: AudioObjectPropertyScope = u32::from_be_bytes(*b"glob");
#[cfg(target_os = "macos")]
pub const K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT: AudioObjectPropertyScope = u32::from_be_bytes(*b"outp");
#[cfg(target_os = "macos")]
pub const K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN: AudioObjectPropertyElement = 0;

#[cfg(target_os = "macos")]
pub const K_AUDIO_HARDWARE_PROP_DEVICES: AudioObjectPropertySelector = u32::from_be_bytes(*b"dev#");
#[cfg(target_os = "macos")]
pub const K_AUDIO_HARDWARE_PROP_DEFAULT_OUTPUT: AudioObjectPropertySelector = u32::from_be_bytes(*b"dOut");
#[cfg(target_os = "macos")]
pub const K_AUDIO_OBJECT_PROP_NAME: AudioObjectPropertySelector = u32::from_be_bytes(*b"lnam");
#[cfg(target_os = "macos")]
pub const K_AUDIO_DEVICE_PROP_DEVICE_UID: AudioObjectPropertySelector = u32::from_be_bytes(*b"uid ");
#[cfg(target_os = "macos")]
pub const K_AUDIO_DEVICE_PROP_STREAMS: AudioObjectPropertySelector = u32::from_be_bytes(*b"stm#");
#[cfg(target_os = "macos")]
pub const K_AUDIO_DEVICE_PROP_NOMINAL_RATE: AudioObjectPropertySelector = u32::from_be_bytes(*b"nsrt");
#[cfg(target_os = "macos")]
pub const K_AUDIO_DEVICE_PROP_AVAIL_RATES: AudioObjectPropertySelector = u32::from_be_bytes(*b"nsr#");
#[cfg(target_os = "macos")]
pub const K_AUDIO_DEVICE_PROP_HOG_MODE: AudioObjectPropertySelector = u32::from_be_bytes(*b"oink");
#[cfg(target_os = "macos")]
pub const K_AUDIO_DEVICE_PROP_TRANSPORT_TYPE: AudioObjectPropertySelector = u32::from_be_bytes(*b"tran");
#[cfg(target_os = "macos")]
pub const K_AUDIO_DEVICE_PROP_DATA_SOURCE: AudioObjectPropertySelector = u32::from_be_bytes(*b"ssrc");
#[cfg(target_os = "macos")]
pub const K_AUDIO_STREAM_PROP_AVAIL_PHYS_FORMATS: AudioObjectPropertySelector = u32::from_be_bytes(*b"pfta");
#[cfg(target_os = "macos")]
pub const K_AUDIO_STREAM_PROP_PHYS_FORMAT: AudioObjectPropertySelector = u32::from_be_bytes(*b"pft ");
#[cfg(target_os = "macos")]
pub const K_AUDIO_STREAM_PROP_VIRTUAL_FORMAT: AudioObjectPropertySelector = u32::from_be_bytes(*b"sfmt");

#[cfg(target_os = "macos")]
pub const K_AUDIO_FORMAT_LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");
#[cfg(target_os = "macos")]
pub const K_AUDIO_FORMAT_FLAG_IS_FLOAT: u32 = 1 << 0;
#[cfg(target_os = "macos")]
pub const K_AUDIO_FORMAT_FLAG_IS_BIG_ENDIAN: u32 = 1 << 1;
#[cfg(target_os = "macos")]
pub const K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER: u32 = 1 << 2;
#[cfg(target_os = "macos")]
pub const K_AUDIO_FORMAT_FLAG_IS_NON_INTERLEAVED: u32 = 1 << 5;
#[cfg(target_os = "macos")]
pub const K_AUDIO_FORMAT_FLAG_IS_NON_MIXABLE: u32 = 1 << 6;
#[cfg(target_os = "macos")]
pub const K_AUDIO_HARDWARE_BAD_OBJECT_ERROR: OSStatus = i32::from_be_bytes(*b"!obj");
#[cfg(target_os = "macos")]
pub const K_AUDIO_HARDWARE_BAD_DEVICE_ERROR: OSStatus = i32::from_be_bytes(*b"!dev");

#[cfg(target_os = "macos")]
pub type AudioDeviceIOProcID = *mut c_void;

#[cfg(target_os = "macos")]
#[repr(C)]
pub struct AudioBuffer {
    pub num_channels: u32,
    pub data_byte_size: u32,
    pub data: *mut c_void,
}

#[cfg(target_os = "macos")]
#[repr(C)]
pub struct AudioBufferList {
    pub num_buffers: u32,
    pub buffers: [AudioBuffer; 1],
}

#[cfg(target_os = "macos")]
pub type AudioObjectPropertyListenerProc = unsafe extern "C" fn(
    in_object_id: AudioObjectID,
    in_number_addresses: u32,
    in_addresses: *const AudioObjectPropertyAddress,
    in_client_data: *mut c_void,
) -> OSStatus;

#[cfg(target_os = "macos")]
pub type AudioDeviceIOProc = unsafe extern "C" fn(
    in_device: AudioObjectID,
    in_now: *const c_void,
    in_input_data: *const AudioBufferList,
    in_input_time: *const c_void,
    out_output_data: *mut AudioBufferList,
    in_output_time: *const c_void,
    in_client_data: *mut c_void,
) -> OSStatus;

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioObjectPropertyAddress {
    pub selector: AudioObjectPropertySelector,
    pub scope: AudioObjectPropertyScope,
    pub element: AudioObjectPropertyElement,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct AudioValueRange {
    pub min: f64,
    pub max: f64,
}

#[cfg(target_os = "macos")]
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

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct AudioStreamRangedDescription {
    pub format: AudioStreamBasicDescription,
    pub rate_range: AudioValueRange,
}

#[cfg(target_os = "macos")]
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
    pub fn AudioDeviceCreateIOProcID(
        in_device: AudioObjectID,
        in_proc: AudioDeviceIOProc,
        in_client_data: *mut c_void,
        out_io_proc_id: *mut AudioDeviceIOProcID,
    ) -> OSStatus;
    pub fn AudioDeviceStart(in_device: AudioObjectID, in_proc_id: AudioDeviceIOProcID) -> OSStatus;
    pub fn AudioDeviceStop(in_device: AudioObjectID, in_proc_id: AudioDeviceIOProcID) -> OSStatus;
    pub fn AudioDeviceDestroyIOProcID(in_device: AudioObjectID, in_proc_id: AudioDeviceIOProcID) -> OSStatus;
    pub fn AudioObjectAddPropertyListener(
        in_object: AudioObjectID,
        in_addr: *const AudioObjectPropertyAddress,
        in_listener: AudioObjectPropertyListenerProc,
        in_client_data: *mut c_void,
    ) -> OSStatus;
    pub fn AudioObjectRemovePropertyListener(
        in_object: AudioObjectID,
        in_addr: *const AudioObjectPropertyAddress,
        in_listener: AudioObjectPropertyListenerProc,
        in_client_data: *mut c_void,
    ) -> OSStatus;
}

#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFStringGetCString(s: *const c_void, buf: *mut u8, buf_size: isize, encoding: u32) -> u8;
    pub fn CFRelease(cf: *const c_void);
}

#[cfg(target_os = "macos")]
pub fn addr(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { selector, scope, element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN }
}
