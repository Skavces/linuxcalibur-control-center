use super::{Page, hsv::Hsv};
use crate::model::{Effect, Rgb};
use ratatui::layout::{Position, Rect};

const HINTS: [(&str, &str); 6] = [
    ("[Enter]", "Seç / Uygula"),
    ("[↑][↓]", "Gezin"),
    ("[←][→]", "Bölge değiştir"),
    ("[Space]", "Aç/Kapat"),
    ("[R]", "Sıfırla"),
    ("[q]", "Çık"),
];
const MAX_RADAR_GRID_HEIGHT: f64 = 16.5;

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
    Page(Page),
    Sidebar(usize),
    ModeTab(usize),
    SelectMode,
    Apply,
    Navigate(i8),
    Horizontal(i8),
    Reset,
    Quit,
}

#[derive(Default)]
pub(super) struct Areas {
    pub menu: [Rect; crate::presets::MAX + 1],
    page: Page,
    pub nav: [Rect; 2],
    pub mode_tabs: [Rect; 3],
    pub radar: Rect,
    pub radar_radius: f64,
    pub fan_panel: Rect,
    pub fans: [Rect; 2],
    pub stats_cpu: Rect,
    pub stats_mem: Rect,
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
    pub labels: [(&'static str, &'static str); 6],
    pub hints: [Rect; 6],
    pub sidebar: Rect,
    pub laptop: Rect,
    pub columns: [u16; 3],
    pub ring: Rect,
    pub footer: Rect,
    pub tab_hint: Rect,
    pub brightness: Rect,
    pub quit: Rect,
    pub message: Rect,
}

