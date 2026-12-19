//! Turns what an input device delivers into the chunks the module emits.
//!
//! A device hands over interleaved `f32` samples at its own rate and channel
//! count. The pipeline mixes them down to mono, resamples to 16 kHz, quantizes
//! to 16-bit PCM and cuts the stream into fixed-size frames, each with the
//! loudness of the audio it carries. It does no I/O, so every stage is tested on
//! plain slices.
//!
//! The resampler (linear interpolation behind a two-pole low-pass) is adapted
//! from gpui-kit's microphone input, Copyright 2024 - 2026 Longbridge, licensed
//! under the Apache License 2.0; see the NOTICE file.

use std::f32::consts::TAU;

pub const TARGET_RATE: u32 = 16_000;

/// 40 ms of audio at the target rate.
pub const FRAME_SAMPLES: usize = 640;

/// The meter reaches its top at half of full scale, where speech into a laptop
/// microphone peaks, so a speaking voice moves the whole range.
const LEVEL_GAIN: f32 = 2.0;

pub struct Frame {
    pub pcm: Vec<i16>,
    /// Loudness of `pcm`, from 0 (silence) to 1.
    pub level: f32,
}

pub struct Pipeline {
    channels: usize,
    resampler: Resampler,
    pending: Vec<i16>,
}

impl Pipeline {
    pub fn new(source_rate: u32, channels: u16) -> Self {
        Self {
            channels: usize::from(channels),
            resampler: Resampler::new(source_rate, TARGET_RATE),
            pending: Vec::with_capacity(FRAME_SAMPLES * 2),
        }
    }

    /// Takes the next interleaved samples of the stream and returns the frames
    /// they complete. The remainder waits for the next call, so the output does
    /// not depend on how the input was split.
    pub fn push(&mut self, interleaved: &[f32]) -> Vec<Frame> {
        let mono = downmix_to_mono(interleaved, self.channels);
        let resampled = self.resampler.process(&mono);
        self.pending.extend(to_pcm16(&resampled));

        let complete = self.pending.len() / FRAME_SAMPLES * FRAME_SAMPLES;
        let frames = self.pending[..complete]
            .chunks_exact(FRAME_SAMPLES)
            .map(|pcm| Frame {
                pcm: pcm.to_vec(),
                level: level(pcm),
            })
            .collect();
        self.pending.drain(..complete);
        frames
    }
}

/// Averages the channels of each frame. A device that reports no channels is
/// read as mono.
pub fn downmix_to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    let channels = channels.max(1);
    interleaved
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect()
}

pub fn to_pcm16(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|sample| (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16)
        .collect()
}

/// The root mean square of `pcm` against full scale, with headroom, capped at 1.
pub fn level(pcm: &[i16]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let energy: f64 = pcm
        .iter()
        .map(|&sample| {
            let value = f64::from(sample) / f64::from(i16::MAX);
            value * value
        })
        .sum();
    let rms = (energy / pcm.len() as f64).sqrt() as f32;
    (rms * LEVEL_GAIN).min(1.0)
}

/// Mono resampling that carries its state across chunks.
struct Resampler {
    /// Source samples per output sample.
    step: f64,
    /// Position of the next output sample, in source samples, where `0.0` is
    /// the last sample of the previous chunk.
    position: f64,
    previous: f32,
    low_pass: Option<LowPass>,
}

impl Resampler {
    fn new(source_rate: u32, target_rate: u32) -> Self {
        let source_rate = source_rate.max(1);
        Self {
            step: f64::from(source_rate) / f64::from(target_rate),
            position: 1.0,
            previous: 0.0,
            // Downsampling folds everything above the new Nyquist rate back into
            // the band speech lives in; filter it out first.
            low_pass: (source_rate > target_rate)
                .then(|| LowPass::new(target_rate as f32 * 0.45, source_rate as f32)),
        }
    }

    fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if input.is_empty() {
            return Vec::new();
        }
        let filtered;
        let input = match self.low_pass.as_mut() {
            Some(low_pass) => {
                filtered = input
                    .iter()
                    .map(|&sample| low_pass.process(sample))
                    .collect::<Vec<_>>();
                &filtered[..]
            }
            None => input,
        };

