use super::*;
use std::sync::OnceLock;

fn sounds() -> Arc<Sounds> {
    static S: OnceLock<Arc<Sounds>> = OnceLock::new();
    S.get_or_init(|| Arc::new(Sounds::generate(BellAudio::VARIANTS)))
        .clone()
}

fn mixer(master: f32) -> (Arc<Control>, Mixer) {
    let c = Arc::new(Control::new(master));
    let m = Mixer::new(c.clone(), sounds());
    (c, m)
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn sounds_are_small_and_complete() {
    let s = sounds();
    assert_eq!(s.bells.len(), 8);
    assert_eq!(s.shimmer.len(), (4.0 * SAMPLE_RATE) as usize);
    assert_eq!(s.wind.len(), (8.0 * SAMPLE_RATE) as usize);
    assert!(s.bytes() < 1_700_000, "{} bytes", s.bytes());
    assert!(s.bells.iter().all(|b| b.iter().any(|&x| x != 0)));
}

#[test]
fn silent_when_nothing_plays() {
    let (_c, mut m) = mixer(0.7);
    let mut buf = vec![1.0f32; 1024];
    assert!(m.render(&mut buf));
    assert!(buf.iter().all(|&s| s == 0.0));
}

#[test]
fn bell_plays_once_and_ends() {
    let (c, mut m) = mixer(1.0);
    c.trigger(0, 3, 0.5, 0.0);
    let mut buf = vec![0.0f32; 2 * 512];
    m.render(&mut buf);
    assert_eq!(m.bells_playing(), 1);
    assert!(peak(&buf) > 0.0);
    // Centred: both channels carry the same signal
    assert!(buf.chunks(2).all(|f| f[0] == f[1]));
    let len = sounds().bells[3].len();
    let mut rest = vec![0.0f32; 2 * len];
    m.render(&mut rest);
    assert_eq!(m.bells_playing(), 0);
    let mut after = vec![0.0f32; 2 * 256];
    assert!(m.render(&mut after));
}

#[test]
fn hard_pan_silences_the_far_side() {
    let (c, mut m) = mixer(1.0);
    c.trigger(1, 0, 0.5, -1.0);
    let mut buf = vec![0.0f32; 2 * 4096];
    m.render(&mut buf);
    assert!(buf.chunks(2).all(|f| f[1] == 0.0));
    assert!(buf.chunks(2).any(|f| f[0] != 0.0));
}

#[test]
fn retrigger_restarts_the_voice() {
    let (c, mut m) = mixer(1.0);
    c.trigger(2, 0, 0.5, 0.0);
    let mut buf = vec![0.0f32; 2 * 4096];
    m.render(&mut buf);
    c.trigger(2, 1, 0.5, 0.0);
    m.render(&mut buf);
    assert_eq!(m.bells_playing(), 1);
}

#[test]
fn gain_changes_glide_without_clicks() {
    let (c, mut m) = mixer(1.0);
    c.set_wind(0.5);
    let mut buf = vec![0.0f32; 2 * 44_100];
    m.render(&mut buf);
    let max_step = buf
        .chunks(2)
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).abs())
        .fold(0.0, f32::max);
    // The wind is low-passed noise; a jump in gain would show as a large sample-to-sample step
    assert!(max_step < 0.02, "step {max_step}");
    assert!(peak(&buf) > 0.05);
}

#[test]
fn master_bounds_overlapping_bells() {
    let (c, mut m) = mixer(0.7);
    for v in 0..VOICES {
        c.trigger(v, v, 0.4 * 0.85, 0.0); // loudest a sequencer bell can be, at full bell volume
    }
    c.set_shimmer(0.22);
    c.set_wind(0.55);
    let mut buf = vec![0.0f32; 2 * 44_100];
    m.render(&mut buf);
    assert!(peak(&buf) < 0.9, "peak {}", peak(&buf));
}

#[test]
fn controller_starts_on_sound_and_stops_after_quiet() {
    let mut a = BellAudio::new();
    assert_eq!(a.sound_bytes(), 0);
    a.update(1.0 / 60.0, 0.0, None, 0.0);
    assert!(!a.running(), "silence must not open the device");
    a.update(
        1.0 / 60.0,
        0.0,
        Some(BellEvent {
            variant: 0,
            gain: 0.8,
            pan: 0.0,
        }),
        0.0,
    );
    assert!(a.running());
    assert!(a.sound_bytes() > 0);
    for _ in 0..(3.9 * 60.0) as usize {
        a.update(1.0 / 60.0, 0.0, None, 0.0);
    }
    assert!(a.running());
    for _ in 0..30 {
        a.update(1.0 / 60.0, 0.0, None, 0.0);
    }
    assert!(!a.running());
    assert!(a.sound_bytes() > 0, "buffers are kept for the next sound");
}

#[test]
fn wind_fades_out_before_stopping() {
    let mut a = BellAudio::new();
    for _ in 0..120 {
        a.update(1.0 / 60.0, 0.0, None, 0.8);
    }
    assert!(a.running());
    // Wind switched off: the level decays for a while, then 4 s idle, then stop
    let mut t = 0.0;
    while a.running() && t < 60.0 {
        a.update(1.0 / 60.0, 0.0, None, 0.0);
        t += 1.0 / 60.0;
    }
    assert!(!a.running());
    assert!(t > 4.0 && t < 20.0, "stopped after {t} s");
}

#[test]
fn settings_mute_and_off_release_everything() {
    let mut a = BellAudio::new();
    let mut s = AppSettings::default();
    s.bells = true;
    s.bell_volume = 0.9;
    assert_eq!(a.apply_settings(&s), (true, false));
    assert_eq!(a.bell_volume, 0.9);
    a.update(0.016, 0.5, None, 0.0);
    assert!(a.running());
    s.muted = true;
    assert_eq!(a.apply_settings(&s), (false, false));
    assert!(!a.running());
    assert_eq!(a.sound_bytes(), 0);
}

#[test]
fn wind_level_matches_swift() {
    let wp = WindParams {
        mean: -35.0,
        turbulence: 5.0,
        gust: 20.0,
    };
    assert!((wind_level(&wp) - 55.0 / 90.0).abs() < 1e-12);
    let wp = WindParams {
        mean: 200.0,
        turbulence: 0.0,
        gust: 0.0,
    };
    assert_eq!(wind_level(&wp), 1.0);
}
