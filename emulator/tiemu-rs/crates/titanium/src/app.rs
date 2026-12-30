//! The window: skin, screen, keyboard, and tools.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Vec2};
use serde::{Deserialize, Serialize};
use ti68k::Key;

use crate::emu::{Emu, LinkEvent, LCD_H, LCD_W};
use crate::keys::{pc_name, KeyMap};
use crate::platform::{self, Done, Mailbox};
use crate::{pack, remote};
use crate::shot::{self, Look, Palette, Picture, Recorder, GLASS, PANE};
use crate::skin::{shade, Skin};

const SLOTS: usize = 4;
const TURBO: f64 = 8.0;
/// Real milliseconds one frame may spend emulating, so a slow device drops speed and not input.
const FRAME_BUDGET_MS: f64 = 24.0;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum ShotOf {
    Screen,
    Calculator,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Keyboard {
    /// Type characters; the emulator finds the key chords.
    Typing,
    /// TiEmu's fixed layout, where PC keys are held like calculator keys.
    TiEmu,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    speed: f64,
    palette: Palette,
    look: Look,
    big_screen: bool,
    /// None follows the display.
    shot_look: Option<Look>,
    screen_only: bool,
    highlight: bool,
    keyboard: Keyboard,
    shot_of: ShotOf,
    shot_scale: usize,
    body_scale: usize,
    shot_palette: Palette,
    shot_clear: bool,
    slots: [Option<String>; SLOTS],
    hint_seen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            speed: 1.0,
            palette: Palette::Lcd,
            look: Look::Smooth,
            big_screen: false,
            shot_look: None,
            screen_only: false,
            highlight: true,
            keyboard: Keyboard::Typing,
            shot_of: ShotOf::Screen,
            shot_scale: 8,
            body_scale: 2,
            shot_palette: Palette::Paper,
            shot_clear: false,
            slots: Default::default(),
            hint_seen: false,
        }
    }
}

/// The calculator and what is known to be stored, shared with the page-close handler.
struct Session {
    emu: Emu,
    /// Saving waits until the previous memory has been read, or it would be overwritten.
    ready: bool,
    owner: bool,
    /// Flash write count already in storage.
    stored_flash: Option<u64>,
}

impl Session {
    fn save(&mut self, mail: &Mailbox) {
        if !self.ready || !self.owner {
            return;
        }
        let writes = self.emu.machine.flash_writes();
        let flash = (self.stored_flash != Some(writes)).then(|| self.emu.machine.rom());
        platform::save_auto(mail, &self.emu.save_ram(), flash);
        self.stored_flash = Some(writes);
        self.emu.dirty = false;
    }
}

struct Toast {
    text: String,
    bad: bool,
    until: f64,
}

type LcdKey = (Vec<u8>, [usize; 2], [u8; 3], [u8; 3], Look);

/// One picture of the LCD, redrawn only when it would change.
struct LcdView {
    texture: egui::TextureHandle,
    drawn: Option<LcdKey>,
}

impl LcdView {
    fn new(ctx: &egui::Context, name: &str) -> Self {
        let blank = egui::ColorImage::filled([1, 1], Color32::BLACK);
        Self { texture: ctx.load_texture(name, blank, egui::TextureOptions::NEAREST), drawn: None }
    }
}

const BUILT_IN: usize = 0;
const DETACHED: usize = 1;

