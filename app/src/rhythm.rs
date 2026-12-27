//! Finds the beat of whatever is sounding. Of the sound it only keeps how much louder it gets at every
//! hundredth of a second, for a few seconds.

/// Hundredths of a second that it remembers.
const MEMORY: usize = 800;
/// It needs this many to say anything.
const ENOUGH: usize = 300;
/// It thinks again this often.
const PAUSE: usize = 50;
/// How long a beat can be, in hundredths of a second: from 180 to 70 a minute.
const FASTEST: f32 = 33.0;
const SLOWEST: f32 = 86.0;
const PRECISION: f32 = 0.25;
/// Between a tempo and its double, people tap to the one that is closer to this.
const NATURAL: f32 = 52.0;
/// How much better than the tempo it is following another one has to be.
const LOYALTY: f32 = 1.3;
/// Less regular than this, it is not music to dance to.
const REGULAR: f32 = 0.06;

pub struct Rhythm {
    /// How much of the sound gets through each of the two filters that split it in three.
    cuts: [f32; 2],
    lows: [f32; 2],
    per_step: usize,
    heard: usize,
    energy: [f32; 3],
    level: [f32; 3],
    /// The latest at the end.
    rises: Vec<f32>,
    until_thinking: usize,
    /// How long the beat is and how far the next one is, in steps.
    beat: Option<(f32, f32)>,
}

impl Rhythm {
    pub fn new(rate: u32) -> Self {
        let cut = |hertz: f32| 1.0 - (-std::f32::consts::TAU * hertz / rate as f32).exp();
        Self {
            cuts: [cut(150.0), cut(2500.0)],
            lows: [0.0; 2],
            per_step: (rate as usize / 100).max(1),
            heard: 0,
            energy: [0.0; 3],
            level: [0.0; 3],
            rises: Vec::with_capacity(MEMORY * 2),
            until_thinking: ENOUGH,
            beat: None,
        }
    }

    /// Takes in some sound and says whether a beat has fallen in it.
    pub fn hear(&mut self, samples: &[f32], channels: usize) -> bool {
        let mut has_fallen = false;
        for frame in samples.chunks_exact(channels.max(1)) {
            let sound = frame.iter().take(2).sum::<f32>() / frame.len().min(2) as f32;
            for (low, cut) in self.lows.iter_mut().zip(self.cuts) {
                *low += (sound - *low) * cut;
            }
            let bands = [self.lows[0], self.lows[1] - self.lows[0], sound - self.lows[1]];
            for (energy, band) in self.energy.iter_mut().zip(bands) {
                *energy += band * band;
            }
            self.heard += 1;
            if self.heard == self.per_step {
                self.heard = 0;
                has_fallen |= self.step();
            }
        }
        has_fallen
    }

    /// Another hundredth of a second has gone by.
    fn step(&mut self) -> bool {
        let mut rise = 0.0;
        // The bass counts the most.
        for (i, weight) in [1.0, 0.6, 0.5].into_iter().enumerate() {
            let level = (1.0 + 1e4 * self.energy[i] / self.per_step as f32).ln();
            rise += (level - self.level[i]).max(0.0) * weight;
            self.level[i] = level;
            self.energy[i] = 0.0;
        }
        if self.rises.len() == MEMORY * 2 {
            self.rises.drain(..MEMORY);
        }
        self.rises.push(rise);
        self.until_thinking -= 1;
        if self.until_thinking == 0 {
            self.until_thinking = PAUSE;
            self.think();
        }
        let Some((length, next)) = &mut self.beat else { return false };
        *next -= 1.0;
        let has_fallen = *next <= 0.0;
        if has_fallen {
            *next += *length;
        }
        has_fallen
    }

    fn think(&mut self) {
        let recent = &self.rises[self.rises.len().saturating_sub(MEMORY)..];
        let mean = recent.iter().sum::<f32>() / recent.len() as f32;
        // Smoothed a little: nobody plays to the hundredth of a second.
        let at = |i: usize| recent.get(i).copied().unwrap_or(mean) - mean;
        let rises: Vec<f32> = (0..recent.len())
            .map(|i| (at(i.wrapping_sub(1)) + 2.0 * at(i) + at(i + 1)) / 4.0)
            .collect();
        let Some(length) = length_of(&rises, self.beat.map(|(length, _)| length)) else {
            self.beat = None;
            return;
        };
        let next = length - since_last(&rises, length);
        self.beat = Some(match self.beat {
            // It gets closer little by little, without a jump.
            Some((before, expected)) if (before - length).abs() < before * 0.06 => {
                let off = (next - expected + length / 2.0).rem_euclid(length) - length / 2.0;
                (before + (length - before) * 0.5, expected + off * 0.5)
            }
            _ => (length, next),
        });
    }
}

/// How alike the sound is to itself some time before. `lag` may fall between two steps.
fn likeness(rises: &[f32], lag: f32) -> f32 {
    let (whole, part) = (lag as usize, lag.fract());
    if whole + 1 >= rises.len() {
        return 0.0;
    }
    let pairs = rises[whole + 1..].iter().zip(rises[1..].iter().zip(rises));
    let count = (rises.len() - whole - 1) as f32;
    pairs.map(|(now, (near, far))| now * (near * (1.0 - part) + far * part)).sum::<f32>() / count
}

