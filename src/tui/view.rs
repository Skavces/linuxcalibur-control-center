use super::{Editor, Notice, Page, icons::Icons, layout::*};
use crate::model::{Effect, PowerMode, Rgb, Status};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Stylize},
    symbols::Marker,
    text::Line,
    widgets::canvas::{Canvas, Circle, Line as Stroke, Painter, Shape},
    widgets::{Block, BorderType, Paragraph, Wrap},
};

const BG: Color = Color::Rgb(11, 13, 16);
const EDGE: Color = Color::Rgb(135, 140, 149);
const TEXT: Color = Color::Rgb(231, 235, 240);
const MUTED: Color = Color::Rgb(174, 180, 190);
const FOCUS: Color = Color::Rgb(83, 222, 244);
const FOCUS_BG: Color = Color::Rgb(18, 47, 55);
const ORANGE: Color = Color::Rgb(255, 138, 30);
const AMBER: Color = Color::Rgb(58, 33, 8);
const DIM: Color = Color::Rgb(111, 119, 133);
const RIM: Color = Color::Rgb(51, 53, 58);

fn rgb(c: Rgb) -> Color {
    let [r, g, b] = c.channels();
    Color::Rgb(r, g, b)
}

fn row(r: Rect, dy: u16) -> Rect {
    Rect::new(r.x, r.y + dy, r.width, 1)
}
fn frame(color: Color) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(color)
}
fn rule(f: &mut Frame, r: Rect, color: Color) {
    let stroke = if color == FOCUS { "━" } else { "─" };
    f.render_widget(Line::from(stroke.repeat(r.width.into())).fg(color), r);
}

pub(super) fn draw(
    f: &mut Frame,
    e: &Editor,
    status: &Result<Status, String>,
    aspect: f32,
    icons: Icons,
) {
    draw_page(f, e, status, aspect, icons);
    if icons == Icons::ASCII {
        // Keep cell coordinates (including the LED wheel) identical in every icon mode.
        for cell in f.buffer_mut().content.iter_mut() {
            if cell.symbol().is_ascii() {
                continue;
            }
            let ch = match cell.symbol().chars().next().unwrap_or(' ') {
                'ı' => 'i',
                'İ' => 'I',
                'ş' => 's',
                'Ş' => 'S',
                'ğ' => 'g',
                'Ğ' => 'G',
                'ü' => 'u',
                'Ü' => 'U',
                'ç' => 'c',
                'Ç' => 'C',
                'ö' => 'o',
                'Ö' => 'O',
                '↑' => '^',
                '↓' => 'v',
                '←' => '<',
                '→' => '>',
                '─' | '━' | '—' | '–' => '-',
                '│' | '┃' => '|',
                '─'..='╿' => '+',
                '▀' | '▪' => '#',
                '°' => ' ',
                '·' => '.',
                '•' if cell.fg == ORANGE => '*',
                '•' => '.',
                '×' => 'x',
                _ => '?',
            };
            cell.set_char(ch);
        }
    }
}

