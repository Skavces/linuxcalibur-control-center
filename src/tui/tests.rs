use super::*;
use crate::{
    acpi::Fake,
    model::{LedSettings, Status, Zone},
    protocol,
    state::tests::TempDir,
};
use KeyCode::*;
use crossterm::event::MouseEvent;
use ratatui::layout::Rect;
use ratatui::{Terminal, backend::TestBackend};
use std::fs;

fn led_editor() -> Editor {
    Editor {
        page: Page::Led,
        ..Editor::default()
    }
}
fn load_led(path: &Path) -> Editor {
    Editor {
        page: Page::Led,
        ..Editor::load(path)
    }
}
fn screen() -> Areas {
    layout::areas(Rect::new(0, 0, 100, 30), 2., Page::Led).unwrap()
}
impl Editor {
    fn press(&mut self, k: KeyEvent, t: &mut dyn Transport, d: &Path) -> bool {
        let areas = layout::areas(Rect::new(0, 0, 100, 30), 2., self.page);
        self.handle(Event::Key(k), areas.as_ref(), t, d)
    }
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn focus_and_exit() {
    let mut e = led_editor();
    for focus in [1, 2, 3, 4, SIDEBAR, 0] {
        e.key(key(Tab));
        assert_eq!(e.focus, focus);
    }
    e.key(key(BackTab));
    assert_eq!(e.focus, SIDEBAR);
    e.key(key(BackTab));
    assert_eq!(e.focus, 4);
    e.key(KeyEvent::new(Tab, KeyModifiers::SHIFT));
    assert_eq!(e.focus, 3);
    for code in [Esc, Char('q')] {
        assert_eq!(e.key(key(code)), Action::Quit);
    }
    assert_eq!(e.key(key(Enter)), Action::Apply);
}

#[test]
fn shutdown_flag_flushes_pending_keyboard_edit() {
    let dir = TempDir::new();
    let mut fake = Fake::default();
    let mut editor = led_editor();
    let shutdown = AtomicBool::new(false);

    assert!(!editor.press(KeyEvent::new(Left, KeyModifiers::SHIFT), &mut fake, &dir.0));
    assert!(editor.deadline.is_some());
    assert!(!editor.quit_if_signaled(&shutdown, &mut fake, &dir.0));
    assert!(fake.writes().is_empty());

    shutdown.store(true, Ordering::Relaxed);
    assert!(editor.quit_if_signaled(&shutdown, &mut fake, &dir.0));
    assert!(editor.deadline.is_none());
    assert!(editor.exit_error.is_none());
    assert_eq!(zones(&fake), [5, 4, 3]);
    assert_eq!(State::keyboard(&dir.0).unwrap(), editor.keyboard);
}

#[test]
fn channels_and_steps() {
    let mut e = led_editor();
    e.key(key(Right));
    assert_eq!(e.zone, 1);
    e.key(key(Left));
    e.key(key(Down));
    e.key(key(Up));
    e.key(key(Right));
    assert_eq!(e.keyboard.colors[0].channels(), [255, 0, 0]);
    e.key(key(Left));
    e.key(KeyEvent::new(Right, KeyModifiers::SHIFT));
    e.key(key(Down));
    e.key(key(Left));
    e.key(key(Right));
    e.key(KeyEvent::new(Left, KeyModifiers::SHIFT));
    e.key(key(Up));
    e.key(key(Up));
    e.key(key(Right));
    assert_eq!(e.keyboard.colors[0].channels(), [248, 7, 8]);
}

#[test]
fn hex_validation_cancel_and_copy() {
    let mut e = led_editor();
    e.key(key(Tab));
    for text in ["abc", "zzzzzz", "1234567"] {
        e.key(key(Char('x')));
        for c in text.chars() {
            e.key(key(Char(c)));
        }
        assert_eq!(e.key(key(Enter)), Action::Edit);
        assert!(e.hex.is_some());
        assert!(!e.message.is_empty());
        assert_eq!(e.keyboard, Keyboard::default());
        assert_eq!(e.key(key(Esc)), Action::Edit);
    }
    for c in "xaBc012".chars() {
        e.key(key(Char(c)));
    }
    assert_eq!(e.key(key(Enter)), Action::Edit);
    assert!(e.hex.is_none());
    e.key(key(Char('c')));
    assert_eq!(e.keyboard.colors, ["ABC012".parse().unwrap(); 3]);
    e.key(key(Char('x')));
    assert_eq!(
        e.key(KeyEvent::new(Char('c'), KeyModifiers::CONTROL)),
        Action::Quit
    );
}

#[test]
fn brightness_clamps_and_effects_wrap_in_both_directions() {
    let mut e = led_editor();
    e.key(key(BackTab));
    assert_eq!(e.focus, SIDEBAR);
    e.key(key(BackTab));
    assert_eq!(e.focus, 4);
    for (code, expected) in [(Left, 0), (Right, 2)] {
        for _ in 0..3 {
            e.key(key(code));
        }
        assert_eq!(e.keyboard.level.number(), expected);
    }
    e.key(key(BackTab));
    assert_eq!(e.focus, 3);
    for (code, expected) in [(Right, [3, 6, 7, 1]), (Left, [7, 6, 3, 1])] {
        for effect in expected {
            e.key(key(code));
            assert_eq!(e.keyboard.effect.number(), effect);
        }
    }
}

#[test]
fn apply_saves_and_cli_replays_exact_frames() {
    let dir = TempDir::new();
    let mut fake = Fake::default();
    let mut e = led_editor();
    assert_eq!(State::keyboard(&dir.0).unwrap(), e.keyboard);
    e.press(key(Char('a')), &mut fake, &dir.0);
    assert_eq!(
        fake.writes().iter().map(protocol::hex).collect::<Vec<_>>(),
        ["050000000000ff12", "0400000000ff0012", "03000000ff000012"]
            .map(|args| format!("00fb0001{args}{}", "0".repeat(40)))
    );
    assert_eq!(State::keyboard(&dir.0).unwrap(), e.keyboard);
    let mut replay = Fake::default();
    crate::run(&["apply"], &mut replay, &mut Vec::new(), || {
        Ok(dir.0.clone())
    })
    .unwrap();
    assert_eq!(replay.writes(), fake.writes());
}

#[test]
fn modified_a_does_not_write_or_save() {
    let dir = TempDir::new();
    let mut fake = Fake::default();
    let mut editor = led_editor();

    for modifier in [
        KeyModifiers::CONTROL,
        KeyModifiers::ALT,
        KeyModifiers::SHIFT,
    ] {
        assert!(!editor.press(KeyEvent::new(Char('a'), modifier), &mut fake, &dir.0));
    }

    assert!(fake.writes().is_empty());
    assert!(!dir.0.join("state").exists());
    assert!(editor.press(
        KeyEvent::new(Char('c'), KeyModifiers::CONTROL),
        &mut fake,
        &dir.0
    ));
}

#[test]
fn unreadable_state_loads_defaults_in_tui_and_prevents_cli_apply() {
    let dir = TempDir::new();
    let path = dir.0.join("state");
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    let mut fake = Fake::default();
    let status = fake.status();

    let mut cases = vec![
        (String::new(), "missing LED setting \"zone\"".to_owned()),
        (
            "keyboard-v1\n".to_owned(),
            "invalid keyboard state".to_owned(),
        ),
    ];
    for effect in [2, 4, 5, 8] {
        let reason = format!("invalid effect \"{effect}\", expected 0, 1, 3, 6, 7");
        cases.push((
            format!("keyboard-v1\n010203\n040506\n070809\n1\n{effect}\n"),
            reason.clone(),
        ));
        cases.push((
            format!("zone=kbd\ncolor=0102FF\nlevel=1\neffect={effect}\n"),
            reason,
        ));
    }

    for (contents, reason) in cases {
        fs::write(&path, &contents).unwrap();
        assert!(
            State::open(&dir.0, false)
                .unwrap()
                .load()
                .unwrap_err()
                .ends_with(&reason)
        );
        let editor = load_led(&dir.0);
        assert_eq!(
            editor.keyboard.colors.map(|color| color.to_string()),
            ["FF0000", "00FF00", "0000FF"]
        );
        assert_eq!(editor.keyboard.effect.to_string(), "1");
        assert_eq!(editor.keyboard.level.to_string(), "2");
        assert_eq!(
            editor.message,
            format!(
                "Kayıtlı ayar okunamadı, varsayılanlarla açıldı: {}: {reason}",
                path.display()
            )
        );

        terminal
            .draw(|f| view::draw(f, &editor, &status, 2., icons::Icons::select(None)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(
            buffer[(screen().message.x, screen().message.y)].fg,
            ratatui::style::Color::LightRed
        );
        let footer = buffer
            .content()
            .chunks_exact(100)
            .skip(screen().message.y.into())
            .take(2)
            .map(|row| {
                row.iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
                    .trim()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            footer.starts_with("Kayıtlı ayar okunamadı, varsayılanlarla açıldı:"),
            "{footer}"
        );
        assert!(footer.contains(&reason), "{footer}");

        let error =
            crate::run(&["apply"], &mut fake, &mut Vec::new(), || Ok(dir.0.clone())).unwrap_err();
        assert!(error.ends_with(&reason));
        assert!(fake.writes().is_empty());
        assert_eq!(fs::read_to_string(&path).unwrap(), contents);
    }
}

#[test]
fn power_toggle_restores_effect_and_level_and_preserves_rgb_in_frames() {
    let dir = TempDir::new();
    let mut fake = Fake::default();
    let initial = "keyboard-v1\n010203\n040506\n070809\n1\n6\n";
    fs::write(dir.0.join("state"), initial).unwrap();
    let mut editor = load_led(&dir.0);
    let before = editor.keyboard;
    editor.press(key(Char(' ')), &mut fake, &dir.0);

    assert_eq!(
        editor.message,
        "Üç bölge uygulandı ve kaydedildi (ışık kapalı)."
    );
    assert_eq!(fake.writes().len(), 3);
    let saved = State::keyboard(&dir.0).unwrap();
    assert_eq!(saved, editor.keyboard);
    assert_eq!(saved.effect.number(), 0);
    assert_eq!(saved.level.number(), 0);
    assert_eq!(saved.colors, before.colors);
    let rgb = [[3, 2, 1], [6, 5, 4], [9, 8, 7]];
    for (frame, color) in fake.writes().iter().zip(rgb) {
        assert_eq!(frame[8..11], color);
        assert_eq!(frame[11], 0);
    }

    let areas = screen();
    click(&mut editor, &mut fake, &dir, areas.effects[3]);
    editor.press(key(Right), &mut fake, &dir.0);
    click(&mut editor, &mut fake, &dir, areas.slider);
    editor.press(key(Right), &mut fake, &dir.0);
    assert_eq!(editor.keyboard, saved);
    assert_eq!(fake.writes().len(), 3);

    editor.press(key(Char(' ')), &mut fake, &dir.0);
    assert_eq!(fake.writes().len(), 6);
    for (frame, color) in fake.writes()[3..].iter().zip(rgb) {
        assert_eq!(frame[8..11], color);
        assert_eq!(frame[11], 0x61);
    }
    assert_eq!(editor.keyboard, before);
    assert_eq!(State::keyboard(&dir.0).unwrap(), before);
}

#[test]
fn legacy_state_survives_partial_write() {
    #[derive(Default)]
    struct FailMiddle(Vec<Zone>);
    impl Transport for FailMiddle {
        fn set_power(&mut self, _: PowerMode) -> Result<(), String> {
            Err("reddedildi".into())
        }
        fn status(&mut self) -> Result<Status, String> {
            unreachable!()
        }
        fn set_led(&mut self, led: LedSettings) -> Result<(), String> {
            self.0.push(led.zone);
            if led.zone == Zone::Key4 {
                Err("test".into())
            } else {
                Ok(())
            }
        }
    }
    let dir = TempDir::new();
    let path = dir.0.join("state");
    let old = "zone=kbd\ncolor=0102FF\nlevel=1\neffect=0\n";
    fs::write(&path, old).unwrap();
    let saved = State::keyboard(&dir.0).unwrap();
    assert_eq!(saved.colors, ["0102FF".parse().unwrap(); 3]);
    assert_eq!(saved.effect.number(), 0);
    assert_eq!(saved.level.number(), 0);
    let mut transport = FailMiddle::default();
    let mut e = led_editor();
    e.press(key(Enter), &mut transport, &dir.0);
    assert_eq!(transport.0, [Zone::Key5, Zone::Key4]);
    let expected = "Sol yazıldı, Orta (4) hata verdi: test. Işık karışık kalmış olabilir, ayarlar kaydedilmedi.";
    assert_eq!(e.message, format!("Yazma hatası · {expected}"));
    assert_eq!(fs::read_to_string(&path).unwrap(), old);

    e.press(key(Char('3')), &mut transport, &dir.0);
    assert_eq!(e.message, format!("Yazma hatası · {expected}"));
    assert_eq!(e.active, None);
    assert_eq!(e.keyboard, e.applied);
    assert_eq!(fs::read_to_string(&path).unwrap(), old);

    State::open(&dir.0, false)
        .unwrap()
        .save(Saved::Keyboard(saved))
        .unwrap();
    let contents = fs::read_to_string(&path).unwrap();
    transport.0.clear();
    let error = crate::run(&["apply"], &mut transport, &mut Vec::new(), || {
        Ok(dir.0.clone())
    })
    .unwrap_err();
    assert_eq!(error, expected);
    assert_eq!(transport.0, [Zone::Key5, Zone::Key4]);
    assert_eq!(fs::read_to_string(&path).unwrap(), contents);

    e.synced = true;
    e.keyboard.colors[0] = "010203".parse().unwrap();
    e.keyboard.colors[1] = "040506".parse().unwrap();
    assert!(!e.apply(false, &mut transport, &dir.0));
    assert_eq!(e.message, format!("Yazma hatası · {expected}"));
    assert!(!e.synced);
    assert_eq!(fs::read_to_string(path).unwrap(), contents);
    let mut f = Fake::default();
    e.keyboard.colors[2] = "123456".parse().unwrap();
    assert!(e.apply(false, &mut f, &dir.0));
    assert_eq!(zones(&f), [5, 4, 3]);
}

#[test]
fn render_status_and_sensor_failure() {
    for (width, height) in [(100, 30), (120, 36), (140, 40)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let editor = led_editor();
        for (status, expected) in [
            (Fake::default().status(), "43°C"),
            (Err("test".into()), "Sensör: test"),
        ] {
            terminal
                .draw(|f| view::draw(f, &editor, &status, 2., icons::Icons::select(None)))
                .unwrap();
            let text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            let areas = layout::areas(Rect::new(0, 0, width, height), 2., Page::Led).unwrap();
            let buffer = terminal.backend().buffer();
            let p = areas.wheel;
            let center = (p.x + p.width / 2, p.y + p.height / 2);
            assert_eq!(buffer[center].symbol(), "▀");
            assert_eq!(buffer[center].fg, ratatui::style::Color::Rgb(255, 255, 255));
            for x in areas.ring.x..areas.ring.right() {
                for y in areas.ring.y..areas.ring.bottom() {
                    let cell = &buffer[(x, y)];
                    assert_eq!(cell.symbol(), "▀");
                    for ((pixel, ink), offset) in areas
                        .pixels(x, y)
                        .into_iter()
                        .zip([cell.fg, cell.bg])
                        .zip([-0.25, 0.25])
                    {
                        if view::marker_pixel(areas.marker(editor.hsv), x, y, offset) {
                            assert_eq!(ink, ratatui::style::Color::Rgb(231, 235, 240));
                            continue;
                        }
                        let [r, g, b] = pixel.map_or(
                            if areas.rim(x, y, offset) {
                                [51, 53, 58]
                            } else {
                                [11, 13, 16]
                            },
                            |c| c.channels(),
                        );
                        assert_eq!(ink, ratatui::style::Color::Rgb(r, g, b));
                    }
                }
            }
            for label in [
                "CONTROL CENTER",
                "TANIMLAR",
                "Tanım ekle",
                "[Enter]",
                "[↑][↓]",
                "[←][→]",
                "[Space]",
                "[R]",
                "[q]",
                expected,
                "#FF0000",
                "Bölge A",
                "Bölge B",
                "Bölge C",
                "100%",
                "Parlaklık",
            ] {
                assert!(text.contains(label), "{label}: {text}");
            }
            assert_eq!(areas.effects.len(), 4);
            for (row, expected) in
                areas
                    .effects
                    .into_iter()
                    .zip(["Statik", "Nefes", "Renkli döngü", "Dinamik ışık"])
            {
                let label = (row.y + 1..row.bottom())
                    .map(|y| {
                        (row.x..row.right())
                            .map(|x| buffer[(x, y)].symbol())
                            .collect::<String>()
                            .trim()
                            .to_owned()
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                assert_eq!(label.trim(), expected);
            }
            assert!(!text.contains("Efekt "));
        }
    }
}
#[test]
fn small_terminal_shows_resize_hint() {
    let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
    terminal
        .draw(|f| {
            view::draw(
                f,
                &led_editor(),
                &Fake::default().status(),
                2.,
                icons::Icons::select(None),
            )
        })
        .unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("100 × 30"));
    assert!(text.contains("q veya Ctrl-C ile çıkış"));
    assert!(led_editor().handle(
        Event::Key(key(Char('q'))),
        None,
        &mut Fake::default(),
        &TempDir::new().0
    ));
}

fn mouse(kind: MouseEventKind, x: u16, y: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    })
}
fn click(e: &mut Editor, f: &mut Fake, d: &TempDir, r: Rect) -> bool {
    let l = layout::areas(Rect::new(0, 0, 100, 30), 2., e.page).unwrap();
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        if e.handle(
            mouse(kind, r.x + r.width / 2, r.y + r.height / 2),
            Some(&l),
            f,
            &d.0,
        ) {
            return true;
        }
    }
    false
}
fn zones(f: &Fake) -> Vec<u8> {
    f.writes().iter().map(|frame| frame[4]).collect()
}

#[test]
fn pointer_controls_and_footer() {
    let l = screen();
    let mut e = led_editor();
    let mut f = Fake::default();
    let d = TempDir::new();
    for i in [0, 2, 1] {
        click(&mut e, &mut f, &d, l.menu[i]);
        assert_eq!(e.active, Some(i));
        assert_eq!(e.keyboard, e.presets.0[i].keyboard);
        assert!(e.drag.is_none());
    }
    assert_eq!(zones(&f), [5, 4, 3].repeat(3));
    let mut f = Fake::default();
    click(&mut e, &mut f, &d, l.tabs[2]);
    assert_eq!(e.zone, 2);
    click(&mut e, &mut f, &d, l.keys[1]);
    assert_eq!(e.zone, 1);
    click(&mut e, &mut f, &d, l.hints[1]);
    assert_eq!(e.channel, 1);
    click(&mut e, &mut f, &d, l.tabs[1]);
    click(&mut e, &mut f, &d, l.hints[2]);
    assert_eq!(e.zone, 2);
    assert!(f.writes().is_empty());
    click(&mut e, &mut f, &d, l.effects[3]);
    assert_eq!(e.keyboard.effect.number(), 7);
    assert_eq!(zones(&f), [5, 4, 3]);
    click(&mut e, &mut f, &d, l.power);
    assert!(e.keyboard.effect.is_off());
    click(&mut e, &mut f, &d, l.hints[3]);
    assert_eq!(e.keyboard.effect.number(), 7);
    click(&mut e, &mut f, &d, l.hints[4]);
    assert_eq!(e.keyboard, Keyboard::default());
    click(&mut e, &mut f, &d, l.hints[0]);
    assert_eq!(zones(&f), [5, 4, 3].repeat(5));
    assert!(click(&mut e, &mut f, &d, l.hints[5]));
    assert!(click(&mut e, &mut f, &d, l.quit));
}

#[test]
fn drag_previews_then_commits_only_changed_zones() {
    use MouseButton::Left as L;
    use MouseEventKind::{Down, Drag, Up};
    let l = screen();
    let mut e = led_editor();
    let mut f = Fake::default();
    let d = TempDir::new();
    click(&mut e, &mut f, &d, l.tabs[1]);
    let p = l.wheel;
    for (kind, x) in [(Down(L), 2), (Drag(L), 7), (Drag(L), 14)] {
        e.handle(mouse(kind, p.x + x, p.y + 2), Some(&l), &mut f, &d.0);
        assert_eq!(
            e.keyboard.colors[1],
            l.wheel_color(Hsv::default(), p.x + x, p.y + 2).rgb()
        );
        assert!(f.writes().is_empty());
        assert!(!d.0.join("state").exists());
    }
    e.handle(mouse(Up(L), p.x + 14, p.y + 2), Some(&l), &mut f, &d.0);
    assert_eq!(zones(&f), [5, 4, 3]);
    assert_eq!(State::keyboard(&d.0).unwrap(), e.keyboard);
    click(&mut e, &mut f, &d, l.all);
    assert!(e.all);
    click(&mut e, &mut f, &d, p);
    assert_eq!(e.keyboard.colors, [Rgb::from_channels([255; 3]); 3]);
    assert_eq!(zones(&f), [5, 4, 3, 5, 4, 3]);
    let s = l.slider;
    for (kind, x, n) in [
        (Down(L), s.x, 0),
        (Drag(L), s.right() - 1, 2),
        (Drag(L), s.x + s.width / 2, 1),
    ] {
        e.handle(mouse(kind, x, s.y), Some(&l), &mut f, &d.0);
        assert_eq!(e.keyboard.level.number(), n);
        assert_eq!(f.writes().len(), 6);
    }
    e.handle(mouse(Up(L), s.x + s.width / 2, s.y), Some(&l), &mut f, &d.0);
    assert_eq!(zones(&f), [5, 4, 3, 5, 4, 3, 5, 4, 3]);
    for (x, n) in [(s.x, 0), (s.right() - 1, 2), (s.x + s.width / 2, 1)] {
        click(&mut e, &mut f, &d, Rect::new(x, s.y, 1, 1));
        assert_eq!(e.keyboard.level.number(), n);
    }
}

#[test]
fn off_color_and_keyboard_coalescing() {
    let d = TempDir::new();
    let mut e = led_editor();
    let mut f = Fake::default();
    click(&mut e, &mut f, &d, screen().power);
    click(&mut e, &mut f, &d, screen().wheel);
    assert_eq!(zones(&f), [5, 4, 3, 5]);
    assert_eq!(f.writes()[3][11], 0);
    assert_eq!(State::keyboard(&d.0).unwrap(), e.keyboard);
    e.press(key(Char('x')), &mut f, &d.0);
    assert!(!e.press(key(Char('q')), &mut f, &d.0));
    e.press(key(Esc), &mut f, &d.0);
    let start = Instant::now();
    for _ in 0..3 {
        e.press(KeyEvent::new(Left, KeyModifiers::SHIFT), &mut f, &d.0);
    }
    assert!(e.deadline.unwrap() <= start + Duration::from_millis(150));
    assert_eq!(f.writes().len(), 4);
    let due = e.deadline.unwrap();
    e.flush_due(due - Duration::from_millis(1), &mut f, &d.0);
    assert_eq!(f.writes().len(), 4);
    e.flush_due(due, &mut f, &d.0);
    assert!(e.deadline.is_none());
    assert!(e.press(key(Char('q')), &mut f, &d.0));
    assert_eq!(zones(&f), [5, 4, 3, 5, 5]);
}

struct Reject;
impl Transport for Reject {
    fn set_power(&mut self, _: PowerMode) -> Result<(), String> {
        Err("reddedildi".into())
    }
    fn status(&mut self) -> Result<Status, String> {
        unreachable!()
    }
    fn set_led(&mut self, led: LedSettings) -> Result<(), String> {
        assert_eq!(led.zone, Zone::Key3);
        Err("reddedildi".into())
    }
}

#[test]
fn failed_live_edit_restores_loaded_color_and_preserves_state() {
    let d = TempDir::new();
    let old = "keyboard-v1\n010203\n040506\n070809\n1\n6\n";
    fs::write(d.0.join("state"), old).unwrap();
    let mut e = load_led(&d.0);
    assert!(e.apply(true, &mut Fake::default(), &d.0));
    let initial = e.keyboard;
    let l = screen();
    let p = l.wheel;
    e.handle(
        mouse(
            MouseEventKind::Down(MouseButton::Left),
            l.keys[2].x,
            l.keys[2].y,
        ),
        Some(&l),
        &mut Reject,
        &d.0,
    );
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        e.handle(
            mouse(kind, p.x + p.width / 2, p.y + p.height / 2),
            Some(&l),
            &mut Reject,
            &d.0,
        );
    }
    assert!(e.message.contains("reddedildi"));
    assert!(e.message.contains("Yazıldığı doğrulanan bölge yok"));
    assert!(e.message.contains("Işık karışık"));
    let mut fake = Fake::default();
    assert!(e.press(key(Char('q')), &mut fake, &d.0));
    assert!(fake.writes().is_empty());
    assert!(!e.synced);
    assert_eq!(e.keyboard, initial);
    assert_eq!(fs::read_to_string(d.0.join("state")).unwrap(), old);
}

#[test]
fn off_start_uses_static_and_resize_discards_drag() {
    let d = TempDir::new();
    let mut f = Fake::default();
    fs::write(
        d.0.join("state"),
        "keyboard-v1\n010203\n040506\n070809\n1\n0\n",
    )
    .unwrap();
    let mut e = load_led(&d.0);
    assert!(e.keyboard.effect.is_off());
    assert_eq!(e.keyboard.level.number(), 0);
    let l = screen();
    click(&mut e, &mut f, &d, l.power);
    assert_eq!(e.keyboard.effect.number(), 1);
    assert_eq!(e.keyboard.level.number(), 2);
    assert!(f.writes().iter().all(|frame| frame[11] == 0x12));
    e.handle(
        mouse(
            MouseEventKind::Down(MouseButton::Left),
            l.slider.x,
            l.slider.y,
        ),
        Some(&l),
        &mut f,
        &d.0,
    );
    assert_eq!(e.keyboard.level.number(), 0);
    e.handle(Event::Resize(50, 10), None, &mut f, &d.0);
    assert_eq!(e.keyboard.level.number(), 2);
    assert!(e.drag.is_none());
    assert_eq!(zones(&f), [5, 4, 3]);
}

#[test]
fn exit_flushes_only_pending_changes_even_before_sync() {
    let d = TempDir::new();
    let mut f = Fake::default();
    let mut e = load_led(&d.0);
    assert!(e.press(key(Char('q')), &mut f, &d.0));
    assert!(f.writes().is_empty());
    for expected in [vec![5, 4, 3], vec![5, 4, 3, 5]] {
        e.press(KeyEvent::new(Left, KeyModifiers::SHIFT), &mut f, &d.0);
        assert!(e.press(key(Esc), &mut f, &d.0));
        assert_eq!(zones(&f), expected);
        assert!(e.synced);
        assert_eq!(State::keyboard(&d.0).unwrap(), e.keyboard);
    }
}

#[test]
fn missing_mouse_up_commits_before_next_input() {
    let l = screen();
    let p = l.wheel;
    for event in [
        Event::Key(key(Tab)),
        mouse(
            MouseEventKind::Down(MouseButton::Left),
            l.tabs[1].x,
            l.tabs[1].y,
        ),
        Event::Key(key(Char('q'))),
    ] {
        let d = TempDir::new();
        let mut f = Fake::default();
        let mut e = led_editor();
        e.handle(
            mouse(
                MouseEventKind::Down(MouseButton::Left),
                p.x + p.width / 2,
                p.y + p.height / 2,
            ),
            Some(&l),
            &mut f,
            &d.0,
        );
        assert!(e.drag.is_some());
        let quit = e.handle(event, Some(&l), &mut f, &d.0);
        assert!(e.drag.is_none());
        assert!(quit || e.zone == 1);
        assert_eq!(zones(&f), [5, 4, 3]);
        assert_eq!(
            State::keyboard(&d.0).unwrap().colors[0],
            Rgb::from_channels([255; 3])
        );
    }
}

#[test]
fn select_all_reports_scope_and_reset_clears_it() {
    let mut e = led_editor();
    let d = TempDir::new();
    let mut f = Fake::default();
    e.click(&screen(), Hit::All);
    assert_eq!(
        e.message,
        "Hepsini seç açık: renk üç bölgeye birden uygulanır"
    );
    e.key(key(Tab));
    e.flush_due(Instant::now() + Duration::from_secs(3), &mut f, &d.0);
    assert!(e.message.starts_with("Hepsini seç açık"));
    e.flush_due(Instant::now() + Duration::from_secs(5), &mut f, &d.0);
    assert!(e.message.is_empty());
    e.click(&screen(), Hit::All);
    assert_eq!(e.message, "Hepsini seç kapalı");
    e.click(&screen(), Hit::All);
    e.press(key(Char('R')), &mut f, &d.0);
    assert!(!e.all);
}

#[test]
fn brightness_hit_area_spans_label_and_value() {
    for w in [100, 128] {
        let l = layout::areas(Rect::new(0, 0, w, 30), 2., Page::Led).unwrap();
        let s = l.slider;
        {
            let y = s.y;
            for x in l.panel.x + 1..l.panel.right() - 1 {
                assert!(matches!(l.hit(x, y), Some(Hit::Level(0..=2))));
            }
            for (x, n) in [
                (l.panel.x + 2, 0),
                (s.x + s.width / 2, 1),
                (l.panel.right() - 2, 2),
            ] {
                assert_eq!(l.hit(x, y), Some(Hit::Level(n)));
            }
        }
    }
}

#[test]
fn compact_screen_keeps_focus_messages_and_hex_visible() {
    use ratatui::style::{Color, Modifier};
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    let mut e = led_editor();
    let l = screen();
    assert!(l.keys.iter().zip(l.columns).all(|(r, n)| r.width >= 3 * n));
    for focus in [0, 3, 4] {
        e.focus = focus;
        terminal
            .draw(|f| {
                view::draw(
                    f,
                    &e,
                    &Fake::default().status(),
                    2.,
                    icons::Icons::select(None),
                )
            })
            .unwrap();
        let b = terminal.backend().buffer();
        let marker = match focus {
            3 => &b[(l.panel.x + 1, l.effects[0].y - 1)],
            4 => &b[(l.panel.x + 1, l.slider.y - 1)],
            _ => &b[(l.tabs[0].x + l.tabs[0].width / 2, l.tabs[0].y)],
        };
        assert_eq!(marker.fg, Color::Rgb(83, 222, 244));
        assert!(
            b.content()
                .iter()
                .any(|c| c.symbol() == "B" && c.modifier.contains(Modifier::BOLD))
        );
        let text: String = b.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("#FF0000"));
        assert!(text.contains("x Hex"));
        assert!(!text.contains("[x] Hex"));
        assert!(text.contains("Parlaklık: ["));
        assert!(text.contains("[OFF] Hepsini seç"));
        assert!(text.contains("[ON]"));
    }
    e.toggle();
    e.click(&screen(), Hit::All);
    e.active = Some(0);
    e.press(key(Char('d')), &mut Fake::default(), &TempDir::new().0);
    e.key(key(Char('x')));
    terminal
        .draw(|f| {
            view::draw(
                f,
                &e,
                &Fake::default().status(),
                2.,
                icons::Icons::select(None),
            )
        })
        .unwrap();
    let b = terminal.backend().buffer();
    let text: String = b.content().iter().map(|c| c.symbol()).collect();
    for label in [
        "[OFF]",
        "[ON] Hepsini seç",
        "[OFF] LED açık/kapalı",
        "#______",
        "TANIMLAR",
        "● Tanım 1",
        "\u{F0415} Tanım ekle",
        "\"Tanım 1\" silinsin mi? Tekrar Del/d",
        "RRGGBB   Enter",
        "Enter onayla",
    ] {
        assert!(text.contains(label), "{label}");
    }
    assert_eq!(b[(l.message.x, l.message.y)].fg, Color::Yellow);
    assert_eq!(b[(l.all.x, l.all.y)].fg, Color::Rgb(255, 138, 30));
    assert_eq!(b[(0, l.message.y)].bg, b[(0, l.message.bottom())].bg);
    for r in l.effects {
        assert_eq!(
            b[(r.x + r.width / 2 - 1, r.y)].fg,
            Color::Rgb(111, 119, 133)
        );
    }
}

