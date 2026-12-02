// Reads CoreAudio device properties.
#![allow(unsafe_code)]

use orbis_types::AudioTargetInfo;

#[cfg(target_os = "macos")]
pub(crate) mod ffi {
    pub use crate::coreaudio_ffi::*;
    use std::ffi::c_void;

    pub fn read_prop_vec<T: Default + Clone>(obj: AudioObjectID, prop: &AudioObjectPropertyAddress) -> Option<Vec<T>> {
        let mut sz = 0_u32;
        // SAFETY: `prop` is a valid address and `sz` a valid out-pointer.
        if unsafe { AudioObjectGetPropertyDataSize(obj, prop, 0, std::ptr::null(), &mut sz) } != 0 || sz == 0 {
            return None;
        }
        let elem_sz = std::mem::size_of::<T>();
        let count = sz as usize / elem_sz;
        if count == 0 {
            return None;
        }
        let mut buf = vec![T::default(); count];
        let mut byte_sz = (count * elem_sz) as u32;
        // SAFETY: `buf` holds `count` plain-data `T`s, i.e. at least `byte_sz` writable bytes.
        if unsafe { AudioObjectGetPropertyData(obj, prop, 0, std::ptr::null(), &mut byte_sz, buf.as_mut_ptr().cast()) } != 0 {
            return None;
        }
        buf.truncate((byte_sz as usize / elem_sz).min(count));
        Some(buf)
    }

    pub fn read_device_name(dev_id: AudioObjectID) -> Option<String> {
        read_cf_string(dev_id, K_AUDIO_OBJECT_PROP_NAME)
    }

    /// `kAudioDevicePropertyDeviceUID`: stable across reboots and replugs, unlike the display name.
    pub fn read_device_uid(dev_id: AudioObjectID) -> Option<String> {
        read_cf_string(dev_id, K_AUDIO_DEVICE_PROP_DEVICE_UID).filter(|u| !u.trim().is_empty())
    }