fn draw_page(
    f: &mut Frame,
    e: &Editor,
    status: &Result<Status, String>,
    aspect: f32,
    icons: Icons,
) {
    let a = f.area();
    f.render_widget(Block::default().bg(BG).fg(TEXT), a);
    let Some(l) = areas(a, aspect, e.page) else {
        f.render_widget(
            Paragraph::new("Terminali en az 100 × 30 yapın.\nq veya Ctrl-C ile çıkış")
                .wrap(Wrap::default()),
            a,
        );
        return;
    };
    let title = Line::from(format!(" {}  CONTROL CENTER", icons.logo)).bold();
    let version = Line::from(concat!("v", env!("CARGO_PKG_VERSION"), "  |  Linux  |  "));
    let left = a.x + title.width() as u16 + 2;
    let right = l.quit.x - version.width() as u16;
    let slot = Rect::new(left, a.y, right.saturating_sub(left + 2), 1);
    f.render_widget(title, row(a, 0));
    f.render_widget(version, Rect::new(right, a.y, l.quit.x - right, 1));
    f.render_widget(Line::from("[q] Çık"), l.quit);
    rule(f, row(a, 1), EDGE);
    let sensors = match status {
        Ok(s) => {
            let cpu = format!("CPU {} {}°C", icons.temperature, s.cpu_c);
            let gpu = format!("GPU {} {}°C", icons.temperature, s.gpu_c);
            let fan = icons.fan;
            let full = format!(
                "{cpu} {fan} {} RPM  {gpu} {fan} {} RPM",
                s.cpu_rpm, s.gpu_rpm
            );
            [full, format!("{cpu}  {gpu}"), cpu]
                .into_iter()
                .map(Line::from)
                .find(|line| line.width() <= usize::from(slot.width))
                .unwrap_or_default()
        }
        Err(reason) => Line::from(format!("Sensör: {reason}")),
    };
    f.render_widget(sensors.fg(MUTED).centered(), slot);
    sidebar(f, e, &l, icons);
    match e.page {
        Page::System => system_page(f, e, &l, status.as_ref().ok(), aspect.into(), icons),
        Page::Led => {
            keyboard(f, e, &l, icons);
            controls(f, e, &l, icons);
        }
    }
    footer(f, e, &l, icons);
}

fn sidebar(f: &mut Frame, e: &Editor, l: &Areas, icons: Icons) {
    f.render_widget(frame(EDGE), l.sidebar);
    let focused = e.focus == super::SIDEBAR;
    for (r, (page, icon, title)) in l.nav.into_iter().zip([
        (Page::System, icons.cpu, "Sistem Modu"),
        (Page::Led, icons.led, "LED Kontrol"),
    ]) {
        let active = e.page == page;
        let accent = if active { icons.accent } else { ' ' };
        let bar = Paragraph::new(format!("{accent} {icon} {title}"));
        f.render_widget(
            if active {
                bar.bold().fg(ORANGE).bg(AMBER)
            } else {
                bar.fg(MUTED)
            },
            r,
        );
    }
    if e.page == Page::System {
        return;
    }
    f.render_widget(
        Line::from(" TANIMLAR").fg(MUTED).bold(),
        Rect {
            y: l.menu[0].y - 1,
            ..l.menu[0]
        },
    );
    for (i, &r) in l.menu.iter().take(e.presets.0.len() + 1).enumerate() {
        let selected = focused && e.cursor == i;
        let active = e.active == Some(i);
        let label = if let Some(p) = e.presets.0.get(i) {
            let number = if i < 9 { (b'1' + i as u8) as char } else { ' ' };
            let mark = if active { icons.dot } else { ' ' };
            let dirty = if active && p.keyboard != e.preset_keyboard() {
                "*"
            } else {
                ""
            };
            if let Some(input) = e.rename.as_ref().filter(|_| selected) {
                format!("{mark} {input}_")
            } else {
                format!("{} {number} {mark}{dirty} {}", icons.palette, p.name)
            }
        } else {
            format!(" {} Tanım ekle", icons.add)
        };
        sidebar_item(f, r, label, selected, active);
    }
}

fn sidebar_item(f: &mut Frame, r: Rect, label: String, selected: bool, active: bool) {
    let ink = if selected {
        FOCUS
    } else if active {
        ORANGE
    } else {
        TEXT
    };
    let mut item = Paragraph::new(label).fg(ink);
    if selected {
        item = item.bg(FOCUS_BG).bold();
    }
    f.render_widget(item, r);
}