#[test]
fn hsv_round_trip_and_gray_preserves_hue() {
    for r in (0..=255).step_by(17) {
        for g in (0..=255).step_by(17) {
            for b in (0..=255).step_by(17) {
                let c = Rgb::from_channels([r, g, b]);
                let hsv = Hsv::from_rgb(c, 1.25);
                if r == g && g == b {
                    assert_eq!(hsv.h, 1.25);
                }
                for (a, b) in c.channels().into_iter().zip(hsv.rgb().channels()) {
                    assert!(a.abs_diff(b) <= 1);
                }
            }
        }
    }
}

#[test]
fn wheel_geometry_and_value_endpoints() {
    for (width, height) in [(100, 30), (140, 40), (101, 31), (100, 60), (140, 30)] {
        let l = layout::areas(Rect::new(0, 0, width, height), 2., Page::Led).unwrap();
        let w = l.wheel;
        assert_eq!(w.width, 2 * w.height);
        assert!((6..=29).contains(&w.height));
        assert_eq!(l.panel.intersection(w), w);
        assert_eq!(l.panel.intersection(l.value), l.value);
        assert!(w.y > l.effects[3].y + 1);
        assert!(l.ring.bottom() <= l.value.y);
        assert!(l.value.y < l.slider.y - 1);
        assert_eq!(l.hit(w.x, w.y), None);
        let hsv = Hsv::from_rgb(Rgb::from_channels([0, 255, 0]), 0.);
        let y = w.y + w.height / 2;
        let white = l.wheel_color(hsv, w.x + w.width / 2, y);
        assert_eq!(white.rgb().channels(), [255; 3]);
        assert_eq!(white.h, hsv.h);
        assert_eq!(l.wheel_color(hsv, w.right() - 1, y).s, 1.);
        assert_eq!(l.wheel_color(hsv, 0, 0).s, 1.);
        for (x, c) in [(l.value.x, [0; 3]), (l.value.right() - 1, [0, 255, 0])] {
            assert_eq!(
                Hsv {
                    v: l.value_at(x),
                    ..hsv
                }
                .rgb()
                .channels(),
                c
            );
        }
    }
}

