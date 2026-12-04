#[cfg(test)]
mod pick_tests {
    use super::super::pick_by_uid;
    use orbis_types::AudioTargetInfo;

    #[test]
    fn selecting_by_uid_picks_the_right_one_of_two_same_name_devices() {
        let dev = |id: &str, uid: &str| AudioTargetInfo { id: id.into(), uid: uid.into(), name: "USB Audio DAC".into(), ..Default::default() };
        let list = || vec![dev("40", "dac-a"), dev("41", "dac-b")];
        assert_eq!(pick_by_uid(list(), "dac-b").map(|d| d.id).as_deref(), Some("41"));
        assert_eq!(pick_by_uid(list(), "dac-a").map(|d| d.id).as_deref(), Some("40"));
        assert!(pick_by_uid(list(), "USB Audio DAC").is_none());
        assert!(pick_by_uid(vec![dev("42", "")], "").is_none());
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    #[ignore = "reads the real CoreAudio device list"]
    fn every_output_device_has_a_distinct_uid() {
        let devices = super::super::list_output_devices();
        let uids: std::collections::HashSet<&str> = devices.iter().map(|d| d.uid.as_str()).collect();
        assert!(devices.iter().all(|d| !d.uid.is_empty()), "{devices:?}");
        assert_eq!(uids.len(), devices.len());
    }
}
