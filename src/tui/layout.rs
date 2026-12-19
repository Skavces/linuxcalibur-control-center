use crate::model::{Effect, Rgb};
use ratatui::layout::{Position, Rect};

pub(super) const MENU: [&str; 6] = [
    "Sistem Modu",
    "LED Kontrol",
    "Ofis",
    "Oyun",
    "Verim",
    "Kullanıcı Tanımı",
];
pub(super) const HINTS: [&str; 6] = [
    "Enter Seç/Uygula",
    "↑↓ Gezin",
    "←→ Bölge değiştir",
    "Space Aç/Kapat",
    "R Sıfırla",
    "q Çık",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Zone(usize),
    Power,
    All,
    Effect(Effect),
    Color(Rgb),
    Level(i8),
    Hex,
    Disabled,
    Apply,
    Navigate(i8),
    Switch(i8),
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
    pub palette: Rect,
    pub hex: Rect,
    pub slider: Rect,
    pub hints: [Rect; 6],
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
    let gap = (panel.height - 23).min(9) / 3;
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
        palette: Rect {
            height: 6,
            ..row(12 + 2 * gap)
        },
        hex: row(18 + 2 * gap),
        slider: Rect::new(panel.x + 14, panel.bottom() - 3, panel.width - 22, 1),
        hints,
        quit: Rect::new(a.right() - 9, a.y, 9, 1),
        message: Rect::new(a.x, a.bottom() - 4, a.width, 2),
    })
}

// Six linear RGB ramps around the hue wheel. Include all three primary colors.
pub(super) fn swatch(col: u16, row: u16) -> Rgb {
    let hue = if col == 5 {
        32
    } else if col == 11 {
        64
    } else {
        col * 6
    };
    let v = 255 - row * 42;
    let up = v * (hue % 16) / 16;
    let down = v - up;
    Rgb::from_channels(
        match hue / 16 {
            0 => [v, up, 0],
            1 => [down, v, 0],
            2 => [0, v, up],
            3 => [0, down, v],
            4 => [up, 0, v],
            _ => [v, 0, down],
        }
        .map(|n| n as u8),
    )
}

impl Areas {
    pub fn swatch_rect(&self, col: u16, row: u16) -> Rect {
        let p = self.palette;
        let edge = |n: u16| p.x + (n * p.width).div_ceil(16);
        Rect::new(edge(col), p.y + row, edge(col + 1) - edge(col), 1)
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
        if inside(&self.palette) {
            return Some(Color(swatch(
                (x - self.palette.x) * 16 / self.palette.width,
                y - self.palette.y,
            )));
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
        Some([Apply, Navigate(dir), Switch(dir), Power, Reset, Quit][i])
    }
}
