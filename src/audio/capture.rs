use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, Stream, StreamConfig, I24, U24};
use serde::{Deserialize, Serialize};

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
const RING_CAPACITY_SAMPLES: usize = TARGET_SAMPLE_RATE as usize * 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ChannelMode {
    #[default]
    MixAll,
    Channel(usize),
}

impl ChannelMode {
    pub const ALL: &'static [ChannelMode] = &[
        ChannelMode::MixAll,
        ChannelMode::Channel(0),
        ChannelMode::Channel(1),
        ChannelMode::Channel(2),
        ChannelMode::Channel(3),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MixAll => "Mix",
            Self::Channel(0) => "Ch 1",
            Self::Channel(1) => "Ch 2",
            Self::Channel(2) => "Ch 3",
            Self::Channel(3) => "Ch 4",
            Self::Channel(_) => "Ch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputDeviceInfo {
    pub id: String,
    pub name: String,
    pub channels: u16,
    pub sample_rate: u32,
    pub is_default: bool,
}

/// Enumerate all available microphone / sound-card input devices on the default audio host.
pub fn list_input_devices() -> Result<Vec<InputDeviceInfo>, String> {
    let host = cpal::default_host();
    let default_id = host
        .default_input_device()
        .and_then(|d| d.id().ok())
        .map(|id| id.to_string());

    let devices = host
        .input_devices()
        .map_err(|e| format!("Failed to enumerate input devices: {e}"))?;

    let mut out = Vec::new();
    for dev in devices {
        let Ok(id) = dev.id() else {
            continue;
        };
        let id_str = id.to_string();
        let name = dev
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| dev.to_string());

        let (channels, sample_rate) = dev
            .default_input_config()
            .map(|c| (c.channels(), c.sample_rate()))
            .unwrap_or((1, 48_000));

        let is_default = default_id.as_deref() == Some(id_str.as_str());
        out.push(InputDeviceInfo {
            id: id_str,
            name,
            channels,
            sample_rate,
            is_default,
        });
    }

    // Put the default input device first, then sort remaining alphabetically.
    out.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(out)
}

#[derive(Debug, Default)]
pub struct AudioRingBuffer {
    samples: VecDeque<f32>,
    total_written: u64,
}

impl AudioRingBuffer {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            samples: VecDeque::with_capacity(cap),
            total_written: 0,
        }
    }

    pub fn push(&mut self, incoming: &[f32]) {
        for &s in incoming {
            if self.samples.len() >= RING_CAPACITY_SAMPLES {
                self.samples.pop_front();
            }
            self.samples.push_back(s);
        }
        self.total_written += incoming.len() as u64;
    }

    pub fn snapshot_tail(&self, max_samples: usize) -> (Vec<f32>, u64) {
        let len = self.samples.len();
        let take = len.min(max_samples);
        let skip = len - take;
        let out: Vec<f32> = self.samples.iter().skip(skip).copied().collect();
        (out, self.total_written)
    }

    pub fn total_written(&self) -> u64 {
        self.total_written
    }
}

/// Low-pass + fractional linear resampler converting arbitrary device rates to 16 kHz mono.
pub struct StreamResampler {
    src_rate: u32,
    step: f64,
    pos: f64,
    lp_alpha: f32,
    lp_state: f32,
    prev_lp: f32,
    has_prev: bool,
}

impl StreamResampler {
    pub fn new(src_rate: u32, dst_rate: u32) -> Self {
        let safe_src = src_rate.max(1);
        let safe_dst = dst_rate.max(1);
        let step = safe_src as f64 / safe_dst as f64;
        // Anti-aliasing low-pass cutoff below Nyquist of 16 kHz (8 kHz).
        let cutoff_hz = (safe_dst as f32 * 0.44).min(safe_src as f32 * 0.45);
        let dt = 1.0 / safe_src as f32;
        let rc = 1.0 / (TAU * cutoff_hz.max(100.0));
        let lp_alpha = (dt / (rc + dt)).clamp(0.01, 1.0);

        Self {
            src_rate: safe_src,
            step,
            pos: 0.0,
            lp_alpha,
            lp_state: 0.0,
            prev_lp: 0.0,
            has_prev: false,
        }
    }

