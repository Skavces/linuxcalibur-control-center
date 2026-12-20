mod hsv;
mod icons;
mod layout;
#[cfg(test)]
mod tests;
mod view;
use crate::model::{Effect, Level, PowerMode, Rgb};
use crossterm::event::{DisableMouseCapture, EnableMouseCapture, MouseButton, MouseEventKind};
use hsv::Hsv;
use layout::{Areas, Hit};

use crate::{
    acpi::Transport,
    model::Keyboard,
    presets::{Preset, Presets},
    state::{Saved, State},
    write_zones,
};
use crossterm::{
    cursor::Show,
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use signal_hook::consts::SIGTERM;
use std::{
    io, panic,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Edit,
    Apply,
    Reset,
    Select(usize),
    Power(PowerMode),
    Change(Change),
    Quit,
}

#[derive(Debug, PartialEq, Eq)]
enum Change {
    Add,
    Save,
    Rename,
    Delete,
}

const SIDEBAR: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    System,
    Led,
}

#[derive(Default)]
enum Notice {
    #[default]
    Info,
    Error,
    Warning,
}

#[derive(Default)]
struct Editor {
    presets: Presets,
    damaged_presets: bool,
    power: Option<PowerMode>,
    page: Page,
    mode_tab: usize,
    sysinfo: crate::sysinfo::SysInfo,
    active: Option<usize>,
    cursor: usize,
    rename: Option<String>,
    pending_delete: Option<(usize, Instant)>,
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
        let mut editor = match State::keyboard(directory) {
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
        };
        match Presets::read(directory) {
            Ok(Some(presets)) => editor.presets = presets,
            Ok(None) => {}
            Err(error) => {
                editor.damaged_presets = true;
                editor.notify(
                    Notice::Warning,
                    format!("Tanımlar okunamadı, örnekler yüklendi · {error}"),
                );
            }
        }
        match State::power(directory) {
            Ok(mode) => {
                editor.power = mode;
                editor.mode_tab = PowerMode::ALL
                    .iter()
                    .position(|&m| Some(m) == mode)
                    .unwrap_or(0);
            }
            Err(error) => {
                editor.notify(Notice::Warning, format!("Sistem modu okunamadı · {error}"))
            }
        }
        editor
    }

    fn sidebar_action(&self, i: usize) -> Action {
        if i == self.presets.0.len() {
            Action::Change(Change::Add)
        } else {
            Action::Select(i)
        }
    }

    fn edit_target(&self) -> Option<usize> {
        if self.focus == SIDEBAR && self.cursor < self.presets.0.len() {
            Some(self.cursor)
        } else {
            self.active
        }
    }

    fn preset_keyboard(&self) -> Keyboard {
        let mut keyboard = self.keyboard;
        // Power is transient. A preset stores the settings restored on power-up.
        if keyboard.effect.is_off() {
            let default = Keyboard::default();
            (keyboard.effect, keyboard.level) =
                self.previous.unwrap_or((default.effect, default.level));
        }
        keyboard
    }

    fn change(&mut self, change: Change, directory: &Path) -> Result<(), String> {
        let mut presets = self.presets.clone();
        let mut active = self.active;
        let mut cursor = self.cursor;
        let selected = || self.edit_target().ok_or("Önce bir tanım seçin");
        let message = match change {
            Change::Add => {
                let name = presets.next_name();
                active = Some(presets.0.len());
                cursor = presets.0.len();
                presets.0.push(Preset {
                    name: name.clone(),
                    keyboard: self.preset_keyboard(),
                });
                format!("{name} eklendi")
            }
            Change::Save => {
                let preset = &mut presets.0[selected()?];
                preset.keyboard = self.preset_keyboard();
                format!("{} kaydedildi", preset.name)
            }
            Change::Rename => {
                presets.0[selected()?].name = self.rename.clone().ok_or("Ad girin")?;
                "Tanım yeniden adlandırıldı".into()
            }
            Change::Delete => {
                let i = selected()?;
                let now = Instant::now();
                if !self
                    .pending_delete
                    .take()
                    .is_some_and(|(target, end)| target == i && now <= end)
                {
                    let end = now + Duration::from_secs(3);
                    self.notify(
                        Notice::Warning,
                        format!("\"{}\" silinsin mi? Tekrar Del/d", presets.0[i].name),
                    );
                    self.pending_delete = Some((i, end));
                    self.message_until = Some(end);
                    return Ok(());
                }
                active = active
                    .filter(|&active| active != i)
                    .map(|active| if active > i { active - 1 } else { active });
                if cursor > i {
                    cursor -= 1;
                }
                format!("{} silindi", presets.0.remove(i).name)
            }
        };
        let backup = presets.save(directory, self.damaged_presets)?;
        self.presets = presets;
        self.damaged_presets = false;
        self.active = active;
        self.cursor = cursor;
        self.rename = None;
        match backup {
            Some(backup) => self.notify(Notice::Warning, format!("{backup} · {message}")),
            None => self.notify(Notice::Info, message),
        }
        Ok(())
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
        if let Some(input) = &mut self.rename {
            match key.code {
                Esc => self.rename = None,
                Enter => return Action::Change(Change::Rename),
                Backspace => {
                    input.pop();
                }
                Char(c) if input.chars().count() < 21 => input.push(c),
                _ => {}
            }
            return Action::Edit;
        }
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
        match key.code {
            Esc | Char('q') => return Action::Quit,
            F(n @ 1..=2) => {
                self.page = if n == 1 { Page::System } else { Page::Led };
                return Action::Edit;
            }
            _ if self.page == Page::System => {
                match key.code {
                    Enter => return Action::Power(PowerMode::ALL[self.mode_tab]),
                    Left | BackTab => self.mode_tab = (self.mode_tab + 2) % 3,
                    Tab if shift => self.mode_tab = (self.mode_tab + 2) % 3,
                    Right | Tab => self.mode_tab = (self.mode_tab + 1) % 3,
                    _ => {}
                }
                return Action::Edit;
            }
            _ => {}
        }
        let delta = if matches!(key.code, Left | Up) { -1 } else { 1 };
        match key.code {
            Char('a') if !shift => return Action::Apply,
            Char(c @ '1'..='9') => return Action::Select(c as usize - '1' as usize),
            Char('s') => return Action::Change(Change::Save),
            Char('n') => {
                if let Some(i) = self.edit_target() {
                    self.cursor = i;
                    self.focus = SIDEBAR;
                    self.rename = Some(String::new());
                } else {
                    self.notify(Notice::Error, "Önce bir tanım seçin");
                }
            }
            Delete | Char('d') if key.kind == KeyEventKind::Press => {
                return Action::Change(Change::Delete);
            }
            Enter if self.focus == SIDEBAR => return self.sidebar_action(self.cursor),
            Enter => return Action::Apply,
            Up | Down if self.focus == SIDEBAR => {
                self.cursor =
                    (self.cursor as i8 + delta).rem_euclid(self.presets.0.len() as i8 + 1) as usize;
            }
            BackTab | Tab => {
                self.focus = (self.focus
                    + if shift || key.code == BackTab {
                        SIDEBAR
                    } else {
                        1
                    })
                    % (SIDEBAR + 1);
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
            Up | Down | Left | Right if self.focus == 4 && !self.keyboard.effect.is_off() => {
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
            Hit::Page(page) => self.page = page,
            Hit::Sidebar(i) if i <= self.presets.0.len() => {
                self.focus = SIDEBAR;
                self.cursor = i;
                return self.sidebar_action(i);
            }
            Hit::Sidebar(_) => {}
            Hit::ModeTab(i) => {
                self.mode_tab = i;
                return Action::Power(PowerMode::ALL[i]);
            }
            Hit::SelectMode => return Action::Power(PowerMode::ALL[self.mode_tab]),
            Hit::Apply => return Action::Apply,
            Hit::Navigate(d) => {
                return self.key(KeyEvent::from(if d < 0 {
                    KeyCode::Up
                } else {
                    KeyCode::Down
                }));
            }
            Hit::Horizontal(_) if self.page == Page::Led && self.focus == SIDEBAR => {
                return self.sidebar_action(self.cursor);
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
            .filter(|((_, led), old)| led.color != *old)
            .map(|(setting, _)| setting);
        let result = if full {
            crate::write_keyboard(transport, self.keyboard)
        } else {
            write_zones(transport, zones)
        };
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
        if matches!(
            event,
            Event::Key(KeyEvent {
                kind: KeyEventKind::Release,
                ..
            })
        ) {
            return false;
        }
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
                let hit = areas
                    .hit(m.column, m.row)
                    .filter(|hit| *hit != Hit::Tab || self.message.is_empty());
                match m.kind {
                    Down(Left) if m.modifiers.is_empty() => {
                        let Some(hit) = hit else { return false };
                        if self.rename.is_some() {
                            return false;
                        } else if self.hex.is_some() {
                            match hit {
                                Hit::Quit if m.row != areas.hints[0].y => Action::Quit,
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
        if !matches!(action, Action::Change(Change::Delete))
            && let Some((_, end)) = self.pending_delete.take()
            && self.message_until == Some(end)
        {
            self.message.clear();
            self.message_until = None;
        }
        match action {
            Action::Power(mode) => match transport.set_power(mode) {
                Err(error) => {
                    self.notify(Notice::Error, format!("Sistem modu yazılamadı · {error}"))
                }
                Ok(()) => {
                    self.power = Some(mode);
                    match State::open(directory, true).and_then(|state| state.save_power(mode)) {
                        Ok(()) => self.notify(Notice::Info, format!("Sistem modu · {mode}")),
                        Err(error) => self.notify(
                            Notice::Error,
                            format!("{mode} uygulandı, kaydedilemedi · {error}"),
                        ),
                    }
                }
            },
            Action::Select(i) => {
                if let Some(p) = self.presets.0.get(i) {
                    self.keyboard = p.keyboard;
                    self.sync_hsv();
                    self.cursor = i;
                    self.apply(true, transport, directory);
                    // A state-file error does not undo a successful hardware write.
                    if self.synced {
                        self.active = Some(i);
                        self.previous = None;
                    }
                } else {
                    self.notify(Notice::Error, "Tanım bulunamadı");
                }
            }
            Action::Change(change) => {
                if let Err(error) = self.change(change, directory) {
                    self.notify(Notice::Error, error);
                }
            }
            Action::Quit => {
                self.flush_on_exit(transport, directory);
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

    fn flush_on_exit(&mut self, transport: &mut dyn Transport, directory: &Path) {
        self.drag = None;
        if !self.apply(false, transport, directory) {
            self.exit_error = Some(self.message.clone());
        }
    }

    fn quit_if_signaled(
        &mut self,
        shutdown: &AtomicBool,
        transport: &mut dyn Transport,
        directory: &Path,
    ) -> bool {
        if !shutdown.load(Ordering::Relaxed) {
            return false;
        }
        self.flush_on_exit(transport, directory);
        true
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
    let shutdown = Arc::new(AtomicBool::new(false));
    // SIGHUP is left at its default: on a hung-up tty crossterm's poll never returns,
    // so a flag handler would orphan the process instead of letting it die.
    let term = signal_hook::flag::register(SIGTERM, Arc::clone(&shutdown))
        .map_err(|error| format!("SIGTERM işleyicisi kaydedilemedi: {error}"))?;
    let mut editor = Editor::load(directory);
    let icons = icons::Icons::select(std::env::var("EXCALIBUR_ICONS").ok().as_deref());
    let previous = Arc::new(panic::take_hook());
    let on_panic = Arc::clone(&previous);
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
        let mut sampler = crate::sysinfo::Sampler::default();
        let mut status = transport.status();
        editor.sysinfo = sampler.sample();
        let mut next = Instant::now() + interval;
        loop {
            if editor.quit_if_signaled(&shutdown, transport, directory) {
                return Ok(());
            }
            if Instant::now() >= next {
                status = transport.status();
                editor.sysinfo = sampler.sample();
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
                    view::draw(frame, &editor, &status, aspect, icons)
                })?
                .area;
            let wake = editor.wake(next);
            while Instant::now() < wake {
                // Recheck signals without advancing the next redraw or status read.
                let timeout = wake
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(200));
                let ready = event::poll(timeout);
                if editor.quit_if_signaled(&shutdown, transport, directory) {
                    return Ok(());
                }
                if !ready? {
                    continue;
                }
                let input = event::read()?;
                if matches!(input,Event::Mouse(m) if m.kind==MouseEventKind::Moved) {
                    continue;
                }
                if matches!(input, Event::Resize(..)) {
                    measured_area = None;
                }
                if editor.handle(
                    input,
                    layout::areas(area, aspect, editor.page).as_ref(),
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
    signal_hook::low_level::unregister(term);
    result
        .and(restored)
        .map_err(|error| format!("Terminal hatası: {error}"))?;
    editor.exit_error.map_or(Ok(()), Err)
}
