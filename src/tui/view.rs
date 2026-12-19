use super::{Editor, Notice, layout::*};
use crate::model::{Effect, Keyboard, Rgb, Status};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Stylize},
    text::Line,
    widgets::{Block, Paragraph, Wrap},
};

const BG: Color = Color::Rgb(15, 17, 21);
const PANEL: Color = Color::Rgb(24, 27, 33);
const EDGE: Color = Color::Rgb(61, 67, 77);
const TEXT: Color = Color::Rgb(231, 235, 240);
const MUTED: Color = Color::Rgb(158, 168, 183);
const FOCUS: Color = Color::Rgb(83, 222, 244);
const ORANGE: Color = Color::Rgb(255, 138, 30);
const DIM: Color = Color::Rgb(111, 119, 133);

fn rgb(c: Rgb) -> Color {
    let [r, g, b] = c.channels();
    Color::Rgb(r, g, b)
}

fn row(r: Rect, dy: u16) -> Rect {
    Rect::new(r.x, r.y + dy, r.width, 1)
}

pub(super) fn draw(f: &mut Frame, e: &Editor, status: &Result<Status, String>, aspect: f32) {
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
    f.render_widget(
        Line::from("  ▰▰  CONTROL CENTER").fg(TEXT).bold(),
        row(a, 0),
    );
    f.render_widget(
        Line::from(concat!("v", env!("CARGO_PKG_VERSION"), " | Linux | "))
            .right_aligned()
            .fg(MUTED),
        Rect {
            width: a.width - 9,
            ..row(a, 0)
        },
    );
    f.render_widget(Line::from("[q] Çık").fg(TEXT), l.quit);
    let sensors = match status {
        Ok(s) => format!(
            "  CPU  {} °C   {} RPM     │     GPU  {} °C   {} RPM",
            s.cpu_c, s.cpu_rpm, s.gpu_c, s.gpu_rpm
        ),
        Err(reason) => format!("  Sensör: {reason}"),
    };
    f.render_widget(Line::from(sensors).fg(MUTED), row(a, 1));
    f.render_widget(Line::from("─".repeat(a.width.into())).fg(EDGE), row(a, 2));
    f.render_widget(
        Block::default().bg(PANEL),
        Rect::new(a.x, l.panel.y, l.menu[0].width, l.panel.height),
    );
    let sidebar = Rect {
        y: l.panel.y,
        ..l.menu[0]
    };
    let led_control = Line::from("▌ LED Kontrol").bold();
    let led_control = if e.focus == super::SIDEBAR && e.cursor == super::LED_CONTROL {
        led_control.fg(FOCUS).bg(EDGE)
    } else {
        led_control.fg(ORANGE).bg(Color::Rgb(54, 37, 25))
    };
    f.render_widget(led_control, l.led_control);
    f.render_widget(Line::from("  TANIMLAR").fg(MUTED).bold(), row(sidebar, 3));
    for (i, r) in l.menu.iter().take(e.presets.0.len() + 1).enumerate() {
        let focused = e.focus == super::SIDEBAR && e.cursor == i;
        let active = e.active == Some(i);
        let label = if let Some(p) = e.presets.0.get(i) {
            let mark = if active { "●" } else { " " };
            if let Some(input) = e.rename.as_ref().filter(|_| focused) {
                format!("{mark} {input}_")
            } else {
                let dirty = if active && p.keyboard != e.preset_keyboard() {
                    "*"
                } else {
                    ""
                };
                format!("{mark}{dirty} {}", p.name)
            }
        } else {
            "  + Tanım ekle".into()
        };
        let mut line = Line::from(label).fg(if active { ORANGE } else { TEXT });
        if focused {
            line = line.fg(FOCUS).bg(EDGE).bold();
        }
        f.render_widget(line, *r);
    }
    for (i, label) in ["  1–9 Uygula", "  s Kaydet", "  n Adlandır", "  d Sil"]
        .into_iter()
        .enumerate()
    {
        f.render_widget(
            Line::from(label).fg(MUTED),
            row(sidebar, l.panel.height - 5 + i as u16),
        );
    }
    keyboard(f, e, &l);
    controls(f, e, &l);
    let ink = match e.notice {
        Notice::Info => TEXT,
        Notice::Error => Color::LightRed,
        Notice::Warning => Color::Yellow,
    };
    f.render_widget(
        Paragraph::new(e.message.as_str())
            .fg(ink)
            .bg(PANEL)
            .bold()
            .wrap(Wrap { trim: true }),
        l.message,
    );
    if e.focus == super::SIDEBAR
        && e.rename.is_none()
        && let Some(p) = e.presets.0.get(e.cursor)
        && Line::from(p.name.as_str()).width() + 3 > sidebar.width as usize
    {
        f.render_widget(
            Line::from(p.name.as_str()).centered().fg(FOCUS),
            row(a, a.height - 2),
        );
    }
    let footer = row(a, a.height - 1);
    f.render_widget(Block::default().bg(PANEL), footer);
    if let Some(name) = &e.rename {
        f.render_widget(
            Line::from(format!("Yeni ad · {name}_    Enter onayla   Esc iptal"))
                .centered()
                .fg(TEXT),
            footer,
        );
    } else if e.hex.is_some() {
        f.render_widget(
            Line::from("RRGGBB   Enter onayla   Esc iptal   Backspace sil")
                .centered()
                .fg(TEXT),
            footer,
        );
    } else {
        let mut labels = HINTS;
        match e.focus {
            super::SIDEBAR => {
                labels[0] = "Uygula";
                labels[1] = "↑↓ Tanım";
                labels[2] = match e.cursor {
                    super::LED_CONTROL => "",
                    i if i == e.presets.0.len() => "Enter Ekle",
                    _ => "Enter Seç",
                };
            }
            3 => {
                labels[1] = "↑↓ Efekt";
                labels[2] = "←→ Efekt";
            }
            4 => {
                labels[1] = "↑↓ Işık";
                labels[2] = "←→ Işık";
            }
            _ if e.rgb_edit => labels[2] = "←→ ±8",
            _ => {}
        }
        if a.width >= 128 && e.focus < 3 {
            let extra = Rect::new(l.hints[7].right() + 1, footer.y, 11, 1);
            f.render_widget(Line::from("Shift+←→ ±1").fg(MUTED), extra);
            f.render_widget(
                Line::from("c Kopyala").fg(MUTED),
                Rect::new(l.hints[0].x - 11, footer.y, 10, 1),
            );
        }
        for (r, label) in l.hints.into_iter().zip(labels) {
            f.render_widget(Line::from(label).centered().fg(TEXT).bg(EDGE), r);
        }
    }
}

