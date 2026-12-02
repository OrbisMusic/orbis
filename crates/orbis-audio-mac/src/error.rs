use orbis_types::AuPluginId;

/// Why an output stream or an Audio Unit could not be used. The texts are shown in the UI
/// (ledger output stage, AU rack slot status), so they stay word for word.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Unable to read supported CoreAudio virtual stream format")]
    StreamFormatUnreadable,
    #[error("DoP v1.1 requires integer CoreAudio virtual stream; refusing float output")]
    DopNeedsIntegerStream,
    #[error("AudioDeviceCreateIOProcID failed: OSStatus {0}")]
    CreateIoProc(i32),
    #[error("AudioDeviceStart refused 4 times: OSStatus {0} ({fourcc})", fourcc = AuPluginId::fourcc(*.0 as u32))]
    StartRefused(i32),
    #[error("plugin is not installed")]
    PluginNotInstalled,
    #[error("could not load plugin (OSStatus {0})")]
    PluginLoad(i32),
    #[error("out of memory")]
    OutOfMemory,
    #[error("saved state is not a property list")]
    StateNotPropertyList,
    #[error("plugin rejected saved state (OSStatus {0})")]
    StateRejected(i32),
    #[error("plugin does not accept stereo float audio (OSStatus {0})")]
    StereoFloatRejected(i32),
    #[error("plugin refused audio input (OSStatus {0})")]
    InputRefused(i32),
    #[error("plugin failed to initialise (OSStatus {0})")]
    InitFailed(i32),
    #[cfg(not(target_os = "macos"))]
    #[error("CoreAudio HAL stream is only available on macOS")]
    HalNeedsMacos,
    #[cfg(not(target_os = "macos"))]
    #[error("Audio Units need macOS")]
    AuNeedsMacos,
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn status_texts_match_the_strings_the_ui_showed_before() {
        assert_eq!(Error::CreateIoProc(-50).to_string(), "AudioDeviceCreateIOProcID failed: OSStatus -50");
        let refused = i32::from_be_bytes(*b"!dev");
        assert_eq!(Error::StartRefused(refused).to_string(), format!("AudioDeviceStart refused 4 times: OSStatus {refused} (!dev)"));
        assert_eq!(Error::StereoFloatRejected(-10868).to_string(), "plugin does not accept stereo float audio (OSStatus -10868)");
        assert_eq!(Error::InitFailed(1).to_string(), "plugin failed to initialise (OSStatus 1)");
    }
}