pub struct App {
    session: Rc<RefCell<Session>>,
    mail: Mailbox,
    settings: Settings,
    skin: Skin,
    skin_texture: egui::TextureHandle,
    lcds: [LcdView; 2],
    keymap: KeyMap,
    typed: Vec<egui::Event>,
    /// Calculator keys each PC key is holding down.
    pc_held: HashMap<egui::Key, Vec<Key>>,
    /// A modifier pressed alone so far; it counts as a tap if nothing else happens.
    lone_modifier: Option<egui::Key>,
    repeating: bool,
    pointer_key: Option<Key>,
    latched: Vec<Key>,
    pasting: bool,
    /// A calculator waiting for the user to agree to replace the current one.
    replacement: Option<(Emu, String)>,
    /// Programs from the web page that wait for TI's OS.
    programs: Vec<remote::File>,
    /// The HOME key was pressed for the waiting programs.
    homed: bool,
    batch: remote::Status,
    /// Programs from a link to another site, until the user agrees to take them.
    offered: Option<(Vec<remote::File>, String)>,
    /// Nothing was stored, so there is no memory that a linked file could replace.
    fresh: bool,
    confirm_reset: bool,
    recorder: Option<Recorder>,
    toasts: Vec<Toast>,
    last_ms: f64,
    last_input_ms: f64,
    last_save_ms: f64,
    show_shot: bool,
    show_view: bool,
    show_debug: bool,
    show_help: bool,
    memory_at: String,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings: Settings = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        let skin = Skin::parse(crate::SKIN).expect("bundled skin");
        let body = egui::ColorImage::from_rgba_unmultiplied(
            [skin.width as usize, skin.height as usize],
            &skin.rgba,
        );
        let session = Rc::new(RefCell::new(Session {
            emu: Emu::pedrom(),
            ready: false,
            owner: true,
            stored_flash: None,
        }));
        let mail = Mailbox::default();
        platform::load_auto(&mail);
        platform::keep_storage();
        let (hidden, hidden_mail) = (session.clone(), mail.clone());
        platform::on_hide(move || {
            if let Ok(mut session) = hidden.try_borrow_mut() {
                session.save(&hidden_mail);
            }
        });
        Self {
            session,
            mail,
            settings,
            skin,
            skin_texture: cc.egui_ctx.load_texture("skin", body, egui::TextureOptions::LINEAR),
            lcds: [LcdView::new(&cc.egui_ctx, "lcd"), LcdView::new(&cc.egui_ctx, "big lcd")],
            keymap: KeyMap::parse(crate::KEYMAP),
            typed: Vec::new(),
            pc_held: HashMap::new(),
            lone_modifier: None,
            repeating: false,
            pointer_key: None,
            latched: Vec::new(),
            pasting: false,
            replacement: None,
            programs: Vec::new(),
            homed: false,
            batch: remote::Status::default(),
            offered: None,
            fresh: false,
            confirm_reset: false,
            recorder: None,
            toasts: Vec::new(),
            last_ms: platform::monotonic_ms(),
            last_input_ms: 0.0,
            last_save_ms: 0.0,
            show_shot: false,
            show_view: false,
            show_debug: false,
            show_help: false,
            memory_at: "004c00".into(),
        }
    }

    fn say(&mut self, text: impl Into<String>) {
        self.toast(text.into(), false);
    }

    fn complain(&mut self, text: impl Into<String>) {
        self.toast(text.into(), true);
    }

    fn toast(&mut self, text: String, bad: bool) {
        let until = platform::monotonic_ms() + if bad { 9000.0 } else { 3500.0 };
        self.toasts.retain(|t| t.text != text);
        self.toasts.push(Toast { text, bad, until });
    }

    /// Put another calculator in place of the current one.
    fn replace(&mut self, emu: Emu, stored_flash: Option<u64>) {
        self.forget_keys();
        self.pasting = false;
        let mut session = self.session.borrow_mut();
        let paused = session.emu.paused;
        session.emu = emu;
        session.emu.paused = paused;
        session.stored_flash = stored_flash;
        drop(session);
        self.last_input_ms = platform::monotonic_ms();
    }

    fn forget_keys(&mut self) {
        self.pc_held.clear();
        self.latched.clear();
        self.pointer_key = None;
        self.lone_modifier = None;
        self.session.borrow_mut().emu.release_all();
    }

    // ---- Background results ----

    fn read_mail(&mut self) {
        for done in self.mail.take() {
            match done {
                Done::Autosave(found) => {
                    self.fresh = found.is_none();
                    if let Some((ram, flash)) = found {
                        match Emu::restore(&ram, flash) {
                            Ok(emu) => {
                                let writes = emu.machine.flash_writes();
                                self.replace(emu, Some(writes));
                            }
                            Err(e) => {
                                // Keep what is stored: a newer build may be able to read it.
                                self.session.borrow_mut().owner = false;
                                self.complain(format!("{e} Nothing will be saved in this session."));
                            }
                        }
                    }
                    self.session.borrow_mut().ready = true;
                    platform::load_linked(&self.mail);
                }
                Done::NotOwner => {
                    self.session.borrow_mut().owner = false;
                    self.complain("The calculator is open in another window. Changes here are not kept.");
                }
                Done::Saved => {}
                Done::SaveFailed(e) => {
                    self.session.borrow_mut().stored_flash = None;
                    self.complain(format!("Memory could not be saved: {e}"));
                }
                Done::Slot(n, None) => self.say(format!("Slot {} is empty", n + 1)),
                Done::Slot(n, Some(bytes)) => match Emu::import(&bytes) {
                    Ok(emu) => {
                        self.replace(emu, None);
                        self.say(format!("Loaded slot {}", n + 1));
                    }
                    Err(e) => self.complain(e),
                },
                Done::Files(files) => {
                    for (name, bytes) in files {
                        self.open(&name, &bytes);
                    }
                }
                Done::Linked(name, bytes, own_site) => {
                    if pack::is_pack(&bytes) && !own_site {
                        match pack::read(&bytes) {
                            Ok(files) => {
                                let text = format!("Load {} programs from {name}?", files.len());
                                self.offered = Some((files, text));
                            }
                            Err(e) => self.complain(e),
                        }
                        continue;
                    }
                    self.open(&name, &bytes);
                    // On a first visit there is nothing to lose by going straight ahead.
                    if self.fresh && own_site {
                        self.accept_replacement();
                    }
                }
                Done::Notice(text) => self.say(text),
                Done::Problem(text) => self.complain(text),
            }
        }
    }

    /// Any file the user picked or dropped: a state, an OS, or something to send over the link.
    fn open(&mut self, name: &str, bytes: &[u8]) {
        if Emu::is_export(bytes) {
            match Emu::import(bytes) {
                Ok(emu) => self.replacement = Some((emu, format!("Load the state in {name}?"))),
                Err(e) => self.complain(e),
            }
            return;
        }
        if pack::is_pack(bytes) {
            match pack::read(bytes) {
                Ok(files) => self.take_programs(files),
                Err(e) => self.complain(e),
            }
            return;
        }
        let parsed = tifiles::parse(bytes);
        let sendable = parsed.as_ref().is_ok_and(|doc| tifiles::os_image(doc).is_none());
        if sendable {
            let result = self.session.borrow_mut().emu.send_file(bytes, name);
            if let Err(e) = result {
                self.complain(e);
            }
            self.last_input_ms = platform::monotonic_ms();
            return;
        }
        match Emu::from_file(bytes) {
            Ok(emu) => {
                let text = format!("Install {} from {name}?", emu.os_version);
                self.replacement = Some((emu, text));
            }
            Err(e) => self.complain(format!("{name}: {e}")),
        }
    }

    /// Do what the web page asked for since the last frame, and tell it how things stand.
    fn read_remote(&mut self) {
        let (open, send) = remote::take();
        for (name, bytes) in open {
            self.open(&name, &bytes);
        }
        if !send.is_empty() {
            if self.batch.left() == 0 {
                self.batch = remote::Status::default();
            }
            self.batch.total += send.len();
            self.programs.extend(send);
        }
        let mut session = self.session.borrow_mut();
        let emu = &mut session.emu;
        self.batch.ams = !emu.is_pedrom;
        let waiting = self.batch.ams && self.replacement.is_none() && !self.programs.is_empty();
        if waiting && !emu.idle() {
            emu.interrupt_if_stuck();
        } else if waiting {
            // A new OS starts on its APPS desktop. Programs arrive, and run, on the home screen.
            if !std::mem::replace(&mut self.homed, true) {
                emu.tap(&[Key::Home]);
            } else {
                self.homed = false;
                for (name, bytes) in self.programs.drain(..) {
                    if let Err(e) = emu.send_file(&bytes, &name) {
                        self.batch.failed.push(e);
                    }
                }
            }
        }
        self.batch.os = if session.ready { session.emu.os_version.clone() } else { String::new() };
        drop(session);
        remote::publish(&self.batch);
    }

    fn take_programs(&mut self, files: Vec<remote::File>) {
        if self.session.borrow().emu.is_pedrom {
            self.say(format!("{} programs are waiting. They load once TI's OS is installed.", files.len()));
        }
        remote::send(files);
    }

    fn accept_replacement(&mut self) {
        if let Some((emu, _)) = self.replacement.take() {
            self.say(format!("Running {}", emu.os_version));
            self.replace(emu, None);
            self.settings.hint_seen = true;
            self.fresh = false;
        }
    }

    fn read_dropped(&mut self, ctx: &egui::Context) {
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            let name = file.path().file_name().unwrap_or_default().to_string_lossy().into_owned();
            #[cfg(target_arch = "wasm32")]
            {
                let mail = self.mail.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    mail.post(match file.bytes_async().await {
                        Ok(bytes) => Done::Files(vec![(name, bytes)]),
                        Err(e) => Done::Problem(format!("{name}: {e}")),
                    });
                });
            }
            #[cfg(not(target_arch = "wasm32"))]
            match file.bytes() {
                Ok(bytes) => self.open(&name, &bytes),
                Err(e) => self.complain(format!("{name}: {e}")),
            }
        }
    }

    fn read_link(&mut self) {
        let events = std::mem::take(&mut self.session.borrow_mut().emu.events);
        for event in events {
            self.last_input_ms = platform::monotonic_ms();
            // A batch reports once, not for every program.
            if self.batch.left() > 0 && self.programs.is_empty() {
                match event {
                    LinkEvent::Sent(_) | LinkEvent::Kept(_) => self.batch.sent += 1,
                    LinkEvent::Failed(why) => {
                        // A calculator that does not answer will not answer the next one either.
                        if why.contains("did not answer") {
                            self.session.borrow_mut().emu.cancel_link();
                            let rest = self.batch.left();
                            self.batch.failed.resize(self.batch.failed.len() + rest, why);
                        } else {
                            self.batch.failed.push(why);
                        }
                    }
                    LinkEvent::Received(_) => {}
                }
                if self.batch.left() == 0 {
                    let (sent, failed) = (self.batch.sent, self.batch.failed.len());
                    if failed == 0 {
                        self.say(format!("{sent} programs loaded"));
                    } else {
                        self.complain(format!("{sent} programs loaded, {failed} failed"));
                    }
                }
                continue;
            }
            match event {
                LinkEvent::Sent(name) => self.say(format!("Sent {name}")),
                LinkEvent::Kept(name) => {
                    self.complain(format!("{name}: already in the archive. Delete that one to replace it."));
                }
                LinkEvent::Failed(why) => self.complain(why),
                LinkEvent::Received(bytes) => {
                    let name = received_name(&bytes);
                    platform::save_file(&self.mail, &name, "application/octet-stream", &bytes);
                    self.say(format!("Received {name}"));
                }
            }
        }
    }

    // ---- Keyboard ----

    fn read_keyboard(&mut self) {
        let events = std::mem::take(&mut self.typed);
        if !events.is_empty() {
            self.last_input_ms = platform::monotonic_ms();
        }
        for event in events {
            match event {
                egui::Event::Paste(text) => self.paste(&text),
                egui::Event::Text(text) if self.settings.keyboard == Keyboard::Typing => {
                    let mut session = self.session.borrow_mut();
                    // Key repeat outruns the calculator; drop the excess and stop when the user does.
                    if !(self.repeating && session.emu.typing()) {
                        session.emu.type_text(&text);
                    }
                }
                egui::Event::Key { key, pressed, repeat, modifiers, .. } => {
                    self.repeating = pressed && repeat;
                    if !repeat || self.settings.keyboard == Keyboard::Typing {
                        self.pc_key(key, pressed, repeat, modifiers);
                    }
                }
                _ => {}
            }
        }
    }

    fn pc_key(&mut self, key: egui::Key, pressed: bool, repeat: bool, modifiers: egui::Modifiers) {
        let mut session = self.session.borrow_mut();
        let emu = &mut session.emu;
        if !pressed {
            for k in self.pc_held.remove(&key).unwrap_or_default().into_iter().rev() {
                emu.release(k);
            }
            if self.lone_modifier.take() == Some(key) {
                emu.tap(&[if is_alt(key) { Key::Second } else { Key::Diamond }]);
            }
            return;
        }
        if self.settings.keyboard == Keyboard::TiEmu {
            // The map lists the key before its modifier; the calculator wants the modifier first.
            let keys: Vec<Key> =
                pc_name(key).map_or(&[][..], |n| self.keymap.keys(n)).iter().rev().copied().collect();
            if !self.pc_held.contains_key(&key) {
                keys.iter().for_each(|k| emu.press(*k));
                self.pc_held.insert(key, keys);
            }
            return;
        }
        if is_alt(key) || is_ctrl(key) {
            if !repeat {
                self.lone_modifier = Some(key);
            }
            return;
        }
        self.lone_modifier = None;
        let Some(mut keys) = special(key) else { return };
        if repeat && !emu.typing() {
            return; // Still held; the calculator repeats it.
        }
        let arrow = matches!(keys[..], [Key::Up | Key::Down | Key::Left | Key::Right]);
        if modifiers.shift && arrow {
            keys.insert(0, Key::Shift);
        }
        // Behind queued text, a held key would overtake it.
        if emu.typing() || (keys.len() > 1 && !arrow) {
            if !repeat {
                emu.tap(&keys);
            }
        } else {
            keys.iter().for_each(|k| emu.press(*k));
            self.pc_held.insert(key, keys);
        }
    }

    fn paste(&mut self, text: &str) {
        let unknown = self.session.borrow_mut().emu.type_text(text);
        self.pasting = true;
        if !unknown.is_empty() {
            self.complain(format!("The keypad cannot type: {unknown}"));
        }
    }

    // ---- Time ----

    fn advance(&mut self) {
        let start = platform::monotonic_ms();
        // A hidden tab gets no frames. Do not race to catch up afterwards.
        let dt = (start - self.last_ms).clamp(0.0, 100.0);
        self.last_ms = start;
        let mut session = self.session.borrow_mut();
        let emu = &mut session.emu;
        self.pasting &= emu.typing();
        emu.machine.set_local_time(platform::local_ms());
        let sending = emu.link_status().is_some_and(|s| s.starts_with("Sending"));
        let speed = if self.pasting || sending || emu.typing_lags() {
            self.settings.speed.max(TURBO)
        } else {
            self.settings.speed
        };
        let mut left = dt * speed;
        while left > 0.0 && platform::monotonic_ms() - start < FRAME_BUDGET_MS {
            emu.run_ms(left.min(5.0));
            left -= 5.0;
        }
        emu.compose();
        if !emu.paused {
            if let Some(recorder) = &mut self.recorder {
                recorder.add(&emu.frame, dt / 1000.0);
            }
        }
        if emu.typing() || sending {
            self.last_input_ms = start;
        }
        // Save soon after the user does something, and now and then while a program runs.
        let since = start - self.last_save_ms;
        let active = self.last_input_ms > self.last_save_ms && start - self.last_input_ms > 700.0;
        if emu.dirty && ((active && since > 1500.0) || since > 10_000.0) {
            session.save(&self.mail);
            self.last_save_ms = start;
        }
    }

    // ---- Pictures ----

    fn shoot(&self) -> Picture {
        let session = self.session.borrow();
        let s = &self.settings;
        let (light, dark) = s.shot_palette.colors(&self.skin);
        let look = s.shot_look.unwrap_or(s.look);
        match s.shot_of {
            ShotOf::Screen => shot::lcd(&session.emu.frame, s.shot_scale, look, light, dark, s.shot_clear),
            ShotOf::Calculator => {
                let scale = s.body_scale.clamp(1, 4);
                shot::calculator(&self.skin, &session.emu.frame, scale, look, light, dark)
            }
        }
    }

    fn save_shot(&mut self) {
        let name = format!("titanium-{}.png", platform::stamp(platform::local_ms()));
        platform::save_file(&self.mail, &name, "image/png", &shot::png(&self.shoot()));
        self.say(format!("Screenshot: {name}"));
    }

    fn copy_shot(&mut self, ctx: &egui::Context) {
        let picture = self.shoot();
        if !platform::copy_png(&self.mail, shot::png(&picture)) {
            let size = [picture.width, picture.height];
            ctx.copy_image(egui::ColorImage::from_rgba_unmultiplied(size, &picture.rgba));
            self.say("Screenshot copied");
        }
    }

    fn toggle_recording(&mut self) {
        match self.recorder.take() {
            None => self.recorder = Some(Recorder::default()),
            Some(recorder) => {
                let (light, dark) = self.settings.shot_palette.colors(&self.skin);
                let look = self.settings.shot_look.unwrap_or(self.settings.look);
                let gif = recorder.finish(self.settings.shot_scale.clamp(1, 6), look, light, dark);
                let name = format!("titanium-{}.gif", platform::stamp(platform::local_ms()));
                platform::save_file(&self.mail, &name, "image/gif", &gif);
                self.say(format!("Recording: {name}"));
            }
        }
    }

    // ---- Drawing ----

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Files", |ui| {
                if ui.button("Send files to calculator…").clicked() {
                    platform::pick_files(&self.mail, platform::CALC_FILES);
                }
                let receiving = self.session.borrow().emu.link_status().is_some();
                if ui.button(if receiving { "Cancel transfer" } else { "Receive a variable" }).clicked() {
                    let emu = &mut self.session.borrow_mut().emu;
                    if receiving {
                        emu.cancel_link();
                        self.programs.clear();
                        self.batch = remote::Status::default();
                    } else {
                        emu.start_receive();
                    }
                }
                ui.separator();
                if ui.button("Install OS or ROM…").clicked() {
                    platform::pick_files(&self.mail, platform::OS_FILES);
                }
                if ui.button("Install bundled PedroM").clicked() {
                    self.replacement = Some((Emu::pedrom(), "Install PedroM 0.81?".into()));
                }
                ui.separator();
                let ams = !self.session.borrow().emu.is_pedrom;
                let clock = ui.add_enabled(ams, egui::Button::new("Set clock to this device's time"));
                if clock.on_hover_text("Types setDate and setTime. Go to the home screen first.").clicked() {
                    let (y, mo, d, h, mi, s) = platform::civil(platform::local_ms());
                    self.paste(&format!("setdate({y},{mo},{d})\nsettime({h},{mi},{s})\n"));
                }
                if ui.button("Reset calculator…").clicked() {
                    self.confirm_reset = true;
                }
            });
            ui.menu_button("Memory", |ui| self.memory_menu(ui));
            ui.toggle_value(&mut self.settings.big_screen, "Big screen");
            ui.toggle_value(&mut self.show_shot, "Screenshot");
            ui.toggle_value(&mut self.show_view, "Settings");
            ui.toggle_value(&mut self.show_debug, "Debugger");
            ui.toggle_value(&mut self.show_help, "Help");
            ui.separator();
            let mut paused = self.session.borrow().emu.paused;
            let label = if paused { "Resume" } else { "Pause" };
            if ui.toggle_value(&mut paused, label).changed() {
                self.session.borrow_mut().emu.paused = paused;
            }
            let back = self.session.borrow().emu.rewind_seconds();
            let rewind = ui.add_enabled(back > 0, egui::Button::new("Rewind 5 s"));
            if rewind.on_hover_text(format!("Undo the last seconds. {back} s kept.")).clicked() {
                self.forget_keys();
                if !self.session.borrow_mut().emu.rewind(5) {
                    self.say("Nothing to rewind: the archive changed");
                }
                self.last_input_ms = platform::monotonic_ms();
            }
            if self.recorder.is_some() && ui.button(RichText::new("Stop GIF").color(Color32::RED)).clicked() {
                self.toggle_recording();
            }
        });
    }

    fn memory_menu(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Memory is kept automatically.").weak());
        for n in 0..SLOTS {
            ui.menu_button(
                format!("Slot {}: {}", n + 1, self.settings.slots[n].as_deref().unwrap_or("empty")),
                |ui| {
                    if ui.button("Save here").clicked() {
                        let session = self.session.borrow();
                        platform::save_slot(&self.mail, n, &session.emu.export());
                        let (y, mo, d, h, mi, _) = platform::civil(platform::local_ms());
                        self.settings.slots[n] = Some(format!(
                            "{}, {y}-{mo:02}-{d:02} {h:02}:{mi:02}",
                            session.emu.os_version
                        ));
                    }
                    if ui.button("Load").clicked() {
                        platform::load_slot(&self.mail, n);
                    }
                },
            );
        }
        ui.separator();
        if ui.button("Export to a file…").clicked() {
            let name = format!("calculator-{}.titanium", platform::stamp(platform::local_ms()));
            let bytes = self.session.borrow().emu.export();
            platform::save_file(&self.mail, &name, "application/octet-stream", &bytes);
        }
        if ui.button("Import from a file…").clicked() {
            platform::pick_files(&self.mail, ".titanium");
        }
    }

    fn windows(&mut self, ctx: &egui::Context, below: Rect) {
        let mut open = self.show_shot;
        tool("Screenshot", below).open(&mut open).resizable(false).show(ctx, |ui| {
            let s = &mut self.settings;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut s.shot_of, ShotOf::Screen, "Screen");
                ui.selectable_value(&mut s.shot_of, ShotOf::Calculator, "Whole calculator");
            });
            let whole = s.shot_of == ShotOf::Calculator;
            let most = if whole { 4 } else { 16 };
            let choice = if whole { &mut s.body_scale } else { &mut s.shot_scale };
            ui.add(egui::Slider::new(choice, 1..=most).text("scale"));
            let scale = *choice;
            let (w, h) = if whole {
                (self.skin.width as usize * scale, self.skin.height as usize * scale)
            } else {
                (LCD_W * scale, LCD_H * scale)
            };
            palette_box(ui, "colours", &mut s.shot_palette);
            let name = s.shot_look.map_or("Same as the display", look_name);
            egui::ComboBox::from_label("look").selected_text(name).show_ui(ui, |ui| {
                ui.selectable_value(&mut s.shot_look, None, "Same as the display");
                for (value, text) in Look::ALL {
                    ui.selectable_value(&mut s.shot_look, Some(value), text);
                }
            });
            ui.add_enabled(!whole, egui::Checkbox::new(&mut s.shot_clear, "Transparent background"));
            ui.label(format!("{w} × {h} pixels"));
            ui.horizontal(|ui| {
                if ui.button("Save PNG").clicked() {
                    self.save_shot();
                }
                if ui.button("Copy").clicked() {
                    self.copy_shot(ctx);
                }
                let label = match &self.recorder {
                    None => "Record GIF".to_string(),
                    Some(r) => format!("Stop GIF ({:.0} s)", r.seconds),
                };
                if ui.button(label).clicked() {
                    self.toggle_recording();
                }
            });
        });
        self.show_shot = open;

        let mut open = self.show_view;
        tool("Settings", below).open(&mut open).resizable(false).show(ctx, |ui| {
            let s = &mut self.settings;
            ui.horizontal(|ui| {
                ui.label("Speed");
                for (v, text) in [(0.25, "¼×"), (0.5, "½×"), (1.0, "1×"), (2.0, "2×"), (4.0, "4×"), (16.0, "Max")] {
                    ui.selectable_value(&mut s.speed, v, text);
                }
            });
            palette_box(ui, "screen colours", &mut s.palette);
            let name = look_name(s.look);
            egui::ComboBox::from_label("screen look").selected_text(name).show_ui(ui, |ui| {
                for (value, text) in Look::ALL {
                    ui.selectable_value(&mut s.look, value, text);
                }
            });
            ui.checkbox(&mut s.screen_only, "Show only the screen");
            ui.checkbox(&mut s.big_screen, "Big screen in its own window");
            ui.checkbox(&mut s.highlight, "Highlight pressed keys");
            ui.separator();
            ui.label("PC keyboard");
            let before = s.keyboard;
            ui.radio_value(&mut s.keyboard, Keyboard::Typing, "Type characters as printed");
            ui.radio_value(&mut s.keyboard, Keyboard::TiEmu, "TiEmu key map (hold keys, for games)");
            if s.keyboard != before {
                self.forget_keys();
            }
        });
        self.show_view = open;

        let mut open = self.show_help;
        tool("Help and links", below).open(&mut open).default_size([420.0, 640.0]).vscroll(true).show(ctx, help);
        self.show_help = open;

        let mut open = self.show_debug;
        tool("Debugger", below).open(&mut open).default_size([430.0, 600.0]).vscroll(true).show(ctx, |ui| {
            debugger(ui, &mut self.session.borrow_mut().emu, &mut self.memory_at);
        });
        self.show_debug = open;

        self.dialogs(ctx);
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let mut answer = None;
        if let Some((_, text)) = &self.replacement {
            answer = ask(ctx, text, "This replaces everything in the calculator's memory.", "Replace");
        }
        match answer {
            Some(true) => self.accept_replacement(),
            Some(false) => self.replacement = None,
            None => {}
        }
        let answer = self.offered.as_ref().and_then(|(_, text)| {
            let detail = "They come from another website. Programs with the same names are replaced.";
            ask(ctx, text, detail, "Load")
        });
        if let Some(yes) = answer {
            let offered = self.offered.take();
            if let (true, Some((files, _))) = (yes, offered) {
                self.take_programs(files);
            }
        }
        if self.confirm_reset {
            let detail = "RAM is cleared. The archive and the OS are kept.";
            match ask(ctx, "Reset the calculator?", detail, "Reset") {
                Some(true) => {
                    self.forget_keys();
                    self.session.borrow_mut().emu.reset();
                    self.last_input_ms = platform::monotonic_ms();
                    self.confirm_reset = false;
                }
                Some(false) => self.confirm_reset = false,
                None => {}
            }
        }
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        let now = platform::monotonic_ms();
        self.toasts.retain(|t| t.until > now);
        let link = self.session.borrow().emu.link_status();
        if self.toasts.is_empty() && link.is_none() {
            return;
        }
        egui::Area::new(egui::Id::unique("toasts"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -16.0])
            .interactable(false)
            .show(ctx, |ui| {
                // An area otherwise stays as narrow as the first message it showed.
                ui.set_max_width(420.0_f32.min(ui.ctx().content_rect().width() - 32.0));
                for (text, bad) in
                    link.iter().map(|t| (t, false)).chain(self.toasts.iter().map(|t| (&t.text, t.bad)))
                {
                    let fill = if bad { Color32::from_rgb(140, 40, 36) } else { Color32::from_rgb(38, 62, 76) };
                    egui::Frame::popup(ui.style()).fill(fill).show(ui, |ui| {
                        ui.label(RichText::new(text).color(Color32::WHITE));
                    });
                }
            });
    }

    fn hint(&mut self, ui: &mut egui::Ui) {
        let session = self.session.borrow();
        let show = session.ready && session.emu.is_pedrom && !self.settings.hint_seen;
        drop(session);
        if !show {
            return;
        }
        egui::Panel::top("hint").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Running PedroM, a free OS. For TI's own AMS, drop your .89u OS file here.");
                if ui.button("Choose file…").clicked() {
                    platform::pick_files(&self.mail, platform::OS_FILES);
                }
                if ui.button("Hide").clicked() {
                    self.settings.hint_seen = true;
                }
            });
        });
    }

    /// Draw the calculator as large as fits and turn pointer events into key presses.
    fn calculator(&mut self, ui: &mut egui::Ui) {
        let mut area = ui.available_rect_before_wrap();
        let ppp = ui.ctx().pixels_per_point();
        let whole = !self.settings.screen_only;
        let size = if whole {
            Vec2::new(self.skin.width as f32, self.skin.height as f32)
        } else {
            Vec2::new(LCD_W as f32, LCD_H as f32)
        };
        let mut k = fit(size, area.size());
        // Make room for the floating screen, so that it covers no keys.
        if whole && self.settings.big_screen && ui.ctx().embed_viewports() {
            let (body, _) = big_layout(size, area.size());
            if body == k {
                area.min.x = area.max.x - size.x * k;
            } else {
                k = body;
                area.min.y = area.max.y - size.y * k;
            }
        }
        let origin = snap(area.center() - size * k / 2.0, ppp);
        let body = Rect::from_min_size(origin, size * k);
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let glass = if whole {
            ui.painter().image(self.skin_texture.id(), body, uv, Color32::WHITE);
            let [x, y, w, h] = PANE.map(|v| v as f32 * k);
            let [r, g, b] = self.lcd_colors().0;
            let pane = Rect::from_min_size(origin + Vec2::new(x, y), Vec2::new(w, h));
            ui.painter().rect_filled(pane, 0.0, Color32::from_rgb(r, g, b));
            let [x, y, w, h] = GLASS.map(|v| v as f32 * k);
            Rect::from_min_size(origin + Vec2::new(x, y), Vec2::new(w, h))
        } else {
            body
        };
        self.draw_lcd(ui, glass, BUILT_IN);
        if whole {
            self.pointer(ui, body, k);
            let session = self.session.borrow();
            if self.settings.highlight {
                for (r, key) in &self.skin.keys {
                    if session.emu.is_down(*key) {
                        let min = origin + Vec2::new(r.left as f32, r.top as f32) * k;
                        let max = origin + Vec2::new(r.right as f32, r.bottom as f32) * k;
                        let light = Color32::from_rgba_unmultiplied(255, 214, 90, 90);
                        ui.painter().rect_filled(Rect::from_min_max(min, max), 5.0 * k, light);
                    }
                }
            }
        }
    }

    /// Colours of a clear and a dark dot at the contrast the calculator has set.
    fn lcd_colors(&self) -> ([u8; 3], [u8; 3]) {
        let (light, dark) = self.settings.palette.colors(&self.skin);
        let contrast = self.session.borrow().emu.machine.contrast();
        (shade(0, contrast, light, dark), shade(255, contrast, light, dark))
    }

    /// Paint the LCD into `glass`, computed for exactly the physical pixels it covers.
    fn draw_lcd(&mut self, ui: &egui::Ui, glass: Rect, view: usize) {
        let ppp = ui.ctx().pixels_per_point();
        let (min, max) = (snap(glass.min, ppp), snap(glass.max, ppp));
        let size = ((max - min) * ppp).round().max(Vec2::splat(1.0));
        let size = [size.x as usize, size.y as usize];
        let (light, dark) = self.lcd_colors();
        let session = self.session.borrow();
        let key = (session.emu.frame.clone(), size, light, dark, self.settings.look);
        let view = &mut self.lcds[view];
        if view.drawn.as_ref() != Some(&key) {
            let p = shot::lcd_sized(&key.0, size, key.4, light, dark, false);
            let image = egui::ColorImage::from_rgba_premultiplied(size, &p.rgba);
            view.texture.set(image, egui::TextureOptions::NEAREST);
            view.drawn = Some(key);
        }
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        ui.painter().image(view.texture.id(), Rect::from_min_max(min, max), uv, Color32::WHITE);
        drop(session);
        if ui.interact(glass, ui.scope_id().with("lcd"), egui::Sense::click()).double_clicked() {
            self.settings.big_screen = !self.settings.big_screen;
        }
    }

    /// The LCD again, as large as its own window: a real one on the desktop, a floating one in a page.
    fn big_screen(&mut self, ctx: &egui::Context, below: Rect) {
        if !self.settings.big_screen {
            return;
        }
        let [r, g, b] = self.lcd_colors().0;
        let frame = egui::Frame::NONE.fill(Color32::from_rgb(r, g, b)).inner_margin(6.0);
        let content = Vec2::new(LCD_W as f32, LCD_H as f32);
        if !ctx.embed_viewports() {
            let builder = egui::ViewportBuilder::default()
                .with_title("TI-89 Titanium screen")
                .with_inner_size([972.0, 612.0])
                .with_min_inner_size([332.0, 212.0]);
            ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("screen"), builder, |ui, _| {
                // Typing works here too. Only the main window passes through `raw_input_hook`.
                self.typed.extend(ui.input(|i| i.events.clone()).into_iter().filter(|e| {
                    matches!(e, egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Key { .. })
                }));
                if ui.input(|i| i.viewport().close_requested()) {
                    self.settings.big_screen = false;
                }
                egui::CentralPanel::default().frame(frame).show(ui, |ui| self.fill_with_lcd(ui));
            });
            return;
        }
        let body = Vec2::new(self.skin.width as f32, self.skin.height as f32);
        let (_, width) = big_layout(body, below.size());
        let mut open = true;
        tool("Big screen", below)
            .open(&mut open)
            .default_size([width, width * content.y / content.x + BIG_TITLE])
            .min_size([160.0, 100.0])
            .show(ctx, |ui| {
                frame.show(ui, |ui| self.fill_with_lcd(ui));
            });
        self.settings.big_screen &= open;
    }

    fn fill_with_lcd(&mut self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        let content = Vec2::new(LCD_W as f32, LCD_H as f32);
        let glass = Rect::from_center_size(area.center(), content * fit(content, area.size()));
        self.draw_lcd(ui, glass, DETACHED);
        ui.advance_cursor_after_rect(area);
    }

    fn pointer(&mut self, ui: &egui::Ui, body: Rect, k: f32) {
        let key_at = |pos: Pos2| {
            let p = (pos - body.min) / k;
            (p.x >= 0.0 && p.y >= 0.0).then(|| self.skin.key_at(p.x as u32, p.y as u32)).flatten()
        };
        let events = ui.input(|i| i.events.clone());
        let mut session = self.session.borrow_mut();
        let emu = &mut session.emu;
        for event in events {
            match event {
                egui::Event::PointerButton { pos, button, pressed: true, .. } => {
                    // Windows and menus lie above the calculator and take their own clicks.
                    if ui.ctx().layer_id_at(pos) != Some(ui.layer_id()) {
                        continue;
                    }
                    let Some(key) = key_at(pos) else { continue };
                    self.last_input_ms = platform::monotonic_ms();
                    if button == egui::PointerButton::Secondary {
                        if let Some(i) = self.latched.iter().position(|k| *k == key) {
                            self.latched.remove(i);
                            emu.release(key);
                        } else {
                            self.latched.push(key);
                            emu.press(key);
                        }
                    } else if button == egui::PointerButton::Primary {
                        if let Some(old) = self.pointer_key.replace(key) {
                            emu.release(old);
                        }
                        emu.press(key);
                    }
                }
                egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. }
                | egui::Event::PointerGone => {
                    if let Some(key) = self.pointer_key.take() {
                        emu.release(key);
                    }
                }
                _ => {}
            }
        }
        if ui.input(|i| i.pointer.hover_pos()).and_then(key_at).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if raw.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))) {
            self.forget_keys();
        }
        let dialog = self.replacement.is_some() || self.offered.is_some() || self.confirm_reset;
        if dialog || ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
            return;
        }
        // Keys belong to the calculator, so take them before egui moves focus or scrolls with them.
        let typing = self.settings.keyboard == Keyboard::Typing;
        let typed = &mut self.typed;
        raw.events.retain(|event| {
            let ours = match event {
                egui::Event::Text(_) | egui::Event::Paste(_) => true,
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    is_ctrl(*key)
                        || !(modifiers.command || (typing && *key == egui::Key::Tab))
                }
                egui::Event::Key { .. } => true,
                _ => false,
            };
            if ours {
                typed.push(event.clone());
            }
            !ours
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.read_mail();
        self.read_dropped(&ctx);
        self.read_remote();
        self.read_keyboard();
        self.advance();
        self.read_link();
        if self.recorder.as_ref().is_some_and(Recorder::full) {
            self.toggle_recording();
        }
        egui::Panel::top("tools").show(ui, |ui| self.toolbar(ui));
        self.hint(ui);
        let below = ui.available_rect_before_wrap();
        egui::CentralPanel::default().show(ui, |ui| self.calculator(ui));
        self.big_screen(&ctx, below);
        self.windows(&ctx, below);
        self.toasts(&ctx);
        ctx.request_repaint();
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.settings);
        #[cfg(not(target_arch = "wasm32"))]
        self.session.borrow_mut().save(&self.mail);
    }

    fn auto_save_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(5)
    }
}