#[test]
fn drag_capture_clamps_and_value_recovers_color_after_black() {
    use MouseButton::Left as L;
    use MouseEventKind::{Down, Drag, Up};
    let l = screen();
    let mut e = led_editor();
    let mut f = Fake::default();
    let d = TempDir::new();
    let w = l.wheel;
    let y = w.y + w.height / 2;
    e.handle(mouse(Down(L), w.x + w.width / 2, y), Some(&l), &mut f, &d.0);
    assert_eq!(e.keyboard.colors[0].channels(), [255; 3]);
    e.handle(mouse(Drag(L), 0, y), Some(&l), &mut f, &d.0);
    assert_eq!(e.keyboard.colors[0].channels(), [0, 255, 255]);
    assert!(f.writes().is_empty());
    e.handle(mouse(Up(L), 0, y), Some(&l), &mut f, &d.0);
    assert_eq!(zones(&f), [5, 4, 3]);
    let v = l.value;
    e.handle(mouse(Down(L), v.x, v.y), Some(&l), &mut f, &d.0);
    assert_eq!(e.keyboard.colors[0].channels(), [0; 3]);
    e.handle(mouse(Drag(L), v.x + v.width / 2, 0), Some(&l), &mut f, &d.0);
    let gray = e.keyboard.colors[0].channels()[1];
    assert!((1..255).contains(&gray));
    assert_eq!(f.writes().len(), 3);
    e.handle(mouse(Up(L), 0, 0), Some(&l), &mut f, &d.0);
    assert_eq!(zones(&f), [5, 4, 3, 5]);
    click(&mut e, &mut f, &d, Rect::new(v.right() - 1, v.y, 1, 1));
    assert_eq!(e.keyboard.colors[0].channels(), [0, 255, 255]);
}