    fn read_cf_string(dev_id: AudioObjectID, selector: AudioObjectPropertySelector) -> Option<String> {
        let a = addr(selector, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let mut cf_str: *const c_void = std::ptr::null();
        let mut sz = std::mem::size_of::<*const c_void>() as u32;
        // SAFETY: `cf_str` is a pointer-sized out slot and `sz` says so; both callers pass a CFString selector (name, UID) that CoreAudio returns at +1.
        let st = unsafe { AudioObjectGetPropertyData(dev_id, &a, 0, std::ptr::null(), &mut sz, (&mut cf_str as *mut *const c_void).cast()) };
        if st != 0 || cf_str.is_null() {
            return None;
        }
        let mut buf = [0_u8; 256];
        // SAFETY: `cf_str` is a live non-null CFString; `buf` and its length are passed together.
        let ok = unsafe { CFStringGetCString(cf_str, buf.as_mut_ptr(), buf.len() as isize, 0x0800_0100) };
        // SAFETY: releases the +1 reference returned by the property read, exactly once.
        unsafe { CFRelease(cf_str) };
        if ok == 0 {
            return None;
        }
        let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..nul]).into_owned())
    }

    /// `None` when CoreAudio refuses the read (unplugged / bad device), never a made-up rate.
    pub fn read_nominal_rate(dev_id: AudioObjectID) -> Option<u32> {
        let a = addr(K_AUDIO_DEVICE_PROP_NOMINAL_RATE, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let mut rate = 0.0_f64;
        let mut sz = std::mem::size_of::<f64>() as u32;
        // SAFETY: `rate` is a live f64 and `sz` its size.
        let st = unsafe { AudioObjectGetPropertyData(dev_id, &a, 0, std::ptr::null(), &mut sz, (&mut rate as *mut f64).cast()) };
        (st == 0 && rate.is_finite() && rate >= 8_000.0).then(|| rate.round() as u32)
    }

    /// `kAudioDevicePropertyTransportType` four-char code (`blue`, `airp`, `usb `…); 0 when unreadable.
    pub fn read_transport_type(dev_id: AudioObjectID) -> u32 {
        read_u32(dev_id, &addr(K_AUDIO_DEVICE_PROP_TRANSPORT_TYPE, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL))
    }

    /// Output `kAudioDevicePropertyDataSource` four-char code (`ispk` built-in speaker, `hdpn` headphones…); 0 when unreadable.
    pub fn read_output_data_source(dev_id: AudioObjectID) -> u32 {
        read_u32(dev_id, &addr(K_AUDIO_DEVICE_PROP_DATA_SOURCE, K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT))
    }

    fn read_u32(dev_id: AudioObjectID, a: &AudioObjectPropertyAddress) -> u32 {
        let mut t = 0_u32;
        let mut sz = std::mem::size_of::<u32>() as u32;
        // SAFETY: `t` is a live u32 and `sz` its size.
        let st = unsafe { AudioObjectGetPropertyData(dev_id, a, 0, std::ptr::null(), &mut sz, (&mut t as *mut u32).cast()) };
        if st == 0 { t } else { 0 }
    }

    pub fn output_streams(dev_id: AudioObjectID) -> Vec<AudioObjectID> {
        let a = addr(K_AUDIO_DEVICE_PROP_STREAMS, K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT);
        read_prop_vec::<AudioObjectID>(dev_id, &a).unwrap_or_default()
    }

    pub fn probe_integer_stream(streams: &[AudioObjectID]) -> bool {
        let a = addr(K_AUDIO_STREAM_PROP_AVAIL_PHYS_FORMATS, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        for &sid in streams {
            let Some(descs) = read_prop_vec::<AudioStreamRangedDescription>(sid, &a) else {
                continue;
            };
            if descs.iter().any(|d| {
                let fl = d.format.format_flags;
                (fl & K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER) != 0 && (fl & K_AUDIO_FORMAT_FLAG_IS_NON_MIXABLE) != 0
            }) {
                return true;
            }
        }
        false
    }

    pub fn read_supported_rates(dev_id: AudioObjectID) -> Vec<u32> {
        let a = addr(K_AUDIO_DEVICE_PROP_AVAIL_RATES, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let Some(ranges) = read_prop_vec::<AudioValueRange>(dev_id, &a) else {
            return vec![44_100, 48_000];
        };
        let std_rates = [44_100_u32, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000];
        let mut out: Vec<u32> =
            std_rates.into_iter().filter(|&r| ranges.iter().any(|rg| f64::from(r) >= rg.min - 1.0 && f64::from(r) <= rg.max + 1.0)).collect();
        if out.is_empty() {
            out.push(read_nominal_rate(dev_id).unwrap_or(48_000));
        }
        out
    }

    pub fn default_output_device_id() -> Option<AudioObjectID> {
        let a = addr(K_AUDIO_HARDWARE_PROP_DEFAULT_OUTPUT, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let mut id: AudioObjectID = 0;
        let mut sz = std::mem::size_of::<AudioObjectID>() as u32;
        // SAFETY: `id` is a live AudioObjectID and `sz` its size.
        let st = unsafe { AudioObjectGetPropertyData(K_AUDIO_OBJECT_SYSTEM_OBJECT, &a, 0, std::ptr::null(), &mut sz, (&mut id as *mut u32).cast()) };
        if st == 0 && id != 0 { Some(id) } else { None }
    }
}

#[cfg(target_os = "macos")]
pub fn list_output_devices() -> Vec<AudioTargetInfo> {
    use ffi::*;
    let a = addr(K_AUDIO_HARDWARE_PROP_DEVICES, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
    let Some(dev_ids) = read_prop_vec::<AudioObjectID>(K_AUDIO_OBJECT_SYSTEM_OBJECT, &a) else {
        return vec![AudioTargetInfo::default()];
    };
    let mut targets = Vec::new();
    for id in dev_ids {
        let streams = output_streams(id);
        if streams.is_empty() {
            continue;
        }
        let name = read_device_name(id).unwrap_or_else(|| format!("CoreAudio Device #{id}"));
        let uid = read_device_uid(id).unwrap_or_default();
        let Some(nominal_rate) = read_nominal_rate(id) else { continue };
        let supported_rates = read_supported_rates(id);
        let integer_mode = probe_integer_stream(&streams);
        // DoP only on user confirmation: 176.4 kHz PCM support does not mean the DAC decodes DoP.
        let dop_capable = orbis_types::dop_consent::dop_allowed(&uid, &supported_rates);
        targets.push(AudioTargetInfo {
            id: id.to_string(),
            uid,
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

/// The live output device with this CoreAudio UID; `None` for an empty UID or an unplugged device.
pub fn find_output_by_uid(uid: &str) -> Option<AudioTargetInfo> {
    pick_by_uid(list_output_devices(), uid)
}

/// Selection is by UID only: display names repeat (two identical DACs), UIDs do not.
pub(crate) fn pick_by_uid(devices: Vec<AudioTargetInfo>, uid: &str) -> Option<AudioTargetInfo> {
    if uid.trim().is_empty() {
        return None;
    }
    devices.into_iter().find(|d| d.uid == uid)
}

/// Every CoreAudio device id in `kAudioHardwarePropertyDevices` order (the order cpal enumerates in).
#[cfg(target_os = "macos")]
pub fn all_device_ids() -> Vec<u32> {
    use ffi::*;
    read_prop_vec::<AudioObjectID>(K_AUDIO_OBJECT_SYSTEM_OBJECT, &addr(K_AUDIO_HARDWARE_PROP_DEVICES, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL)).unwrap_or_default()
}

#[cfg(not(target_os = "macos"))]
pub fn all_device_ids() -> Vec<u32> {
    Vec::new()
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

#[cfg(test)]
mod pick_tests {
    use super::pick_by_uid;
    use orbis_types::AudioTargetInfo;

    #[test]
    fn selecting_by_uid_picks_the_right_one_of_two_same_name_devices() {
        let dev = |id: &str, uid: &str| AudioTargetInfo { id: id.into(), uid: uid.into(), name: "USB Audio DAC".into(), ..Default::default() };
        let list = || vec![dev("40", "dac-a"), dev("41", "dac-b")];
        assert_eq!(pick_by_uid(list(), "dac-b").map(|d| d.id).as_deref(), Some("41"));
        assert_eq!(pick_by_uid(list(), "dac-a").map(|d| d.id).as_deref(), Some("40"));
        // Never by name, and never a device without a UID.
        assert!(pick_by_uid(list(), "USB Audio DAC").is_none());
        assert!(pick_by_uid(vec![dev("42", "")], "").is_none());
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    #[ignore = "reads the real CoreAudio device list"]
    fn every_output_device_has_a_distinct_uid() {
        let devices = super::list_output_devices();
        let uids: std::collections::HashSet<&str> = devices.iter().map(|d| d.uid.as_str()).collect();
        assert!(devices.iter().all(|d| !d.uid.is_empty()), "{devices:?}");
        assert_eq!(uids.len(), devices.len());
    }
}
