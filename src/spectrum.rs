//! Turns sound into numbers that are pleasant to draw: how loud each range of tones is, smoothed in
//! time, and when a beat happens.

use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

/// Samples used for one picture: 85 ms at 48 kHz, enough to tell low tones apart.
pub const WINDOW: usize = 4096;
pub const BANDS: usize = 96;

const LOWEST: f32 = 45.0;
const HIGHEST: f32 = 14_000.0;

/// The difference between an empty and a full bar.
const RANGE_DB: f32 = 42.0;
/// Music has less energy in high tones, so without this the right side would hardly move.
const TILT_DB_PER_OCTAVE: f32 = 3.5;
/// Quieter sound than this is not amplified to full height.
const QUIETEST_CEILING_DB: f32 = -42.0;

const RISE: f32 = 0.022;
const FALL: f32 = 0.17;

/// Everything a picture needs to know about the sound at one moment.
#[derive(Clone)]
pub struct Sound {
    /// Loudness of each range of tones, from low to high, 0 to 1.
    pub bands: [f32; BANDS],
    /// Average loudness, 0 to 1.
    pub level: f32,
    /// Jumps to 1 on a beat and fades out.
    pub pulse: f32,
    /// A beat has started just now.
    pub beat: bool,
}

pub struct Analyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    shape: Vec<f32>,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
    ceiling: f32,
    bass_average: f32,
    since_beat: f32,
    /// More than 1 makes the movement calmer, less than 1 makes it sharper.
    pub smoothness: f32,
    /// More than 1 makes quiet tones higher, less than 1 leaves only the loud ones.
    pub sensitivity: f32,
    pub sound: Sound,
}

impl Analyzer {
    pub fn new() -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(WINDOW);
        let shape = (0..WINDOW)
            .map(|index| {
                let turn = std::f32::consts::TAU * index as f32 / WINDOW as f32;
                0.5 - 0.5 * turn.cos()
            })
            .collect();
        Self {
            shape,
            input: fft.make_input_vec(),
            output: fft.make_output_vec(),
            fft,
            ceiling: QUIETEST_CEILING_DB,
            bass_average: 0.0,
            since_beat: 1.0,
            smoothness: 1.0,
            sensitivity: 1.0,
            sound: Sound {
                bands: [0.0; BANDS],
                level: 0.0,
                pulse: 0.0,
                beat: false,
            },
        }
    }

    /// Takes the last `WINDOW` samples. `elapsed` is the time since the previous call in seconds.
    pub fn update(&mut self, samples: &[f32], rate: u32, elapsed: f32) {
        for ((input, sample), shape) in self.input.iter_mut().zip(samples).zip(&self.shape) {
            *input = sample * shape;
        }
        if self.fft.process(&mut self.input, &mut self.output).is_err() {
            return;
        }

        let hz_per_bin = rate as f32 / WINDOW as f32;
        let mut loudness = [0.0_f32; BANDS];
        for (band, loudness) in loudness.iter_mut().enumerate() {
            let low = edge(band);
            let high = edge(band + 1);
            let middle = (low * high).sqrt();
            let decibels = 20.0 * self.amplitude(low / hz_per_bin, high / hz_per_bin).log10();
            *loudness = decibels + TILT_DB_PER_OCTAVE * (middle / 1000.0).log2();
        }

        // Quiet and loud music should both fill the picture, so the top follows the loudness:
        // quickly up, slowly down.
        let loudest = loudness.iter().copied().fold(f32::MIN, f32::max);
        let speed = if loudest > self.ceiling { 0.25 } else { 6.0 };
        self.ceiling = approach(self.ceiling, loudest, elapsed, speed).max(QUIETEST_CEILING_DB);

        let sound = &mut self.sound;
        let mut bass = 0.0;
        for (band, value) in sound.bands.iter_mut().enumerate() {
            let target = 1.0 + (loudness[band] - self.ceiling) / RANGE_DB;
            let target = target.clamp(0.0, 1.0);
            if band < BANDS / 8 {
                bass += target / (BANDS / 8) as f32;
            }
            let target = target.powf(1.0 / self.sensitivity);
            let speed = if target > *value { RISE } else { FALL };
            *value = approach(*value, target, elapsed, speed * self.smoothness);
            if *value < 0.002 {
                *value = 0.0;
            }
        }
        sound.level = sound.bands.iter().sum::<f32>() / BANDS as f32;

        self.since_beat += elapsed;
        sound.beat = bass > 0.35 && bass > self.bass_average * 1.18 && self.since_beat > 0.22;
        if sound.beat {
            self.since_beat = 0.0;
            sound.pulse = 1.0;
        } else {
            sound.pulse = approach(sound.pulse, 0.0, elapsed, 0.16);
        }
        if sound.pulse < 0.005 {
            sound.pulse = 0.0;
        }
        self.bass_average = approach(self.bass_average, bass, elapsed, 0.35);
    }

    /// The loudest tone between two positions in the spectrum.
    fn amplitude(&self, low: f32, high: f32) -> f32 {
        // A bell-shaped window halves the amplitude, and half of the energy is in the mirrored part.
        let scale = 4.0 / WINDOW as f32;
        let at = |position: f32| {
            let last = self.output.len() - 1;
            let index = (position as usize).min(last);
            let next = (index + 1).min(last);
            let part = position.fract();
            self.output[index].norm() * (1.0 - part) + self.output[next].norm() * part
        };
        // Low ranges are narrower than one step of the spectrum, so values in between are needed.
        let inside = (low.ceil() as usize)..=(high.floor() as usize);
        let edges = at(low).max(at(high));
        let loudest = inside.fold(edges, |loudest, index| loudest.max(at(index as f32)));
        (loudest * scale).max(1e-7)
    }
}

