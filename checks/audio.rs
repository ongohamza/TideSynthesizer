#[path = "../src/dsp.rs"]
mod dsp;

fn close(got: f32, want: f32) {
    assert!(
        (got - want).abs() < 0.00003,
        "expected {want} but got {got}"
    );
}

#[test]
fn bright() {
    let mut power = [0.; 3];
    for i in 0..2048 {
        let x = std::f32::consts::TAU * i as f32 / 2048.;
        let partials = [x.sin(), (3. * x).sin(), (5. * x).sin()];
        let sample = dsp::bright(partials[0], partials[1], partials[2]);
        assert!(
            sample.is_finite() && sample.abs() <= 1.00001,
            "nonfinite or clipping table"
        );
        for h in 0..3 {
            power[h] += sample * partials[h] / 1024.;
        }
    }
    for (h, (lo, hi)) in [(0.49, 0.81), (0.14, 0.34), (0.06, 0.18)]
        .into_iter()
        .enumerate()
    {
        assert!(
            (lo..=hi).contains(&power[h]),
            "partial {h}: {} outside {lo}..{hi}",
            power[h]
        );
    }
}
#[test]
fn blend() {
    for (a, b) in [(-0.91, 0.73), (0.82, -0.32), (-0.11, -0.97)] {
        for i in 0..=32 {
            let t = i as f32 / 32.;
            close(dsp::blend(a, b, t), a * (1. - t) + b * t);
        }
    }
}
#[test]
fn attack() {
    for n in [48, 441, 9600] {
        let mut y = 0.;
        for i in 1..=n + 10 {
            y = dsp::attack(y, 1. / n as f32);
            assert!(
                (y - (i as f32 / n as f32).min(1.)).abs() < 0.0002,
                "sample {i} of {n}, amplitude {y}"
            );
        }
    }
}
#[test]
fn release() {
    for start in [0.17, 0.92, 1.] {
        let mut y = start;
        for i in 1..=1100 {
            y = dsp::release(y, 0.001);
            close(y, (start - i as f32 * 0.001).max(0.));
        }
        assert_eq!(y, 0.);
    }
}
#[test]
fn lowpass() {
    for a in [0.02, 0.3, 0.9] {
        let mut y = 0.;
        for i in 0..100 {
            let x = if i == 0 { 1. } else { 0. };
            y = dsp::lowpass(y, x, a);
            close(y, a * (1f32 - a).powi(i));
        }
        close(dsp::lowpass(-0.9, 0.6, a), -0.9 + 1.5 * a);
    }
}
