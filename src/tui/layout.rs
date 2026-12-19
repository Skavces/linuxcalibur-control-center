use super::hsv::Hsv;
use crate::model::{Effect, Rgb};
use ratatui::layout::{Position, Rect};

pub(super) const HINTS: [&str; 8] = [
    "Enter Uygula",
    "↑↓ Kanal",
    "←→ Bölge",
    "Space Aç/Kapat",
    "R Sıfırla",
    "q Çık",
    "x Hex",
    "Tab Odak",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Zone(usize),
    Power,
    All,
    Effect(Effect),
    Wheel(u16, u16),
    Value(u16),
    Tab,
    Level(i8),
    Hex,
    LedControl,
    Sidebar(usize),
    Apply,
    Navigate(i8),
    Horizontal(i8),
    Reset,
    Quit,
}

pub(super) struct Areas {
    pub menu: [Rect; crate::presets::MAX + 1],
    pub led_control: Rect,
    pub tabs: [Rect; 3],
    pub keys: [Rect; 3],
    pub panel: Rect,
    pub power: Rect,
    pub all: Rect,
    pub effects: [Rect; Effect::ACTIVE_COUNT],
    pub wheel: Rect,
    aspect: f32,
    pub value: Rect,
    pub hex: Rect,
    pub slider: Rect,
    pub hints: [Rect; 8],
    pub quit: Rect,
    pub message: Rect,
}

fn thirds(r: Rect) -> [Rect; 3] {
    std::array::from_fn(|i| {
        let x = r.x + r.width / 3 * i as u16;
        Rect::new(
            x,
            r.y,
            if i == 2 { r.right() - x } else { r.width / 3 },
            r.height,
        )
    })
}

pub(super) fn areas(a: Rect, aspect: f32) -> Option<Areas> {
    if a.width < 100 || a.height < 30 {
        return None;
    }
    let y = a.y + 3;
    let panel_width = if a.width >= 128 {
        52
    } else {
        (a.width - 71).min(36)
    };
    // Leave two columns on the left, a gap, seven hex digits and the border.
    let columns = |rows: u16| (f32::from(rows) * aspect).round() as u16;
    let panel_width = panel_width.max(columns(6) + 11);
    let panel = Rect::new(a.right() - panel_width, y, panel_width, a.height - 7);
    let x = a.x + 19;
    let w = panel.x - x - 1;
    let row = |dy| Rect::new(panel.x + 2, y + dy, panel.width - 4, 1);
    let mut rows = (panel.height - 14).min(14);
    while columns(rows) > panel.width - 11 {
        rows -= 1;
    }
    let gap = (panel.height - 14 - rows) / 3;
    let wheel = Rect::new(panel.x + 2, y + 9 + 2 * gap, columns(rows), rows);
    let hex = Rect::new(
        wheel.right() + 1,
        wheel.y + 1,
        panel.right() - wheel.right() - 2,
        1,
    );
    let footer_width = HINTS
        .iter()
        .map(|s| s.chars().count() as u16 + 3)
        .sum::<u16>()
        - 1;
    let mut left = a.x + (a.width - footer_width) / 2;
    let hints = HINTS.map(|s| {
        let width = s.chars().count() as u16 + 2;
        let rect = Rect::new(left, a.bottom() - 1, width, 1);
        left += width + 1;
        rect
    });
    let h = 13;
    Some(Areas {
        menu: std::array::from_fn(|i| Rect::new(a.x, y + 5 + i as u16, 18, 1)),
        led_control: Rect::new(a.x, y + 1, 18, 1),
        tabs: thirds(Rect::new(x, y, w, 3)),
        keys: thirds(Rect::new(x, y + 3 + (panel.height - 6 - h) / 2, w, h)),
        panel,
        power: row(1),
        all: row(2),
        effects: std::array::from_fn(|i| row(4 + gap + i as u16)),
        wheel,
        aspect,
        value: Rect::new(wheel.x, wheel.bottom(), wheel.width, 1),
        hex,
        slider: Rect::new(panel.x + 14, panel.bottom() - 3, panel.width - 22, 1),
        hints,
        quit: Rect::new(a.right() - 9, a.y, 9, 1),
        message: Rect::new(a.x, a.bottom() - 4, a.width, 2),
    })
}