    pub fn process(&mut self, input_mono: &[f32], out: &mut Vec<f32>) {
        out.clear();
        if self.src_rate == TARGET_SAMPLE_RATE {
            out.extend_from_slice(input_mono);
            return;
        }

        for &raw in input_mono {
            let sample = if self.step > 1.0 {
                self.lp_state += self.lp_alpha * (raw - self.lp_state);
                self.lp_state
            } else {
                raw
            };

            if !self.has_prev {
                self.prev_lp = sample;
                self.has_prev = true;
                continue;
            }

            while self.pos < 1.0 {
                let t = self.pos as f32;
                out.push(self.prev_lp + (sample - self.prev_lp) * t);
                self.pos += self.step;
            }
            self.pos -= 1.0;
            self.prev_lp = sample;
        }
    }
}

/// Active microphone/sound-card capture stream. Dropping stops capture.
pub struct AudioCapture {
    _stream: Stream,
    pub buffer: Arc<Mutex<AudioRingBuffer>>,
    meter_bits: Arc<AtomicU32>,
    last_error: Arc<Mutex<Option<String>>>,
    pub device_name: String,
    pub sample_rate: u32,
    pub channels: u16,
}

impl AudioCapture {
    pub fn start(
        device_id: Option<&str>,
        channel_mode: ChannelMode,
    ) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = if let Some(wanted) = device_id {
            host.input_devices()
                .map_err(|e| format!("Failed to list input devices: {e}"))?
                .find(|d| d.id().ok().map(|id| id.to_string()).as_deref() == Some(wanted))
                .ok_or_else(|| "Selected audio input device is no longer available.".to_string())?
        } else {
            host.default_input_device()
                .ok_or_else(|| "No default microphone or audio input device found.".to_string())?
        };

        let device_name = device
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| device.to_string());

        let supported_cfg = device
            .default_input_config()
            .map_err(|e| format!("Unable to read input format for '{device_name}': {e}"))?;

        let sample_format = supported_cfg.sample_format();
        let channels = supported_cfg.channels().max(1);
        let sample_rate = supported_cfg.sample_rate();
        let stream_config: StreamConfig = supported_cfg.into();

        let buffer = Arc::new(Mutex::new(AudioRingBuffer::with_capacity(
            RING_CAPACITY_SAMPLES,
        )));
        let meter_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let last_error = Arc::new(Mutex::new(None));

        let err_slot = Arc::clone(&last_error);
        let err_fn = move |err: cpal::Error| {
            if let Ok(mut guard) = err_slot.lock() {
                *guard = Some(err.to_string());
            }
        };

        let stream = match sample_format {
            SampleFormat::F32 => build_typed_stream::<f32>(
                &device,
                stream_config,
                channels,
                sample_rate,
                channel_mode,
                &buffer,
                &meter_bits,
                err_fn,
            )?,
            SampleFormat::F64 => build_typed_stream::<f64>(
                &device,
                stream_config,
                channels,
                sample_rate,
                channel_mode,
                &buffer,
                &meter_bits,
                err_fn,
            )?,
            SampleFormat::I8 => build_typed_stream::<i8>(
                &device,
                stream_config,
                channels,
                sample_rate,
                channel_mode,
                &buffer,
                &meter_bits,
                err_fn,
            )?,
            SampleFormat::I16 => build_typed_stream::<i16>(
                &device,
                stream_config,
                channels,
                sample_rate,
                channel_mode,
                &buffer,
                &meter_bits,
                err_fn,
            )?,
            SampleFormat::I24 => build_typed_stream::<I24>(
                &device,
                stream_config,
                channels,
                sample_rate,
                channel_mode,
                &buffer,
                &meter_bits,
                err_fn,
            )?,
            SampleFormat::I32 => build_typed_stream::<i32>(
                &device,
                stream_config,
                channels,
                sample_rate,
                channel_mode,
                &buffer,
                &meter_bits,
                err_fn,
            )?,
            SampleFormat::U8 => build_typed_stream::<u8>(
                &device,
                stream_config,
                channels,
                sample_rate,
                channel_mode,
                &buffer,
                &meter_bits,
                err_fn,
            )?,
            SampleFormat::U16 => build_typed_stream::<u16>(
                &device,
                stream_config,
                channels,
                sample_rate,
                channel_mode,
                &buffer,
                &meter_bits,
                err_fn,
            )?,
            SampleFormat::U24 => build_typed_stream::<U24>(
                &device,
                stream_config,
                channels,
                sample_rate,
                channel_mode,
                &buffer,
                &meter_bits,
                err_fn,
            )?,
            SampleFormat::U32 => build_typed_stream::<u32>(
                &device,
                stream_config,
                channels,
                sample_rate,
                channel_mode,
                &buffer,
                &meter_bits,
                err_fn,
            )?,
            other => {
                return Err(format!("Unsupported audio sample format: {other:?}"));
            }
        };

        stream
            .play()
            .map_err(|e| format!("Failed to start audio stream on '{device_name}': {e}"))?;

        Ok(Self {
            _stream: stream,
            buffer,
            meter_bits,
            last_error,
            device_name,
            sample_rate,
            channels,
        })
    }

    /// Perceptual 0.0..=1.0 input level for the UI meter.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.meter_bits.load(Ordering::Relaxed))
    }

    pub fn take_stream_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|mut g| g.take())
    }
}

