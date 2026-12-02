//! Live internet-radio playback for streams AVPlayer cannot open (Ogg FLAC/Vorbis), on its own
//! shared-mode output stream like AVPlayer; it bypasses the DSP chain and exclusive HAL path.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use orbis_decoder::AudioSource;
use rtrb::RingBuffer;
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

#[derive(Default)]
struct Shared {
    volume_bits: AtomicU32,
    stop: AtomicBool,
    failed: AtomicBool,
    /// Playing from the buffer; cleared on underrun so a network stall rebuffers instead of stuttering.
    primed: AtomicBool,
}

pub struct LiveStream {
    _stream: cpal::Stream,
    shared: Arc<Shared>,
}

impl LiveStream {
    /// Plays `reader` on the default output; `ext` is the container hint. `None` if no output opens.
    pub fn start<R: Read + Send + Sync + 'static>(reader: R, ext: &str, volume: f32) -> Option<Self> {
        let dev = cpal::default_host().default_output_device()?;
        let cfg = dev.default_output_config().ok()?;
        let rate = cfg.sample_rate().0;
        let channels = usize::from(cfg.channels()).max(1);
        let (mut producer, mut consumer) = RingBuffer::<[f32; 2]>::new(rate as usize * 4);
        let shared = Arc::new(Shared::default());
        shared.volume_bits.store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);

        let cb = Arc::clone(&shared);
        let on_err = Arc::clone(&shared);
        // shortcut: stays on the device that was default at start (an unplugged one fails the stream,
        // switching the default does not move it); follow AudioDeviceWatcher if users switch outputs mid-stream.
        let stream = dev
            .build_output_stream(
                &cfg.into(),
                move |data: &mut [f32], _| {
                    let vol = f32::from_bits(cb.volume_bits.load(Ordering::Relaxed));
                    let primed = cb.primed.load(Ordering::Acquire);
                    for frame in data.chunks_mut(channels) {
                        let [l, r] = match primed.then(|| consumer.pop()) {
                            Some(Ok(pair)) => pair,
                            Some(Err(_)) => {
                                cb.primed.store(false, Ordering::Release);
                                [0.0, 0.0]
                            }
                            None => [0.0, 0.0],
                        };
                        for (i, s) in frame.iter_mut().enumerate() {
                            *s = match i {
                                0 => l * vol,
                                1 => r * vol,
                                _ => 0.0,
                            };
                        }
                    }
                },
                move |e| {
                    if matches!(e, cpal::StreamError::DeviceNotAvailable) {
                        on_err.failed.store(true, Ordering::Release);
                    }
                },
                None,
            )
            .ok()?;
        if !orbis_audio_mac::retry_start(|| stream.play().is_ok()) {
            return None;
        }

        let dec = Arc::clone(&shared);
        let ring_cap = producer.buffer().capacity();
        let prime_frames = rate as usize * 2;
        let ext = ext.to_string();
        std::thread::Builder::new()
            .name("orbis-live-decode".into())
            .spawn(move || {
                let Ok(mut src) = AudioSource::open_stream(reader, &ext, rate) else {
                    dec.failed.store(true, Ordering::Release);
                    return;
                };
                let mut buf = vec![0.0_f32; 4096];
                while !dec.stop.load(Ordering::Relaxed) {
                    let n = src.fill_stereo(&mut buf);
                    if n == 0 {
                        // A live stream never ends on its own: EOF means the server dropped us.
                        dec.failed.store(true, Ordering::Release);
                        return;
                    }
                    for &pair in &buf.as_chunks::<2>().0[..n] {
                        while producer.is_full() {
                            dec.primed.store(true, Ordering::Release);
                            if dec.stop.load(Ordering::Relaxed) {
                                return;
                            }
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        let _ = producer.push(pair);
                    }
                    if ring_cap - producer.slots() >= prime_frames {
                        dec.primed.store(true, Ordering::Release);
                    }
                }
            })
            .ok()?;
        Some(Self { _stream: stream, shared })
    }

    pub fn set_volume(&self, volume: f32) {
        self.shared.volume_bits.store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// The stream could not be decoded, the server ended it, or its output device went away.
    pub fn failed(&self) -> bool {
        self.shared.failed.load(Ordering::Acquire)
    }
}

impl Drop for LiveStream {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}
