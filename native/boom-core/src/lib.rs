//! Portable audio/display engine. Android/JNI lives in boom-android, not in this crate.
use std::f32::consts::PI;
mod dynamics;
mod font;
pub mod scene;
pub const FRAME_PACKET_LEN: usize = 1111;

#[derive(Clone, Copy)]
pub struct Settings {
    pub layout: u8,
    pub smoothing: u8,
    pub attack: f32,
    pub release: f32,
    pub lower_mode: u8,
    pub low_hz: f32,
    pub high_hz: f32,
    pub gain: f32,
    pub volume_mode: u8,
    pub trigger_ratio: f32,
    pub ring_decay: f32,
    pub depth_weight: bool,
    pub ring_hz: f32,
    pub sensitivity_db: f32,
    pub band_balance: f32,
    pub master_gain_db: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            layout: 2,
            smoothing: 0,
            attack: 0.020,
            release: 0.160,
            lower_mode: 0,
            low_hz: 35.,
            high_hz: 160.,
            gain: 1.8,
            volume_mode: 2,
            trigger_ratio: 1.5,
            ring_decay: 0.25,
            depth_weight: false,
            ring_hz: 4.,
            sensitivity_db: 0.,
            band_balance: 0.,
            master_gain_db: 0.,
        }
    }
}
pub struct AudioFrame {
    /// Log-compressed magnitudes for the existing spectrum/bass presentation.
    pub magnitudes: [f32; 512],
    /// Linear FFT amplitudes before display compression/limiting; same bin layout.
    pub linear_magnitudes: [f32; 512],
    pub wave: [f32; 64],
    pub bin_hz: f32,
}
impl Default for AudioFrame {
    fn default() -> Self {
        Self {
            magnitudes: [0.; 512],
            linear_magnitudes: [0.; 512],
            wave: [0.; 64],
            bin_hz: 44100. / 1024.,
        }
    }
}

pub struct Engine {
    pub levels: [f32; 12],
    pub peaks: [f32; 12],
    pub dots: [f32; 11],
    pub meter: f32,
    pub meter_peak: f32,
    pub kicks: u32,
    bands: [f32; 12],
    held: [f32; 12],
    holds: [f32; 12],
    average: f32,
    previous: f32,
    bass_envelope: f32,
    amplitude: f32,
    phase: f32,
    cooldown: f32,
    frequency: f32,
    master_held: f32,
    master_hold: f32,
}
impl Default for Engine {
    fn default() -> Self {
        Self {
            levels: [0.; 12],
            peaks: [0.; 12],
            dots: [0.; 11],
            meter: 0.,
            meter_peak: 0.,
            kicks: 0,
            bands: [0.; 12],
            held: [0.; 12],
            holds: [0.; 12],
            average: 0.,
            previous: 0.,
            bass_envelope: 0.,
            amplitude: 0.,
            phase: 0.,
            cooldown: 0.,
            frequency: 80.,
            master_held: 0.,
            master_hold: 0.,
        }
    }
}
pub fn follow(value: f32, target: f32, dt: f32, tau: f32) -> f32 {
    value + (target - value) * (-(-dt / tau.max(0.001)).exp_m1())
}

// Shared peak-hold behavior for the spectrum and master: 180 ms hold, then
// 0.65 display units/second. Account for partial hold expiry independently of FPS.
fn track_peak(value: f32, held: &mut f32, hold: &mut f32, dt: f32) {
    if value >= *held {
        *held = value;
        *hold = 0.18;
    } else {
        let fall_dt = (dt - *hold).max(0.);
        *hold = (*hold - dt).max(0.);
        *held = (*held - 0.65 * fall_dt).max(value);
    }
}