fn is_alt(key: egui::Key) -> bool {
    matches!(key, egui::Key::AltLeft | egui::Key::AltRight)
}

fn is_ctrl(key: egui::Key) -> bool {
    matches!(key, egui::Key::ControlLeft | egui::Key::ControlRight)
}

/// PC keys that are not characters, in typing mode.
fn special(key: egui::Key) -> Option<Vec<Key>> {
    use egui::Key as Pc;
    Some(match key {
        Pc::ArrowUp => vec![Key::Up],
        Pc::ArrowDown => vec![Key::Down],
        Pc::ArrowLeft => vec![Key::Left],
        Pc::ArrowRight => vec![Key::Right],
        Pc::Enter => vec![Key::Enter1],
        Pc::Backspace => vec![Key::Backspace],
        Pc::Delete => vec![Key::Clear],
        Pc::Escape => vec![Key::Escape],
        Pc::F1 => vec![Key::F1],
        Pc::F2 => vec![Key::F2],
        Pc::F3 => vec![Key::F3],
        Pc::F4 => vec![Key::F4],
        Pc::F5 => vec![Key::F5],
        Pc::F6 => vec![Key::Second, Key::F1],
        Pc::F7 => vec![Key::Second, Key::F2],
        Pc::F8 => vec![Key::Second, Key::F3],
        Pc::F9 => vec![Key::Apps],
        Pc::F10 => vec![Key::Mode],
        Pc::Insert => vec![Key::Catalog],
        Pc::Home => vec![Key::Home],
        Pc::End => vec![Key::On],
        Pc::PageUp => vec![Key::Second, Key::Up],
        Pc::PageDown => vec![Key::Second, Key::Down],
        _ => return None,
    })
}

