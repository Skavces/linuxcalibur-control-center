use crate::model::{Keyboard, Rgb};
use std::f32::consts::TAU;

// Hue is in radians. Saturation and value are in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Default for Hsv {
    fn default() -> Self {
        Self::from_rgb(Keyboard::default().colors[0], 0.)
    }
}

impl Hsv {
    pub fn from_rgb(color: Rgb, previous_hue: f32) -> Self {
        let [r, g, b] = color.channels().map(f32::from);
        let max = r.max(g).max(b);
        let delta = max - r.min(g).min(b);
        let h = if delta == 0. {
            previous_hue
        } else {
            let sector = if max == r {
                (g - b) / delta
            } else if max == g {
                2. + (b - r) / delta
            } else {
                4. + (r - g) / delta
            };
            sector.rem_euclid(6.) * TAU / 6.
        };
        Self {
            h,
            s: if max == 0. { 0. } else { delta / max },
            v: max / 255.,
        }
    }

    pub fn rgb(self) -> Rgb {
        let sector = self.h.rem_euclid(TAU) * 6. / TAU;
        let c = self.v * self.s;
        let x = c * (1. - (sector % 2. - 1.).abs());
        let channels = match sector as u8 % 6 {
            0 => [c, x, 0.],
            1 => [x, c, 0.],
            2 => [0., c, x],
            3 => [0., x, c],
            4 => [x, 0., c],
            _ => [c, 0., x],
        };
        Rgb::from_channels(channels.map(|n| ((n + self.v - c) * 255.).round() as u8))
    }

    // Keep the half-block gradient, but center it on the selectable RGB.
    // Limit each channel symmetrically so clipping cannot shift the mean.
    pub fn halves(self, top: Self, bottom: Self) -> [Rgb; 2] {
        let center = self.rgb().channels().map(i16::from);
        let top = top.rgb().channels().map(i16::from);
        let bottom = bottom.rgb().channels().map(i16::from);
        [1, -1].map(|sign| {
            Rgb::from_channels(std::array::from_fn(|i| {
                let c = center[i];
                let limit = c.min(255 - c);
                let delta = ((top[i] - bottom[i]) / 2).clamp(-limit, limit);
                (c + sign * delta) as u8
            }))
        })
    }

    pub fn at_point(self, dx: f32, dy: f32, radius: f32) -> Self {
        let distance = dx.hypot(dy);
        Self {
            h: if distance == 0. {
                self.h
            } else {
                dy.atan2(dx).rem_euclid(TAU)
            },
            s: (distance / radius).min(1.),
            ..self
        }
    }
}