        let sample = |index: usize| {
            if index == 0 {
                self.previous
            } else {
                input[index - 1]
            }
        };
        let last = input.len();
        let length = last as f64;
        let mut output = Vec::with_capacity((length / self.step) as usize + 1);
        while self.position <= length {
            let index = self.position.floor() as usize;
            let fraction = (self.position - index as f64) as f32;
            let next = sample((index + 1).min(last));
            output.push(sample(index) * (1.0 - fraction) + next * fraction);
            self.position += self.step;
        }
        self.position -= length;
        self.previous = input[last - 1];
        output
    }
}

/// Two cascaded one-pole low-pass filters, 12 dB per octave.
struct LowPass {
    alpha: f32,
    stages: [f32; 2],
}

impl LowPass {
    fn new(cutoff: f32, sample_rate: f32) -> Self {
        Self {
            alpha: 1.0 - (-TAU * cutoff / sample_rate).exp(),
            stages: [0.0; 2],
        }
    }

    fn process(&mut self, mut sample: f32) -> f32 {
        for stage in &mut self.stages {
            *stage += self.alpha * (sample - *stage);
            sample = *stage;
        }
        sample
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(frequency: f32, rate: u32, amplitude: f32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| amplitude * (TAU * frequency * i as f32 / rate as f32).sin())
            .collect()
    }

    fn resample_in_chunks(source_rate: u32, input: &[f32], chunk: usize) -> Vec<f32> {
        let mut resampler = Resampler::new(source_rate, TARGET_RATE);
        input
            .chunks(chunk)
            .flat_map(|part| resampler.process(part))
            .collect()
    }

    fn zero_crossings(samples: &[f32]) -> usize {
        samples
            .windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
            .count()
    }

    fn peak(samples: &[f32]) -> f32 {
        samples
            .iter()
            .fold(0.0, |max, sample| max.max(sample.abs()))
    }

    #[test]
    fn downmix_averages_the_channels_of_each_frame() {
        assert_eq!(downmix_to_mono(&[1.0, 0.0, 0.5, -0.5], 2), vec![0.5, 0.0]);
        let mixed = downmix_to_mono(&[0.25, 0.5, 0.75, 0.0, 0.0, 0.5], 3);
        assert_eq!(mixed, vec![0.5, 1.0 / 6.0]);
    }

    #[test]
    fn downmix_leaves_mono_alone() {
        assert_eq!(
            downmix_to_mono(&[0.25, -0.5, 1.0], 1),
            vec![0.25, -0.5, 1.0]
        );
    }

    #[test]
    fn downmix_treats_zero_channels_as_mono() {
        assert_eq!(downmix_to_mono(&[0.25, -0.5], 0), vec![0.25, -0.5]);
    }

    #[test]
    fn opposite_channels_cancel() {
        assert_eq!(
            downmix_to_mono(&[0.5, -0.5, 0.25, -0.25], 2),
            vec![0.0, 0.0]
        );
    }

    #[test]
    fn pcm16_scales_rounds_and_clamps() {
        assert_eq!(
            to_pcm16(&[0.0, 1.0, -1.0, 0.5, -0.5, 2.0, -3.0]),
            vec![0, 32767, -32767, 16384, -16384, 32767, -32767]
        );
    }

    #[test]
    fn level_is_zero_for_silence_and_nothing() {
        assert_eq!(level(&[0; 640]), 0.0);
        assert_eq!(level(&[]), 0.0);
    }

    #[test]
    fn level_is_the_rms_with_headroom() {
        // Constant 4096 is an eighth of full scale: rms 0.125, doubled.
        assert!((level(&[4096; 100]) - 0.25).abs() < 1e-3);
        // The sign does not matter.
        assert!((level(&[-4096; 100]) - 0.25).abs() < 1e-3);
    }

    #[test]
    fn level_never_exceeds_one() {
        assert_eq!(level(&[i16::MAX; 100]), 1.0);
        assert_eq!(level(&[i16::MIN; 100]), 1.0);
    }

    #[test]
    fn resampler_passes_the_target_rate_through() {
        let mut resampler = Resampler::new(16_000, TARGET_RATE);
        assert_eq!(resampler.process(&[0.0, 0.5, -0.5]), vec![0.0, 0.5, -0.5]);
    }