impl Engine {
    pub fn step(&mut self, a: &AudioFrame, s: &Settings, dt: f32) {
        let dt = dt.clamp(0.0001, 0.1);
        let visual_gain = dynamics::sensitivity(s.sensitivity_db);
        let count = if s.layout == 0 { 12 } else { 6 };
        let (attack, release) = match s.smoothing {
            1 => (0.05, 0.30),
            2 => (s.attack, s.release),
            _ => (0.02, 0.16),
        };
        let mut master_energy = 0.;
        let mut master_bandwidth = 0.;
        for i in 0..count {
            let lo = 60. * (16000f32 / 60.).powf(i as f32 / count as f32);
            let hi = 60. * (16000f32 / 60.).powf((i + 1) as f32 / count as f32);
            let start = ((lo / a.bin_hz - 0.5).max(1.)) as usize;
            let end = ((hi / a.bin_hz + 0.5) as usize).min(511);
            let mut energy = 0.;
            let mut linear_energy = 0.;
            let mut weight = 0.;
            for k in start..=end {
                let overlap = (hi.min((k as f32 + 0.5) * a.bin_hz)
                    - lo.max((k as f32 - 0.5) * a.bin_hz))
                .max(0.);
                energy += a.magnitudes[k].powi(2) * overlap;
                linear_energy += a.linear_magnitudes[k].powi(2) * overlap;
                weight += overlap;
            }
            let target = if weight > 0. {
                (energy / weight).sqrt().clamp(0., 1.)
            } else {
                0.
            };
            let processed = dynamics::band_level(target, visual_gain, s.band_balance);
            // Express the displayed band's change as a virtual linear amplitude gain.
            // This preserves the spectrum's existing control response without treating
            // log-compressed heights as physical energy. No actual audio is modified.
            let before = dynamics::display_amplitude(target);
            let virtual_gain = if before > 0.0000001 {
                dynamics::display_amplitude(processed) / before
            } else {
                0.
            };
            if weight > 0. {
                let processed_energy = linear_energy * virtual_gain.powi(2);
                master_energy += processed_energy;
                master_bandwidth += weight;
            }
            let target = processed;
            self.bands[i] = if s.smoothing == 3 {
                target
            } else {
                follow(
                    self.bands[i],
                    target,
                    dt,
                    if target > self.bands[i] {
                        attack
                    } else {
                        release
                    },
                )
            };
            track_peak(self.bands[i], &mut self.held[i], &mut self.holds[i], dt);
        }
        // Frequency-width-weighted RMS of the virtually processed linear spectrum.
        // Fixed bandwidth normalization: no content-dependent auto gain, no duplicate
        // energy from mirrored columns. This is a relative display level, not dBFS.
        let master_gain = dynamics::sensitivity(s.master_gain_db.clamp(-12., 12.));
        let master_target = if master_bandwidth > 0. {
            (master_energy / master_bandwidth).sqrt() * master_gain
        } else {
            0.
        };
        let target = dynamics::display_level(master_target);
        // Use the same display-domain smoothing as the frequency bars, including Off.
        self.meter = if s.smoothing == 3 {
            target
        } else {
            follow(
                self.meter,
                target,
                dt,
                if target > self.meter { attack } else { release },
            )
        };
        // Hold only levels reached by this master itself, never a separate band maximum.
        track_peak(self.meter, &mut self.master_held, &mut self.master_hold, dt);
        self.meter_peak = self.master_held;
        for i in 0..12 {
            let j = match s.layout {
                1 => {
                    if i < 6 {
                        5 - i
                    } else {
                        i - 6
                    }
                }
                2 => {
                    if i < 6 {
                        i
                    } else {
                        11 - i
                    }
                }
                _ => i,
            };
            self.levels[i] = self.bands[j];
            self.peaks[i] = self.held[j];
        }
        let mut energy = 0.;
        let mut weighted = 0.;
        let mut count = 0;
        for k in 1..512 {
            let hz = k as f32 * a.bin_hz;
            if hz >= s.low_hz && hz <= s.high_hz {
                let power = a.magnitudes[k].powi(2);
                energy += power;
                weighted += power * hz;
                count += 1;
            }
        }
        let bass = if count > 0 {
            (energy / count as f32).sqrt()
        } else {
            0.
        };
        let bass = bass * visual_gain;
        self.cooldown = (self.cooldown - dt).max(0.);
        if bass > 0.035
            && bass > self.average * s.trigger_ratio + 0.015
            && bass > self.previous + 0.012
            && self.cooldown == 0.
        {
            self.frequency = if energy > 0. { weighted / energy } else { 80. };
            let depth = if s.depth_weight {
                (80. / self.frequency.max(30.)).sqrt().clamp(0.65, 1.6)
            } else {
                1.
            };
            self.amplitude = self.amplitude.max((bass * s.gain * depth).clamp(0., 1.));
            self.phase = 0.;
            self.cooldown = 0.1;
            self.kicks += 1;
        }
        self.average = follow(self.average, bass, dt, 0.25);
        self.previous = bass;
        let target = (bass * s.gain).clamp(0., 1.);
        self.bass_envelope = follow(
            self.bass_envelope,
            target,
            dt,
            if target > self.bass_envelope {
                0.015
            } else {
                0.12
            },
        );
        self.amplitude *= (-dt / s.ring_decay.max(0.02)).exp();
        if self.amplitude < 0.002 {
            self.amplitude = 0.;
        }
        self.phase = (self.phase + 2. * PI * s.ring_hz * dt) % (2. * PI);
        for i in 0..11 {
            let x = i as f32 / 10.;
            self.dots[i] = match s.lower_mode {
                1 => self.bass_envelope * (PI * x).sin(),
                2 => {
                    let start = i * 64 / 11;
                    let end = (i + 1) * 64 / 11;
                    (a.wave[start..end].iter().sum::<f32>() / (end - start) as f32
                        * s.gain
                        * visual_gain)
                        .clamp(-1., 1.)
                }
                _ => {
                    self.amplitude
                        * (x * 2. * PI * (0.9 + self.frequency / 220.) - self.phase).sin()
                }
            };
        }
    }
}

