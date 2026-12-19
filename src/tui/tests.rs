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
    layout::areas(Rect::new(0, 0, 100, 30)).unwrap()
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
    for focus in [1, 2, 3, 4, 0] {
        e.key(key(Tab));
        assert_eq!(e.focus, focus);
    }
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

        terminal.draw(|f| view::draw(f, &editor, &status)).unwrap();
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
            terminal.draw(|f| view::draw(f, &editor, &status)).unwrap();
            let text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            let areas = layout::areas(Rect::new(0, 0, width, height)).unwrap();
            let buffer = terminal.backend().buffer();
            let p = areas.wheel;
            let center = (p.x + p.width / 2, p.y + p.height / 2);
            assert_eq!(buffer[center].symbol(), "▀");
            assert_eq!(buffer[center].fg, ratatui::style::Color::Rgb(255, 255, 255));
            for x in p.x..p.right() {
                for y in p.y..p.bottom() {
                    let py = 2 * (y - p.y);
                    let cell = &buffer[(x, y)];
                    if (x, y) == areas.marker(editor.hsv) {
                        assert_eq!(cell.symbol(), "○");
                        continue;
                    }
                    assert_eq!(cell.symbol(), "▀");
                    for (dy, ink) in [(0, cell.fg), (1, cell.bg)] {
                        let [r, g, b] = areas
                            .pixel(x, py + dy)
                            .map_or([24, 27, 33], |h| h.rgb().channels());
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
        .draw(|f| view::draw(f, &Editor::default(), &Fake::default().status()))
        .unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("100 × 30"));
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
    for i in [0, 2, 3, 4, 5] {
        click(&mut e, &mut f, &d, l.menu[i]);
        assert_eq!(e.message, "Yakında");
    }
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
        let l = layout::areas(Rect::new(0, 0, w, 30)).unwrap();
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
            .draw(|f| view::draw(f, &e, &Fake::default().status()))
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
    e.click(&screen(), Hit::Disabled);
    e.key(key(Char('x')));
    terminal
        .draw(|f| view::draw(f, &e, &Fake::default().status()))
        .unwrap();
    let b = terminal.backend().buffer();
    let text: String = b.content().iter().map(|c| c.symbol()).collect();
    for label in [
        "[OFF]",
        "[x] Hepsini seç",
        "EFEKT · Kapalı",
        "#______",
        "Yakında",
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
        let l = layout::areas(Rect::new(0, 0, width, height)).unwrap();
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
