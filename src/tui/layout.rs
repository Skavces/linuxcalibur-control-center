use super::hsv::Hsv;
use crate::model::Effect;
use ratatui::layout::{Position, Rect};

pub(super) const MENU: [&str; 6] = [
    "Sistem Modu",
    "LED Kontrol",
    "Ofis",
    "Oyun",
    "Verim",
    "Kullanıcı Tanımı",
];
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
    Disabled,
    Apply,
    Navigate(i8),
    Horizontal(i8),
    Reset,
    Quit,
}

pub(super) struct Areas {
    pub menu: [Rect; 6],
    pub tabs: [Rect; 3],
    pub keys: [Rect; 3],
    pub panel: Rect,
    pub power: Rect,
    pub all: Rect,
    pub effects: [Rect; Effect::ACTIVE_COUNT],
    pub wheel: Rect,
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

pub(super) fn areas(a: Rect) -> Option<Areas> {
    if a.width < 100 || a.height < 30 {
        return None;
    }
    let y = a.y + 3;
    let panel_width = if a.width >= 128 {
        52
    } else {
        (a.width - 71).min(36)
    };
    let panel = Rect::new(a.right() - panel_width, y, panel_width, a.height - 7);
    let x = a.x + 19;
    let w = panel.x - x - 1;
    let row = |dy| Rect::new(panel.x + 2, y + dy, panel.width - 4, 1);
    let rows = (panel.height - 14).min((panel.width - 13) / 2).min(14);
    let gap = (panel.height - 14 - rows) / 3;
    let wheel = Rect::new(panel.x + 2, y + 9 + 2 * gap, 2 * rows, rows);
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
        menu: std::array::from_fn(|i| Rect::new(a.x, y + 1 + i as u16 * 2, 18, 1)),
        tabs: thirds(Rect::new(x, y, w, 3)),
        keys: thirds(Rect::new(x, y + 3 + (panel.height - 6 - h) / 2, w, h)),
        panel,
        power: row(1),
        all: row(2),
        effects: std::array::from_fn(|i| row(4 + gap + i as u16)),
        wheel,
        value: Rect::new(wheel.x, wheel.bottom(), wheel.width, 1),
        hex,
        slider: Rect::new(panel.x + 14, panel.bottom() - 3, panel.width - 22, 1),
        hints,
        quit: Rect::new(a.right() - 9, a.y, 9, 1),
        message: Rect::new(a.x, a.bottom() - 4, a.width, 2),
    })
}

impl Areas {
    // Half-pixel offsets keep the even-diameter disk symmetric.
    fn offset(&self, x: u16, pixel_y: f32) -> (f32, f32) {
        let r = f32::from(self.wheel.height);
        (
            f32::from(x) - f32::from(self.wheel.x) + 0.5 - r,
            pixel_y + 0.5 - r,
        )
    }

    pub fn pixel(&self, x: u16, pixel_y: u16) -> Option<Hsv> {
        let (dx, dy) = self.offset(x, pixel_y.into());
        let r = f32::from(self.wheel.height);
        (dx.hypot(dy) <= r).then(|| {
            let white = dx.abs() <= 0.5 && dy.abs() <= 0.5;
            let base = Hsv {
                h: 0.,
                s: 0.,
                v: 1.,
            };
            if white {
                base
            } else {
                base.at_point(dx, dy, r - 0.5)
            }
        })
    }

    pub fn wheel_color(&self, hsv: Hsv, x: u16, y: u16) -> Hsv {
        let w = self.wheel;
        let (dx, dy) = self.offset(x, 2. * (f32::from(y) - f32::from(w.y)) + 0.5);
        let dx = if dx.abs() <= 0.5 { 0. } else { dx };
        // The terminal reports a row, not a half-block. Snap the center
        // to white and sample the outer pixel along the top and bottom.
        let dy = if y == w.y + w.height / 2 {
            0.
        } else if y == w.y || y == w.bottom() - 1 {
            dy + 0.5 * dy.signum()
        } else {
            dy
        };
        hsv.at_point(dx, dy, f32::from(w.height) - 0.5)
    }

    pub fn marker(&self, hsv: Hsv) -> (u16, u16) {
        let w = self.wheel;
        let r = f32::from(w.height);
        let d = hsv.s * (r - 0.5);
        (
            w.x + (r + d * hsv.h.cos()) as u16,
            w.y + ((r + d * hsv.h.sin()) / 2.) as u16,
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
        ] {
            if inside(&rect) {
                return Some(action);
            }
        }
        if inside(&self.wheel) {
            let py = 2 * (y - self.wheel.y);
            return (self.pixel(x, py).is_some() || self.pixel(x, py + 1).is_some())
                .then_some(Wheel(x, y));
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
            return (i != 1).then_some(Disabled);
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