#[test]
fn hsv_tracks_loaded_hex_channel_zone_and_reset_colors() {
    let d = TempDir::new();
    fs::write(
        d.0.join("state"),
        "keyboard-v1\n804020\n00FF00\n0000FF\n1\n1\n",
    )
    .unwrap();
    let mut e = load_led(&d.0);
    assert_eq!(e.hsv.rgb().channels(), [128, 64, 32]);
    e.key(key(Tab));
    assert_eq!(e.hsv.rgb().channels(), [0, 255, 0]);
    let hue = e.hsv.h;
    for c in "x808080".chars() {
        e.key(key(Char(c)));
    }
    e.key(key(Enter));
    assert_eq!(e.hsv.h, hue);
    assert_eq!(e.hsv.s, 0.);
    assert_eq!(e.hsv.rgb().channels(), [128; 3]);
    e.key(KeyEvent::new(Right, KeyModifiers::SHIFT));
    assert_eq!(e.hsv.rgb().channels(), [129, 128, 128]);
    let mut f = Fake::default();
    e.press(key(Char('R')), &mut f, &d.0);
    assert_eq!(e.hsv.rgb().channels(), [0, 255, 0]);
}

#[test]
fn select_all_writes_in_order_even_when_first_zone_already_matches() {
    let l = screen();
    let mut e = Editor {
        synced: true,
        all: true,
        ..led_editor()
    };
    let d = TempDir::new();
    let mut f = Fake::default();
    click(
        &mut e,
        &mut f,
        &d,
        Rect::new(l.wheel.right() - 1, l.wheel.y + l.wheel.height / 2, 1, 1),
    );
    assert_eq!(zones(&f), [5, 4, 3]);
    assert_eq!(e.keyboard.colors, [Rgb::from_channels([255, 0, 0]); 3]);
}

#[test]
fn cell_aspect_uses_valid_override_then_pixels_then_default() {
    use crossterm::terminal::WindowSize;
    let size = |width, height| {
        Some(WindowSize {
            columns: 100,
            rows: 30,
            width,
            height,
        })
    };
    let measured = size(1000, 708);
    assert!((cell_aspect(measured.as_ref(), None) - 2.36).abs() < 0.0001);
    assert_eq!(cell_aspect(size(1000, 600).as_ref(), None), 2.);
    for invalid in [
        None,
        size(0, 600),
        size(1000, 0),
        size(1000, 300),
        size(1000, 1200),
    ] {
        assert_eq!(cell_aspect(invalid.as_ref(), None), 2.);
        assert_eq!(cell_aspect(invalid.as_ref(), Some("2.36")), 2.36);
    }
    assert_eq!(cell_aspect(measured.as_ref(), Some("1.8")), 1.8);
    for bad in ["NaN", "abc", "1.19", "3.51"] {
        assert_eq!(
            cell_aspect(measured.as_ref(), Some(bad)),
            cell_aspect(measured.as_ref(), None)
        );
    }
}

#[test]
fn wheel_cells_round_trip_through_the_rendered_colors() {
    use ratatui::style::Color;
    let channels = |color| match color {
        Color::Rgb(r, g, b) => [r, g, b].map(u16::from),
        _ => panic!("expected RGB"),
    };
    for aspect in [1.2, 2., 2.36, 3.5] {
        for (width, height) in [(100, 30), (120, 36), (140, 40)] {
            let screen = Rect::new(0, 0, width, height);
            let l = layout::areas(screen, aspect, Page::Led).unwrap();
            let w = l.wheel;
            assert!((6..=29).contains(&w.height));
            assert_eq!(screen.intersection(l.panel), l.panel);
            assert_eq!(l.panel.intersection(w), w);
            assert!(l.hex.width >= 7 && l.hex.y > l.value.y);
            assert!(l.value.y < l.slider.y - 1);
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let mut e = led_editor();
            let status = Fake::default().status();
            terminal
                .draw(|f| view::draw(f, &e, &status, aspect, icons::Icons::select(None)))
                .unwrap();
            // Move the outline away to inspect the colors underneath it.
            let marker = l.marker(e.hsv);
            let original = terminal.backend().buffer().clone();
            e.hsv.s = 0.;
            terminal
                .draw(|f| view::draw(f, &e, &status, aspect, icons::Icons::select(None)))
                .unwrap();
            let centered = terminal.backend().buffer();
            let mut bounds = None::<Rect>;
            for y in w.y..w.bottom() {
                for x in w.x..w.right() {
                    let covered = [-0.25, 0.25]
                        .into_iter()
                        .any(|offset| view::marker_pixel(marker, x, y, offset));
                    let cell = if covered {
                        &centered[(x, y)]
                    } else {
                        &original[(x, y)]
                    };
                    let panel = Color::Rgb(11, 13, 16);
                    if cell.fg != panel || cell.bg != panel {
                        let r = Rect::new(x, y, 1, 1);
                        bounds = Some(bounds.map_or(r, |b| b.union(r)));
                    }
                    let dx = f32::from(x - w.x) + 0.5 - f32::from(w.width) / 2.;
                    let dy = (f32::from(y - w.y) + 0.5 - f32::from(w.height) / 2.) * aspect;
                    let inside = dx.hypot(dy) <= f32::from(w.width) / 2.;
                    let hit = l.hit(x, y);
                    assert_eq!(hit, inside.then_some(Hit::Wheel(x, y)));
                    if !inside {
                        continue;
                    }
                    e.click(&l, hit.unwrap());
                    assert_eq!(l.marker(e.hsv), (x, y), "{aspect} {w:?}");
                    let selected = e.keyboard.colors[0].channels().map(u16::from);
                    let top = channels(cell.fg);
                    let bottom = channels(cell.bg);
                    for i in 0..3 {
                        let shown = (top[i] + bottom[i]) / 2;
                        assert!(
                            selected[i].abs_diff(shown) <= 1,
                            "{aspect} {w:?} {x} {y} {selected:?} {shown}"
                        );
                    }
                }
            }
            let b = bounds.unwrap();
            assert!((f32::from(b.width) - aspect * f32::from(b.height)).abs() <= 1.);
            let center = (w.x + w.width / 2, w.y + w.height / 2);
            e.pick(Hsv { v: 0., ..e.hsv });
            e.click(&l, l.hit(center.0, center.1).unwrap());
            assert_eq!(e.hsv.v, 1.);
            assert_eq!(e.keyboard.colors[0].channels(), [255; 3]);
            terminal
                .draw(|f| view::draw(f, &e, &status, aspect, icons::Icons::select(None)))
                .unwrap();
            let b = terminal.backend().buffer();
            assert_eq!(b[center].symbol(), "▀");
            assert_eq!(b[center].fg, Color::Rgb(255, 255, 255));
            assert_eq!(b[center].bg, b[center].fg);
            for dx in [-1, 1] {
                let side = &b[(center.0.checked_add_signed(dx).unwrap(), center.1)];
                assert_eq!(side.fg, Color::Rgb(11, 13, 16));
                assert_eq!(side.bg, side.fg);
            }
        }
    }
}

fn rendered(editor: &Editor) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal
        .draw(|frame| {
            view::draw(
                frame,
                editor,
                &Fake::default().status(),
                2.,
                icons::Icons::select(None),
            )
        })
        .unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