fn footer(f: &mut Frame, e: &Editor, l: &Areas, icons: Icons) {
    let ink = match e.notice {
        Notice::Info => TEXT,
        Notice::Error => Color::LightRed,
        Notice::Warning => Color::Yellow,
    };
    f.render_widget(
        Paragraph::new(e.message.as_str())
            .fg(ink)
            .bold()
            .wrap(Wrap { trim: true }),
        l.message,
    );
    f.render_widget(frame(EDGE), l.footer);
    let bar = row(l.footer, 1);
    if let Some(name) = &e.rename {
        f.render_widget(
            Line::from(format!(
                "Yeni ad {} {name}_    Enter onayla   Esc iptal",
                icons.separator
            ))
            .centered(),
            bar,
        );
    } else if e.hex.is_some() {
        f.render_widget(
            Line::from("RRGGBB   Enter onayla   Esc iptal   Backspace sil").centered(),
            bar,
        );
    } else {
        if e.page == Page::Led && e.message.is_empty() {
            f.render_widget(Line::from("Tab Odak").fg(MUTED), l.tab_hint);
            let context = Rect::new(l.tab_hint.right() + 3, l.message.y, l.message.width - 11, 1);
            if e.focus == super::SIDEBAR {
                let hint = format!(
                    "S Kaydet {d} N Yeniden adlandır {d} Del Sil {d} 1-9 Hızlı geçiş",
                    d = icons.separator
                );
                f.render_widget(Line::from(hint).fg(MUTED), context);
                if let Some(p) = e.presets.0.get(e.cursor)
                    && Line::from(p.name.as_str()).width() + 7 > usize::from(l.menu[0].width)
                {
                    f.render_widget(Line::from(p.name.as_str()).fg(FOCUS), row(l.message, 1));
                }
            } else if e.focus < 3 {
                f.render_widget(Line::from("c Kopyala   Shift+←→ +/-1").fg(MUTED), context);
            }
        }
        for (i, (key, mut label)) in l.labels.into_iter().enumerate() {
            if i == 2 && e.page == Page::Led {
                label = match e.focus {
                    super::SIDEBAR => "Seç / Ekle",
                    3 => "Efekt",
                    4 => "Parlaklık",
                    _ if e.rgb_edit => "RGB +/-8",
                    _ => label,
                };
            }
            f.render_widget(
                Line::from(vec![key.fg(ORANGE).bold(), format!(" {label}").fg(TEXT)]),
                l.hints[i],
            );
        }
    }
}

fn keyboard(f: &mut Frame, e: &Editor, l: &Areas, icons: Icons) {
    for (i, tab) in l.tabs.into_iter().enumerate() {
        let active = i == e.zone;
        let title = ["Bölge A", "Bölge B", "Bölge C"][i];
        let (border, label) = if active {
            (
                Block::bordered()
                    .border_type(BorderType::Thick)
                    .border_style(ORANGE),
                title.fg(ORANGE).bold(),
            )
        } else {
            (frame(EDGE), title.fg(MUTED))
        };
        f.render_widget(
            Paragraph::new(Line::from(label)).centered().block(border),
            tab,
        );
        if e.focus == i {
            f.render_widget(Line::from("━━━").centered().fg(FOCUS), row(tab, 0));
        }
    }
    let body = l.laptop;
    let deck_y = l.keys[0].y - 2;
    let lid = Rect {
        height: deck_y - body.y,
        ..body
    };
    if lid.height == 1 {
        rule(f, lid, EDGE);
    } else {
        f.render_widget(frame(EDGE), lid);
    }
    let hinge = lid.width * 3 / 5;
    let seam = Rect::new(lid.x + (lid.width - hinge) / 2, lid.bottom() - 1, hinge, 1);
    if lid.height == 3 {
        let line = format!("╭{}╮", "─".repeat((hinge - 2).into()));
        f.render_widget(
            Line::from(line).fg(DIM),
            Rect {
                y: seam.y - 1,
                ..seam
            },
        );
        for x in [seam.x, seam.right() - 1] {
            f.buffer_mut()[(x, seam.y)].set_symbol("┴");
        }
    } else {
        rule(f, seam, DIM);
    }
    let deck = Rect::new(body.x, deck_y, body.width, body.bottom() - deck_y);
    f.render_widget(frame(EDGE).title(format!(" {} ", icons.logo)), deck);
    let bezel = Rect::new(deck.x + 1, deck.y + 1, deck.width - 2, l.keys[0].height + 2);
    f.render_widget(frame(DIM), bezel);
    for (i, r) in l.keys.into_iter().enumerate() {
        let ink = if e.keyboard.effect.is_off() {
            DIM
        } else {
            let mut hsv = super::Hsv::from_rgb(e.keyboard.colors[i], 0.);
            hsv.v = hsv.v.max(0.55) * if e.zone == i { 1. } else { 0.68 };
            rgb(hsv.rgb())
        };
        let count = l.columns[i];
        for j in 0..6 {
            let mut k = 0;
            while k < count {
                let span = match (i, j, k) {
                    (1, 5, 0) => count - 1,
                    (0, 2..=4, 0) => 2,
                    (2, 1..=3, n) if n == count - 2 => 2,
                    _ => 1,
                };
                let start = r.width * k / count;
                k += span;
                let key = Rect::new(r.x + start, r.y + 2 * j, r.width * k / count - start, 2);
                f.render_widget(Block::bordered().border_style(ink), key);
            }
        }
    }
    let room = deck.bottom() - 1 - bezel.bottom();
    let pad_h = (room - 1).min(4);
    let pad_y = bezel.bottom() + (room - pad_h).div_ceil(2);
    f.render_widget(
        frame(DIM),
        Rect::new(body.x + body.width / 4, pad_y, body.width / 2, pad_h),
    );
}