struct NativeState {
    engine: Engine,
    audio: AudioFrame,
    scene: scene::Scene,
    last_sequence: f32,
    time: f32,
    last_layout: u8,
    last_mode: u8,
    last_demo: bool,
}
#[no_mangle]
pub extern "C" fn boom_create() -> *mut std::ffi::c_void {
    Box::into_raw(Box::new(NativeState {
        engine: Engine::default(),
        audio: AudioFrame::default(),
        scene: scene::Scene::new(),
        last_sequence: -1.,
        time: 0.,
        last_layout: 2,
        last_mode: 0,
        last_demo: false,
    }))
    .cast()
}
#[no_mangle]
pub unsafe extern "C" fn boom_destroy(p: *mut std::ffi::c_void) {
    if !p.is_null() {
        drop(Box::from_raw(p.cast::<NativeState>()));
    }
}
#[no_mangle]
pub unsafe extern "C" fn boom_buffer(p: *mut std::ffi::c_void) -> *const f32 {
    (*p.cast::<NativeState>()).scene.buffer.as_ptr()
}
#[no_mangle]
pub extern "C" fn boom_capacity() -> usize {
    scene::CAPACITY
}
#[no_mangle]
pub unsafe extern "C" fn boom_frame(p: *mut std::ffi::c_void, packet: *const f32, dt: f32) -> i32 {
    let st = &mut *p.cast::<NativeState>();
    let v = std::slice::from_raw_parts(packet, FRAME_PACKET_LEN);
    let c = &v[1092..];
    let settings = Settings {
        volume_mode: c[15].clamp(0., 2.) as u8,
        layout: c[0].clamp(0., 2.) as u8,
        smoothing: c[1].clamp(0., 3.) as u8,
        attack: c[2] / 1000.,
        release: c[3] / 1000.,
        lower_mode: c[4].clamp(0., 2.) as u8,
        low_hz: c[5].max(20.),
        high_hz: c[6].max(c[5] + 20.),
        gain: c[7].clamp(0.1, 5.),
        trigger_ratio: c[8].clamp(1.05, 4.),
        ring_decay: c[9] / 1000.,
        depth_weight: c[10] > 0.5,
        ring_hz: c[11].clamp(1., 10.),
        sensitivity_db: c[16].clamp(-12., 24.),
        band_balance: (c[17] / 100.).clamp(0., 1.),
        master_gain_db: c[18].clamp(-12., 12.),
    };
    st.time += dt.clamp(0., 0.1);
    let demo = c[12] > 0.5;
    if settings.layout != st.last_layout
        || settings.lower_mode != st.last_mode
        || demo != st.last_demo
    {
        st.engine = Engine::default();
        st.last_layout = settings.layout;
        st.last_mode = settings.lower_mode;
        st.last_demo = demo;
    }
    if demo {
        let phase = (st.time * 124. / 60.) % 1.;
        let kick = (-phase * 9.5).exp();
        st.audio.bin_hz = 44100. / 1024.;
        for k in 0..512 {
            let hz = k as f32 * st.audio.bin_hz;
            let u = (hz.max(60.) / 60.).ln() / (16000f32 / 60.).ln();
            let bass = kick * (-u * 8.).exp() * 0.9;
            let lead = 0.5 * (-((u - (0.5 + 0.23 * (st.time * 1.7).sin())) / 0.1).powi(2)).exp();
            let hat = (-((st.time * 4.) % 1.) * 15.).exp() * u * u * 0.4;
            st.audio.magnitudes[k] = (bass + lead + hat).clamp(0., 1.);
            st.audio.linear_magnitudes[k] = dynamics::display_amplitude(st.audio.magnitudes[k]);
        }
        for i in 0..64 {
            st.audio.wave[i] = (i as f32 / 64. * 4. * PI - st.time * 8.).sin() * kick * 0.6;
        }
        st.last_sequence = -1.;
    } else if v[1091] <= 0. {
        st.audio.magnitudes.fill(0.);
        st.audio.linear_magnitudes.fill(0.);
        st.audio.wave.fill(0.);
        st.last_sequence = -1.;
    } else {
        if v[1090] != st.last_sequence {
            let size = v[1089].clamp(128., 1024.) as usize;
            st.audio.bin_hz = v[1088].max(8000.) / size as f32;
            st.audio.magnitudes.fill(0.);
            st.audio.linear_magnitudes.fill(0.);
            for k in 1..size / 2 {
                let magnitude = v[k * 2].hypot(v[k * 2 + 1]);
                let linear = (magnitude - 1.2).max(0.) * 0.45 / dynamics::FFT_REFERENCE;
                st.audio.linear_magnitudes[k] = linear;
                st.audio.magnitudes[k] = dynamics::display_level(linear);
            }
            st.last_sequence = v[1090];
        }
        st.audio.wave.copy_from_slice(&v[1024..1088]);
    }
    st.engine.step(&st.audio, &settings, dt);
    st.scene.draw(
        &st.engine,
        &settings,
        volume_value(c[13], c[14], settings.volume_mode),
    )
}

