//! Microphone in, 16 kHz mono out.

use std::any::Any;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::Sender;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};

use crate::speech::Msg;

const OUT: u32 = tinyasr::SAMPLE_RATE;

/// Loudness of the last few milliseconds (RMS, as f32 bits), for the overlay.
static LEVEL: AtomicU32 = AtomicU32::new(0);

pub fn level() -> f32 {
    f32::from_bits(LEVEL.load(Relaxed))
}

fn name(d: &cpal::Device) -> Option<String> {
    d.description().ok().map(|d| d.name().to_string())
}

pub fn microphones() -> Vec<String> {
    let mut v: Vec<String> = cpal::default_host().input_devices().map(|d| d.filter_map(|d| name(&d)).collect()).unwrap_or_default();
    v.sort();
    v.dedup();
    v
}

/// Records until the returned value is dropped. `mic`: a name from [`microphones`]; empty, or gone: the default one.
pub fn record(mic: &str, tx: Sender<Msg>) -> Result<Box<dyn Any>, String> {
    LEVEL.store(0, Relaxed);
    #[cfg(feature = "wav-input")]
    if let Ok(path) = std::env::var("TINYDICTATION_WAV") {
        return Ok(wav(&path, tx));
    }
    let host = cpal::default_host();
    let chosen = if mic.is_empty() { None } else { host.input_devices().ok().and_then(|mut l| l.find(|d| name(d).as_deref() == Some(mic))) };
    let dev = chosen.or_else(|| host.default_input_device()).ok_or("No microphone found. Connect one and try again.")?;
    let cfg = dev.default_input_config().map_err(mic_error)?;
    let stream = match cfg.sample_format() {
        SampleFormat::F32 => open::<f32>(&dev, cfg, tx),
        SampleFormat::I16 => open::<i16>(&dev, cfg, tx),
        SampleFormat::I32 => open::<i32>(&dev, cfg, tx),
        SampleFormat::I24 => open::<cpal::I24>(&dev, cfg, tx),
        SampleFormat::U8 => open::<u8>(&dev, cfg, tx),
        f => return Err(format!("This microphone uses a format TinyDictation can't read ({f}).")),
    }?;
    stream.play().map_err(mic_error)?;
    Ok(Box::new(stream))
}

fn mic_error(e: cpal::Error) -> String {
    format!("The microphone could not be opened. Check Windows Settings > Privacy > Microphone. ({e})")
}

fn open<T: SizedSample + Send + 'static>(dev: &cpal::Device, cfg: cpal::SupportedStreamConfig, tx: Sender<Msg>) -> Result<cpal::Stream, String>
where
    f32: FromSample<T>,
{
    let ch = cfg.channels().max(1) as usize;
    let mut rs = Resampler::new(cfg.sample_rate());
    let failed = tx.clone();
    dev.build_input_stream(
        cfg.into(),
        move |data: &[T], _: &_| {
            let mono: Vec<f32> = data.chunks_exact(ch).map(|f| f.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / ch as f32).collect();
            feed(&mut rs, &mono, &tx);
        },
        move |e: cpal::Error| {
            use cpal::ErrorKind::*;
            if !matches!(e.kind(), DeviceChanged | Xrun | RealtimeDenied) {
                let _ = failed.send(Msg::AudioFailed(mic_error(e)));
            }
        },
        None,
    )
    .map_err(mic_error)
}

fn feed(rs: &mut Resampler, mono: &[f32], tx: &Sender<Msg>) {
    if mono.is_empty() {
        return;
    }
    let rms = (mono.iter().map(|x| x * x).sum::<f32>() / mono.len() as f32).sqrt();
    LEVEL.store(rms.to_bits(), Relaxed);
    let _ = tx.send(Msg::Audio(rs.push(mono)));
}