#[test]
fn preset_shortcuts_sidebar_and_power() {
    let d = TempDir::new();
    let mut e = load_led(&d.0);
    let mut f = Fake::default();
    assert_eq!(e.active, None);
    e.press(key(BackTab), &mut f, &d.0);
    e.press(key(Down), &mut f, &d.0);
    assert!(f.writes().is_empty());
    e.press(key(Enter), &mut f, &d.0);
    assert_eq!(e.active, Some(1));
    e.press(key(Up), &mut f, &d.0);
    assert_eq!(e.cursor, 0);
    e.all = true;
    e.press(key(Char(' ')), &mut f, &d.0);
    assert!(e.keyboard.effect.is_off());
    e.press(key(Char('1')), &mut f, &d.0);
    assert!(e.all);
    assert_eq!(e.keyboard, Keyboard::default());
    assert_eq!(zones(&f), [5, 4, 3].repeat(3));
    assert!(!d.0.join("presets").exists());
    for i in 3..9 {
        click(&mut e, &mut f, &d, screen().menu[i]);
    }
    for c in '1'..='9' {
        e.press(key(Char(c)), &mut f, &d.0);
        let i = c as usize - '1' as usize;
        assert_eq!(e.active, Some(i));
        assert_eq!(e.keyboard, e.presets.0[i].keyboard);
    }
    assert_eq!(zones(&f), [5, 4, 3].repeat(12));
    let reopened = load_led(&d.0);
    assert_eq!(reopened.active, None);
    assert_eq!(reopened.keyboard, e.keyboard);
}

#[test]
fn preset_delete_reuse_save_and_rename() {
    let d = TempDir::new();
    let mut e = load_led(&d.0);
    let mut f = Fake::default();
    e.press(key(Char('1')), &mut f, &d.0);
    e.press(key(Char('d')), &mut f, &d.0);
    assert_eq!(e.message, "\"Tanım 1\" silinsin mi? Tekrar Del/d");
    assert!(!d.0.join("presets").exists());
    e.pending_delete = Some((0, Instant::now() - Duration::from_secs(1)));
    e.press(key(Delete), &mut f, &d.0);
    assert_eq!(e.active, Some(0));
    e.press(key(Char('d')), &mut f, &d.0);
    assert_eq!(e.active, None);
    assert_eq!(Presets::load(&d.0).unwrap().0.len(), 2);
    click(&mut e, &mut f, &d, screen().menu[2]);
    assert_eq!(e.active, Some(2));
    assert_eq!(e.presets.0[2].name, "Tanım 1");
    click(&mut e, &mut f, &d, screen().effects[1]);
    assert!(rendered(&e).contains("●* Tanım 1"));
    e.press(key(Char('s')), &mut f, &d.0);
    assert!(rendered(&e).contains("● Tanım 1"));
    assert_eq!(Presets::load(&d.0).unwrap().0[2].keyboard, e.keyboard);
    let count = f.writes().len();
    for input in ["x123456789q", "n123456789q"] {
        for c in input.chars() {
            assert!(!e.press(key(Char(c)), &mut f, &d.0));
        }
        assert!(!e.press(key(Esc), &mut f, &d.0));
    }
    for name in ["", "a|b", "TANIM 2", "q9"] {
        e.press(key(Char('n')), &mut f, &d.0);
        for c in name.chars() {
            assert!(!e.press(key(Char(c)), &mut f, &d.0));
        }
        e.press(key(Enter), &mut f, &d.0);
        if name != "q9" {
            assert!(e.rename.is_some());
            assert!(matches!(e.notice, Notice::Error));
            assert_eq!(e.presets.0[2].name, "Tanım 1");
            e.press(key(Esc), &mut f, &d.0);
        }
    }
    assert_eq!(f.writes().len(), count);
    assert_eq!(Presets::load(&d.0).unwrap().0[2].name, "q9");
}

#[test]
fn preset_actions_follow_sidebar_cursor_and_keep_the_active_preset() {
    let d = TempDir::new();
    let mut e = load_led(&d.0);
    let mut f = Fake::default();
    e.press(key(Char('3')), &mut f, &d.0);
    e.press(key(BackTab), &mut f, &d.0);
    e.press(key(Up), &mut f, &d.0);

    let active = e.presets.0[2].clone();
    e.keyboard.colors[0] = "123456".parse().unwrap();
    e.press(key(Char('s')), &mut f, &d.0);
    assert_eq!(e.presets.0[1].keyboard, e.keyboard);
    assert_eq!(e.presets.0[2], active);
    e.press(key(Char('n')), &mut f, &d.0);
    for c in "Gece".chars() {
        e.press(key(Char(c)), &mut f, &d.0);
    }
    e.press(key(Enter), &mut f, &d.0);
    assert_eq!(e.presets.0[1].name, "Gece");

    e.press(key(Char('d')), &mut f, &d.0);
    assert_eq!(e.message, "\"Gece\" silinsin mi? Tekrar Del/d");
    e.press(key(Up), &mut f, &d.0);
    assert!(e.pending_delete.is_none());
    assert!(e.message.is_empty());
    e.press(key(Char('d')), &mut f, &d.0);
    assert_eq!(e.message, "\"Tanım 1\" silinsin mi? Tekrar Del/d");
    e.press(key(Down), &mut f, &d.0);
    e.press(key(Char('d')), &mut f, &d.0);
    assert_eq!(e.presets.0.len(), 3);
    e.press(key(Char('d')), &mut f, &d.0);
    let persisted = Presets::load(&d.0).unwrap();
    assert_eq!(persisted.0.len(), 2);
    assert_eq!(persisted.0[0].name, "Tanım 1");
    assert_eq!(e.active, Some(1));
    assert_eq!(persisted.0[1], active);
}

#[test]
fn preset_actions_fall_back_to_active_off_preset_rows() {
    let d = TempDir::new();
    let mut e = load_led(&d.0);
    let mut f = Fake::default();
    e.press(key(Char('2')), &mut f, &d.0);
    e.press(key(BackTab), &mut f, &d.0);
    e.press(key(Down), &mut f, &d.0);
    e.press(key(Down), &mut f, &d.0);
    assert_eq!(e.cursor, e.presets.0.len());
    e.press(key(Char('d')), &mut f, &d.0);
    assert_eq!(e.message, "\"Tanım 2\" silinsin mi? Tekrar Del/d");
    e.press(key(Char('3')), &mut f, &d.0);
    e.press(key(Tab), &mut f, &d.0);
    assert_ne!(e.focus, SIDEBAR);
    e.press(key(Delete), &mut f, &d.0);
    assert_eq!(e.message, "\"Tanım 3\" silinsin mi? Tekrar Del/d");
    assert_eq!(e.presets.0.len(), 3);
}

#[test]
fn footer_apply_uses_working_settings_with_sidebar_focused() {
    let d = TempDir::new();
    let mut e = load_led(&d.0);
    let mut f = Fake::default();
    let l = screen();
    e.press(key(Char('2')), &mut f, &d.0);
    e.press(key(BackTab), &mut f, &d.0);
    e.press(key(Down), &mut f, &d.0);
    e.press(key(Down), &mut f, &d.0);
    assert_eq!(e.cursor, e.presets.0.len());
    let mut working = e.keyboard;
    working.colors[0] = "AB1234".parse().unwrap();
    e.keyboard = working;
    let writes_before = f.writes().len();
    click(&mut e, &mut f, &d, l.hints[0]);
    assert_eq!(e.presets, Presets::default());
    assert!(!d.0.join("presets").exists());
    assert_eq!(e.active, Some(1));
    assert_eq!(State::keyboard(&d.0).unwrap(), working);
    assert_eq!(&zones(&f)[writes_before..], &[5]);

    e.press(key(Up), &mut f, &d.0);
    click(&mut e, &mut f, &d, l.hints[0]);
    assert_eq!(e.keyboard, working);
    assert_eq!(e.active, Some(1));
    click(&mut e, &mut f, &d, l.menu[2]);
    assert_eq!(e.active, Some(2));
    assert_eq!(e.keyboard, e.presets.0[2].keyboard);
}

#[test]
fn damaged_presets_warn_and_keep_saved_led() {
    let d = TempDir::new();
    let keyboard = Presets::default().0[2].keyboard;
    State::open(&d.0, true)
        .unwrap()
        .save(Saved::Keyboard(keyboard))
        .unwrap();
    fs::write(
        d.0.join("presets"),
        "presets-v1\nx|123456|123456|123456|0|0",
    )
    .unwrap();
    let e = load_led(&d.0);
    assert!(matches!(e.notice, Notice::Warning));
    assert!(e.message.contains("örnekler"));
    assert_eq!(e.keyboard, keyboard);
    assert_eq!(e.presets, Presets::default());
    assert!(Presets::load(&d.0).is_err());
}

#[test]
fn first_preset_edit_backs_up_raw_bytes_and_preserves_earlier_backups() {
    for occupied in [false, true] {
        let d = TempDir::new();
        let original = b"presets-v1\n\xff";
        fs::write(d.0.join("presets"), original).unwrap();
        if occupied {
            fs::write(d.0.join("presets.bad"), b"older backup").unwrap();
        }
        let mut e = load_led(&d.0);
        let mut f = Fake::default();
        let l = screen();
        assert_eq!(e.presets, Presets::default());
        click(&mut e, &mut f, &d, l.menu[3]);
        let backup = if occupied {
            "presets.bad.1"
        } else {
            "presets.bad"
        };
        assert_eq!(fs::read(d.0.join(backup)).unwrap(), original);
        assert!(
            e.message
                .contains(&format!("Bozuk tanım dosyası {backup} olarak yedeklendi"))
        );
        assert_eq!(Presets::load(&d.0).unwrap().0.len(), 4);
        click(&mut e, &mut f, &d, l.menu[4]);
        assert_eq!(Presets::load(&d.0).unwrap().0.len(), 5);
        assert!(!d.0.join("presets.bad.2").exists());
        if occupied {
            assert_eq!(fs::read(d.0.join("presets.bad")).unwrap(), b"older backup");
        } else {
            assert!(!d.0.join("presets.bad.1").exists());
        }
    }
}

#[test]
fn a_corrupt_preset_file_missing_before_backup_blocks_writes() {
    let d = TempDir::new();
    let path = d.0.join("presets");
    fs::write(&path, b"broken").unwrap();
    let mut e = load_led(&d.0);
    fs::rename(&path, d.0.join("original")).unwrap();
    click(&mut e, &mut Fake::default(), &d, screen().menu[3]);
    assert!(matches!(e.notice, Notice::Error));
    assert!(e.message.contains("yedeklenemedi"));
    assert!(!path.exists());
    assert!(!d.0.join("presets.bad").exists());
    assert_eq!(e.presets, Presets::default());
}

#[test]
fn adding_while_off_preserves_power() {
    let d = TempDir::new();
    let mut e = load_led(&d.0);
    let mut f = Fake::default();
    assert!(e.message.is_empty());
    assert!(!e.damaged_presets);
    e.press(key(Char('3')), &mut f, &d.0);
    let on = e.keyboard;
    e.press(key(Char(' ')), &mut f, &d.0);
    for i in 3..12 {
        click(&mut e, &mut f, &d, screen().menu[i]);
        assert_eq!(e.presets.0[i].keyboard, on);
        assert_eq!(e.active, Some(i));
    }
    assert!(rendered(&e).contains("● Tanım 12"));
    click(&mut e, &mut f, &d, screen().menu[12]);
    assert!(e.message.contains("12"));
    assert_eq!(e.active, Some(11));
    assert!(e.keyboard.effect.is_off());
    assert_eq!(zones(&f), [5, 4, 3].repeat(2));
    assert_eq!(e.presets, Presets::load(&d.0).unwrap());
}

