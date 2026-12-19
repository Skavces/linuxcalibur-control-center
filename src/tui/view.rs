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

pub(super) fn draw(f: &mut Frame, e: &Editor, status: &Result<Status, String>) {
    let a = f.area();
    f.render_widget(Block::default().bg(BG).fg(TEXT), a);
    let Some(l) = areas(a) else {
        f.render_widget(
            Paragraph::new("Terminali en az 100 × 30 yapın. Ctrl-C çıkış").wrap(Wrap::default()),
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
    for (i, r) in l.menu.iter().enumerate() {
        let line = if i == 1 {
            Line::from("▌ LED Kontrol")
                .fg(ORANGE)
                .bg(Color::Rgb(54, 37, 25))
                .bold()
        } else {
            Line::from(format!("  {}", MENU[i])).fg(DIM)
        };
        f.render_widget(line, *r);
    }
    keyboard(f, e, &l);
    controls(f, e, &l);
    let hint = if e.hex.is_some() {
        "RRGGBB   Enter onayla   Esc iptal   Backspace sil"
    } else if e.rgb_edit && e.focus < 3 {
        "↑↓ Kanal   ←→ ±8   Shift+←→ ±1   Tab Odak   x Hex   c Kopyala"
    } else if e.focus == 3 {
        "←→ Efekt değiştir   Tab Odak   Space Aç/Kapat"
    } else {
        "Tab Odak   ↑↓ Kanal / değer   Shift+←→ ±1   x Hex   c Kopyala"
    };
    let ink = match e.notice {
        Notice::Info => TEXT,
        Notice::Error => Color::LightRed,
        Notice::Soon => Color::Yellow,
    };
    f.render_widget(
        Paragraph::new(e.message.as_str())
            .fg(ink)
            .bold()
            .wrap(Wrap { trim: true }),
        l.message,
    );
    f.render_widget(Line::from(hint).fg(MUTED), row(a, a.height - 2));
    f.render_widget(Block::default().bg(PANEL), row(a, a.height - 1));
    for (r, label) in l.hints.into_iter().zip(HINTS) {
        f.render_widget(Line::from(label).centered().fg(TEXT).bg(EDGE), r);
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
        Line::from(if e.all {
            "[x] Hepsini seç"
        } else {
            "[ ] Hepsini seç"
        }),
        l.all,
    );
    let heading = |r: Rect| Rect {
        y: r.y - 1,
        height: 1,
        ..r
    };
    let name = if off { "EFEKT · Kapalı" } else { "EFEKT" };
    let title = if e.focus == 3 {
        Line::from(format!("› {name}")).fg(FOCUS).bold()
    } else {
        Line::from(name).fg(MUTED)
    };
    f.render_widget(title, heading(l.effects[0]));
    for (r, &(effect, name)) in l.effects.into_iter().zip(Effect::active()) {
        let mut line = Line::from(format!(" {name:<w$}", w = r.width as usize - 1));
        if e.keyboard.effect == effect {
            line = line.bg(ORANGE).fg(BG).bold();
        } else if off {
            line = line.fg(DIM);
        }
        f.render_widget(line, r);
    }
    let color = e.keyboard.colors[e.zone];
    f.render_widget(Line::from("RENK").fg(MUTED), heading(l.palette));
    for y in 0..6 {
        for x in 0..16 {
            let c = swatch(x, y);
            let cell = l.swatch_rect(x, y);
            let [r, g, b] = c.channels().map(u32::from);
            let contrast = if r * 3 + g * 6 + b > 1200 { BG } else { TEXT };
            f.render_widget(
                Paragraph::new(if c == color { "□" } else { "" })
                    .centered()
                    .fg(contrast)
                    .bg(rgb(c)),
                cell,
            );
        }
    }
    let hex = if let Some(s) = &e.hex {
        format!("#{s:_<6} · Enter · Esc")
    } else {
        format!("#{color}   [x] Hex")
    };
    f.render_widget(
        Line::from(vec!["  ".bg(rgb(color)), format!(" {hex}").fg(TEXT)]),
        l.hex,
    );
    let s = l.slider;
    let label = Rect::new(s.x - 12, s.y, 12, 1);
    f.render_widget(
        if e.focus == 4 {
            Line::from("›Parlaklık [").fg(FOCUS).bold()
        } else {
            Line::from("Parlaklık: [").fg(TEXT)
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