#[allow(clippy::too_many_arguments)]
fn build_typed_stream<T>(
    device: &cpal::Device,
    stream_config: StreamConfig,
    channels: u16,
    sample_rate: u32,
    channel_mode: ChannelMode,
    buffer: &Arc<Mutex<AudioRingBuffer>>,
    meter_bits: &Arc<AtomicU32>,
    err_fn: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<Stream, String>
where
    T: cpal::SizedSample,
    f32: FromSample<T>,
{
    let ch_count = channels.max(1) as usize;
    let buf_ref = Arc::clone(buffer);
    let meter_ref = Arc::clone(meter_bits);
    let mut resampler = StreamResampler::new(sample_rate, TARGET_SAMPLE_RATE);
    let mut mono_scratch = Vec::with_capacity(2048);
    let mut resampled_scratch = Vec::with_capacity(2048);
    let mut smoothed_level = 0.0f32;

    device
        .build_input_stream(
            stream_config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                mono_scratch.clear();
                let mut sum_sq = 0.0f32;

                for frame in data.chunks_exact(ch_count) {
                    let s = match channel_mode {
                        ChannelMode::MixAll => {
                            let mut acc = 0.0f32;
                            for &ch_sample in frame {
                                acc += f32::from_sample(ch_sample);
                            }
                            acc / ch_count as f32
                        }
                        ChannelMode::Channel(idx) => {
                            let clamped = idx.min(ch_count - 1);
                            f32::from_sample(frame[clamped])
                        }
                    };
                    sum_sq += s * s;
                    mono_scratch.push(s);
                }

                if mono_scratch.is_empty() {
                    return;
                }

                let rms = (sum_sq / mono_scratch.len() as f32).sqrt();
                // Map -60 dB .. 0 dB onto 0.0 .. 1.0 for an intuitive VU bar.
                let db = if rms > 1e-6 {
                    20.0 * rms.log10()
                } else {
                    -60.0
                };
                let norm_level = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
                if norm_level > smoothed_level {
                    smoothed_level = smoothed_level * 0.35 + norm_level * 0.65;
                } else {
                    smoothed_level = smoothed_level * 0.85 + norm_level * 0.15;
                }
                meter_ref.store(smoothed_level.to_bits(), Ordering::Relaxed);

                resampler.process(&mono_scratch, &mut resampled_scratch);
                if !resampled_scratch.is_empty()
                    && let Ok(mut guard) = buf_ref.try_lock()
                {
                    guard.push(&resampled_scratch);
                }
            },
            err_fn,
            None,
        )
        .map_err(|e| format!("Failed to build input stream: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampler_preserves_duration_from_48k_and_44k1() {
        let mut r48 = StreamResampler::new(48_000, TARGET_SAMPLE_RATE);
        let in48 = vec![0.25f32; 48_000];
        let mut out48 = Vec::new();
        r48.process(&in48, &mut out48);
        assert!((out48.len() as i32 - 16_000).abs() <= 4);

        let mut r44 = StreamResampler::new(44_100, TARGET_SAMPLE_RATE);
        let in44 = vec![0.25f32; 44_100];
        let mut out44 = Vec::new();
        r44.process(&in44, &mut out44);
        assert!((out44.len() as i32 - 16_000).abs() <= 4);
    }

    #[test]
    fn ring_buffer_caps_capacity_and_returns_tail() {
        let mut ring = AudioRingBuffer::with_capacity(1024);
        let chunk = vec![1.0f32; 10_000];
        ring.push(&chunk);
        let (tail, total) = ring.snapshot_tail(500);
        assert_eq!(total, 10_000);
        assert_eq!(tail.len(), 500);
        assert!(tail.iter().all(|&x| (x - 1.0).abs() < 1e-6));
    }
}
