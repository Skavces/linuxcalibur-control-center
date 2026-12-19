mod hsv;
mod layout;
#[cfg(test)]
mod tests;
mod view;
use crate::model::{Effect, Level, Rgb};
use crossterm::event::{DisableMouseCapture, EnableMouseCapture, MouseButton, MouseEventKind};
use hsv::Hsv;
use layout::{Areas, Hit};

use crate::{
    acpi::Transport,
    model::Keyboard,
    state::{Saved, State},
    write_zones,
};
use crossterm::{
    cursor::Show,
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use std::{
    io, panic,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Edit,
    Apply,
    Reset,
    Quit,
}

#[derive(Default)]
enum Notice {
    #[default]
    Info,
    Error,
    Soon,
}

#[derive(Default)]
struct Editor {
    applied: Keyboard,
    previous: Option<(Effect, Level)>,
    zone: usize,
    all: bool,
    rgb_edit: bool,
    hsv: Hsv,
    drag: Option<(Keyboard, Hsv, Hit)>,
    deadline: Option<Instant>,
    synced: bool,
    exit_error: Option<String>,
    keyboard: Keyboard,
    focus: usize,
    channel: usize,
    hex: Option<String>,
    message: String,
    notice: Notice,
    message_until: Option<Instant>,
}

impl Editor {
    fn notify(&mut self, notice: Notice, message: impl Into<String>) {
        self.notice = notice;
        self.message = message.into();
        self.message_until = Some(Instant::now() + Duration::from_secs(4));
    }

    fn load(directory: &Path) -> Self {
        match State::keyboard(directory) {
            Ok(keyboard) => Self {
                hsv: Hsv::from_rgb(keyboard.colors[0], 0.),
                applied: keyboard,
                keyboard,
                ..Self::default()
            },
            Err(error) => {
                let mut editor = Self::default();
                editor.notify(
                    Notice::Error,
                    format!("Kayıtlı ayar okunamadı, varsayılanlarla açıldı: {error}"),
                );
                editor
            }
        }
    }

    fn key(&mut self, key: KeyEvent) -> Action {
        use KeyCode::*;
        if key.kind == KeyEventKind::Release {
            return Action::Edit;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, Char('c' | 'C')) {
            return Action::Quit;
        }
        if !(key.modifiers - KeyModifiers::SHIFT).is_empty() {
            return Action::Edit;
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if let Some(input) = &mut self.hex {
            match key.code {
                Esc => {
                    self.hex = None;
                }
                Enter => match input.parse() {
                    Ok(color) => {
                        self.color(color);
                        self.hex = None;
                    }
                    Err(_) => {
                        self.notify(Notice::Error, "Geçersiz renk · 6 hex hanesi girin (RRGGBB)");
                    }
                },
                Backspace => {
                    input.pop();
                }
                Char(c) => {
                    // Keep one invalid position so Enter cannot accept a truncated color.
                    if input.len() < 7 {
                        input.push(if c.is_ascii_hexdigit() {
                            c.to_ascii_uppercase()
                        } else {
                            '?'
                        });
                    }
                    if input.len() > 6 || input.contains('?') {
                        self.notify(Notice::Error, "Yalnızca 6 hex hanesi (0–9, A–F)");
                    }
                }
                _ => {}
            }
            return Action::Edit;
        }
        if shift && !matches!(key.code, Tab | BackTab | Left | Right | Char('R')) {
            return Action::Edit;
        }
        let delta = if matches!(key.code, Left | Up) { -1 } else { 1 };
        match key.code {
            Esc | Char('q') => return Action::Quit,
            Char('a') if !shift => return Action::Apply,
            Enter => return Action::Apply,
            BackTab | Tab => {
                self.focus = (self.focus + if shift || key.code == BackTab { 4 } else { 1 }) % 5;
                if self.focus < 3 {
                    self.zone = self.focus;
                    self.sync_hsv();
                }
                self.rgb_edit = false;
            }
            Up | Down if self.focus < 3 => {
                self.channel = (self.channel + if delta < 0 { 2 } else { 1 }) % 3;
                self.rgb_edit = true;
            }
            Left | Right if self.focus < 3 && (shift || self.rgb_edit) => {
                let mut color = self.keyboard.colors[self.zone];
                color.adjust(self.channel, delta * if shift { 1 } else { 8 });
                self.color(color);
            }
            Left | Right if self.focus < 3 => self.switch(delta),
            Up | Down | Left | Right if self.focus == 3 => {
                let effects = Effect::active();
                if let Some(index) = effects
                    .iter()
                    .position(|&(effect, _)| effect == self.keyboard.effect)
                {
                    let next = (index as i8 + delta).rem_euclid(effects.len() as i8) as usize;
                    self.keyboard.effect = effects[next].0;
                }
            }
            Up | Down | Left | Right if !self.keyboard.effect.is_off() => {
                self.keyboard.level.adjust(delta);
            }
            Char('x') => self.hex = Some(String::new()),
            Char('c') => self.keyboard.colors = [self.keyboard.colors[self.zone]; 3],
            Char(' ') => self.toggle(),
            Char('R' | 'r') => {
                return Action::Reset;
            }
            _ => return Action::Edit,
        }
        Action::Edit
    }

    fn pick(&mut self, hsv: Hsv) {
        self.hsv = hsv;
        self.focus = self.zone;
        self.rgb_edit = false;
        self.set_rgb(hsv.rgb());
    }

    fn sync_hsv(&mut self) {
        self.hsv = Hsv::from_rgb(self.keyboard.colors[self.zone], self.hsv.h);
    }

    fn color(&mut self, color: Rgb) {
        self.set_rgb(color);
        self.sync_hsv();
    }

    fn set_rgb(&mut self, color: Rgb) {
        if self.all {
            self.keyboard.colors = [color; 3];
        } else {
            self.keyboard.colors[self.zone] = color;
        }
    }

    fn switch(&mut self, delta: i8) {
        self.zone = (self.zone as i8 + delta).rem_euclid(3) as usize;
        self.focus = self.zone;
        self.sync_hsv();
        self.rgb_edit = false;
    }

    fn toggle(&mut self) {
        if self.keyboard.effect.is_off() {
            (self.keyboard.effect, self.keyboard.level) = self.previous.unwrap_or_else(|| {
                let defaults = Keyboard::default();
                (defaults.effect, defaults.level)
            });
        } else {
            self.previous = Some((self.keyboard.effect, self.keyboard.level));
            self.keyboard.effect = Effect::OFF;
            self.keyboard.level = Level::MIN;
        }
    }

    fn click(&mut self, areas: &Areas, hit: Hit) -> Action {
        match hit {
            Hit::Zone(i) => {
                self.zone = i;
                self.switch(0);
            }
            Hit::Power => self.toggle(),
            Hit::All => {
                self.all = !self.all;
                self.notify(
                    Notice::Info,
                    if self.all {
                        "Hepsini seç açık: renk üç bölgeye birden uygulanır"
                    } else {
                        "Hepsini seç kapalı"
                    },
                );
            }
            Hit::Effect(effect) => {
                self.focus = 3;
                if !self.keyboard.effect.is_off() {
                    self.keyboard.effect = effect;
                }
            }
            Hit::Wheel(x, y) => self.pick(areas.wheel_color(self.hsv, x, y)),
            Hit::Value(x) => self.pick(Hsv {
                v: areas.value_at(x),
                ..self.hsv
            }),
            Hit::Tab => return self.key(KeyEvent::from(KeyCode::Tab)),
            Hit::Level(n) => {
                self.focus = 4;
                if !self.keyboard.effect.is_off() {
                    self.keyboard.level = Level::MIN;
                    self.keyboard.level.adjust(n);
                }
            }
            Hit::Hex => self.hex = Some(String::new()),
            Hit::Disabled => {
                self.notify(Notice::Soon, "Yakında");
            }
            Hit::Apply => return Action::Apply,
            Hit::Navigate(d) => {
                return self.key(KeyEvent::from(if d < 0 {
                    KeyCode::Up
                } else {
                    KeyCode::Down
                }));
            }
            Hit::Horizontal(d) => {
                return self.key(KeyEvent::from(if d < 0 {
                    KeyCode::Left
                } else {
                    KeyCode::Right
                }));
            }
            Hit::Reset => {
                return Action::Reset;
            }
            Hit::Quit => return Action::Quit,
        }
        Action::Edit
    }

    fn apply(&mut self, force: bool, transport: &mut dyn Transport, directory: &Path) -> bool {
        self.deadline = None;
        if !force && self.keyboard == self.applied {
            return true;
        }
        let full = force
            || !self.synced
            || (self.all && self.keyboard.colors != self.applied.colors)
            || self.keyboard.effect != self.applied.effect
            || self.keyboard.level != self.applied.level;
        let zones = self
            .keyboard
            .settings()
            .zip(self.applied.colors)
            .filter(|((_, led), old)| full || led.color != *old)
            .map(|(setting, _)| setting);
        let result = write_zones(transport, zones);
        if let Err(error) = result {
            self.keyboard = self.applied;
            self.sync_hsv();
            self.synced = false;
            self.notify(Notice::Error, format!("Yazma hatası · {error}"));
            return false;
        }
        self.synced = true;
        self.applied = self.keyboard;
        let message = match State::open(directory, true)
            .and_then(|state| state.save(Saved::Keyboard(self.keyboard)))
        {
            Ok(()) => format!(
                "{}uygulandı ve kaydedildi{}.",
                if full { "Üç bölge " } else { "Renk " },
                if self.keyboard.effect.is_off() {
                    " (ışık kapalı)"
                } else {
                    ""
                }
            ),
            Err(error) => {
                self.notify(Notice::Error, format!("Uygulandı, kaydedilemedi · {error}"));
                return false;
            }
        };
        self.notify(Notice::Info, message);
        true
    }

    fn handle(
        &mut self,
        event: Event,
        areas: Option<&Areas>,
        transport: &mut dyn Transport,
        directory: &Path,
    ) -> bool {
        use MouseButton::Left;
        use MouseEventKind::{Down, Drag, Up};
        // A new press can be the first event after a lost mouse-up.
        let interrupted = matches!(
            event,
            Event::Key(_) | Event::Mouse(event::MouseEvent { kind: Down(_), .. })
        ) && self.drag.take().is_some();
        let committed_drag = interrupted && self.keyboard != self.applied;
        if committed_drag && !self.apply(false, transport, directory) {
            let quit = match event {
                Event::Key(k) => {
                    k.kind != KeyEventKind::Release
                        && (matches!(k.code, KeyCode::Esc | KeyCode::Char('q'))
                            && k.modifiers.is_empty()
                            || k.modifiers.contains(KeyModifiers::CONTROL)
                                && matches!(k.code, KeyCode::Char('c' | 'C')))
                }
                Event::Mouse(m) => {
                    m.kind == Down(Left)
                        && m.modifiers.is_empty()
                        && areas.and_then(|a| a.hit(m.column, m.row)) == Some(Hit::Quit)
                }
                _ => false,
            };
            if quit {
                self.exit_error = Some(self.message.clone());
                return true;
            }
            return false;
        }
        let before = self.keyboard;
        let action = match event {
            Event::Key(k) => {
                if areas.is_none()
                    && !matches!(k.code, KeyCode::Esc | KeyCode::Char('q'))
                    && !(k.modifiers.contains(KeyModifiers::CONTROL)
                        && matches!(k.code, KeyCode::Char('c' | 'C')))
                {
                    return false;
                }
                self.key(k)
            }
            Event::Resize(..) => {
                if let Some((start, hsv, _)) = self.drag.take() {
                    self.keyboard = start;
                    self.hsv = hsv;
                }
                return false;
            }
            Event::Mouse(m) => {
                let Some(areas) = areas else { return false };
                let hit = areas.hit(m.column, m.row);
                match m.kind {
                    Down(Left) if m.modifiers.is_empty() => {
                        let Some(hit) = hit else { return false };
                        if self.hex.is_some() {
                            if m.row == areas.hints[0].y {
                                return false;
                            }
                            match hit {
                                Hit::Apply => self.key(KeyEvent::from(KeyCode::Enter)),
                                Hit::Quit => Action::Quit,
                                _ => return false,
                            }
                        } else {
                            if matches!(hit, Hit::Wheel(..) | Hit::Value(_) | Hit::Level(_)) {
                                self.drag = Some((before, self.hsv, hit));
                            }
                            self.click(areas, hit)
                        }
                    }
                    Drag(Left) | Up(Left) if self.drag.is_some() => {
                        let target = match self.drag.unwrap().2 {
                            Hit::Wheel(..) => Some(Hit::Wheel(m.column, m.row)),
                            Hit::Value(_) => Some(Hit::Value(m.column)),
                            _ => hit.filter(|h| matches!(h, Hit::Level(_))),
                        };
                        if let Some(h) = target {
                            self.click(areas, h);
                        }
                        if m.kind == Up(Left) {
                            self.drag = None;
                            self.apply(false, transport, directory);
                        }
                        return false;
                    }
                    _ => return false,
                }
            }
            _ => return false,
        };
        match action {
            Action::Quit => {
                if !self.apply(false, transport, directory) {
                    self.exit_error = Some(self.message.clone());
                }
                return true;
            }
            Action::Reset => {
                self.all = false;
                self.keyboard = Keyboard::default();
                self.sync_hsv();
                self.apply(true, transport, directory);
            }
            Action::Apply if !committed_drag => {
                self.apply(self.keyboard == self.applied, transport, directory);
            }
            Action::Edit if before != self.keyboard && self.drag.is_none() => {
                if matches!(event, Event::Mouse(_))
                    || before.effect.is_off() != self.keyboard.effect.is_off()
                {
                    self.apply(false, transport, directory);
                } else {
                    self.deadline
                        .get_or_insert_with(|| Instant::now() + Duration::from_millis(120));
                }
            }
            _ => {}
        }
        false
    }

    fn flush_due(&mut self, now: Instant, transport: &mut dyn Transport, directory: &Path) {
        if self.message_until.is_some_and(|t| now >= t) {
            self.message.clear();
            self.message_until = None;
        }
        if self.drag.is_none() && self.deadline.is_some_and(|t| now >= t) {
            self.apply(false, transport, directory);
        }
    }

    fn wake(&self, next: Instant) -> Instant {
        let next = self.message_until.unwrap_or(next).min(next);
        if self.drag.is_some() {
            next
        } else {
            self.deadline.unwrap_or(next).min(next)
        }
    }
}

fn cell_aspect(
    size: Option<&crossterm::terminal::WindowSize>,
    override_value: Option<&str>,
) -> f32 {
    let valid = |n: &f32| (1.2..=3.5).contains(n);
    override_value
        .and_then(|s| s.trim().parse().ok())
        .filter(valid)
        .or_else(|| {
            let s = size?;
            let height = f32::from(s.height) / f32::from(s.rows);
            let width = f32::from(s.width) / f32::from(s.columns);
            Some(height / width).filter(valid)
        })
        .unwrap_or(2.)
}

fn terminal_aspect() -> f32 {
    cell_aspect(
        crossterm::terminal::window_size().ok().as_ref(),
        std::env::var("EXCALIBUR_CELL_ASPECT").ok().as_deref(),
    )
}

fn restore() -> io::Result<()> {
    let raw = disable_raw_mode();
    let screen = execute!(
        io::stdout(),
        DisableMouseCapture,
        LeaveAlternateScreen,
        Show
    );
    raw.and(screen)
}

pub fn run(transport: &mut dyn Transport, directory: &Path) -> Result<(), String> {
    let mut editor = Editor::load(directory);
    let previous = std::sync::Arc::new(panic::take_hook());
    let on_panic = std::sync::Arc::clone(&previous);
    panic::set_hook(Box::new(move |info| {
        let _ = restore();
        on_panic(info);
    }));
    let result = (|| -> io::Result<()> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
        let mut measured_area = None;
        let mut aspect = 2.;
        let interval = Duration::from_secs(2);
        let mut status = transport.status();
        let mut next = Instant::now() + interval;
        loop {
            if Instant::now() >= next {
                status = transport.status();
                next = Instant::now() + interval;
            }
            editor.flush_due(Instant::now(), transport, directory);
            let area = terminal
                .draw(|frame| {
                    // A backend can notice a changed size before a Resize event arrives.
                    if measured_area != Some(frame.area()) {
                        aspect = terminal_aspect();
                        measured_area = Some(frame.area());
                    }
                    view::draw(frame, &editor, &status, aspect)
                })?
                .area;
            let wake = editor.wake(next);
            while Instant::now() < wake
                && event::poll(wake.saturating_duration_since(Instant::now()))?
            {
                let input = event::read()?;
                if matches!(input,Event::Mouse(m) if m.kind==MouseEventKind::Moved) {
                    continue;
                }
                if matches!(input, Event::Resize(..)) {
                    measured_area = None;
                }
                if editor.handle(
                    input,
                    layout::areas(area, aspect).as_ref(),
                    transport,
                    directory,
                ) {
                    return Ok(());
                }
                break;
            }
        }
    })();
    let restored = restore();
    panic::set_hook(Box::new(move |info| previous(info)));
    result
        .and(restored)
        .map_err(|error| format!("Terminal hatası: {error}"))?;
    editor.exit_error.map_or(Ok(()), Err)
}