fn controls(f: &mut Frame, e: &Editor, l: &Areas, icons: Icons) {
    f.render_widget(frame(EDGE), l.panel);
    let off = e.keyboard.effect.is_off();
    for (r, on, name) in [
        (l.power, !off, "LED açık/kapalı"),
        (l.all, e.all, "Hepsini seç"),
    ] {
        let badge = if on {
            "[ON]".fg(ORANGE).bold()
        } else {
            "[OFF]".fg(MUTED)
        };
        f.render_widget(Line::from(vec![badge, format!(" {name}").into()]), r);
    }
    let focused = e.focus == 3;
    let accent = if focused { FOCUS } else { EDGE };
    rule(
        f,
        Rect {
            y: l.effects[0].y - 1,
            ..l.brightness
        },
        accent,
    );
    rule(
        f,
        Rect {
            y: l.effects[0].bottom(),
            ..l.brightness
        },
        accent,
    );
    for ((r, &(effect, name)), icon) in l
        .effects
        .into_iter()
        .zip(Effect::active())
        .zip(icons.effects)
    {
        let (first, last) = name.split_once(' ').unwrap_or((name, ""));
        let mut tile = Paragraph::new(format!("{icon} \n{first}\n{last}")).centered();
        tile = if e.keyboard.effect == effect {
            if focused {
                tile.bg(FOCUS_BG).fg(FOCUS).bold()
            } else {
                tile.bg(AMBER).fg(ORANGE).bold()
            }
        } else if off {
            tile.fg(DIM)
        } else {
            tile.fg(MUTED)
        };
        f.render_widget(tile, r);
    }
    picker(f, e, l, icons);
    let focused = e.focus == 4;
    rule(
        f,
        Rect {
            y: l.slider.y - 1,
            ..l.brightness
        },
        if focused { FOCUS } else { EDGE },
    );
    let n = usize::from(e.keyboard.level.number());
    let s = l.slider;
    let stop = l.stops()[n];
    let label = "Parlaklık: [";
    let bar = Line::from(vec![
        label.into(),
        format!("{}{}", "━".repeat((stop - s.x).into()), icons.dot).fg(if off {
            DIM
        } else {
            ORANGE
        }),
        "─".repeat((s.right() - 1 - stop).into()).fg(MUTED),
        "] ".into(),
        format!("{}%", [33, 67, 100][n]).fg(ORANGE).bold(),
    ]);
    f.render_widget(
        if focused {
            bar.fg(FOCUS).bg(FOCUS_BG).bold()
        } else {
            bar
        },
        l.brightness,
    );
}

fn contrast(c: Rgb) -> Color {
    let [r, g, b] = c.channels().map(u32::from);
    if r * 3 + g * 6 + b > 1200 { BG } else { TEXT }
}

// The center lies between the two half-block samples of the selected cell.
pub(super) fn marker_pixel((mx, my): (u16, u16), x: u16, y: u16, offset: f32) -> bool {
    let dx = f32::from(x.abs_diff(mx));
    let dy = 2. * (f32::from(y) - f32::from(my) + offset);
    (1.0..=1.75).contains(&dx.hypot(dy))
}

