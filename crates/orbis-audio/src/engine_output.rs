use super::*;

impl AudioEngine {
    pub fn list_targets(&self) -> Vec<AudioTargetInfo> {
        list_output_devices()
    }
    pub fn live_device_rate(&self) -> u32 {
        self.telemetry
            .device_rate
            .load(Ordering::Acquire)
            .max(8_000)
    }

    pub fn current_target(&self) -> AudioTargetInfo {
        let mut info = self
            .hal_state
            .read()
            .map(|h| h.target.clone())
            .unwrap_or_default();
        info.nominal_rate = self.live_device_rate();
        info
    }

    /// Synchronizes shared `cpal` stream pause/play with Exclusive Direct HAL IOProc state.
    pub fn sync_hal_output(&mut self) -> bool {
        let direct = self.telemetry.hal_direct_active.load(Ordering::Acquire);
        self.device_rate = self.live_device_rate();
        if let Some(ref stream) = self._stream {
            if direct && !self.stream_paused {
                let _ = stream.pause();
                self.stream_paused = true;
            } else if !direct && self.stream_paused {
                let _ = stream.play();
                self.stream_paused = false;
            }
        }
        self.telemetry.hal_changed.swap(false, Ordering::AcqRel)
    }

    pub fn select_target(
        &mut self,
        name: &str,
        exclusive: bool,
        resync_delay_ms: u16,
    ) -> AudioTargetInfo {
        if exclusive
            && let Some(ref stream) = self._stream
            && !self.stream_paused
        {
            // Pause shared cpal IOProc first so CoreAudio allows non-mixable Integer Mode & Hog acquisition.
            let _ = stream.pause();
            self.stream_paused = true;
        }
        let info = self
            .hal_state
            .write()
            .map(|mut h| h.select_target(name, exclusive, resync_delay_ms))
            .unwrap_or_default();
        if !info.exclusive_hog
            && let Some(ref stream) = self._stream
            && self.stream_paused
        {
            let _ = stream.play();
            self.stream_paused = false;
        }
        self.device_rate = info.nominal_rate;
        let _ = self.tx.send(AudioCmd::ConfigureHal {
            device_rate: info.nominal_rate,
        });
        info
    }

    pub fn switch_output(&mut self, target_name: &str) -> Result<AudioTargetInfo, String> {
        let host = cpal::default_host();
        let devices: Vec<cpal::Device> =
            host.output_devices().map_err(|e| e.to_string())?.collect();
        let dev = devices
            .iter()
            .find(|d| d.name().ok().as_deref() == Some(target_name))
            .or_else(|| {
                devices.iter().find(|d| {
                    d.name()
                        .ok()
                        .is_some_and(|n| n.eq_ignore_ascii_case(target_name))
                })
            })
            .ok_or_else(|| format!("Output device not found: {target_name}"))?;
        let actual_name = dev.name().unwrap_or_else(|_| target_name.to_string());
        let (producer, consumer) = RingBuffer::<RingFrame>::new(RING_CAPACITY_FRAMES);
        let (stream, actual_rate) = open_cpal_stream(dev, Arc::clone(&self.telemetry), consumer)
            .ok_or_else(|| format!("Could not open stream on {actual_name}"))?;
        let (exclusive, resync_delay_ms) = self
            .hal_state
            .read()
            .map(|h| (h.target.exclusive_hog, h.target.resync_delay_ms))
            .unwrap_or((false, 50));
        if exclusive {
            // Pause shared cpal IOProc before acquiring Hog/Integer mode on the new DAC.
            let _ = stream.pause();
        }
        let mut info = self
            .hal_state
            .write()
            .map(|mut h| h.select_target(&actual_name, exclusive, resync_delay_ms))
            .unwrap_or_default();
        let paused = info.exclusive_hog;
        if exclusive && !paused {
            let _ = stream.play();
        }
        info.name = actual_name.clone();
        info.nominal_rate = actual_rate;
        let _ = self.tx.send(AudioCmd::SwapOutput {
            producer,
            device_rate: actual_rate,
            has_output: true,
        });
        self._stream = Some(stream);
        self.stream_paused = paused;
        self.device_name = actual_name;
        self.device_rate = actual_rate;
        Ok(info)
    }
}