fn received_name(bytes: &[u8]) -> String {
    let Ok(tifiles::Document::Variables { entries, .. }) = tifiles::parse(bytes) else {
        return "received.89g".into();
    };
    let [var] = &entries[..] else { return "received.89g".into() };
    let ext = match var.kind {
        0x00 => "89e",
        0x04 => "89l",
        0x06 => "89m",
        0x0a => "89c",
        0x0b => "89t",
        0x0c => "89s",
        0x0e => "89d",
        0x10 => "89i",
        0x12 => "89p",
        0x13 => "89f",
        0x1c => "89y",
        0x21 => "89z",
        _ => "89g",
    };
    let name: String = var.name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    format!("{name}.{ext}")
}

/// A tool window that opens under the toolbar and stays clear of it.
fn tool(title: &'static str, below: Rect) -> egui::Window<'static> {
    egui::Window::new(title).default_pos(below.min + Vec2::new(8.0, 8.0)).constrain_to(below)
}

/// Height of the floating screen's title bar and margins.
const BIG_TITLE: f32 = 44.0;

/// Points per skin pixel for the calculator, and the width of the floating screen that goes with it.
///
/// Beside the calculator there is often room for the screen. Otherwise it goes above the keypad, at
/// twice the built-in size, and the calculator shrinks until its keys clear the window.
fn big_layout(body: Vec2, area: Vec2) -> (f32, f32) {
    let k = fit(body, area);
    let double = GLASS[2] as f32 * k * 2.0;
    let free = area.x - body.x * k - 40.0;
    if free >= double {
        return (k, free.min(960.0));
    }
    let width = double.min(area.x - 24.0);
    let height = width * LCD_H as f32 / LCD_W as f32 + BIG_TITLE + 24.0;
    let keypad = body.y - (PANE[1] + PANE[3]) as f32;
    (((area.y - height) / keypad).clamp(k * 0.5, k * 0.999), width)
}

fn look_name(look: Look) -> &'static str {
    Look::ALL.iter().find(|(l, _)| *l == look).map_or("", |l| l.1)
}