fn picker(f: &mut Frame, e: &Editor, l: &Areas, icons: Icons) {
    let marker = l.marker(e.hsv);
    let selected = l
        .wheel_color(super::Hsv { v: 1., ..e.hsv }, marker.0, marker.1)
        .rgb();
    let outline = contrast(selected);
    for y in l.ring.y..l.ring.bottom() {
        for x in l.ring.x..l.ring.right() {
            let [a, b] = l.pixels(x, y);
            let [top, bottom] = [(a, -0.25), (b, 0.25)].map(|(c, offset)| {
                if marker_pixel(marker, x, y, offset) {
                    return outline;
                }
                match c {
                    Some(c) => rgb(c),
                    None if l.rim(x, y, offset) => RIM,
                    None => BG,
                }
            });
            f.buffer_mut()[(x, y)]
                .set_symbol("▀")
                .set_fg(top)
                .set_bg(bottom);
        }
    }
    let bar = l.value;
    let cursor = bar.x + (e.hsv.v * f32::from(bar.width - 1)).round() as u16;
    for x in bar.x..bar.right() {
        let c = super::Hsv {
            v: l.value_at(x),
            ..e.hsv
        }
        .rgb();
        f.buffer_mut()[(x, bar.y)]
            .set_symbol(if x == cursor { "│" } else { " " })
            .set_fg(contrast(c))
            .set_bg(rgb(c));
    }
    let color = e.keyboard.colors[e.zone];
    let hex = e
        .hex
        .as_ref()
        .map_or_else(|| format!("#{color}"), |s| format!("#{s:_<6}"));
    let mut parts = vec![format!("{} ", icons.dot).fg(rgb(color)), hex.bold()];
    for (i, (name, n)) in ["R", "G", "B"]
        .into_iter()
        .zip(color.channels())
        .enumerate()
    {
        parts.push("  ".into());
        let label = format!("{name} {n:>3}");
        parts.push(if e.focus < 3 && e.channel == i {
            label.fg(FOCUS).bold()
        } else {
            label.fg(MUTED)
        });
    }
    parts.push("  x Hex".fg(TEXT));
    f.render_widget(Line::from(parts).centered(), l.hex);
}

// illustrative, not measured; not verified against the vendor app
// PowerMode::ALL order, axes clockwise from noise reduction.
const RADAR: [[f64; 5]; 3] = [
    [1., 1., 0.4, 0.4, 0.5],
    [0.7, 0.8, 0.85, 0.85, 0.75],
    [0.4, 0.5, 1., 1., 1.],
];

fn vertex(i: usize, radius: f64, aspect: f64) -> (f64, f64) {
    let angle = std::f64::consts::TAU * i as f64 / 5.;
    (radius * angle.sin(), radius * angle.cos() / aspect)
}

struct RadarFill {
    points: [(f64, f64); 5],
    dot_columns: usize,
    dot_rows: usize,
    row_stride: usize,
}

impl Shape for RadarFill {
    fn draw(&self, painter: &mut Painter<'_, '_>) {
        let (&[left, right], &[bottom, top]) = painter.bounds();
        let x_scale = (self.dot_columns - 1) as f64 / (right - left);
        let y_step = (top - bottom) / (self.dot_rows - 1) as f64;
        for row in (0..self.dot_rows).step_by(self.row_stride) {
            let y = top - row as f64 * y_step;
            let mut start = f64::INFINITY;
            let mut end = f64::NEG_INFINITY;
            for (i, &(x1, y1)) in self.points.iter().enumerate() {
                let (x2, y2) = self.points[(i + 1) % 5];
                if y1 != y2 && (y1.min(y2)..=y1.max(y2)).contains(&y) {
                    let x = x1 + (x2 - x1) * ((y - y1) / (y2 - y1));
                    start = start.min(x);
                    end = end.max(x);
                }
            }
            if start <= end {
                // Round inward so the first and last dots stay inside the polygon.
                let first = ((start - left) * x_scale).ceil() as usize;
                let last = ((end - left) * x_scale).floor() as usize;
                for column in first..=last {
                    painter.paint(column, row, Color::Rgb(145, 69, 13));
                }
            }
        }
    }
}