/// The length of the beat, if there is one. It does not change its mind about `current` for a trifle.
fn length_of(rises: &[f32], current: Option<f32>) -> Option<f32> {
    let score = |length: f32| {
        // A real one shows after two, three and four beats as well.
        let regular =
            (1..=4).map(|times| likeness(rises, length * times as f32)).sum::<f32>() / 4.0;
        let octaves = (length / NATURAL).log2();
        let is_current = current.is_some_and(|it| (it - length).abs() < it * 0.03);
        regular * (-0.5 * (octaves / 0.8).powi(2)).exp() * if is_current { LOYALTY } else { 1.0 }
    };
    let steps = ((SLOWEST - FASTEST) / PRECISION) as usize;
    let lengths = (0..=steps).map(|i| FASTEST + i as f32 * PRECISION);
    let (best, length) =
        lengths.map(|length| (score(length), length)).max_by(|a, b| a.0.total_cmp(&b.0))?;
    let power = likeness(rises, 0.0);
    (power > 1e-6 && best > power * REGULAR).then_some(length)
}

/// How long ago the last beat fell, in steps.
fn since_last(rises: &[f32], length: f32) -> f32 {
    let score = |ago: usize| {
        let beats = (0..8).map(|times| (times, ago + (length * times as f32).round() as usize));
        let heard = beats.map_while(|(times, back)| {
            Some(rises[rises.len().checked_sub(1 + back)?] * 0.9f32.powi(times))
        });
        heard.sum::<f32>()
    };
    (0..length as usize).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap_or(0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// Drums and bass at some tempo, and a quieter drum in between. Both ears hear the same.
    fn song(bpm: f32, seconds: u32) -> Vec<f32> {
        let beat = 60.0 / bpm;
        let sound = |i: u32| {
            let t = i as f32 / RATE as f32;
            let since = t % beat;
            let kick = (std::f32::consts::TAU * 55.0 * since).sin() * (-since * 12.0).exp();
            let half = (t + beat / 2.0) % beat;
            let hat = (std::f32::consts::TAU * 6000.0 * half).sin() * (-half * 60.0).exp() * 0.2;
            let bass = (std::f32::consts::TAU * 82.0 * t).sin() * 0.15;
            kick * 0.7 + hat + bass
        };
        (0..RATE * seconds).map(sound).flat_map(|it| [it, it]).collect()
    }

    /// When the beats fall, in seconds.
    fn beats(rhythm: &mut Rhythm, samples: &[f32]) -> Vec<f32> {
        let chunks = samples.chunks(RATE as usize / 100 * 2).enumerate();
        chunks.filter_map(|(i, chunk)| rhythm.hear(chunk, 2).then_some(i as f32 / 100.0)).collect()
    }

    #[test]
    fn follows_songs_of_any_tempo() {
        for bpm in [78.0, 95.0, 112.0, 128.0, 150.0] {
            let length = 60.0 / bpm;
            let found = beats(&mut Rhythm::new(RATE), &song(bpm, 20));
            let late: Vec<f32> = found.into_iter().filter(|at| *at > 8.0).collect();
            assert!(late.len() as f32 > 10.0 / length, "{bpm}: only {} beats", late.len());
            for at in &late {
                let off = (at + length / 2.0) % length - length / 2.0;
                assert!(off.abs() < 0.07, "{bpm}: a beat {off} s away from the drum");
            }
        }
    }

    #[test]
    fn hears_no_beat_in_silence_nor_in_a_steady_noise() {
        assert!(beats(&mut Rhythm::new(RATE), &vec![0.0; RATE as usize * 20]).is_empty());
        let hum: Vec<f32> = (0..RATE * 20).map(|i| (i as f32 * 0.02).sin() * 0.5).collect();
        assert!(beats(&mut Rhythm::new(RATE), &hum).len() < 5);
    }

    #[test]
    fn changes_along_with_the_song() {
        let mut rhythm = Rhythm::new(RATE);
        beats(&mut rhythm, &song(90.0, 15));
        let found = beats(&mut rhythm, &song(125.0, 25));
        let late: Vec<f32> = found.into_iter().filter(|at| *at > 15.0).collect();
        let length = (late[late.len() - 1] - late[0]) / (late.len() - 1) as f32;
        assert!((length - 0.48).abs() < 0.02, "a beat every {length} s");
    }

    #[test]
    fn makes_do_with_one_channel_or_many() {
        let mono: Vec<f32> = song(120.0, 15).chunks(2).map(|both| both[0]).collect();
        let many: Vec<f32> = mono.iter().flat_map(|it| [*it, *it, 0.0, 0.0, 0.0, 0.0]).collect();
        let count = |samples: &[f32], channels| {
            let mut rhythm = Rhythm::new(RATE);
            samples.chunks(480 * channels).filter(|chunk| rhythm.hear(chunk, channels)).count()
        };
        assert!(count(&mono, 1) > 15);
        assert_eq!(count(&mono, 1), count(&many, 6));
    }
}
