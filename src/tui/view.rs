use super::{Editor, Notice, icons::Icons, layout::*};
use crate::model::{Effect, PowerMode, Rgb, Status};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Stylize},
    text::Line,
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
    let a = f.area();
    f.render_widget(Block::default().bg(BG).fg(TEXT), a);
    let Some(l) = areas(a, aspect) else {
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
            e.limits
                .map(|[pl1, pl2]| format!("{full}  PL1 {pl1} W · PL2 {pl2} W"))
                .into_iter()
                .chain([full, format!("{cpu}  {gpu}"), cpu])
                .map(Line::from)
                .find(|line| line.width() <= usize::from(slot.width))
                .unwrap_or_default()
        }
        Err(reason) => Line::from(format!("Sensör: {reason}")),
    };
    f.render_widget(sensors.fg(MUTED).centered(), slot);
    sidebar(f, e, &l, icons);
    keyboard(f, e, &l, icons);
    controls(f, e, &l, icons);
    footer(f, e, &l, icons);
}

fn sidebar(f: &mut Frame, e: &Editor, l: &Areas, icons: Icons) {
    f.render_widget(frame(EDGE), l.sidebar);
    let focused = e.focus == super::SIDEBAR;
    let mut bar = Paragraph::new(format!("{} {} LED Kontrol", icons.accent, icons.led))
        .bold()
        .fg(ORANGE)
        .bg(AMBER);
    if focused && e.cursor == super::LED_CONTROL {
        bar = bar.underlined();
    }
    f.render_widget(bar, l.led_control);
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
    f.render_widget(
        Line::from(" SİSTEM MODU").fg(MUTED).bold(),
        Rect {
            y: l.modes[0].y - 1,
            ..l.modes[0]
        },
    );
    for (i, mode) in PowerMode::ALL.into_iter().enumerate() {
        let active = e.power == Some(mode);
        let mark = if active { icons.dot } else { ' ' };
        sidebar_item(
            f,
            l.modes[i],
            format!("{mark} {mode}"),
            focused && e.cursor == e.mode_start() + i,
            active,
        );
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
        if e.message.is_empty() {
            f.render_widget(Line::from("Tab Odak").fg(MUTED), l.tab_hint);
            let context = Rect::new(l.tab_hint.right() + 3, l.message.y, l.message.width - 11, 1);
            if e.focus == super::SIDEBAR && (e.mode_start()..super::LED_CONTROL).contains(&e.cursor)
            {
                f.render_widget(
                    Line::from(format!("Enter Modu uygula   {} Son seçilen mod", icons.dot))
                        .fg(MUTED),
                    context,
                );
            } else if e.focus == super::SIDEBAR {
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
            if i == 2 {
                label = match e.focus {
                    super::SIDEBAR if (e.mode_start()..super::LED_CONTROL).contains(&e.cursor) => {
                        "Modu seç"
                    }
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