#[test]
fn failed_preset_save_keeps_the_editor_list() {
    let d = TempDir::new();
    let mut f = Fake::default();
    fs::create_dir(d.0.join("presets")).unwrap();
    let mut e = load_led(&d.0);
    click(&mut e, &mut f, &d, screen().menu[3]);
    assert!(matches!(e.notice, Notice::Error));
    assert!(e.message.contains("yedeklenemedi"));
    assert!(d.0.join("presets").is_dir());
    assert_eq!(e.presets, Presets::default());
    assert_eq!(e.active, None);
    assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1);
    assert!(f.writes().is_empty());
}

#[test]
fn layout_bounds_and_pointer_targets() {
    fn disjoint(parent: Rect, children: &[Rect]) {
        for (i, &r) in children.iter().enumerate() {
            assert!(!r.is_empty());
            assert_eq!(parent.intersection(r), r);
            for &other in &children[..i] {
                assert!(!r.intersects(other), "{r:?} overlaps {other:?}");
            }
        }
    }
    for (w, h) in [
        (100, 30),
        (101, 31),
        (120, 40),
        (230, 60),
        (120, 36),
        (140, 40),
        (101, 39),
        (115, 31),
    ] {
        for aspect in [1.2, 2., 2.36, 3.5] {
            let a = Rect::new(3, 4, w, h);
            let l = layout::areas(a, aspect, Page::Led).unwrap();
            disjoint(
                a,
                &[
                    l.quit, l.sidebar, l.laptop, l.panel, l.message, l.footer, l.tabs[0],
                    l.tabs[1], l.tabs[2],
                ],
            );
            let sys = layout::areas(a, aspect, Page::System).unwrap();
            disjoint(
                a,
                &[
                    sys.quit,
                    sys.sidebar,
                    sys.radar,
                    sys.fan_panel,
                    sys.stats_cpu,
                    sys.stats_mem,
                    sys.message,
                    sys.footer,
                    sys.mode_tabs[0],
                    sys.mode_tabs[1],
                    sys.mode_tabs[2],
                ],
            );
            disjoint(sys.sidebar, &sys.nav);
            disjoint(sys.fan_panel, &sys.fans);
            disjoint(sys.footer, &sys.hints);
            for (r, hit) in sys
                .mode_tabs
                .into_iter()
                .enumerate()
                .map(|(i, r)| (r, Hit::ModeTab(i)))
                .chain([
                    (sys.nav[0], Hit::Page(Page::System)),
                    (sys.nav[1], Hit::Page(Page::Led)),
                    (sys.hints[0], Hit::SelectMode),
                    (sys.hints[2], Hit::Page(Page::System)),
                    (sys.hints[3], Hit::Page(Page::Led)),
                    (sys.hints[4], Hit::Horizontal(1)),
                    (sys.hints[5], Hit::Quit),
                ])
            {
                for y in r.y..r.bottom() {
                    for x in r.x..r.right() {
                        assert_eq!(sys.hit(x, y), Some(hit));
                    }
                }
            }
            for r in [sys.radar, sys.fan_panel, sys.stats_cpu, sys.stats_mem] {
                for y in r.y..r.bottom() {
                    for x in r.x..r.right() {
                        assert_eq!(sys.hit(x, y), None);
                    }
                }
            }
            disjoint(l.laptop, &l.keys);
            disjoint(l.footer, &l.hints);
            let mut menu = l.menu.to_vec();
            menu.extend(l.nav);
            menu.push(Rect {
                y: l.menu[0].y - 1,
                ..l.menu[0]
            });
            disjoint(l.sidebar, &menu);
            let mut controls = l.effects.to_vec();
            controls.extend([l.power, l.all, l.ring, l.value, l.hex, l.brightness]);
            disjoint(l.panel, &controls);
            assert!((11..=15).contains(&l.columns.iter().sum::<u16>()));
            let check = |r: Rect, expected: Hit| {
                for x in r.x..r.right() {
                    for y in r.y..r.bottom() {
                        assert_eq!(l.hit(x, y), Some(expected));
                    }
                }
            };
            for (i, r) in l.keys.into_iter().enumerate() {
                assert_eq!(r.height, 12);
                assert!((2 * l.columns[i]..=4 * l.columns[i]).contains(&r.width));
                check(r, Hit::Zone(i));
                check(l.tabs[i], Hit::Zone(i));
                assert_eq!(l.hit(l.stops()[i], l.slider.y), Some(Hit::Level(i as i8)));
            }
            for (i, r) in l.menu.into_iter().enumerate() {
                check(r, Hit::Sidebar(i));
            }
            for (r, &(effect, _)) in l.effects.into_iter().zip(Effect::active()) {
                check(r, Hit::Effect(effect));
            }
            for (r, hit) in [
                (l.power, Hit::Power),
                (l.all, Hit::All),
                (l.hex, Hit::Hex),
                (l.quit, Hit::Quit),
                (l.tab_hint, Hit::Tab),
                (l.nav[0], Hit::Page(Page::System)),
                (l.nav[1], Hit::Page(Page::Led)),
                (l.hints[0], Hit::Apply),
                (l.hints[3], Hit::Power),
                (l.hints[4], Hit::Reset),
                (l.hints[5], Hit::Quit),
            ] {
                check(r, hit);
            }
            for (i, r) in [(1, l.hints[1]), (2, l.hints[2])] {
                for (dx, d) in [(0, -1), (3, 1)] {
                    check(
                        Rect::new(r.x + dx, r.y, 3, 1),
                        if i == 1 {
                            Hit::Navigate(d)
                        } else {
                            Hit::Horizontal(d)
                        },
                    );
                }
            }
            for x in l.value.x..l.value.right() {
                assert_eq!(l.hit(x, l.value.y), Some(Hit::Value(x)));
            }
            assert_eq!(l.hit(l.wheel.x + l.wheel.width / 2, l.ring.y), None);
        }
    }
}

#[test]
fn icon_modes_and_rendered_fallbacks() {
    use icons::Icons;
    let nerd = Icons::select(None);
    assert_eq!(nerd, Icons::select(Some("nerd")));
    assert_eq!(nerd, Icons::select(Some("invalid")));
    assert_eq!(
        nerd.effects.map(u32::from),
        [0xF05A8, 0xF059D, 0xF049F, 0xF078D]
    );
    assert_eq!(
        [
            nerd.led,
            nerd.palette,
            nerd.add,
            nerd.logo,
            nerd.temperature,
            nerd.fan
        ]
        .map(u32::from),
        [0xF1051, 0xF03D8, 0xF0415, 0xF0C2A, 0xF050F, 0xF0210]
    );
    for mode in ["nerd", "unicode", "ascii"] {
        let icons = Icons::select(Some(mode));
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        let e = Editor {
            active: Some(0),
            focus: SIDEBAR,
            ..led_editor()
        };
        terminal
            .draw(|f| view::draw(f, &e, &Fake::default().status(), 2., icons))
            .unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        for icon in icons.effects.into_iter().chain([
            icons.led,
            icons.palette,
            icons.add,
            icons.logo,
            icons.temperature,
            icons.fan,
        ]) {
            assert!(text.contains(&format!("{icon} ")));
        }
        if mode != "nerd" {
            assert!(!text.chars().any(
                |c| matches!(c as u32,0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD)
            ));
            assert!(text.contains(if mode == "ascii" {
                "+ Tanim ekle"
            } else {
                "+ Tanım ekle"
            }));
        }
        if mode == "ascii" {
            assert!(text.is_ascii());
        } else {
            let d = icons.separator;
            assert!(text.contains(&format!(
                "S Kaydet {d} N Yeniden adlandır {d} Del Sil {d} 1-9 Hızlı geçiş"
            )));
        }
    }
}

#[test]
fn keyboard_and_slider_follow_selection_and_power() {
    use ratatui::style::Color;
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    let l = layout::areas(Rect::new(0, 0, 120, 36), 2., Page::Led).unwrap();
    let mut e = led_editor();
    let status = Fake::default().status();
    let icons = icons::Icons::select(None);
    for (i, percent) in ["33%", "67%", "100%"].into_iter().enumerate() {
        e.click(&l, Hit::Zone(i));
        e.click(&l, Hit::Level(i as i8));
        terminal
            .draw(|f| view::draw(f, &e, &status, 2., icons))
            .unwrap();
        let b = terminal.backend().buffer();
        let bar: String = (l.brightness.x..l.brightness.right())
            .map(|x| b[(x, l.slider.y)].symbol())
            .collect();
        assert!(bar.contains(percent));
        assert_eq!(b[(l.stops()[i], l.slider.y)].symbol(), "●");
        for (j, r) in l.keys.into_iter().enumerate() {
            let mut channels = [0; 3];
            channels[j] = if i == j { 255 } else { 173 };
            let [red, green, blue] = channels;
            for dy in 0..12 {
                let cell = &b[(r.x, r.y + dy)];
                assert_eq!(cell.symbol(), if dy % 2 == 0 { "┌" } else { "└" });
                assert_eq!(cell.fg, Color::Rgb(red, green, blue));
            }
        }
    }
    e.toggle();
    terminal
        .draw(|f| view::draw(f, &e, &status, 2., icons))
        .unwrap();
    for r in l.keys {
        assert_eq!(
            terminal.backend().buffer()[(r.x, r.y)].fg,
            Color::Rgb(111, 119, 133)
        );
    }
}

#[test]
fn compact_keyboard_and_background_fill_their_regions() {
    use ratatui::style::Color;
    for (width, height) in [(100, 30), (120, 36)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let l = layout::areas(Rect::new(0, 0, width, height), 2., Page::Led).unwrap();
        let mut e = led_editor();
        e.color(Rgb::from_channels([0; 3]));
        terminal
            .draw(|f| {
                view::draw(
                    f,
                    &e,
                    &Fake::default().status(),
                    2.,
                    icons::Icons::select(None),
                )
            })
            .unwrap();
        let b = terminal.backend().buffer();
        for y in 0..height {
            for x in 0..width {
                let pos = ratatui::layout::Position::new(x, y);
                if ![l.ring, l.value, l.effects[0], l.nav[1]]
                    .iter()
                    .any(|r| r.contains(pos))
                {
                    assert_eq!(b[(x, y)].bg, Color::Rgb(11, 13, 16), "{x} {y}");
                }
            }
        }
        assert_eq!(b[(l.keys[0].x, l.keys[0].y)].fg, Color::Rgb(140, 140, 140));
        assert_eq!(e.keyboard.colors[0].channels(), [0; 3]);
        for r in l.keys {
            for j in 0..6 {
                for (dy, left, right) in [(0, "┌", "┐"), (1, "└", "┘")] {
                    let y = r.y + j * 2 + dy;
                    assert_eq!(b[(r.x, y)].symbol(), left);
                    assert_eq!(b[(r.right() - 1, y)].symbol(), right);
                }
            }
        }
        let r = l.keys[0];
        assert_eq!(b[(r.x - 1, r.bottom())].symbol(), "╰");
        assert_eq!(
            b[(l.laptop.x + l.laptop.width / 4, l.laptop.bottom() - 2)].symbol(),
            "╰"
        );
    }
}

