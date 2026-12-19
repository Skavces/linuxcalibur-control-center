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

fn screen() -> Areas {
    layout::areas(Rect::new(0, 0, 100, 30), 2.).unwrap()
}
impl Editor {
    fn press(&mut self, k: KeyEvent, t: &mut dyn Transport, d: &Path) -> bool {
        self.handle(Event::Key(k), Some(&screen()), t, d)
    }
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn focus_and_exit() {
    let mut e = Editor::default();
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
fn channels_and_steps() {
    let mut e = Editor::default();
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
    let mut e = Editor::default();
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
    let mut e = Editor::default();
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
    let mut e = Editor::default();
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
    let mut editor = Editor::default();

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
        let editor = Editor::load(&dir.0);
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
            .draw(|f| view::draw(f, &editor, &status, 2.))
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 26)].fg, ratatui::style::Color::LightRed);
        let footer = buffer
            .content()
            .chunks_exact(100)
            .skip(26)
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
    let mut editor = Editor::load(&dir.0);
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
    let mut e = Editor::default();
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
    for (width, height) in [(100, 30), (140, 40)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let editor = Editor::default();
        for (status, expected) in [
            (Fake::default().status(), "43 °C"),
            (Err("test".into()), "Sensör: test"),
        ] {
            terminal
                .draw(|f| view::draw(f, &editor, &status, 2.))
                .unwrap();
            let text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            let areas = layout::areas(Rect::new(0, 0, width, height), 2.).unwrap();
            let buffer = terminal.backend().buffer();
            let p = areas.wheel;
            let center = (p.x + p.width / 2, p.y + p.height / 2);
            assert_eq!(buffer[center].symbol(), "▀");
            assert_eq!(buffer[center].fg, ratatui::style::Color::Rgb(255, 255, 255));
            for x in p.x..p.right() {
                for y in p.y..p.bottom() {
                    let cell = &buffer[(x, y)];
                    if (x, y) == areas.marker(editor.hsv) {
                        assert_eq!(cell.symbol(), "○");
                        continue;
                    }
                    assert_eq!(cell.symbol(), "▀");
                    for (pixel, ink) in areas.pixels(x, y).into_iter().zip([cell.fg, cell.bg]) {
                        let [r, g, b] = pixel.map_or([24, 27, 33], |c| c.channels());
                        assert_eq!(ink, ratatui::style::Color::Rgb(r, g, b));
                    }
                }
            }
            for label in [
                "Sol",
                "Orta",
                "Sağ",
                expected,
                "#FF0000",
                "Bölge A",
                "Bölge B",
                "Bölge C",
                "2/2",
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
                let label: String = (row.x..row.right())
                    .map(|x| buffer[(x, row.y)].symbol())
                    .collect();
                assert_eq!(label.trim_end_matches('>').trim(), expected);
            }
            assert!(!text.contains("Efekt "));
        }
    }
}
#[test]
fn small_terminal_shows_resize_hint() {
    let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
    terminal
        .draw(|f| view::draw(f, &Editor::default(), &Fake::default().status(), 2.))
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
    assert!(Editor::default().handle(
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
    let l = screen();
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
    let mut e = Editor::default();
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
    let mut e = Editor::default();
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
    let mut e = Editor::default();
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

#[test]
fn failed_live_edit_restores_loaded_color_and_preserves_state() {
    struct Reject;
    impl Transport for Reject {
        fn status(&mut self) -> Result<Status, String> {
            unreachable!()
        }
        fn set_led(&mut self, led: LedSettings) -> Result<(), String> {
            assert_eq!(led.zone, Zone::Key3);
            Err("reddedildi".into())
        }
    }
    let d = TempDir::new();
    let old = "keyboard-v1\n010203\n040506\n070809\n1\n6\n";
    fs::write(d.0.join("state"), old).unwrap();
    let mut e = Editor::load(&d.0);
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
    let mut e = Editor::load(&d.0);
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
    let mut e = Editor::load(&d.0);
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
        let mut e = Editor::default();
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
    let mut e = Editor::default();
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
        let l = layout::areas(Rect::new(0, 0, w, 30), 2.).unwrap();
        let s = l.slider;
        for y in s.y - 1..=s.y + 1 {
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
    let mut e = Editor::default();
    let l = screen();
    assert!(l.keys.iter().all(|r| r.width >= 17));
    for focus in [0, 3, 4] {
        e.focus = focus;
        terminal
            .draw(|f| view::draw(f, &e, &Fake::default().status(), 2.))
            .unwrap();
        let b = terminal.backend().buffer();
        let marker = match focus {
            3 => &b[(l.panel.x + 1, l.effects[0].y - 1)],
            4 => &b[(l.panel.x + 1, l.slider.y - 1)],
            _ => b.content().iter().find(|c| c.symbol() == "›").unwrap(),
        };
        assert_eq!(marker.fg, Color::Rgb(83, 222, 244));
        assert!(b.content().iter().any(
            |c| c.symbol() == "B" && c.modifier.contains(Modifier::BOLD | Modifier::UNDERLINED)
        ));
        let text: String = b.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("#FF0000"));
        assert!(text.contains("x Hex"));
        assert!(!text.contains("[x] Hex"));
        assert!(text.contains("Parlaklık: ["));
        assert!(text.contains("[ ] Hepsini seç"));
        assert!(text.contains("[ON]"));
    }
    e.toggle();
    e.click(&screen(), Hit::All);
    e.active = Some(0);
    e.press(key(Char('d')), &mut Fake::default(), &TempDir::new().0);
    e.key(key(Char('x')));
    terminal
        .draw(|f| view::draw(f, &e, &Fake::default().status(), 2.))
        .unwrap();
    let b = terminal.backend().buffer();
    let text: String = b.content().iter().map(|c| c.symbol()).collect();
    for label in [
        "[OFF]",
        "[x] Hepsini seç",
        "EFEKT · Kapalı",
        "#______",
        "TANIMLAR",
        "● Tanım 1",
        "+ Tanım ekle",
        "\"Tanım 1\" silinsin mi? Tekrar Del/d",
        "RRGGBB   Enter",
        "Enter onayla",
    ] {
        assert!(text.contains(label), "{label}");
    }
    assert_eq!(b[(l.message.x, l.message.y)].fg, Color::Yellow);
    assert_eq!(b[(l.all.x, l.all.y)].fg, Color::Rgb(255, 138, 30));
    assert_ne!(b[(0, l.message.y)].bg, b[(0, l.message.bottom())].bg);
    for r in l.effects {
        assert_eq!(b[(r.x + 1, r.y)].fg, Color::Rgb(111, 119, 133));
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
        let l = layout::areas(Rect::new(0, 0, width, height), 2.).unwrap();
        let w = l.wheel;
        assert_eq!(w.width, 2 * w.height);
        assert!((6..=14).contains(&w.height));
        assert_eq!(l.panel.intersection(w), w);
        assert_eq!(l.panel.intersection(l.value), l.value);
        assert!(w.y > l.effects[3].y + 1);
        assert_eq!(w.bottom(), l.value.y);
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
    let mut e = Editor::default();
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
    let mut e = Editor::load(&d.0);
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
        ..Editor::default()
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
        for (width, height) in [(100, 30), (140, 40)] {
            let screen = Rect::new(0, 0, width, height);
            let l = layout::areas(screen, aspect).unwrap();
            let w = l.wheel;
            assert!((6..=14).contains(&w.height));
            assert_eq!(screen.intersection(l.panel), l.panel);
            assert_eq!(l.panel.intersection(w), w);
            assert!(l.hex.width >= 7 && l.hex.x > w.right());
            assert!(l.value.y < l.slider.y - 1);
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let mut e = Editor::default();
            let status = Fake::default().status();
            terminal
                .draw(|f| view::draw(f, &e, &status, aspect))
                .unwrap();
            let buffer = terminal.backend().buffer();
            let mut bounds = None::<Rect>;
            for y in w.y..w.bottom() {
                for x in w.x..w.right() {
                    let cell = &buffer[(x, y)];
                    let panel = Color::Rgb(24, 27, 33);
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
                        let shown = if cell.symbol() == "○" {
                            bottom[i]
                        } else {
                            (top[i] + bottom[i]) / 2
                        };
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
                .draw(|f| view::draw(f, &e, &status, aspect))
                .unwrap();
            assert_eq!(terminal.backend().buffer()[center].symbol(), "○");
        }
    }
}

fn rendered(editor: &Editor) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal
        .draw(|frame| view::draw(frame, editor, &Fake::default().status(), 2.))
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
    let mut e = Editor::load(&d.0);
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
    let reopened = Editor::load(&d.0);
    assert_eq!(reopened.active, None);
    assert_eq!(reopened.keyboard, e.keyboard);
}

#[test]
fn preset_delete_reuse_save_and_rename() {
    let d = TempDir::new();
    let mut e = Editor::load(&d.0);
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
    let mut e = Editor::load(&d.0);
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
    let mut e = Editor::load(&d.0);
    let mut f = Fake::default();
    e.press(key(Char('2')), &mut f, &d.0);
    e.press(key(BackTab), &mut f, &d.0);
    e.press(key(Down), &mut f, &d.0);
    e.press(key(Down), &mut f, &d.0);
    assert_eq!(e.cursor, e.presets.0.len());
    e.press(key(Char('d')), &mut f, &d.0);
    assert_eq!(e.message, "\"Tanım 2\" silinsin mi? Tekrar Del/d");
    e.press(key(Char('3')), &mut f, &d.0);
    click(&mut e, &mut f, &d, screen().led_control);
    assert_eq!(e.cursor, LED_CONTROL);
    e.press(key(Delete), &mut f, &d.0);
    assert_eq!(e.message, "\"Tanım 3\" silinsin mi? Tekrar Del/d");
    assert_eq!(e.presets.0.len(), 3);
}

#[test]
fn footer_apply_uses_working_settings_with_sidebar_focused() {
    let d = TempDir::new();
    let mut e = Editor::load(&d.0);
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
    let e = Editor::load(&d.0);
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
        let mut e = Editor::load(&d.0);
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
    let mut e = Editor::load(&d.0);
    fs::rename(&path, d.0.join("original")).unwrap();
    click(&mut e, &mut Fake::default(), &d, screen().menu[3]);
    assert!(matches!(e.notice, Notice::Error));
    assert!(e.message.contains("yedeklenemedi"));
    assert!(!path.exists());
    assert!(!d.0.join("presets.bad").exists());
    assert_eq!(e.presets, Presets::default());
}

#[test]
fn adding_while_off_preserves_power_and_limit() {
    let d = TempDir::new();
    let mut e = Editor::load(&d.0);
    let mut f = Fake::default();
    assert!(matches!(e.notice, Notice::Warning));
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
    let mut e = Editor::load(&d.0);
    click(&mut e, &mut f, &d, screen().menu[3]);
    assert!(matches!(e.notice, Notice::Error));
    assert!(e.message.contains("yedeklenemedi"));
    assert!(d.0.join("presets").is_dir());
    assert_eq!(e.presets, Presets::default());
    assert_eq!(e.active, None);
    assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1);
    assert!(f.writes().is_empty());
}