/// Plays a 16-bit mono 48 kHz WAV at real speed in place of the microphone.
#[cfg(feature = "wav-input")]
fn wav(path: &str, tx: Sender<Msg>) -> Box<dyn Any> {
    let b = std::fs::read(path).expect("TINYDICTATION_WAV");
    let pcm: Vec<f32> = b[46..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let mut rs = Resampler::new(48_000);
        let start = std::time::Instant::now();
        for (i, c) in pcm.chunks(480).chain(std::iter::repeat(&[0.0; 480][..])).enumerate() {
            feed(&mut rs, c, &tx);
            let due = std::time::Duration::from_millis(10 * (i as u64 + 1));
            if stopped.recv_timeout(due.saturating_sub(start.elapsed())) == Err(std::sync::mpsc::RecvTimeoutError::Disconnected) {
                return;
            }
        }
    });
    Box::new(stop)
}

/// Streaming windowed-sinc resampler to 16 kHz.
struct Resampler {
    /// One filter per output phase.
    filters: Vec<Vec<f32>>,
    step: usize,
    phase: usize,
    buf: Vec<f32>,
}

impl Resampler {
    fn new(rate: u32) -> Resampler {
        let gcd = |mut a: u32, mut b: u32| {
            while b != 0 {
                (a, b) = (b, a % b);
            }
            a
        };
        let g = gcd(rate, OUT);
        let (phases, step) = ((OUT / g) as usize, (rate / g) as usize);
        // pass up to 7.2 kHz or the input's own limit, in input samples
        let cut = 0.9 * (OUT as f64 / rate as f64).min(1.0);
        let half = (16.0 / cut).ceil() as usize;
        let filters = (0..phases)
            .map(|p| {
                let frac = p as f64 / phases as f64;
                let w: Vec<f64> = (0..2 * half)
                    .map(|i| {
                        let x = i as f64 - (half - 1) as f64 - frac;
                        let sinc = if x.abs() < 1e-9 { 1.0 } else { (PI * x * cut).sin() / (PI * x * cut) };
                        sinc * (0.5 + 0.5 * (PI * x / half as f64).cos())
                    })
                    .collect();
                let sum: f64 = w.iter().sum();
                w.iter().map(|v| (v / sum) as f32).collect()
            })
            .collect();
        Resampler { filters, step, phase: 0, buf: vec![0.0; half - 1] }
    }

    fn push(&mut self, x: &[f32]) -> Vec<f32> {
        self.buf.extend_from_slice(x);
        let (phases, taps) = (self.filters.len(), self.filters[0].len());
        let mut out = Vec::with_capacity(x.len() * phases / self.step + 1);
        let mut pos = 0;
        while pos + taps <= self.buf.len() {
            out.push(self.buf[pos..pos + taps].iter().zip(&self.filters[self.phase]).map(|(a, b)| a * b).sum());
            self.phase += self.step;
            pos += self.phase / phases;
            self.phase %= phases;
        }
        // `pos` may be past the end only when a step is longer than the filter, which 16 zero crossings rule out
        self.buf.drain(..pos.min(self.buf.len()));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RMS of a tone after resampling, and how many samples came out.
    fn tone(rate: u32, hz: f64) -> (f32, usize) {
        let x: Vec<f32> = (0..rate).map(|i| (2.0 * PI * hz * i as f64 / rate as f64).sin() as f32).collect();
        let mut r = Resampler::new(rate);
        let y: Vec<f32> = x.chunks(441).flat_map(|c| r.push(c)).collect();
        let mid = &y[1000..y.len() - 1000];
        ((mid.iter().map(|v| v * v).sum::<f32>() / mid.len() as f32).sqrt(), y.len())
    }

    #[test]
    fn keeps_speech_and_drops_what_would_alias() {
        for rate in [8_000, 16_000, 44_100, 48_000, 96_000] {
            let (rms, n) = tone(rate, 1000.0);
            assert!((rms - 0.7071).abs() < 0.01, "{rate}: {rms}");
            assert!((15_900..=16_000).contains(&n), "{rate}: {n}");
        }
        assert!(tone(48_000, 11_000.0).0 < 0.01);
        assert!(tone(44_100, 11_000.0).0 < 0.01);
    }
}
