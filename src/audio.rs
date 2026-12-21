//! Records what the computer is playing. Windows can give a copy of the sound of the default output
//! device ("loopback"), so no microphone is involved and nothing is saved.

use std::collections::VecDeque;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Error, ErrorKind, Stream};

/// How much sound is kept, which also limits the delay.
const HISTORY: Duration = Duration::from_secs(1);

/// When nothing plays, Windows sends no data at all instead of silence.
const GAP: Duration = Duration::from_millis(100);

/// The last second of sound, mixed to one channel.
struct History {
    samples: VecDeque<f32>,
    rate: u32,
    updated: Instant,
}

impl History {
    fn new(now: Instant) -> Self {
        Self {
            samples: VecDeque::new(),
            rate: 48_000,
            updated: now,
        }
    }

    fn capacity(&self) -> usize {
        self.count(HISTORY)
    }

    fn count(&self, time: Duration) -> usize {
        (time.as_secs_f64() * f64::from(self.rate)) as usize
    }

    fn push(&mut self, samples: impl Iterator<Item = f32>, now: Instant) {
        self.samples.extend(samples);
        let extra = self.samples.len().saturating_sub(self.capacity());
        self.samples.drain(..extra);
        self.updated = now;
    }

    /// Copies the sound that ended `delay` ago.
    fn read(&mut self, target: &mut [f32], delay: Duration, now: Instant) {
        let silent_for = now.saturating_duration_since(self.updated);
        if silent_for > GAP {
            let missing = self.count(silent_for.min(HISTORY));
            self.push(std::iter::repeat_n(0.0, missing), now);
        }
        let end = self.samples.len().saturating_sub(self.count(delay));
        let start = end.saturating_sub(target.len());
        let (silence, sound) = target.split_at_mut(target.len() - (end - start));
        silence.fill(0.0);
        for (target, sample) in sound.iter_mut().zip(self.samples.range(start..end)) {
            *target = *sample;
        }
    }
}

/// Listens to the default output device in the background, and follows it when it changes, for
/// example when headphones are connected.
pub struct Capture {
    history: Arc<Mutex<History>>,
}

impl Capture {
    pub fn start() -> Self {
        let history = Arc::new(Mutex::new(History::new(Instant::now())));
        let shared = Arc::clone(&history);
        thread::spawn(move || {
            loop {
                let (failed, failure) = mpsc::channel();
                match listen(&shared, failed) {
                    // The stream works until it reports a failure.
                    Ok(_stream) => drop(failure.recv()),
                    Err(_) => thread::sleep(Duration::from_secs(1)),
                }
                thread::sleep(Duration::from_millis(200));
            }
        });
        Self { history }
    }

    /// Fills `target` with the latest sound and returns its sample rate.
    pub fn read(&self, target: &mut [f32], delay: Duration) -> u32 {
        let mut history = lock(&self.history);
        history.read(target, delay, Instant::now());
        history.rate
    }
}

fn lock(history: &Mutex<History>) -> MutexGuard<'_, History> {
    history
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn listen(history: &Arc<Mutex<History>>, failed: mpsc::Sender<()>) -> Result<Stream, Error> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or(ErrorKind::DeviceNotAvailable)?;
    let config = device.default_output_config()?.config();
    let channels = usize::from(config.channels).max(1);
    {
        let mut history = lock(history);
        history.rate = config.sample_rate;
        history.samples.clear();
    }

    let history = Arc::clone(history);
    let stream = device.build_input_stream(
        config,
        move |data: &[f32], _| {
            let mixed = data
                .chunks_exact(channels)
                .map(|frame| frame.iter().sum::<f32>() / channels as f32);
            lock(&history).push(mixed, Instant::now());
        },
        move |error: Error| {
            // These two only mean that some sound was missed.
            if !matches!(error.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
                let _ = failed.send(());
            }
        },
        None,
    )?;
    stream.play()?;
    Ok(stream)
}

/// Invented music for screenshots and tests: a kick drum, a bass and a few chords.
pub fn demo(target: &mut [f32], rate: u32, end: f64) {
    let start = end - target.len() as f64 / f64::from(rate);
    for (index, sample) in target.iter_mut().enumerate() {
        let time = start + index as f64 / f64::from(rate);
        *sample = if time < 0.0 { 0.0 } else { demo_sample(time) };
    }
}

fn demo_sample(time: f64) -> f32 {
    use std::f64::consts::TAU;
    const CHORDS: [[f64; 3]; 4] = [
        [220.0, 261.6, 329.6],
        [174.6, 220.0, 261.6],
        [261.6, 329.6, 392.0],
        [196.0, 246.9, 293.7],
    ];
    let beat = time % 0.5;
    let kick = (TAU * (52.0 * beat + 4.0 * (1.0 - (-beat * 30.0).exp()))).sin();
    let mut sound = 0.5 * kick * (-beat * 11.0).exp();

    let chord = CHORDS[(time / 2.0) as usize % CHORDS.len()];
    sound += 0.12 * (TAU * chord[0] / 2.0 * time).sin();
    for note in chord {
        for harmonic in 1..=14 {
            let harmonic = f64::from(harmonic);
            let vibrato = 0.6 + 0.4 * (time * (0.7 + harmonic * 0.31)).sin();
            sound += 0.07 / harmonic * vibrato * (TAU * note * harmonic * time).sin();
        }
    }
    let hat = (time + 0.25) % 0.5;
    let noise = ((time * 91_733.7).sin() * 43_758.545).fract();
    sound += 0.05 * noise * (-hat * 45.0).exp();
    sound as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_latest_samples() {
        let now = Instant::now();
        let mut history = History::new(now);
        history.push([1.0, 2.0, 3.0].into_iter(), now);
        let mut target = [9.0; 2];
        history.read(&mut target, Duration::ZERO, now);
        assert_eq!(target, [2.0, 3.0]);
        // There was no sound before the first sample.
        let mut target = [9.0; 5];
        history.read(&mut target, Duration::ZERO, now);
        assert_eq!(target, [0.0, 0.0, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn a_pause_becomes_silence() {
        let now = Instant::now();
        let mut history = History::new(now);
        history.push(std::iter::repeat_n(1.0, 48_000), now);
        let mut target = [9.0; 4096];
        history.read(&mut target, Duration::ZERO, now + GAP);
        assert!(target.iter().all(|sample| *sample == 1.0));
        history.read(&mut target, Duration::ZERO, now + Duration::from_secs(5));
        assert!(target.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn the_delay_shows_older_sound() {
        let now = Instant::now();
        let mut history = History::new(now);
        history.push((0..48_000).map(|index| index as f32), now);
        let mut target = [0.0; 2];
        history.read(&mut target, Duration::from_millis(100), now);
        assert_eq!(target, [43_198.0, 43_199.0]);
        history.read(&mut target, Duration::from_secs(9), now);
        assert_eq!(target, [0.0, 0.0]);
    }

    #[test]
    fn keeps_only_one_second() {
        let now = Instant::now();
        let mut history = History::new(now);
        for _ in 0..5 {
            history.push(std::iter::repeat_n(1.0, 30_000), now);
        }
        assert_eq!(history.samples.len(), 48_000);
    }
}
