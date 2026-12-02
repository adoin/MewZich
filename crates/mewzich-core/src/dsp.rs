//! Allocation-free-per-sample DSP; test directly with rustc without dependencies.
use std::f32::consts::PI;

#[derive(Clone, Debug)]
pub enum Effect {
    Gain {
        db: f32,
    },
    Eq3 {
        low_db: f32,
        mid_db: f32,
        high_db: f32,
    },
    StereoWidth {
        amount: f32,
    },
    Limiter {
        ceiling_db: f32,
    },
}
struct Stage {
    effect: Effect,
    low: Vec<f32>,
    high: Vec<f32>,
}
pub struct Processor {
    stages: Vec<Stage>,
    channels: usize,
    a_low: f32,
    a_high: f32,
}
fn gain(db: f32) -> f32 {
    10_f32.powf(db / 20.)
}
impl Processor {
    pub fn new(rate: u32, channels: u16, effects: &[Effect]) -> Self {
        let channels = usize::from(channels).max(1);
        let rate = rate.max(8000) as f32;
        Self {
            stages: effects
                .iter()
                .take(16)
                .cloned()
                .map(|effect| Stage {
                    effect,
                    low: vec![0.; channels],
                    high: vec![0.; channels],
                })
                .collect(),
            channels,
            a_low: 1. - (-2. * PI * 200. / rate).exp(),
            a_high: 1. - (-2. * PI * 4000. / rate).exp(),
        }
    }
    pub fn process(&mut self, samples: &mut [f32]) {
        for stage in &mut self.stages {
            match stage.effect {
                Effect::Gain { db } => {
                    let gain = gain(db.clamp(-24., 12.));
                    for sample in samples.iter_mut() {
                        *sample *= gain;
                    }
                }
                Effect::Eq3 {
                    low_db,
                    mid_db,
                    high_db,
                } => {
                    let low_gain = gain(low_db.clamp(-12., 12.));
                    let mid_gain = gain(mid_db.clamp(-12., 12.));
                    let high_gain = gain(high_db.clamp(-12., 12.));
                    for frame in samples.chunks_exact_mut(self.channels) {
                        for (channel, sample) in frame.iter_mut().enumerate() {
                            stage.low[channel] += self.a_low * (*sample - stage.low[channel]);
                            stage.high[channel] += self.a_high * (*sample - stage.high[channel]);
                            *sample = stage.low[channel] * low_gain
                                + (stage.high[channel] - stage.low[channel]) * mid_gain
                                + (*sample - stage.high[channel]) * high_gain;
                        }
                    }
                }
                Effect::StereoWidth { amount } => {
                    if self.channels == 2 {
                        for frame in samples.chunks_exact_mut(2) {
                            let mid = (frame[0] + frame[1]) * 0.5;
                            let side = (frame[0] - frame[1]) * 0.5 * amount.clamp(0., 2.);
                            frame[0] = mid + side;
                            frame[1] = mid - side;
                        }
                    }
                }
                Effect::Limiter { ceiling_db } => {
                    let ceiling = gain(ceiling_db.clamp(-12., 0.));
                    for sample in samples.iter_mut() {
                        *sample = sample.clamp(-ceiling, ceiling);
                    }
                }
            }
        }
        for sample in samples {
            *sample = if sample.is_finite() {
                sample.clamp(-1., 1.)
            } else {
                0.
            };
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_chain_preserves_normal_audio() {
        let mut data = [0.25, -0.5];
        Processor::new(48000, 2, &[]).process(&mut data);
        assert_eq!(data, [0.25, -0.5]);
    }
    #[test]
    fn mono_width_is_dual_mono() {
        let mut data = [0.8, -0.2];
        Processor::new(48000, 2, &[Effect::StereoWidth { amount: 0. }]).process(&mut data);
        assert!((data[0] - 0.3).abs() < 0.0001);
        assert_eq!(data[0], data[1]);
    }
    #[test]
    fn limiter_bounds_gain_and_nan() {
        let mut data = [0.9, -0.9, f32::NAN];
        Processor::new(
            48000,
            1,
            &[
                Effect::Gain { db: 12. },
                Effect::Limiter { ceiling_db: -6. },
            ],
        )
        .process(&mut data);
        assert!(data[0] < 0.502);
        assert!(data[1] > -0.502);
        assert_eq!(data[2], 0.);
    }
    #[test]
    fn neutral_eq_preserves_audio() {
        let mut data = [0.2, -0.3, 0.7, -0.6];
        let original = data;
        Processor::new(
            44100,
            2,
            &[Effect::Eq3 {
                low_db: 0.,
                mid_db: 0.,
                high_db: 0.,
            }],
        )
        .process(&mut data);
        for (a, b) in data.iter().zip(original) {
            assert!((*a - b).abs() < 0.00001);
        }
    }
}