fn radar(
    f: &mut Frame,
    area: Rect,
    radius: f64,
    mode: Option<PowerMode>,
    aspect: f64,
    marker: Marker,
) {
    let w = f64::from(area.width);
    let h = f64::from(area.height - 2);
    let full = area.width >= 62;
    // The lower vertices extend cos(36°) radii below the center.
    let top = h / 2. + 0.095 * radius / aspect;
    let plot = Rect::new(area.x, area.y + 1, area.width, area.height - 2);
    let points = PowerMode::ALL
        .iter()
        .position(|&m| Some(m) == mode)
        .map(|i| RADAR[i].map(|value| radius * value.clamp(0., 1.)))
        .map(|radii| std::array::from_fn(|i| vertex(i, radii[i], aspect)));
    let canvas = Canvas::default()
        .marker(marker)
        .background_color(BG)
        .x_bounds([-w / 2., w / 2.])
        .y_bounds([top - h, top])
        .paint(|ctx| {
            let stroke = |(x1, y1), (x2, y2), color| Stroke {
                x1,
                y1,
                x2,
                y2,
                color,
            };
            for i in 0..5 {
                ctx.draw(&stroke((0., 0.), vertex(i, radius, aspect), RIM));
                for n in 1..=3 {
                    let r = radius * f64::from(n) / 3.;
                    ctx.draw(&stroke(
                        vertex(i, r, aspect),
                        vertex((i + 1) % 5, r, aspect),
                        if n == 3 { DIM } else { RIM },
                    ));
                }
            }
            let Some(points) = points else { return };
            let (columns, rows, row_stride) = if marker == Marker::Braille {
                // Leave two dot rows per cell for the grid and axes to show through.
                (2, 4, 2)
            } else {
                (1, 1, 1)
            };
            // Keep the grid and fill on the same layer so their Braille dots merge.
            ctx.draw(&RadarFill {
                points,
                dot_columns: usize::from(plot.width) * columns,
                dot_rows: usize::from(plot.height) * rows,
                row_stride,
            });
            for (i, p) in points.into_iter().enumerate() {
                ctx.draw(&stroke(p, points[(i + 1) % 5], ORANGE));
                ctx.draw(&Circle {
                    x: p.0,
                    y: p.1,
                    radius: 0.35,
                    color: ORANGE,
                });
            }
        });
    f.render_widget(canvas, plot);
    let [noise, energy, cpu, gpu] = if full {
        [
            "Gürültü Azaltma",
            "Enerji Tasarrufu",
            "CPU Performansı",
            "GPU Performansı",
        ]
    } else {
        ["Gürültü", "Enerji", "CPU", "GPU"]
    };
    let padding = (top - radius / aspect).floor() as u16;
    f.render_widget(Line::from(noise).centered().fg(MUTED), row(area, padding));
    let side_y = (top - vertex(1, radius, aspect).1).floor() as u16 + 1;
    for (dy, left, right, offset) in [
        (side_y, "Soğutma", energy, vertex(1, radius, aspect).0 + 1.),
        (
            area.height - 1 - padding,
            gpu,
            cpu,
            (vertex(2, radius, aspect).0 - cpu.chars().count() as f64 / 2.).max(1.),
        ),
    ] {
        let len = (w / 2. - offset) as u16;
        let r = Rect::new(area.x, area.y + dy, len, 1);
        f.render_widget(Line::from(left).right_aligned().fg(MUTED), r);
        f.render_widget(
            Line::from(right).fg(MUTED),
            Rect {
                x: area.right() - len,
                ..r
            },
        );
    }
    if mode.is_none() {
        f.render_widget(
            Line::from(" Mod seçilmedi ").fg(TEXT).bg(BG).centered(),
            row(area, area.height / 2),
        );
    }
}