pub(super) fn areas(a: Rect, aspect: f32, page: Page) -> Option<Areas> {
    if a.width < 100 || a.height < 30 {
        return None;
    }
    let y = a.y + 2;
    let h = a.height - 7;
    let sidebar = Rect::new(a.x, y, (a.width / 6 + 3).clamp(21, 24), h);
    let footer = Rect::new(a.x, a.bottom() - 3, a.width, 3);
    let mut labels = HINTS;
    if page == Page::System {
        labels = [
            ("[Enter]", "Seç"),
            ("[←][→]", "Mod"),
            ("[F1]", "Sistem"),
            ("[F2]", "LED"),
            ("[Tab]", "Sonraki"),
            ("[q]", "Çık"),
        ];
    } else if a.width < 110 {
        labels[0].1 = "Uygula";
        labels[2].1 = "Bölge";
    }
    let mut widths =
        labels.map(|(key, label)| (key.chars().count() + 1 + label.chars().count()) as u16);
    // Allow contextual labels such as "Seç / Ekle" without moving hit targets.
    if page == Page::Led {
        widths[2] = widths[2].max(17);
    }
    let spare = a.width - 4 - widths.iter().sum::<u16>();
    let mut left = a.x + 2;
    let hints = std::array::from_fn(|i| {
        let rect = Rect::new(
            left + (u32::from(spare) * i as u32 / 5) as u16,
            footer.y + 1,
            widths[i],
            1,
        );
        left += widths[i];
        rect
    });
    let common = Areas {
        page,
        sidebar,
        footer,
        hints,
        labels,
        aspect,
        nav: std::array::from_fn(|i| {
            Rect::new(sidebar.x + 1, y + 1 + i as u16, sidebar.width - 2, 1)
        }),
        quit: Rect::new(a.right() - 8, a.y, 7, 1),
        message: Rect::new(a.x + 1, footer.y - 2, a.width - 2, 2),
        ..Areas::default()
    };
    let x = sidebar.right() + 1;
    if page == Page::System {
        let right = (a.width / 4).clamp(28, 32);
        let rx = a.right() - right;
        let w = rx - x - 1;
        let fh = (h / 8).clamp(4, 7) * 2;
        let fan_panel = Rect::new(x, y + h - fh, w, fh);
        let radar_space = h - 3 - fh;
        let aspect = f64::from(aspect);
        let label_margin = if w >= 62 { 17. } else { 8. };
        let height_per_radius = 1.81 / aspect;
        let old_radius = (f64::from(w) / 2. - label_margin)
            .min((f64::from(radar_space) - 2.5) / height_per_radius);
        // Keep the compact chart at 30 rows and taper to 72% by 40 rows.
        let scale = 1. - 0.028 * f64::from((radar_space - 12).min(10));
        let radar_radius = (old_radius * scale).min(MAX_RADAR_GRID_HEIGHT / height_per_radius);
        let grid_height = (radar_radius * height_per_radius).min(MAX_RADAR_GRID_HEIGHT);
        let radar_height = ((grid_height + 2.5).ceil() as u16).min(radar_space);
        let radar_width = (2. * (radar_radius + label_margin)).ceil() as u16;
        // Keep the full labels when the available width supports them.
        let radar_width = (if w >= 62 {
            radar_width.max(62)
        } else {
            radar_width
        })
        .min(w);
        let half = (w - 2) / 2;
        let cpu_h = (u32::from(h) * 4 / 7) as u16;
        // Reserve room for the full performance label even at minimum width.
        let first = (w - 8) / 3;
        return Some(Areas {
            mode_tabs: [
                Rect::new(x, y, first, 3),
                Rect::new(x + first + 1, y, first, 3),
                Rect::new(x + 2 * first + 2, y, w - 2 * first - 2, 3),
            ],
            radar: Rect::new(
                x + (w - radar_width) / 2,
                y + 3 + (radar_space - radar_height) / 2,
                radar_width,
                radar_height,
            ),
            radar_radius,
            fan_panel,
            fans: std::array::from_fn(|i| {
                Rect::new(x + 1 + i as u16 * half, fan_panel.y + 1, half, fh - 2)
            }),
            stats_cpu: Rect::new(rx, y, right, cpu_h),
            stats_mem: Rect::new(rx, y + cpu_h, right, h - cpu_h),
            ..common
        });
    }
    let pw = if a.width < 115 { 41 } else { 42 };
    let panel = Rect::new(a.right() - pw, y, pw, h);
    let row = |dy| Rect::new(panel.x + 1, y + dy, pw - 2, 1);
    let inner = pw - 2;
    // Keep at least 33 keyboard cells plus the four bezel columns.
    let available = (panel.x - x - 1).max(37);
    let tab_width = ((available - 2) / 3).min(15);
    let tabs = std::array::from_fn(|i| Rect::new(x + i as u16 * (tab_width + 1), y, tab_width, 3));

    let width = (available - 4).min(60);
    let count = (width / 3).clamp(11, 15);
    let side = (count + 1) / 3;
    let columns = [side, count - 2 * side, side];
    let body_h = (h - 3).min(24);
    let laptop = Rect::new(
        x + (available - width - 4) / 2,
        y + 3 + (h - 3 - body_h) / 2,
        width + 4,
        body_h,
    );
    // Reserve 12 key rows, two bezel rows, deck borders and a touchpad.
    let lid_height = (body_h.saturating_sub(21)).clamp(1, 3);
    // Split at column boundaries so drawing and hit testing share the same zones.
    let mut column = 0;
    let keys = columns.map(|n| {
        let start = width * column / count;
        column += n;
        Rect::new(
            laptop.x + 2 + start,
            laptop.y + lid_height + 2,
            width * column / count - start,
            12,
        )
    });

    // Seven rows above the ring, five below. Leave a half-cell rim at each pole.
    let columns_for = |rows: u16| (f32::from(rows) * aspect).round() as u16;
    // An odd number gives pure red and cyan an exact horizontal axis.
    let mut rows = (h - 14).min(((inner - 4) as f32 / aspect).ceil() as u16);
    while columns_for(rows) > inner - 4 {
        rows -= 1;
    }
    rows -= 1 - rows % 2;
    let diameter = columns_for(rows);
    let wheel = Rect::new(
        panel.x + (pw - diameter) / 2,
        y + 8 + (h - 14 - rows) / 2,
        diameter,
        rows,
    );
    let ring = Rect::new(wheel.x - 2, wheel.y - 1, diameter + 4, rows + 2);
    let brightness = row(h - 2);
    Some(Areas {
        laptop,
        columns,
        ring,
        brightness,
        tab_hint: Rect::new(a.x + 1, footer.y - 2, 8, 1),
        menu: std::array::from_fn(|i| {
            Rect::new(sidebar.x + 1, y + 5 + i as u16, sidebar.width - 2, 1)
        }),
        tabs,
        keys,
        panel,
        power: Rect {
            width: 21,
            ..row(1)
        },
        all: Rect::new(panel.right() - 18, y + 1, 17, 1),
        effects: std::array::from_fn(|i| {
            let start = inner * i as u16 / 4;
            Rect::new(
                panel.x + 1 + start,
                y + 3,
                inner * (i as u16 + 1) / 4 - start,
                3,
            )
        }),
        wheel,
        value: Rect::new(wheel.x, y + h - 5, wheel.width, 1),
        hex: row(h - 4),
        slider: Rect::new(brightness.x + 12, brightness.y, inner - 18, 1),
        ..common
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

    pub fn rim(&self, x: u16, y: u16, offset: f32) -> bool {
        let (dx, dy) = self.point(x, y, offset);
        let d = dx.hypot(dy) - self.radius();
        (0.65..=1.75).contains(&d)
    }

    pub fn stops(&self) -> [u16; 3] {
        let s = self.slider;
        [s.x, s.x + (s.width - 1) / 2, s.right() - 1]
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
        if inside(&self.quit) {
            return Some(Quit);
        }
        if let Some(i) = self.nav.iter().position(inside) {
            return Some(Page([super::Page::System, super::Page::Led][i]));
        }
        if let Some(i) = self.hints.iter().position(inside) {
            let dir = if x < self.hints[i].x + 3 { -1 } else { 1 };
            return Some(match self.page {
                super::Page::System => [
                    SelectMode,
                    Horizontal(dir),
                    Page(super::Page::System),
                    Page(super::Page::Led),
                    Horizontal(1),
                    Quit,
                ][i],
                super::Page::Led => [Apply, Navigate(dir), Horizontal(dir), Power, Reset, Quit][i],
            });
        }
        if self.page == super::Page::System {
            return self.mode_tabs.iter().position(inside).map(ModeTab);
        }
        for (rect, action) in [
            (self.tab_hint, Tab),
            (self.power, Power),
            (self.all, All),
            (self.hex, Hex),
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
        if inside(&self.brightness) {
            let stops = self.stops();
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
        None
    }
}