impl Areas {
    // Coordinates are in cell widths. Row offsets ±0.25 sample the two half-blocks.
    fn point(&self, x: u16, y: u16, row_offset: f32) -> (f32, f32) {
        let w = self.wheel;
        (
            f32::from(x) - f32::from(w.x) + 0.5 - f32::from(w.width) / 2.,
            (f32::from(y) - f32::from(w.y) + 0.5 + row_offset - f32::from(w.height) / 2.)
                * self.aspect,
        )
    }

    fn radius(&self) -> f32 {
        f32::from(self.wheel.width) / 2.
    }

    const WHITE: Hsv = Hsv {
        h: 0.,
        s: 0.,
        v: 1.,
    };

    fn contains_center(&self, x: u16, y: u16) -> bool {
        self.sample(Self::WHITE, x, y, 0.).1
    }

    fn sample(&self, hsv: Hsv, x: u16, y: u16, offset: f32) -> (Hsv, bool) {
        let (dx, dy) = self.point(x, y, offset);
        let inside = dx.hypot(dy) <= self.radius();
        let w = self.wheel;
        // On even grids reserve just one of the tied nearest cells for white.
        let color = if offset == 0. && (x, y) == (w.x + w.width / 2, w.y + w.height / 2) {
            Hsv { s: 0., ..hsv }
        } else {
            hsv.at_point(dx, dy, self.radius() - 0.5)
        };
        (color, inside)
    }

    pub fn pixels(&self, x: u16, y: u16) -> [Option<Rgb>; 2] {
        let base = Self::WHITE;
        let (center, inside) = self.sample(base, x, y, 0.);
        let halves = [-0.25, 0.25].map(|offset| self.sample(base, x, y, offset));
        if inside {
            center.halves(halves[0].0, halves[1].0).map(Some)
        } else {
            // A non-selectable cell may still contain a sliver of the rim.
            halves.map(|(color, visible)| visible.then(|| color.rgb()))
        }
    }

    pub fn wheel_color(&self, mut hsv: Hsv, x: u16, y: u16) -> Hsv {
        if hsv.v == 0. {
            hsv.v = 1.;
        }
        self.sample(hsv, x, y, 0.).0
    }

    pub fn marker(&self, hsv: Hsv) -> (u16, u16) {
        let w = self.wheel;
        let d = hsv.s * (self.radius() - 0.5);
        let nearest = |size: u16, delta: f32| {
            (f32::from(size) / 2. - 0.5 + delta)
                .round()
                .clamp(0., f32::from(size - 1)) as u16
        };
        (
            w.x + nearest(w.width, d * hsv.h.cos()),
            w.y + nearest(w.height, d * hsv.h.sin() / self.aspect),
        )
    }

    pub fn value_at(&self, x: u16) -> f32 {
        let v = self.value;
        f32::from(x.clamp(v.x, v.right() - 1) - v.x) / f32::from(v.width - 1)
    }

    pub fn hit(&self, x: u16, y: u16) -> Option<Hit> {
        use Hit::*;
        let inside = |r: &Rect| r.contains(Position::new(x, y));
        for (rect, action) in [
            (self.quit, Quit),
            (self.power, Power),
            (self.all, All),
            (self.hex, Hex),
            (self.led_control, LedControl),
        ] {
            if inside(&rect) {
                return Some(action);
            }
        }
        if inside(&self.wheel) {
            return self.contains_center(x, y).then_some(Wheel(x, y));
        }
        if inside(&self.value) {
            return Some(Value(x));
        }
        let s = self.slider;
        if inside(&Rect::new(
            self.panel.x + 1,
            s.y - 1,
            self.panel.width - 2,
            3,
        )) {
            let stops = [s.x, s.x + (s.width - 1) / 2, s.right() - 1];
            let nearest = (0..3).min_by_key(|&i| x.abs_diff(stops[i])).unwrap();
            return Some(Level(nearest as i8));
        }
        if let Some(i) = self.menu.iter().position(inside) {
            return Some(Sidebar(i));
        }
        if let Some(i) = self
            .tabs
            .iter()
            .position(inside)
            .or_else(|| self.keys.iter().position(inside))
        {
            return Some(Zone(i));
        }
        if let Some(i) = self.effects.iter().position(inside) {
            return Some(Hit::Effect(self::Effect::active()[i].0));
        }
        let i = self.hints.iter().position(inside)?;
        let dir = if x <= self.hints[i].x + 1 { -1 } else { 1 };
        Some(
            [
                Apply,
                Navigate(dir),
                Horizontal(dir),
                Power,
                Reset,
                Quit,
                Hex,
                Tab,
            ][i],
        )
    }
}