fn system_page(
    f: &mut Frame,
    e: &Editor,
    l: &Areas,
    status: Option<&Status>,
    aspect: f64,
    icons: Icons,
) {
    for (i, tab) in l.mode_tabs.into_iter().enumerate() {
        let focused = i == e.mode_tab;
        let active = e.power == Some(PowerMode::ALL[i]);
        let title = ["Ofis Modu", "Oyun", "Yüksek Performans"][i];
        let border = if focused {
            FOCUS
        } else if active {
            ORANGE
        } else {
            EDGE
        };
        let label = Paragraph::new(title).centered().block(frame(border));
        let label = if active {
            label.fg(ORANGE).bg(AMBER).bold()
        } else if focused {
            label.fg(FOCUS).bg(FOCUS_BG)
        } else {
            label.fg(MUTED)
        };
        f.render_widget(label, tab);
    }
    let marker = if icons == Icons::ASCII {
        Marker::Dot
    } else {
        Marker::Braille
    };
    radar(f, l.radar, l.radar_radius, e.power, aspect, marker);
    f.render_widget(frame(EDGE).title(" FAN HIZI "), l.fan_panel);
    for (area, (name, rpm)) in l.fans.into_iter().zip([
        ("CPU", status.map(|s| s.cpu_rpm)),
        ("GPU", status.map(|s| s.gpu_rpm)),
    ]) {
        let ring = Rect {
            height: area.height - 1,
            ..area
        };
        let x = f64::from(ring.width) / 2.;
        let y = f64::from(ring.height) * aspect / 2.;
        let radius = x.min(y) - 0.3;
        f.render_widget(
            Canvas::default()
                .marker(marker)
                .background_color(BG)
                .x_bounds([-x, x])
                .y_bounds([-y, y])
                .paint(|ctx| {
                    ctx.draw(&Circle {
                        x: 0.,
                        y: 0.,
                        radius,
                        color: ORANGE,
                    })
                }),
            ring,
        );
        let value = rpm.map_or_else(|| "—".into(), |v| v.to_string());
        f.render_widget(
            Line::from(value).centered().bold(),
            row(ring, ring.height / 2),
        );
        f.render_widget(
            Line::from(format!("{} {name} FAN", icons.fan))
                .centered()
                .fg(MUTED),
            row(area, area.height - 1),
        );
    }
    stats(f, l, e.sysinfo, status, icons);
}

fn meter(f: &mut Frame, area: Rect, percent: Option<u32>) {
    let n = usize::from(area.width);
    let filled = (percent.unwrap_or(0).min(100) as usize * n + 50) / 100;
    f.render_widget(
        Line::from(vec![
            "▪".repeat(filled).fg(ORANGE),
            "▪".repeat(n - filled).fg(RIM),
        ]),
        area,
    );
}