/// Platform adapters provide current/max media volume; display mapping is shared.
pub fn volume_value(current: f32, max: f32, mode: u8) -> u32 {
    let fraction = (current / max.max(1.)).clamp(0., 1.);
    match mode {
        1 => (fraction * 100.).round() as u32,
        2 => (fraction * 30.).round() as u32,
        _ => current.clamp(0., 100.).round() as u32,
    }
}
#[no_mangle]
pub unsafe extern "C" fn boom_set_text(
    p: *mut std::ffi::c_void,
    title: *const u16,
    title_len: usize,
    caption: *const u16,
    caption_len: usize,
) {
    let a = String::from_utf16_lossy(std::slice::from_raw_parts(title, title_len))
        .to_uppercase()
        .chars()
        .take(32)
        .collect::<String>();
    let b = String::from_utf16_lossy(std::slice::from_raw_parts(caption, caption_len))
        .to_uppercase()
        .chars()
        .take(40)
        .collect::<String>();
    (*p.cast::<NativeState>()).scene.set_text(a, b);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sync_linear(audio: &mut AudioFrame) {
        for k in 0..512 {
            audio.linear_magnitudes[k] = dynamics::display_amplitude(audio.magnitudes[k]);
        }
    }
    #[test]
    fn volume_scales_follow_platform_maximum() {
        assert_eq!(volume_value(8., 15., 2), 16);
        assert_eq!(volume_value(8., 15., 1), 53);
        assert_eq!(volume_value(15., 15., 2), 30);
        assert_eq!(volume_value(15., 15., 1), 100);
        assert_eq!(volume_value(8., 15., 0), 8);
    }
    #[test]
    fn sensitivity_controls_spectrum_and_master_without_changing_volume() {
        let mut audio = AudioFrame::default();
        audio.magnitudes.fill(0.1);
        sync_linear(&mut audio);
        audio.wave.fill(0.05);
        let mut normal = Engine::default();
        let mut boosted = Engine::default();
        let a = Settings {
            smoothing: 3,
            ..Settings::default()
        };
        let b = Settings {
            sensitivity_db: 12.,
            ..a
        };
        for _ in 0..60 {
            normal.step(&audio, &a, 1. / 60.);
            boosted.step(&audio, &b, 1. / 60.);
        }
        assert!(boosted.levels[0] > normal.levels[0] * 3.9);
        assert!(boosted.meter > normal.meter * 3.9);
        assert_eq!(
            volume_value(15., 15., a.volume_mode),
            volume_value(15., 15., b.volume_mode)
        );
    }
    #[test]
    fn balanced_master_follows_spectrum_instead_of_loud_waveform() {
        let mut audio = AudioFrame::default();
        audio.magnitudes.fill(0.9);
        sync_linear(&mut audio);
        audio.wave.fill(0.95); // Previously pinned the waveform-based master at 1.
        let settings = Settings {
            smoothing: 3,
            ..Settings::default()
        };
        let balanced = Settings {
            band_balance: 1.,
            ..settings
        };
        let mut plain_engine = Engine::default();
        let mut balanced_engine = Engine::default();
        for _ in 0..120 {
            plain_engine.step(&audio, &settings, 1. / 60.);
            balanced_engine.step(&audio, &balanced, 1. / 60.);
        }
        assert!(plain_engine.meter > 0.89 && plain_engine.meter < 0.91);
        assert!(balanced_engine.meter < plain_engine.meter - 0.2);
        assert!((balanced_engine.meter - balanced_engine.levels[0]).abs() < 0.0001);
        let peak = balanced_engine.meter;
        audio.magnitudes.fill(0.3);
        sync_linear(&mut audio);
        for _ in 0..120 {
            balanced_engine.step(&audio, &balanced, 1. / 60.);
        }
        assert!(balanced_engine.meter < peak - 0.2); // Dynamics survive a loud waveform.
        audio.magnitudes.fill(0.);
        sync_linear(&mut audio);
        for _ in 0..240 {
            balanced_engine.step(&audio, &balanced, 1. / 60.);
        }
        assert!(balanced_engine.meter < 0.0001);
    }
    #[test]
    fn master_uses_global_smoothing_in_all_modes() {
        let mut audio = AudioFrame::default();
        audio.magnitudes.fill(0.8);
        sync_linear(&mut audio);
        for smoothing in [0, 1, 2, 3] {
            let settings = Settings {
                smoothing,
                attack: 0.07,
                release: 0.41,
                ..Settings::default()
            };
            let mut engine = Engine::default();
            for i in 0..120 {
                let input = if i < 30 {
                    &audio
                } else {
                    &AudioFrame::default()
                };
                engine.step(input, &settings, 1. / 60.);
                // A flat spectrum has the same target: all visible envelopes must match.
                assert!((engine.meter - engine.levels[0]).abs() < 0.00001);
            }
            if smoothing == 3 {
                assert_eq!(engine.meter, 0.);
            }
        }
    }
    #[test]
    fn master_gain_only_changes_master_and_its_own_peak_hold() {
        let mut audio = AudioFrame::default();
        audio.magnitudes.fill(0.8);
        sync_linear(&mut audio);
        let settings = Settings::default();
        let reduced = Settings {
            master_gain_db: -6.,
            ..settings
        };
        let mut normal = Engine::default();
        let mut attenuated = Engine::default();
        for _ in 0..120 {
            normal.step(&audio, &settings, 1. / 60.);
            attenuated.step(&audio, &reduced, 1. / 60.);
        }
        assert_eq!(normal.levels, attenuated.levels);
        assert!(attenuated.meter < normal.meter - 0.1);
        assert!(attenuated.meter_peak < normal.meter_peak - 0.1);
    }
    #[test]
    fn master_peak_never_uses_a_higher_bass_band() {
        let mut audio = AudioFrame::default();
        audio.magnitudes[1..3].fill(0.9);
        sync_linear(&mut audio);
        let mut engine = Engine::default();
        let mut highest_master = 0f32;
        for frame in 0..120 {
            let input = if frame < 60 {
                &audio
            } else {
                &AudioFrame::default()
            };
            engine.step(input, &Settings::default(), 1. / 60.);
            highest_master = highest_master.max(engine.meter);
            assert!(engine.meter_peak <= highest_master + 0.00001);
            assert!(engine.meter_peak >= engine.meter);
            if frame == 59 {
                assert!(engine.levels[0] > engine.meter_peak + 0.1);
                assert!((engine.meter_peak - engine.meter).abs() < 0.00001);
            }
        }
    }
    #[test]
    fn master_tracks_dominant_band_and_is_frame_rate_independent() {
        let mut audio = AudioFrame::default();
        audio.magnitudes[1..3].fill(0.8);
        sync_linear(&mut audio);
        for layout in [0, 1, 2] {
            let settings = Settings {
                layout,
                smoothing: 3,
                ..Settings::default()
            };
            let mut slow = Engine::default();
            let mut fast = Engine::default();
            for _ in 0..30 {
                slow.step(&audio, &settings, 1. / 30.);
            }
            for _ in 0..120 {
                fast.step(&audio, &settings, 1. / 120.);
            }
            let peak = slow.levels.iter().copied().fold(0., f32::max);
            assert!(slow.meter > 0. && slow.meter < peak);
            assert!((slow.meter_peak - slow.meter).abs() < 0.00001);
            assert!((slow.meter - fast.meter).abs() < 0.00001);
            if layout == 1 {
                // Mirroring order must not affect the master.
                let other = Settings {
                    layout: 2,
                    ..settings
                };
                let mut outside = Engine::default();
                for _ in 0..30 {
                    outside.step(&audio, &other, 1. / 30.);
                }
                assert_eq!(slow.meter, outside.meter);
            }
        }
    }
    #[test]
    fn master_combines_linear_power_and_does_not_double_mirrored_energy() {
        let mut single = AudioFrame::default();
        single.linear_magnitudes[10] = 0.3;
        single.magnitudes[10] = dynamics::display_level(0.3);
        let mut double = AudioFrame::default();
        for k in [10, 11] {
            double.linear_magnitudes[k] = 0.3;
            double.magnitudes[k] = dynamics::display_level(0.3);
        }
        let mut baseline = 0.;
        for layout in [0, 1, 2] {
            let settings = Settings {
                layout,
                smoothing: 3,
                ..Settings::default()
            };
            let mut a = Engine::default();
            let mut b = Engine::default();
            for _ in 0..120 {
                a.step(&single, &settings, 1. / 60.);
                b.step(&double, &settings, 1. / 60.);
            }
            // Two equal independent spectral energies double power, not amplitude.
            let ratio = dynamics::display_amplitude(b.meter) / dynamics::display_amplitude(a.meter);
            assert!((ratio - 2f32.sqrt()).abs() < 0.0001);
            if layout == 0 {
                baseline = a.meter;
            } else {
                assert!((a.meter - baseline).abs() < 0.00001);
            }
        }
    }
    #[test]
    fn live_fft_keeps_raw_energy_beyond_display_ceiling_and_clears_on_silence() {
        let mut packet = [0.; FRAME_PACKET_LEN];
        packet[1092..].copy_from_slice(&[
            2., 0., 20., 160., 0., 35., 160., 1.8, 1.5, 250., 0., 4., 0., 0., 15., 2., 0., 0., 0.,
        ]);
        packet[1088] = 44100.;
        packet[1089] = 1024.;
        packet[1090] = 1.;
        packet[1091] = 1.;
        packet[20] = 127.;
        packet[21] = 127.;
        unsafe {
            let state = boom_create();
            for _ in 0..120 {
                boom_frame(state, packet.as_ptr(), 1. / 60.);
            }
            let st = &*state.cast::<NativeState>();
            assert_eq!(st.audio.magnitudes[10], 1.);
            assert!(st.audio.linear_magnitudes[10] > 1.2);
            assert!(st.engine.meter > 0. && st.engine.meter < 1.);
            assert!((st.engine.meter_peak - st.engine.meter).abs() < 0.00001);
            packet[1091] = 0.;
            for _ in 0..420 {
                boom_frame(state, packet.as_ptr(), 1. / 60.);
            }
            let st = &*state.cast::<NativeState>();
            assert!(st.audio.linear_magnitudes.iter().all(|v| *v == 0.));
            assert!(st.engine.meter < 0.00001 && st.engine.meter_peak < 0.00001);
            boom_destroy(state);
        }
    }
    #[test]
    fn raw_energy_survives_equal_clipped_band_displays() {
        let mut a = AudioFrame::default();
        let mut b = AudioFrame::default();
        a.linear_magnitudes[10] = 1.;
        b.linear_magnitudes[10] = 1.2;
        a.magnitudes[10] = dynamics::display_level(1.);
        b.magnitudes[10] = dynamics::display_level(1.2);
        let mut first = Engine::default();
        let mut second = Engine::default();
        for _ in 0..120 {
            first.step(&a, &Settings::default(), 1. / 60.);
            second.step(&b, &Settings::default(), 1. / 60.);
        }
        assert_eq!(first.levels, second.levels);
        assert!(second.meter > first.meter);
    }
    #[test]
    fn master_peak_holds_its_own_highest_level_then_releases_in_silence() {
        let mut audio = AudioFrame::default();
        audio.magnitudes.fill(0.8);
        sync_linear(&mut audio);
        let mut e = Engine::default();
        let settings = Settings::default();
        for _ in 0..120 {
            e.step(&audio, &settings, 1. / 60.);
        }
        let peak = e.meter_peak;
        for _ in 0..6 {
            e.step(&AudioFrame::default(), &settings, 1. / 60.);
        }
        assert!((e.meter_peak - peak).abs() < 0.000001);
        assert!(e.meter < e.meter_peak);
        for _ in 0..60 {
            e.step(&AudioFrame::default(), &settings, 1. / 60.);
        }
        assert!(e.meter_peak < peak - 0.1);
        for _ in 0..360 {
            e.step(&AudioFrame::default(), &settings, 1. / 60.);
        }
        assert!(e.meter_peak < 0.00001);
    }
    #[test]
    fn master_settings_cross_the_platform_packet() {
        let mut packet = [0.; FRAME_PACKET_LEN];
        packet[1092..].copy_from_slice(&[
            2., 0., 20., 160., 0., 35., 160., 1.8, 1.5, 250., 0., 4., 1., 0., 15., 2., 0., 0., 0.,
        ]);
        unsafe {
            let normal = boom_create();
            let reduced = boom_create();
            for _ in 0..90 {
                boom_frame(normal, packet.as_ptr(), 1. / 60.);
            }
            packet[1092 + 18] = -12.;
            for _ in 0..90 {
                boom_frame(reduced, packet.as_ptr(), 1. / 60.);
            }
            let a = &*normal.cast::<NativeState>();
            let b = &*reduced.cast::<NativeState>();
            assert_eq!(a.engine.levels, b.engine.levels);
            assert!(a.engine.meter > b.engine.meter);
            assert!(a.scene.buffer[..60].iter().all(|v| v.is_finite()));
            boom_destroy(normal);
            boom_destroy(reduced);
        }
    }
    #[test]
    fn high_frequencies_do_not_trigger_bass() {
        let mut e = Engine::default();
        let mut a = AudioFrame::default();
        a.magnitudes[40] = 1.;
        for _ in 0..30 {
            e.step(&a, &Settings::default(), 1. / 60.);
        }
        assert_eq!(e.kicks, 0);
        assert!(e.dots.iter().all(|v| *v == 0.));
    }
    #[test]
    fn editable_text_and_percent_fit_scene() {
        let mut scene = scene::Scene::new();
        scene.set_text("B".repeat(32), "W".repeat(40));
        let n = scene.draw(
            &Engine::default(),
            &Settings {
                volume_mode: 1,
                ..Settings::default()
            },
            100,
        );
        assert!((n as usize) * 6 < scene::CAPACITY);
    }
    #[test]
    fn silence_never_animates() {
        let mut e = Engine::default();
        for _ in 0..600 {
            e.step(&AudioFrame::default(), &Settings::default(), 1. / 60.);
        }
        assert_eq!(e.kicks, 0);
        assert!(e.dots.iter().all(|v| *v == 0.));
        assert!(e.levels.iter().all(|v| *v == 0.));
    }
    #[test]
    fn mirror_levels_and_peaks_match() {
        let mut a = AudioFrame::default();
        for k in 1..512 {
            a.magnitudes[k] = (k as f32 * 0.13).sin().abs() * 0.8;
        }
        for layout in [1, 2] {
            let mut e = Engine::default();
            let s = Settings {
                layout,
                ..Settings::default()
            };
            for _ in 0..60 {
                e.step(&a, &s, 1. / 60.);
            }
            for i in 0..6 {
                assert_eq!(e.levels[i], e.levels[11 - i]);
                assert_eq!(e.peaks[i], e.peaks[11 - i]);
            }
        }
    }
    #[test]
    fn kick_rings_then_stops_in_silence() {
        let mut e = Engine::default();
        let mut a = AudioFrame::default();
        a.magnitudes[1] = 0.9;
        a.magnitudes[2] = 0.7;
        e.step(&a, &Settings::default(), 1. / 60.);
        assert_eq!(e.kicks, 1);
        assert!(e.dots.iter().any(|v| v.abs() > 0.05));
        for _ in 0..240 {
            e.step(&AudioFrame::default(), &Settings::default(), 1. / 60.);
        }
        assert!(e.dots.iter().all(|v| *v == 0.));
    }
    #[test]
    fn filter_is_frame_rate_independent() {
        for tau in [0.02, 0.16, 0.3] {
            let mut a = 0.;
            let mut b = 0.;
            for _ in 0..30 {
                a = follow(a, 1., 1. / 30., tau);
            }
            for _ in 0..120 {
                b = follow(b, 1., 1. / 120., tau);
            }
            assert!((a - b).abs() < 0.00001);
        }
    }
    #[test]
    fn strong_smoothing_preserves_input_response() {
        let mut a = AudioFrame::default();
        a.magnitudes.fill(0.8);
        let mut e = Engine::default();
        e.step(
            &a,
            &Settings {
                smoothing: 1,
                ..Settings::default()
            },
            1. / 60.,
        );
        assert!(e.levels[0] > 0.1);
        assert!(e.levels[0] < 0.8);
    }
    #[test]
    fn bounded_geometry_all_modes() {
        let mut scene = scene::Scene::new();
        let mut e = Engine::default();
        e.levels.fill(1.);
        e.peaks.fill(1.);
        e.meter = 1.;
        for v in [0, 18, 100] {
            let n = scene.draw(&e, &Settings::default(), v);
            assert!(n > 0);
            assert!((n as usize) * 6 < scene::CAPACITY);
            assert!(scene.buffer[..n as usize * 6].iter().all(|v| v.is_finite()));
        }
    }
}