/// Move a point onto the grid of physical pixels.
fn snap(p: Pos2, ppp: f32) -> Pos2 {
    Pos2::new((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp)
}

/// Size of a TI-89 Titanium picture that fits `size`.
fn fit(content: Vec2, size: Vec2) -> f32 {
    (size.x / content.x).min(size.y / content.y).max(0.05)
}

fn palette_box(ui: &mut egui::Ui, label: &str, palette: &mut Palette) {
    let name = Palette::ALL.iter().find(|(p, _)| p == palette).map_or("", |p| p.1);
    egui::ComboBox::from_label(label).selected_text(name).show_ui(ui, |ui| {
        for (value, text) in Palette::ALL {
            ui.selectable_value(palette, value, text);
        }
    });
}

/// A yes or no question over everything else.
fn ask(ctx: &egui::Context, title: &str, detail: &str, yes: &str) -> Option<bool> {
    let modal = egui::Modal::new(egui::Id::unique("ask")).show(ctx, |ui| {
        ui.set_max_width(320.0);
        ui.heading(title);
        ui.label(detail);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(yes).clicked() {
                Some(true)
            } else if ui.button("Cancel").clicked() {
                Some(false)
            } else {
                None
            }
        })
        .inner
    });
    modal.inner.or(modal.should_close().then_some(false))
}