fn stats(
    f: &mut Frame,
    l: &Areas,
    info: crate::sysinfo::SysInfo,
    status: Option<&Status>,
    icons: Icons,
) {
    let cpu = l.stats_cpu;
    f.render_widget(frame(EDGE).title(" CPU ve GPU "), cpu);
    let inset = |area: Rect, dy| Rect::new(area.x + 2, area.y + dy, area.width - 4, 1);
    let cpu_pad = (cpu.height / 2 - 5) / 2;
    let ghz = info
        .cpu_ghz
        .map_or_else(|| "—".into(), |v| format!("{v:.2}"));
    let load = info
        .cpu_percent
        .map_or_else(|| "—".into(), |v| format!("{v}%"));
    for (dy, name, speed, temp) in [
        (
            1 + cpu_pad,
            "CPU",
            format!("{ghz} GHz  {load}"),
            status.map(|s| s.cpu_c),
        ),
        (
            cpu.height / 2 + 1 + cpu_pad,
            "GPU",
            "— GHz  —".into(),
            status.map(|s| s.gpu_c),
        ),
    ] {
        let r = inset(cpu, dy);
        f.render_widget(Line::from(format!("{} {name}", icons.cpu)).bold(), r);
        f.render_widget(Line::from(speed).right_aligned().fg(MUTED), r);
        if name == "CPU" {
            meter(f, inset(cpu, dy + 1), info.cpu_percent.map(u32::from));
        }
        let asleep = name == "GPU" && temp == Some(0);
        let value = if asleep {
            "Uykuda".into()
        } else {
            temp.map_or_else(|| "—".into(), |v| format!("{v}°C"))
        };
        f.render_widget(
            Line::from(format!("{} {value}", icons.temperature)).fg(MUTED),
            inset(cpu, dy + 2),
        );
        if !asleep {
            meter(f, inset(cpu, dy + 3), temp);
        }
    }
    rule(f, inset(cpu, cpu.height / 2), RIM);
    let mem = l.stats_mem;
    f.render_widget(frame(EDGE).title(" Bellek ve Disk "), mem);
    let mem_pad = (mem.height / 2 - 4) / 2;
    for (dy, icon, name, usage) in [
        (1 + mem_pad, icons.memory, "RAM", info.ram),
        (mem.height / 2 + mem_pad, icons.disk, "SSD", info.disk),
    ] {
        let r = inset(mem, dy);
        f.render_widget(Line::from(format!("{icon} {name}")).bold(), r);
        let percent = usage.map(|u| u.percent());
        f.render_widget(
            Line::from(percent.map_or_else(|| "—".into(), |p| format!("{p}%")))
                .right_aligned()
                .fg(ORANGE),
            r,
        );
        let size = usage.map_or_else(
            || "—".into(),
            |u| format!("{:.1}/{:.1} GB", u.used as f64 / 1e9, u.total as f64 / 1e9),
        );
        f.render_widget(Line::from(size).fg(MUTED), inset(mem, dy + 1));
        meter(f, inset(mem, dy + 2), percent.map(u32::from));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radar_fill_paints_only_dots_inside_the_polygon() {
        use ratatui::{buffer::Buffer, widgets::Widget};

        let area = Rect::new(0, 0, 5, 3);
        let fill = RadarFill {
            points: [(4., 0.2), (7.7, 2.3), (6.4, 4.5), (1.6, 4.5), (0.3, 2.3)],
            dot_columns: 10,
            dot_rows: 12,
            row_stride: 2,
        };
        let mut buf = Buffer::empty(area);
        Canvas::default()
            .marker(Marker::Braille)
            .x_bounds([0., 9.])
            .y_bounds([0., 5.5])
            .paint(|ctx| ctx.draw(&fill))
            .render(area, &mut buf);

        let bits = [[1, 2, 4, 64], [8, 16, 32, 128]];
        for column in 0..fill.dot_columns {
            for row in 0..fill.dot_rows {
                let x = column as f64;
                let y = 5.5 - row as f64 / 2.;
                let inside = fill.points.iter().enumerate().all(|(i, &(x1, y1))| {
                    let (x2, y2) = fill.points[(i + 1) % 5];
                    (x2 - x1) * (y - y1) - (y2 - y1) * (x - x1) >= -1e-12
                });
                let symbol = buf[((column / 2) as u16, (row / 4) as u16)].symbol();
                let dots = u32::from(symbol.chars().next().unwrap()).saturating_sub(0x2800);
                assert_eq!(
                    dots & bits[column % 2][row % 4] != 0,
                    inside && row % 2 == 0,
                    "{x}, {y}"
                );
            }
        }
    }

    #[test]
    fn radar_geometry_and_values() {
        let points: [_; 5] = std::array::from_fn(|i| vertex(i, 1., 2.));
        assert_eq!(points[0], (0., 0.5));
        assert!(points[1].0 > 0. && points[1].1 > 0.);
        for (i, (x, y)) in points.into_iter().enumerate() {
            let (u, v) = points[(i + 1) % 5];
            assert!((x.hypot(2. * y) - 1.).abs() < 1e-12);
            let side = 2. * (std::f64::consts::PI / 5.).sin();
            assert!(((x - u).hypot(2. * (y - v)) - side).abs() < 1e-12);
        }
        assert!(RADAR.iter().flatten().all(|v| (0.0..=1.).contains(v)));
    }
}