impl Sound {
    /// Nothing is moving, so the picture does not have to be redrawn.
    pub fn is_silent(&self) -> bool {
        self.pulse == 0.0 && self.bands.iter().all(|band| *band == 0.0)
    }

    /// The loudest band in a part of the spectrum. 0 is the lowest tone, 1 is the highest.
    pub fn loudest(&self, from: f32, to: f32) -> f32 {
        let first = ((from * BANDS as f32) as usize).min(BANDS - 1);
        let last = ((to * BANDS as f32).ceil() as usize).clamp(first + 1, BANDS);
        self.bands[first..last].iter().copied().fold(0.0, f32::max)
    }

    pub fn average(&self, from: f32, to: f32) -> f32 {
        let first = ((from * BANDS as f32) as usize).min(BANDS - 1);
        let last = ((to * BANDS as f32) as usize).clamp(first + 1, BANDS);
        self.bands[first..last].iter().sum::<f32>() / (last - first) as f32
    }
}

/// The frequency where a band starts. Bands cover equal musical intervals.
fn edge(band: usize) -> f32 {
    LOWEST * (HIGHEST / LOWEST).powf(band as f32 / BANDS as f32)
}

/// Moves a value towards the target at a speed that does not depend on the frame rate.
pub fn approach(value: f32, target: f32, elapsed: f32, time: f32) -> f32 {
    target + (value - target) * (-elapsed / time).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn play(analyzer: &mut Analyzer, seconds: f32, sound: impl Fn(f32) -> f32) {
        let frames = (seconds * 60.0) as usize;
        for frame in 0..frames {
            let samples: Vec<f32> = (0..WINDOW)
                .map(|index| sound((frame * RATE as usize / 60 + index) as f32 / RATE as f32))
                .collect();
            analyzer.update(&samples, RATE, 1.0 / 60.0);
        }
    }

    fn tone(frequency: f32) -> impl Fn(f32) -> f32 {
        move |time| 0.5 * (std::f32::consts::TAU * (frequency * time).fract()).sin()
    }

    #[test]
    fn a_tone_lights_its_own_band() {
        for frequency in [60.0, 250.0, 1000.0, 8000.0] {
            let mut analyzer = Analyzer::new();
            play(&mut analyzer, 1.0, tone(frequency));
            let bands = &analyzer.sound.bands;
            let loudest = (0..BANDS)
                .max_by(|a, b| bands[*a].total_cmp(&bands[*b]))
                .unwrap();
            assert!(bands[loudest] > 0.9, "{frequency}: {}", bands[loudest]);
            let distance = (edge(loudest) / frequency).log2().abs();
            assert!(distance < 0.3, "{frequency} is shown at {}", edge(loudest));
            let far = if frequency < 500.0 { BANDS - 1 } else { 0 };
            assert!(bands[far] < 0.1, "{frequency} spreads: {}", bands[far]);
        }
    }

    #[test]
    fn quiet_and_loud_music_look_alike() {
        let height = |volume: f32| {
            let mut analyzer = Analyzer::new();
            play(&mut analyzer, 3.0, |time| volume * tone(1000.0)(time));
            analyzer.sound.loudest(0.0, 1.0)
        };
        assert!((height(1.0) - height(0.05)).abs() < 0.1);
        // Noise of a silent sound card stays invisible.
        assert!(height(0.00005) < 0.1);
    }

    #[test]
    fn sensitivity_changes_quiet_tones() {
        let average = |sensitivity: f32| {
            let mut analyzer = Analyzer::new();
            analyzer.sensitivity = sensitivity;
            let sound = |time| tone(1000.0)(time) + 0.05 * tone(4000.0)(time);
            play(&mut analyzer, 1.0, sound);
            assert!(analyzer.sound.loudest(0.0, 1.0) > 0.9);
            analyzer.sound.level
        };
        let [low, usual, high] = [0.5, 1.0, 2.0].map(average);
        assert!(low * 1.1 < usual && usual * 1.1 < high);
    }

    #[test]
    fn settles_after_the_music_stops() {
        let mut analyzer = Analyzer::new();
        play(&mut analyzer, 1.0, tone(100.0));
        assert!(!analyzer.sound.is_silent());
        play(&mut analyzer, 3.0, |_| 0.0);
        assert!(analyzer.sound.is_silent());
    }

    #[test]
    fn counts_beats() {
        let mut analyzer = Analyzer::new();
        let mut samples = vec![0.0; WINDOW];
        let mut beats = 0;
        for frame in 0..600 {
            let time = f64::from(frame) / 60.0;
            crate::audio::demo(&mut samples, RATE, time);
            analyzer.update(&samples, RATE, 1.0 / 60.0);
            beats += usize::from(analyzer.sound.beat);
        }
        // Ten seconds at 120 beats per minute.
        assert!((18..=22).contains(&beats), "{beats} beats");
    }

    #[test]
    fn bands_follow_each_other() {
        assert!((edge(0) - LOWEST).abs() < 0.01);
        assert!((edge(BANDS) - HIGHEST).abs() < 1.0);
        assert!((0..BANDS).all(|band| edge(band) < edge(band + 1)));
    }
}