#[test]
fn sidebar_actions_span_every_inner_column() {
    let l = screen();
    let mut e = led_editor();
    let mut fake = Fake::default();
    let d = TempDir::new();
    for x in l.sidebar.x + 1..l.sidebar.right() - 1 {
        click(&mut e, &mut fake, &d, Rect::new(x, l.nav[1].y, 1, 1));
        assert_eq!(e.page, Page::Led);
        for (i, r) in l.menu.iter().enumerate() {
            assert_eq!(l.hit(x, r.y), Some(Hit::Sidebar(i)));
            assert_eq!(r.y, l.nav[1].y + 3 + i as u16);
        }
        click(&mut e, &mut fake, &d, Rect::new(x, l.menu[0].y, 1, 1));
        assert_eq!((e.cursor, e.active), (0, Some(0)));
    }
}

#[test]
fn compact_footer_separates_badges_and_prioritizes_messages() {
    let l = screen();
    let mut e = led_editor();
    for focus in 0..=SIDEBAR {
        e.focus = focus;
        let text = rendered(&e);
        let line = |y: u16| {
            text.chars()
                .skip(100 * usize::from(y))
                .take(100)
                .collect::<String>()
        };
        assert_eq!(line(l.footer.y), format!("╭{}╮", "─".repeat(98)));
        assert!(line(l.message.y).starts_with(" Tab Odak"));
        assert!(line(0).contains("2425 RPM"));
        assert!(line(0).contains("2588 RPM"));
        let bar = line(l.footer.y + 1);
        assert!(bar.contains("[Enter] Uygula"));
        for key in ["[↑]", "[←]", "[Space]", "[R]", "[q]"] {
            assert!(bar.contains(&format!("  {key}")), "{bar}");
        }
    }
    e.notify(Notice::Info, "Deneme");
    let text = rendered(&e);
    assert!(text.contains(" Deneme"));
    assert!(!text.contains("Tab Odak"));
    assert!(!text.contains("S Kaydet"));
    click(&mut e, &mut Fake::default(), &TempDir::new(), l.tab_hint);
    assert_eq!(e.focus, SIDEBAR);
    e.message.clear();
    click(&mut e, &mut Fake::default(), &TempDir::new(), l.tab_hint);
    assert_eq!(e.focus, 0);
}

#[test]
fn missing_presets_are_silent_but_invalid_presets_warn() {
    let d = TempDir::new();
    let e = load_led(&d.0);
    assert!(e.message.is_empty() && e.message_until.is_none());
    assert_eq!(e.presets, Presets::default());
    fs::write(d.0.join("presets"), "broken").unwrap();
    let e = load_led(&d.0);
    assert!(matches!(e.notice, Notice::Warning));
    assert!(!e.message.is_empty());
}

#[test]
fn wheel_edge_has_only_background_hue_or_annulus_and_marker_is_centered() {
    use ratatui::style::Color;
    let bg = Color::Rgb(11, 13, 16);
    let rim = Color::Rgb(51, 53, 58);
    for (width, height) in [(100, 30), (120, 36)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let l = layout::areas(Rect::new(0, 0, width, height), 2., Page::Led).unwrap();
        let mut e = led_editor();
        let w = l.wheel;
        let center = (w.x + w.width / 2, w.y + w.height / 2);
        e.click(&l, Hit::Wheel(center.0, center.1));
        terminal
            .draw(|f| {
                view::draw(
                    f,
                    &e,
                    &Fake::default().status(),
                    2.,
                    icons::Icons::select(None),
                )
            })
            .unwrap();
        let b = terminal.backend().buffer();
        let mut ring_pixels = 0;
        for y in l.ring.y..l.ring.bottom() {
            for x in l.ring.x..l.ring.right() {
                let cell = &b[(x, y)];
                for (half, ink) in [(-0.5, cell.fg), (0.5, cell.bg)] {
                    let dx = f32::from(x) - f32::from(center.0);
                    let dy = 2. * (f32::from(y) - f32::from(center.1)) + half;
                    let edge = (dx + 0.5).hypot(dy) - f32::from(w.width) / 2.;
                    if (0.65..=1.75).contains(&edge) {
                        assert_eq!(ink, rim);
                        ring_pixels += 1;
                    } else if edge > 0.5 {
                        assert_eq!(ink, bg);
                    } else if edge >= -0.5 {
                        let Color::Rgb(r, g, b) = ink else {
                            panic!("expected RGB")
                        };
                        assert!(ink == bg || r.max(g).max(b) == 255);
                    }
                    if dx.abs() <= 2. && dy.abs() <= 2.5 {
                        let outline =
                            matches!((dx.abs() as u16, (dy.abs() * 2.) as u16), (1, 1) | (0, 3));
                        assert_eq!(ink == bg, outline, "{dx} {dy}");
                    }
                }
            }
        }
        assert!(ring_pixels > usize::from(w.width) * 2);
    }
}

#[test]
fn effect_and_brightness_focus_highlight_the_controls() {
    use ratatui::style::{Color, Modifier};
    let l = screen();
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    let mut e = led_editor();
    for focus in 0..=4 {
        terminal
            .draw(|f| {
                view::draw(
                    f,
                    &e,
                    &Fake::default().status(),
                    2.,
                    icons::Icons::select(None),
                )
            })
            .unwrap();
        let b = terminal.backend().buffer();
        for (target, r) in [(3, l.effects[0]), (4, l.slider)] {
            let cell = &b[(r.x, r.y)];
            assert_eq!(cell.bg == Color::Rgb(18, 47, 55), focus == target);
            if focus == target {
                assert!(cell.modifier.contains(Modifier::BOLD));
            }
        }
        e.key(key(Tab));
    }
}

#[test]
fn rendered_key_columns_are_balanced_and_match_zone_hits() {
    for (w, h) in [(100, 30), (101, 31), (120, 40), (140, 40), (140, 30)] {
        let l = layout::areas(Rect::new(0, 0, w, h), 2., Page::Led).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal
            .draw(|f| {
                view::draw(
                    f,
                    &led_editor(),
                    &Fake::default().status(),
                    2.,
                    icons::Icons::select(None),
                )
            })
            .unwrap();
        let b = terminal.backend().buffer();
        // The top row has no merged keys.
        let mut widths = Vec::new();
        for (i, r) in l.keys.into_iter().enumerate() {
            let mut start = r.x;
            for x in r.x..r.right() {
                assert_eq!(l.hit(x, r.y), Some(Hit::Zone(i)));
                if b[(x, r.y)].symbol() == "┐" {
                    assert_eq!(b[(start, r.y)].symbol(), "┌");
                    widths.push(x + 1 - start);
                    start = x + 1;
                }
            }
            assert_eq!(start, r.right());
        }
        assert_eq!(widths.len(), usize::from(l.columns.iter().sum::<u16>()));
        assert!(*widths.iter().min().unwrap() >= 3);
        assert!(
            widths.iter().max().unwrap() - widths.iter().min().unwrap() <= 1,
            "{w}x{h} {widths:?}"
        );
    }
}

#[test]
fn unicode_icons_are_single_cell() {
    let i = icons::Icons::select(Some("unicode"));
    for glyph in i.effects.into_iter().chain([
        i.led,
        i.palette,
        i.add,
        i.logo,
        i.temperature,
        i.fan,
        i.cpu,
        i.memory,
        i.disk,
        i.dot,
        i.accent,
        i.separator,
    ]) {
        assert_eq!(
            ratatui::text::Span::raw(glyph.to_string()).width(),
            1,
            "{glyph}"
        );
        assert!(!matches!(glyph, '♨' | '✣'));
    }
}

#[test]
fn system_mode_click_keys_and_failed_write() {
    let d = TempDir::new();
    let mut fake = Fake::default();
    let mut e = Editor::load(&d.0);
    let l = layout::areas(Rect::new(0, 0, 100, 30), 2., Page::System).unwrap();
    assert_eq!(e.page, Page::System);
    assert_eq!(e.power, None);
    assert!(rendered(&e).contains("Mod seçilmedi"));
    e.flush_due(Instant::now(), &mut fake, &d.0);
    assert!(fake.writes().is_empty());
    click(&mut e, &mut fake, &d, l.mode_tabs[1]);
    assert_eq!(fake.writes(), &[protocol::power_request(PowerMode::Game)]);
    let mut e = Editor::load(&d.0);
    assert_eq!(e.mode_tab, 1);
    assert_eq!(e.power, Some(PowerMode::Game));
    e.flush_due(Instant::now(), &mut fake, &d.0);
    for (k, i) in [(Left, 0), (BackTab, 2), (Right, 0), (Tab, 1), (Right, 2)] {
        e.press(key(k), &mut fake, &d.0);
        assert_eq!(e.mode_tab, i);
        assert_eq!(e.key(key(Enter)), Action::Power(PowerMode::ALL[i]));
    }
    assert_eq!(fake.writes().len(), 1);
    e.press(key(Enter), &mut fake, &d.0);
    assert_eq!(
        fake.writes()[1],
        protocol::power_request(PowerMode::Performance)
    );
    e.press(key(Left), &mut fake, &d.0);
    e.press(key(Enter), &mut Reject, &d.0);
    assert!(matches!(e.notice, Notice::Error));
    assert!(e.message.contains("reddedildi"));
    assert_eq!(e.power, Some(PowerMode::Performance));
    assert_eq!(State::power(&d.0), Ok(e.power));
    assert!(!d.0.join("state").exists());
}

#[test]
fn damaged_power_warns_and_full_sidebar_fits() {
    let d = TempDir::new();
    fs::write(d.0.join("power"), "bad").unwrap();
    let mut e = load_led(&d.0);
    assert!(matches!(e.notice, Notice::Warning));
    assert!(e.message.contains("Sistem modu"));
    assert_eq!(e.power, None);
    while e.presets.0.len() < crate::presets::MAX {
        e.change(Change::Add, &d.0).unwrap();
    }
    let l = screen();
    let text = rendered(&e);
    let row = |y: u16| {
        text.chars()
            .skip(100 * y as usize + 1)
            .take(19)
            .collect::<String>()
    };
    assert!(row(l.menu[crate::presets::MAX].y).contains("Tanım ekle"));
    assert!(row(l.nav[0].y).contains("Sistem Modu"));
    assert!(row(l.nav[1].y).contains("LED Kontrol"));
}

#[test]
fn sensor_width_fallback() {
    let e = Editor::default();
    for width in [100, 140] {
        let mut terminal = Terminal::new(TestBackend::new(width, 30)).unwrap();
        terminal
            .draw(|f| {
                view::draw(
                    f,
                    &e,
                    &Fake::default().status(),
                    2.,
                    icons::Icons::select(None),
                )
            })
            .unwrap();
        let line: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .take(width as usize)
            .map(|c| c.symbol())
            .collect();
        assert!(line.contains("2588 RPM"), "{line}");
    }
}

