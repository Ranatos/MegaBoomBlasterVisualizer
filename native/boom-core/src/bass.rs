//! Bass-only motion. Detection uses linear FFT energy before any display gain.
use crate::{dynamics, follow, AudioFrame, Settings};
use std::f32::consts::TAU;

pub(crate) struct BassMotion {
    pub dots: [f32; 11],
    pub kicks: u32,
    fast: f32,
    baseline: f32,
    crest: f32,
    armed: bool,
    cooldown: f32,
    envelope: f32,
    impulse: f32,
    phase: f32,
}
impl Default for BassMotion {
    fn default() -> Self {
        Self {
            dots: [0.; 11],
            kicks: 0,
            fast: 0.,
            baseline: 0.,
            crest: 0.,
            armed: true,
            cooldown: 0.,
            envelope: 0.,
            impulse: 0.,
            phase: 0.,
        }
    }
}
impl BassMotion {
    pub fn step(&mut self, audio: &AudioFrame, settings: &Settings, dt: f32) {
        let low = settings.low_hz.max(20.);
        let high = settings.high_hz.max(low + 20.);
        let mut bass_power = 0.;
        let mut bass_width = 0.;
        let mut total_power = 0.;
        let mut weighted_hz = 0.;
        for k in 1..512 {
            let hz = k as f32 * audio.bin_hz;
            let left = (hz - audio.bin_hz / 2.).max(20.);
            let right = (hz + audio.bin_hz / 2.).min(16000.);
            let width = (right - left).max(0.);
            let power = audio.linear_magnitudes[k].powi(2);
            total_power += power * width;
            let overlap = (right.min(high) - left.max(low)).max(0.);
            bass_power += power * overlap;
            bass_width += overlap;
            weighted_hz += power * overlap * hz;
        }
        let bass = if bass_width > 0. {
            (bass_power / bass_width).sqrt()
        } else {
            0.
        };
        let share = if total_power > 0. {
            bass_power / total_power
        } else {
            0.
        };
        let previous_fast = self.fast;
        self.fast = follow(
            self.fast,
            bass,
            dt,
            if bass > self.fast { 0.010 } else { 0.060 },
        );
        self.cooldown = (self.cooldown - dt).max(0.);
        self.crest = self.crest.max(self.fast);
        // A meaningful dip must re-arm detection. Steady notes/FFT phase ripple do not.
        if self.fast < 0.003 || self.fast < self.crest * 0.70 {
            self.armed = true;
            self.crest = self.fast;
        }
        let frequency = if bass_power > 0. {
            weighted_hz / bass_power
        } else {
            80.
        };
        let depth = if settings.depth_weight {
            (80. / frequency.max(30.)).sqrt().clamp(0.65, 1.6)
        } else {
            1.
        };
        let bass_present = bass >= 0.003 && share >= 0.08;
        let visual_level = if bass_present {
            (dynamics::display_level(bass)
                * dynamics::sensitivity(settings.sensitivity_db)
                * settings.gain
                * depth)
                .clamp(0., 1.)
        } else {
            0.
        };
        let onset = self.armed
            && self.cooldown <= 0.
            && share >= 0.15
            && self.fast >= 0.006
            && self.fast > previous_fast + 0.01 * dt
            && self.fast > self.baseline * settings.trigger_ratio.clamp(1.05, 4.) + 0.003;
        if onset {
            self.kicks = self.kicks.saturating_add(1);
            self.armed = false;
            self.cooldown = 0.140;
            self.crest = self.fast;
            self.impulse = self.impulse.max(visual_level);
            if settings.lower_mode == 0 {
                self.phase = 0.;
            }
        }
        self.baseline = follow(self.baseline, bass, dt, 0.250);
        self.envelope = follow(
            self.envelope,
            visual_level,
            dt,
            if visual_level > self.envelope {
                0.020
            } else {
                0.160
            },
        );
        self.impulse *= (-dt / settings.ring_decay.max(0.02)).exp();
        if self.impulse < 0.002 {
            self.impulse = 0.;
        }
        if self.envelope < 0.002 {
            self.envelope = 0.;
        }
        self.phase = (self.phase + TAU * settings.ring_hz * dt) % TAU;
        let amplitude = if settings.lower_mode == 1 {
            self.envelope
        } else {
            self.impulse
        };
        for (i, dot) in self.dots.iter_mut().enumerate() {
            // A complete, travelling sine, with both positive and negative lobes.
            *dot = amplitude * (TAU * i as f32 / 10. - self.phase).sin();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthesize PCM and a 1024-point FFT, quantized like the 8-bit Android capture.
    // Off-bin tones include spectral leakage; ideal isolated bins would miss that bug.
    fn spectrum(tones: &[(f32, f32)], sample_offset: usize) -> AudioFrame {
        const N: usize = 1024;
        let mut re = [0f32; N];
        let mut im = [0f32; N];
        for (i, sample) in re.iter_mut().enumerate() {
            let time = (sample_offset + i) as f32 / 44100.;
            let value: f32 = tones
                .iter()
                .map(|(hz, amplitude)| amplitude * (TAU * hz * time).sin())
                .sum();
            *sample = (value.clamp(-1., 1.) * 127.).round() / 127.;
        }
        let mut j = 0;
        for i in 1..N {
            let mut bit = N >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j ^= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut length = 2;
        while length <= N {
            for start in (0..N).step_by(length) {
                for k in 0..length / 2 {
                    let angle = -TAU * k as f32 / length as f32;
                    let (sin, cos) = angle.sin_cos();
                    let a = start + k;
                    let b = a + length / 2;
                    let tr = re[b] * cos - im[b] * sin;
                    let ti = re[b] * sin + im[b] * cos;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            length *= 2;
        }
        let mut audio = AudioFrame::default();
        for k in 1..512 {
            let r = (re[k] * 128. / N as f32).round().clamp(-128., 127.);
            let i = (im[k] * 128. / N as f32).round().clamp(-128., 127.);
            let linear = (r.hypot(i) - 1.2).max(0.) * 0.45 / dynamics::FFT_REFERENCE;
            audio.linear_magnitudes[k] = linear;
            audio.magnitudes[k] = dynamics::display_level(linear);
        }
        audio
    }

    #[test]
    fn envelope_is_a_moving_full_sine_and_silence_stops_it() {
        let settings = Settings {
            lower_mode: 1,
            ..Settings::default()
        };
        let mut motion = BassMotion::default();
        let audio = spectrum(&[(55., 0.65)], 0);
        for _ in 0..30 {
            motion.step(&audio, &settings, 1. / 60.);
        }
        let first = motion.dots;
        assert!(first.iter().any(|v| *v > 0.1));
        assert!(first.iter().any(|v| *v < -0.1)); // A half-sine dome cannot pass.
        for _ in 0..3 {
            motion.step(&audio, &settings, 1. / 60.);
        }
        assert!(
            first
                .iter()
                .zip(motion.dots)
                .map(|(a, b)| (a - b).abs())
                .sum::<f32>()
                > 0.2
        );
        for _ in 0..300 {
            motion.step(&AudioFrame::default(), &settings, 1. / 60.);
        }
        assert!(motion.dots.iter().all(|v| *v == 0.));
    }
    #[test]
    fn held_subbass_triggers_once_despite_phase_and_small_level_ripple() {
        let mut motion = BassMotion::default();
        let settings = Settings::default();
        for frame in 0..180 {
            let time = frame as f32 / 60.;
            let amplitude = 0.6 * (1. + 0.06 * (TAU * 3. * time).sin());
            let audio = spectrum(&[(45., amplitude)], frame * 735);
            motion.step(&audio, &settings, 1. / 60.);
        }
        assert_eq!(motion.kicks, 1);
    }
    #[test]
    fn distinct_kicks_are_time_locked_at_30_60_and_120_fps() {
        for fps in [30usize, 60, 120] {
            let mut motion = BassMotion::default();
            let settings = Settings::default();
            let mut audio = AudioFrame::default();
            let mut detected = Vec::new();
            let mut previous = 0;
            for frame in 0..fps * 5 / 2 {
                let time = frame as f32 / fps as f32;
                if frame % (fps / 30) == 0 {
                    let age = time % 0.5;
                    let amplitude = if age < 0.3 {
                        0.85 * (-age / 0.075).exp()
                    } else {
                        0.
                    };
                    audio = spectrum(&[(55., amplitude)], (time * 44100.) as usize);
                }
                motion.step(&audio, &settings, 1. / fps as f32);
                if motion.kicks != previous {
                    detected.push(time);
                    previous = motion.kicks;
                }
            }
            assert_eq!(detected.len(), 5, "fps={fps}, events={detected:?}");
            for (note, time) in detected.iter().enumerate() {
                assert!(
                    (*time - note as f32 * 0.5).abs() <= 0.05,
                    "fps={fps}, events={detected:?}"
                );
            }
        }
    }
    #[test]
    fn higher_tone_bursts_do_not_trigger_even_with_maximum_visual_gain() {
        let settings = Settings {
            sensitivity_db: 24.,
            gain: 4.,
            trigger_ratio: 1.1,
            ..Settings::default()
        };
        for hz in [220., 523.25, 1000., 4000., 8000.] {
            let mut motion = BassMotion::default();
            for frame in 0..90 {
                let amplitude = if frame % 30 < 8 { 0.9 } else { 0. };
                let audio = spectrum(&[(hz, amplitude)], frame * 735);
                motion.step(&audio, &settings, 1. / 60.);
            }
            assert_eq!(motion.kicks, 0, "false bass onset at {hz} Hz");
        }
    }
    #[test]
    fn treble_bursts_over_steady_bass_do_not_retrigger_it() {
        let mut motion = BassMotion::default();
        for frame in 0..180 {
            let high = if frame % 30 < 6 { 0.55 } else { 0. };
            let audio = spectrum(&[(55., 0.35), (1700., high)], frame * 735);
            motion.step(&audio, &Settings::default(), 1. / 60.);
        }
        assert_eq!(motion.kicks, 1);
    }
    #[test]
    fn sensitivity_changes_amplitude_but_not_which_bass_notes_trigger() {
        let mut quiet = BassMotion::default();
        let mut loud = BassMotion::default();
        let a = Settings {
            sensitivity_db: -12.,
            ..Settings::default()
        };
        let b = Settings {
            sensitivity_db: 24.,
            ..a
        };
        for frame in 0..120 {
            let amplitude = if frame % 30 < 5 { 0.7 } else { 0. };
            let audio = spectrum(&[(65., amplitude)], frame * 735);
            quiet.step(&audio, &a, 1. / 60.);
            loud.step(&audio, &b, 1. / 60.);
            assert_eq!(quiet.kicks, loud.kicks);
        }
        assert_eq!(quiet.kicks, 4);
    }
}
