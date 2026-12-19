//! The default input device, opened through cpal (Core Audio, WASAPI or ALSA).
//!
//! The cpal version is the one GPUI Kit uses: both link ALSA, and Cargo allows
//! one copy of it per app.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BuildStreamError, DefaultStreamConfigError, FromSample, Sample, SampleFormat, SizedSample,
    Stream, StreamConfig, StreamError,
};

use crate::error::{CaptureError, CaptureErrorKind};
use crate::session::{Deliver, Format, Input};

pub struct DefaultInput;

impl Input for DefaultInput {
    type Stream = Stream;

    fn open(self, deliver: Deliver) -> Result<(Format, Stream), CaptureError> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or_else(no_device)?;
        let supported = device.default_input_config().map_err(|error| match error {
            DefaultStreamConfigError::DeviceNotAvailable => no_device(),
            other => CaptureError::failed(other),
        })?;
        let format = Format {
            sample_rate: supported.sample_rate().0,
            channels: supported.channels(),
        };
        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.into();

        let stream = match sample_format {
            SampleFormat::I8 => build::<i8>(&device, &config, deliver),
            SampleFormat::I16 => build::<i16>(&device, &config, deliver),
            SampleFormat::I32 => build::<i32>(&device, &config, deliver),
            SampleFormat::I64 => build::<i64>(&device, &config, deliver),
            SampleFormat::U8 => build::<u8>(&device, &config, deliver),
            SampleFormat::U16 => build::<u16>(&device, &config, deliver),
            SampleFormat::U32 => build::<u32>(&device, &config, deliver),
            SampleFormat::U64 => build::<u64>(&device, &config, deliver),
            SampleFormat::F32 => build::<f32>(&device, &config, deliver),
            SampleFormat::F64 => build::<f64>(&device, &config, deliver),
            other => {
                return Err(CaptureError::failed(format!(
                    "the input delivers {other} samples, which are not supported"
                )))
            }
        }?;
        stream.play().map_err(|error| CaptureError::failed(error))?;
        Ok((format, stream))
    }
}

/// Runs on the audio thread, so it converts and sends and does nothing else.
fn build<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    deliver: Deliver,
) -> Result<Stream, CaptureError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let failures = deliver.clone();
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                deliver.samples(
                    data.iter()
                        .map(|&sample| f32::from_sample(sample))
                        .collect(),
                );
            },
            move |error: StreamError| failures.failed(describe_stream_error(error)),
            None,
        )
        .map_err(|error| match error {
            BuildStreamError::DeviceNotAvailable => no_device(),
            other => CaptureError::failed(other),
        })
}

fn no_device() -> CaptureError {
    CaptureError::new(
        CaptureErrorKind::NoInputDevice,
        "the input device is not available",
    )
}

fn describe_stream_error(error: StreamError) -> CaptureError {
    match error {
        StreamError::DeviceNotAvailable => no_device(),
        other => CaptureError::failed(other),
    }
}