#[test]
fn pages_isolate_shortcuts_and_preserve_led_input() {
    let d = TempDir::new();
    let mut fake = Fake::default();
    let mut e = Editor::load(&d.0);
    let l = screen();
    for code in "123456789asndRrxc "
        .chars()
        .map(Char)
        .chain([Delete, Up, Down])
    {
        assert_eq!(e.key(key(code)), Action::Edit);
    }
    assert_eq!(e.keyboard, Keyboard::default());
    assert!(e.message.is_empty() && e.rename.is_none() && e.hex.is_none());
    e.press(KeyEvent::new(Tab, KeyModifiers::SHIFT), &mut fake, &d.0);
    assert_eq!(e.mode_tab, 2);
    e.press(key(F(2)), &mut fake, &d.0);
    assert_eq!(e.page, Page::Led);
    e.press(key(BackTab), &mut fake, &d.0);
    for code in [Char('x'), Char('n')] {
        e.press(key(code), &mut fake, &d.0);
        assert!(e.hex.is_some() || e.rename.is_some());
        e.press(key(F(1)), &mut fake, &d.0);
        click(&mut e, &mut fake, &d, l.nav[0]);
        assert_eq!(e.page, Page::Led);
        e.press(key(Esc), &mut fake, &d.0);
    }
    e.press(key(F(1)), &mut fake, &d.0);
    assert_eq!(e.page, Page::System);
    click(&mut e, &mut fake, &d, l.nav[1]);
    assert_eq!(e.page, Page::Led);
    click(&mut e, &mut fake, &d, l.nav[0]);
    assert_eq!(e.page, Page::System);
    assert!(fake.writes().is_empty());
    let sys = layout::areas(Rect::new(0, 0, 100, 30), 2., Page::System).unwrap();
    click(&mut e, &mut fake, &d, sys.hints[1]);
    assert_eq!(e.mode_tab, 0);
    click(&mut e, &mut fake, &d, sys.hints[0]);
    // The System page may only ever write the single power frame, never LED frames.
    assert_eq!(fake.writes().len(), 1);
    assert_eq!(&fake.writes()[0][..8], &[0, 0xfb, 0, 3, 2, 0, 0, 0]);
    for code in [Esc, Char('q')] {
        assert_eq!(e.key(key(code)), Action::Quit);
    }
    assert_eq!(
        e.key(KeyEvent::new(Char('c'), KeyModifiers::CONTROL)),
        Action::Quit
    );
}

#[test]
fn radar_fits_and_stays_centered_at_supported_sizes() {
    let status = Fake::default().status();
    let editor = Editor {
        power: Some(PowerMode::Game),
        ..Editor::default()
    };
    for (w, h) in [
        (100, 30),
        (101, 31),
        (120, 40),
        (140, 40),
        (200, 50),
        (230, 60),
    ] {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        for aspect in [1.6, 2., 2.4, 3.] {
            let l = layout::areas(Rect::new(0, 0, w, h), aspect, Page::System).unwrap();
            let fan = l.fan_panel;
            let top = l.mode_tabs[0].bottom();
            let space = Rect::new(fan.x, top, fan.width, fan.y - top);
            let radar = l.radar;
            assert_eq!(space.intersection(radar), radar);
            assert!((radar.x - space.x).abs_diff(space.right() - radar.right()) <= 1);
            assert!((radar.y - top).abs_diff(fan.y - radar.bottom()) <= 1);
            assert!(radar.height <= 19);

            let margin = if space.width >= 62 { 17. } else { 8. };
            let height_per_radius = 1.81 / f64::from(aspect);
            let old_radius = (f64::from(space.width) / 2. - margin)
                .min((f64::from(space.height) - 2.5) / height_per_radius);
            let ratio = l.radar_radius / old_radius;
            match h {
                30 | 31 => assert!((0.90..=1.).contains(&ratio)),
                40 => assert!((0.70..=0.75).contains(&ratio)),
                _ => assert!(ratio <= 0.75),
            }
            assert!(l.radar_radius * height_per_radius <= 16.5 + 1e-12);

            terminal
                .draw(|f| {
                    view::draw(
                        f,
                        &editor,
                        &status,
                        aspect,
                        icons::Icons::select(Some("unicode")),
                    )
                })
                .unwrap();
            let buf = terminal.backend().buffer();
            let mut chart_bounds = Rect::ZERO;
            for y in space.y..space.bottom() {
                for x in space.x..space.right() {
                    let cell = buf[(x, y)].symbol();
                    if cell.starts_with(|ch| ('\u{2801}'..='\u{28ff}').contains(&ch)) {
                        let dot = Rect::new(x, y, 1, 1);
                        chart_bounds = if chart_bounds.is_empty() {
                            dot
                        } else {
                            chart_bounds.union(dot)
                        };
                    }
                }
            }
            assert!(!chart_bounds.is_empty());
            assert_eq!(radar.intersection(chart_bounds), chart_bounds);
            assert!((chart_bounds.x - space.x).abs_diff(space.right() - chart_bounds.right()) <= 2);
            assert!((chart_bounds.y - top).abs_diff(fan.y - chart_bounds.bottom()) <= 2);
            let radar_text: String = (radar.y..radar.bottom())
                .flat_map(|y| (radar.x..radar.right()).map(move |x| buf[(x, y)].symbol()))
                .collect();
            let labels = if space.width >= 62 {
                [
                    "Gürültü Azaltma",
                    "Enerji Tasarrufu",
                    "CPU Performansı",
                    "GPU Performansı",
                ]
            } else {
                ["Gürültü", "Enerji", "CPU", "GPU"]
            };
            for label in labels.into_iter().chain(["Soğutma"]) {
                assert!(radar_text.contains(label), "{w}x{h}, {aspect}: {label}");
            }
        }
    }
}

#[test]
fn radar_fill_keeps_even_coverage_across_grid_lines() {
    use ratatui::style::Color;

    let mut terminal = Terminal::new(TestBackend::new(140, 40)).unwrap();
    let status = Fake::default().status();
    let mut render = |power| {
        let editor = Editor {
            power,
            ..Editor::default()
        };
        terminal
            .draw(|f| {
                view::draw(
                    f,
                    &editor,
                    &status,
                    2.,
                    icons::Icons::select(Some("unicode")),
                )
            })
            .unwrap();
        terminal.backend().buffer().clone()
    };
    let grid = render(None);
    let filled = render(Some(PowerMode::Performance));

    // This rectangle sits inside the performance outline, below and left of the center.
    // Both columns of Braille dot rows 0 and 2 must be filled in every cell.
    let fill_dots = 0x2d;
    for y in 16..20 {
        for x in 57..65 {
            let cell = &filled[(x, y)];
            let symbol = cell.symbol().chars().next().unwrap();
            assert!(
                ('\u{2801}'..='\u{28fe}').contains(&symbol),
                "({x}, {y}): {symbol}"
            );
            assert_eq!(
                (u32::from(symbol) - 0x2800) & fill_dots,
                fill_dots,
                "({x}, {y})"
            );
            assert_eq!(cell.fg, Color::Rgb(145, 69, 13), "({x}, {y})");
        }
    }

    // The horizontal side of the innermost pentagon adds both dots on row 1.
    let on_ring = (64, 18);
    assert_eq!(grid[on_ring].symbol(), "⠒");
    assert_eq!(filled[on_ring].symbol(), "⠿");
}

#[test]
fn system_panel_content_and_fallbacks() {
    for (w, h) in [(100, 30), (101, 31), (120, 40), (140, 40), (230, 60)] {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        for aspect in [1.2, 2., 3.5] {
            let l = layout::areas(Rect::new(0, 0, w, h), aspect, Page::System).unwrap();
            for mode in ["unicode", "ascii", "nerd"] {
                for power in [
                    None,
                    Some(PowerMode::Office),
                    Some(PowerMode::Game),
                    Some(PowerMode::Performance),
                ] {
                    let e = Editor {
                        power,
                        ..Editor::default()
                    };
                    let status = if power.is_none() {
                        Err("test".into())
                    } else {
                        Fake::default().status()
                    };
                    terminal
                        .draw(|f| {
                            view::draw(f, &e, &status, aspect, icons::Icons::select(Some(mode)))
                        })
                        .unwrap();
                    let buf = terminal.backend().buffer();
                    let region = |r: Rect| {
                        (r.y..r.bottom())
                            .flat_map(|y| (r.x..r.right()).map(move |x| buf[(x, y)].symbol()))
                            .collect::<String>()
                    };
                    let text = region(buf.area);
                    assert!(!text.contains("TANIMLAR"));
                    assert!(
                        region(l.stats_mem).contains("RAM") && region(l.stats_mem).contains("SSD")
                    );
                    if mode == "ascii" {
                        assert!(text.is_ascii() && !text.contains('?'));
                        continue;
                    }
                    assert!(region(l.stats_mem).contains('—'));
                    assert!(region(l.stats_cpu).contains("— GHz"));
                    for (r, label) in
                        l.mode_tabs
                            .into_iter()
                            .zip(["Ofis Modu", "Oyun", "Yüksek Performans"])
                    {
                        assert!(region(r).contains(label));
                    }
                    assert_eq!(region(l.radar).contains("Mod seçilmedi"), power.is_none());
                    for (r, label) in l.fans.into_iter().zip(["CPU FAN", "GPU FAN"]) {
                        assert!(region(r).contains(label));
                    }
                    if power.is_some() {
                        assert!(region(l.stats_cpu).contains("Uykuda"));
                        assert!(
                            region(l.fans[0]).contains("2425")
                                && region(l.fans[1]).contains("2588")
                        );
                    } else {
                        for r in l.fans {
                            assert!(region(r).contains('—'));
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn radar_tracks_applied_mode_and_stats_show_live_values() {
    use crate::sysinfo::{SysInfo, Usage};
    let mut editor = Editor {
        power: Some(PowerMode::Office),
        sysinfo: SysInfo {
            cpu_percent: Some(37),
            cpu_ghz: Some(3.25),
            ram: Some(Usage {
                used: 4_000_000_000,
                total: 16_000_000_000,
            }),
            disk: Some(Usage {
                used: 100_000_000_000,
                total: 200_000_000_000,
            }),
        },
        ..Editor::default()
    };
    let mut status = Fake::default().status().unwrap();
    status.gpu_c = 51;
    let status = Ok(status);
    let l = layout::areas(Rect::new(0, 0, 100, 30), 2., Page::System).unwrap();
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    let mut render = |e: &Editor| {
        terminal
            .draw(|f| view::draw(f, e, &status, 2., icons::Icons::select(None)))
            .unwrap();
        let b = terminal.backend().buffer();
        let region = |r: Rect| {
            (r.y..r.bottom())
                .flat_map(|y| (r.x..r.right()).map(move |x| b[(x, y)].symbol()))
                .collect::<String>()
        };
        let cpu = region(l.stats_cpu);
        assert!(cpu.contains("3.25 GHz  37%") && cpu.contains("51°C") && !cpu.contains("Uykuda"));
        let mem = region(l.stats_mem);
        for label in ["25%", "4.0/16.0 GB", "50%", "100.0/200.0 GB"] {
            assert!(mem.contains(label));
        }
        region(l.radar)
    };
    let office = render(&editor);
    editor.key(key(Right));
    assert_eq!(office, render(&editor));
    editor.power = Some(PowerMode::Game);
    let game = render(&editor);
    assert_ne!(office, game);
    editor.power = Some(PowerMode::Performance);
    assert_ne!(game, render(&editor));
}