    #[test]
    fn resampler_keeps_the_duration_across_rates_and_chunkings() {
        for (rate, chunk) in [(48_000, 480), (48_000, 7), (44_100, 441), (32_000, 1024)] {
            let input = sine(440.0, rate, 0.5, 1.0);
            let output = resample_in_chunks(rate, &input, chunk);
            let difference = output.len() as i64 - TARGET_RATE as i64;
            assert!(
                difference.abs() <= 1,
                "{rate} Hz in {chunk}s gave {}",
                output.len()
            );
        }
    }

    #[test]
    fn resampler_upsamples() {
        let input = sine(440.0, 8_000, 0.5, 1.0);
        let output = resample_in_chunks(8_000, &input, 80);
        assert!((output.len() as i64 - TARGET_RATE as i64).abs() <= 1);
    }

    #[test]
    fn resampler_output_does_not_depend_on_how_the_input_is_split() {
        let input = sine(1_000.0, 48_000, 0.5, 0.5);
        let whole = resample_in_chunks(48_000, &input, input.len());
        assert_eq!(resample_in_chunks(48_000, &input, 480), whole);
        assert_eq!(resample_in_chunks(48_000, &input, 1), whole);
        assert_eq!(resample_in_chunks(48_000, &input, 997), whole);
    }

    #[test]
    fn resampler_keeps_the_pitch_and_level_of_a_tone() {
        let input = sine(1_000.0, 48_000, 0.5, 1.0);
        let output = resample_in_chunks(48_000, &input, 480);
        assert!((zero_crossings(&output) as i64 - 1_000).abs() <= 2);
        let settled = &output[output.len() / 2..];
        assert!(
            peak(settled) > 0.45 && peak(settled) < 0.55,
            "{}",
            peak(settled)
        );
    }

    #[test]
    fn resampler_removes_what_would_fold_into_the_band() {
        // 12 kHz is above the new Nyquist rate and would land at 4 kHz.
        let input = sine(12_000.0, 48_000, 0.5, 1.0);
        let output = resample_in_chunks(48_000, &input, 480);
        assert!(peak(&output[output.len() / 2..]) < 0.2);
    }

    #[test]
    fn frames_are_cut_at_a_fixed_size_and_the_remainder_waits() {
        let mut pipeline = Pipeline::new(16_000, 1);
        let frames = pipeline.push(&vec![0.1; 1_000]);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].pcm.len(), FRAME_SAMPLES);
        let frames = pipeline.push(&vec![0.1; 280]);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].pcm.len(), FRAME_SAMPLES);
        assert!(pipeline.push(&vec![0.1; 639]).is_empty());
    }

    #[test]
    fn the_frames_of_a_stream_do_not_depend_on_how_it_was_split() {
        let input = sine(300.0, 48_000, 0.4, 1.0);
        let collect = |chunk: usize| {
            let mut pipeline = Pipeline::new(48_000, 1);
            input
                .chunks(chunk)
                .flat_map(|part| pipeline.push(part))
                .flat_map(|frame| frame.pcm)
                .collect::<Vec<_>>()
        };
        let whole = collect(input.len());
        assert_eq!(whole.len() % FRAME_SAMPLES, 0);
        assert_eq!(whole.len(), 16_000 / FRAME_SAMPLES * FRAME_SAMPLES);
        assert_eq!(collect(480), whole);
        assert_eq!(collect(333), whole);
    }

    #[test]
    fn a_stereo_device_is_mixed_down_before_anything_else() {
        let mut pipeline = Pipeline::new(16_000, 2);
        let loud = pipeline.push(&[0.5, 0.5].repeat(FRAME_SAMPLES));
        assert_eq!(loud.len(), 1);
        assert_eq!(loud[0].level, 1.0);
        assert!(loud[0].pcm.iter().all(|&sample| sample == 16384));

        let cancelled = pipeline.push(&[0.5, -0.5].repeat(FRAME_SAMPLES));
        assert_eq!(cancelled[0].level, 0.0);
    }

    #[test]
    fn each_frame_carries_its_own_level() {
        let mut pipeline = Pipeline::new(16_000, 1);
        let mut input = vec![0.0; FRAME_SAMPLES];
        input.extend(vec![0.125; FRAME_SAMPLES]);
        let frames = pipeline.push(&input);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].level, 0.0);
        assert!((frames[1].level - 0.25).abs() < 1e-3);
    }
}