fn help(ui: &mut egui::Ui) {
    ui.label("Click keys with the mouse. Right-click holds a key down until you right-click it again.");
    ui.label("Double-click the screen, or use Big screen, to detach a larger copy. Drag its corner to resize it.");
    ui.label("Type on your keyboard. Capitals, brackets and symbols find their own key combinations.");
    ui.add_space(6.0);
    egui::Grid::new("keys").num_columns(2).striped(true).show(ui, |ui| {
        for (pc, ti) in [
            ("tap Ctrl", "♦ (green)"),
            ("tap Alt", "2nd"),
            ("F1 – F5, F6 – F8", "F1 – F8"),
            ("Delete", "CLEAR"),
            ("Home, F9, F10", "HOME, APPS, MODE"),
            ("Insert", "CATALOG"),
            ("End", "ON"),
            ("Shift + arrows", "select text"),
            ("Ctrl + V", "paste as keystrokes"),
        ] {
            ui.label(pc);
            ui.label(ti);
            ui.end_row();
        }
    });
    ui.add_space(6.0);
    ui.label("Drop .89p, .89s and other calculator files to send them, or an .89u, .tib or ROM file to install an OS. Send files from the home screen.");
    ui.separator();
    ui.label("Free software under the GNU GPL, version 2 or later, with no warranty. A Rust port of TiEmu by Romain Liévin, Julien Blache, Kevin Kofler and others. Skin by Iñaki Navarro. PedroM by Patrick Pélissier.");
    ui.label("TI-89 Titanium and AMS belong to Texas Instruments. AMS is not included.");
    ui.horizontal_wrapped(|ui| {
        for (text, url) in [
            ("TI-89 programs", "https://github.com/dapperfu/TI-89"),
            ("TiEmu", "http://lpg.ticalc.org/prj_tiemu/"),
            ("TiEmu source", "https://github.com/debrouxl/tiemu"),
        ] {
            ui.hyperlink_to(text, url).on_hover_text(url);
        }
    });
}