fn keyboard(f: &mut Frame, e: &Editor, l: &Areas) {
    for i in 0..3 {
        let active = e.zone == i;
        let focused = e.focus == i;
        let accent = if active { TEXT } else { EDGE };
        let tab = l.tabs[i];
        let title = ["Bölge A", "Bölge B", "Bölge C"][i];
        let label = if active {
            title.white().bold().underlined()
        } else {
            title.fg(MUTED)
        };
        let marker = if focused {
            "› ".fg(FOCUS).bold()
        } else {
            "  ".into()
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![marker, label, "  ".into()]))
                .centered()
                .block(Block::bordered().border_style(if focused { FOCUS } else { EDGE })),
            tab,
        );
        let r = l.keys[i];
        let color = e.keyboard.colors[i];
        let ink = if e.keyboard.effect.is_off() {
            EDGE
        } else {
            rgb(color)
        };
        let block = Block::bordered().border_style(accent).bg(PANEL).title(
            Line::from(format!(" {} ", Keyboard::ZONES[i].1))
                .centered()
                .fg(if active { TEXT } else { MUTED }),
        );
        f.render_widget(block, r);
        let w = r.width - 2;
        let count = (w / 3).clamp(4, 6);
        for j in 0..6 {
            let y = r.y + 1 + j * (r.height - 3) / 5;
            let mut x = r.x + 1;
            let mut k = 0;
            while k < count {
                let span = match (i, j, k) {
                    (1, 5, 0) => count - 1,
                    (0, 2..=4, 0) => 2,
                    (2, 1..=3, n) if n == count - 2 => 2,
                    _ => 1,
                };
                k += span;
                let end = r.x + 1 + w * k / count;
                let glyph = if j == 0 { "▄" } else { "█" };
                f.render_widget(
                    Line::from(glyph.repeat((end - x - 1).into())).fg(ink),
                    Rect::new(x, y, end - x, 1),
                );
                x = end;
            }
        }
        f.render_widget(
            Line::from(format!("#{color}"))
                .centered()
                .fg(if active { TEXT } else { MUTED }),
            Rect::new(r.x, r.bottom() + 1, r.width, 1),
        );
    }
    let [r, g, b] = e.keyboard.colors[e.zone].channels();
    let first = l.keys[0];
    let last = l.keys[2];
    let field = Rect::new(first.x, l.panel.bottom() - 2, last.right() - first.x, 1);
    let parts = [r, g, b]
        .into_iter()
        .enumerate()
        .map(|(i, v)| {
            let label = format!(" {} {:>3} ", ["R", "G", "B"][i], v);
            if e.focus < 3 && e.channel == i {
                label.fg(BG).bg(FOCUS).bold()
            } else {
                label.fg(MUTED).bg(PANEL)
            }
        })
        .collect::<Vec<_>>();
    f.render_widget(Line::from(parts).centered(), field);
}