fn debugger(ui: &mut egui::Ui, emu: &mut Emu, memory_at: &mut String) {
    ui.horizontal(|ui| {
        if ui.button(if emu.paused { "Run" } else { "Pause" }).clicked() {
            emu.paused = !emu.paused;
        }
        for (count, text) in [(1, "Step"), (100, "Step 100")] {
            if ui.add_enabled(emu.paused, egui::Button::new(text)).clicked() {
                (0..count).for_each(|_| emu.step());
            }
        }
    });
    let cpu = &emu.cpu;
    let sr = cpu.sr();
    let flag = |bit: u16, c: char| if sr & (1 << bit) != 0 { c } else { '-' };
    let flags: String = [(4, 'X'), (3, 'N'), (2, 'Z'), (1, 'V'), (0, 'C')].map(|(b, c)| flag(b, c)).iter().collect();
    let mut text = String::new();
    for i in 0..8 {
        let a = if i < 7 {
            cpu.a[i]
        } else if sr & 0x2000 != 0 {
            cpu.ssp
        } else {
            cpu.usp
        };
        text += &format!("D{i} {:08X}   A{i} {a:08X}\n", cpu.d[i]);
    }
    text += &format!("PC {:06X}  SR {sr:04X}  {flags}  mask {}", cpu.pc(), cpu.interrupt_mask());
    if cpu.stopped {
        text += "  stopped";
    }
    ui.monospace(text);
    ui.separator();
    let word = |a: u32| u16::from_be_bytes([emu.machine.peek(a), emu.machine.peek(a.wrapping_add(1))]);
    let mut pc = cpu.pc();
    let mut code = String::new();
    for _ in 0..10 {
        let insn = m68k::disassemble(pc, &mut |a| word(a));
        code += &format!("{pc:06X}  {}\n", insn.text);
        pc = pc.wrapping_add(insn.words.max(1) * 2);
    }
    ui.monospace(code);
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Memory at");
        ui.add(egui::TextEdit::singleline(memory_at).desired_width(70.0).font(egui::TextStyle::Monospace));
    });
    match u32::from_str_radix(memory_at.trim().trim_start_matches(['$']), 16) {
        Ok(start) => {
            let mut dump = String::new();
            for row in 0..8u32 {
                let at = start.wrapping_add(row * 16) & 0xff_ffff;
                let bytes: Vec<u8> = (0..16).map(|i| emu.machine.peek((at + i) & 0xff_ffff)).collect();
                dump += &format!("{at:06X} ");
                bytes.iter().for_each(|b| dump += &format!(" {b:02X}"));
                dump += "  ";
                dump.extend(bytes.iter().map(|b| if (32..127).contains(b) { *b as char } else { '.' }));
                dump.push('\n');
            }
            ui.monospace(dump);
        }
        Err(_) => {
            ui.label("Enter a hexadecimal address.");
        }
    }
}