fn controls(f: &mut Frame, e: &Editor, l: &Areas) {
    f.render_widget(Block::bordered().border_style(EDGE).bg(PANEL), l.panel);
    let off = e.keyboard.effect.is_off();
    let badge = if off {
        "[OFF]".fg(MUTED)
    } else {
        "[ON]".fg(BG).bg(ORANGE).bold()
    };
    f.render_widget(Line::from(vec![badge, "  LED açık/kapalı".into()]), l.power);
    f.render_widget(
        if e.all {
            Line::from("[x] Hepsini seç").fg(ORANGE).bold()
        } else {
            Line::from("[ ] Hepsini seç")
        },
        l.all,
    );
    let section = |y, height, focus| {
        let area = Rect::new(l.panel.x + 1, y - 1, l.panel.width - 2, height + 2);
        let frame = Block::bordered().border_style(if e.focus == focus { FOCUS } else { EDGE });
        (area, frame)
    };
    let name = if off { "EFEKT · Kapalı" } else { "EFEKT" };
    let title = if e.focus == 3 {
        Line::from(format!("› {name}")).fg(FOCUS).bold()
    } else {
        Line::from(name).fg(MUTED)
    };
    let (area, frame) = section(l.effects[0].y, l.effects.len() as u16, 3);
    f.render_widget(frame.title(title), area);
    for (r, &(effect, name)) in l.effects.into_iter().zip(Effect::active()) {
        let mut line = Line::from(format!(" {name:<w$}", w = r.width as usize - 1));
        if e.keyboard.effect == effect {
            line = line.bg(ORANGE).fg(BG).bold();
        } else if off {
            line = line.fg(DIM);
        }
        f.render_widget(line, r);
    }
    picker(f, e, l);
    let s = l.slider;
    let (area, frame) = section(s.y, 1, 4);
    f.render_widget(frame, area);
    let label = Rect::new(s.x - 12, s.y, 12, 1);
    let title = Line::from("Parlaklık: [");
    f.render_widget(
        if e.focus == 4 {
            title.fg(FOCUS).bold()
        } else {
            title
        },
        label,
    );
    let n = e.keyboard.level;
    let mut track = vec!['─'; s.width.into()];
    for i in [0, (s.width - 1) / 2, s.width - 1] {
        track[i as usize] = '┆';
    }
    let stop = (s.width as usize - 1) * usize::from(n.number()) / 2;
    track[..stop].fill('━');
    track[stop] = '●';
    f.render_widget(
        Line::from(vec![
            track[..=stop]
                .iter()
                .collect::<String>()
                .fg(if off { DIM } else { ORANGE }),
            track[stop + 1..].iter().collect::<String>().fg(MUTED),
        ]),
        s,
    );
    f.render_widget(
        Line::from(format!("] {n}/2")),
        Rect::new(s.right(), s.y, 6, 1),
    );
}

fn contrast(c: Rgb) -> Color {
    let [r, g, b] = c.channels().map(u32::from);
    if r * 3 + g * 6 + b > 1200 { BG } else { TEXT }
}

fn picker(f: &mut Frame, e: &Editor, l: &Areas) {
    let w = l.wheel;
    let marker = l.marker(e.hsv);
    for y in w.y..w.bottom() {
        for x in w.x..w.right() {
            let cell = &mut f.buffer_mut()[(x, y)];
            if (x, y) == marker {
                let c = l.wheel_color(super::Hsv { v: 1., ..e.hsv }, x, y).rgb();
                cell.set_symbol("○").set_fg(contrast(c)).set_bg(rgb(c));
            } else {
                let [top, bottom] = l.pixels(x, y).map(|c| c.map_or(PANEL, rgb));
                cell.set_symbol("▀").set_fg(top).set_bg(bottom);
            }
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
    let field = l.hex;
    f.render_widget(Block::default().bg(rgb(color)), Rect { y: w.y, ..field });
    f.render_widget(Line::from(hex).bold(), field);
    for (i, (name, n)) in ["R", "G", "B"]
        .into_iter()
        .zip(color.channels())
        .enumerate()
    {
        f.render_widget(
            Line::from(format!("{name}  {n:>3}")).fg(MUTED),
            row(field, 2 + i as u16),
        );
    }
    f.render_widget(Line::from("DEĞER").fg(MUTED), Rect { y: bar.y, ..field });
}
