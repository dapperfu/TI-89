//! Purpose: Show the calculator skin and run the CPU on a separate thread.
//! Rationale: The window only reads a published LCD plane and posts keys and commands.
//! Assumptions: A 30 ms sleep matches one engine slice when speed is real time.
//! Constraints: The GUI thread does not touch the CPU. It reads a published debugger snapshot.
//! Reference: plans/20261216_185306_tiemu-rs.md

use std::collections::{HashSet, VecDeque};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use ti68k::{Key, Model};

use crate::debug;
use crate::host;
use crate::keys::{self, KeyMap};
use crate::skin::{self, Skin};

const KEY_COUNT: usize = 85;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scale {
    One,
    Two,
    Fit,
}

enum Command {
    Open(Vec<u8>),
    Reset,
    Pause(bool),
    Unlimited(bool),
    Protect(bool),
    Keys(Vec<(Key, bool)>),
    Export(std::sync::mpsc::Sender<Result<Vec<u8>, String>>),
    Import(Vec<u8>),
    Send(Vec<u8>, bool),
    Upgrade(Vec<u8>, bool),
    Receive,
    Debug(bool),
    Step,
    StepOver,
    Run,
    Breaks(Vec<u32>, Vec<u32>, Option<(u32, u32)>),
    DisasmBase(u32),
    MemBase(u32),
    Follow(bool),
    ListenLink,
    ConnectLink,
    ProbeSilver,
    LinkAudio(bool),
    Ams(bool),
}

#[derive(Clone)]
struct View {
    model: Option<Model>,
    version: String,
    width: u32,
    height: u32,
    plane: Vec<u8>,
    contrast: u8,
    message: String,
    received: Option<Vec<u8>>,
    snap: Option<crate::debug::Snap>,
    debug_paused: bool,
    call_addrs: Vec<(u16, u32)>,
    heap: Vec<(u16, u32)>,
    heap_note: String,
    tone: i16,
}

impl View {
    fn empty() -> Self {
        Self {
            model: None,
            version: String::new(),
            width: 0,
            height: 0,
            plane: Vec::new(),
            contrast: 16,
            message: "Open a ROM".to_string(),
            received: None,
            snap: None,
            debug_paused: false,
            call_addrs: Vec::new(),
            heap: Vec::new(),
            heap_note: "Heap table is unavailable".to_string(),
            tone: 0,
        }
    }
}

struct Desk {
    tx: Sender<Command>,
    shared: Arc<Mutex<View>>,
    skin: Option<Skin>,
    skin_model: Option<Model>,
    map: KeyMap,
    scale: Scale,
    unlimited: bool,
    paused: bool,
    protect: bool,
    rom_path: Option<PathBuf>,
    note: String,
    pc_down: HashSet<String>,
    mouse: Option<Key>,
    applied: [bool; KEY_COUNT],
    texture: Option<egui::TextureHandle>,
    composed: Vec<u8>,
    composed_size: [u32; 2],
    panels: crate::debug::Panels,
    ams_open: bool,
    ams_filter: String,
    link_audio: bool,
}

pub fn run() -> eframe::Result {
    let (tx, rx) = mpsc::channel();
    let shared = Arc::new(Mutex::new(View::empty()));
    let shared_thread = Arc::clone(&shared);
    thread::spawn(move || emulate(rx, shared_thread));
    let mut desk = Desk::new(tx, shared);
    desk.open_configured_rom();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("tiemu-rs")
            .with_inner_size([520.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native("tiemu-rs", options, Box::new(|_cc| Ok(Box::new(desk))))
}

impl Desk {
    fn new(tx: Sender<Command>, shared: Arc<Mutex<View>>) -> Self {
        let settings = Settings::load();
        let mut desk = Self {
            tx,
            shared,
            skin: None,
            skin_model: None,
            map: KeyMap::default(),
            scale: settings.scale,
            unlimited: settings.unlimited,
            paused: false,
            protect: settings.protect,
            rom_path: settings.rom,
            note: String::new(),
            pc_down: HashSet::new(),
            mouse: None,
            applied: [false; KEY_COUNT],
            texture: None,
            composed: Vec::new(),
            composed_size: [0, 0],
            panels: crate::debug::Panels::new(),
            ams_open: false,
            ams_filter: String::new(),
            link_audio: false,
        };
        desk.load_skin_files(Model::Ti89);
        let _ = desk.tx.send(Command::Unlimited(desk.unlimited));
        let _ = desk.tx.send(Command::Protect(desk.protect));
        desk
    }

    fn open_configured_rom(&mut self) {
        let Some(path) = self.rom_path.clone() else {
            return;
        };
        self.open_rom(&path);
    }

    fn open_rom(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(bytes) => {
                self.rom_path = Some(path.to_path_buf());
                self.note.clear();
                let _ = self.tx.send(Command::Open(bytes));
                self.applied = [false; KEY_COUNT];
                self.sync_keys();
                self.save_settings();
            }
            Err(err) => self.note = err.to_string(),
        }
    }

    fn load_skin_files(&mut self, model: Model) {
        if self.skin_model == Some(model) && self.skin.is_some() {
            return;
        }
        self.skin_model = Some(model);
        let (skin_name, map_name) = files_for(model);
        match find_file(skin_name)
            .or_else(|| find_file("ti89.skn"))
            .map(|path| Skin::load(&path))
        {
            Some(Ok(skin)) => self.skin = Some(skin),
            Some(Err(err)) => {
                self.note = err;
                self.skin = None;
            }
            None => self.skin = None,
        }
        if let Some(path) = find_file(map_name) {
            if let Ok(text) = std::fs::read_to_string(path) {
                self.map = KeyMap::parse(&text);
            }
        }
    }

    fn sync_keys(&mut self) {
        let mut want = [false; KEY_COUNT];
        for name in &self.pc_down {
            for key in self.map.keys(name) {
                let index = *key as usize;
                if index < KEY_COUNT {
                    want[index] = true;
                }
            }
        }
        if let Some(key) = self.mouse {
            let index = key as usize;
            if index < KEY_COUNT {
                want[index] = true;
            }
        }
        let mut changes = Vec::new();
        for (index, (wanted, applied)) in want.iter().zip(self.applied).enumerate() {
            if *wanted != applied {
                changes.push((key_from_index(index), *wanted));
            }
        }
        self.applied = want;
        if !changes.is_empty() {
            let _ = self.tx.send(Command::Keys(changes));
        }
    }

    fn take_view(&self) -> View {
        self.shared
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }

    fn status_line(&self, view: &View) -> String {
        let mut line = if view.model.is_none() && !self.note.is_empty() {
            self.note.clone()
        } else {
            view.message.clone()
        };
        if view.model.is_some() && !self.note.is_empty() {
            line = format!("{line} — {}", self.note);
        }
        if view.tone != 0 {
            line = format!("{line}  link {}", view.tone);
        }
        if let Some(skin) = &self.skin {
            if !skin.name.is_empty() {
                line.push_str(" — ");
                line.push_str(&skin.name);
                if !skin.author.is_empty() {
                    line.push_str(" by ");
                    line.push_str(&skin.author);
                }
            }
            let calc = skin.calc.trim();
            if !calc.is_empty() {
                line.push_str(" [");
                line.push_str(calc);
                line.push(']');
            }
        }
        if self.paused {
            line.push_str(" (paused)");
        }
        line
    }

    fn compose(&mut self, view: &View) {
        if let Some(model) = view.model {
            self.load_skin_files(model);
        }
        let white = self
            .skin
            .as_ref()
            .map(|skin| skin.lcd_white)
            .unwrap_or([0xb0, 0xcc, 0xae]);
        let black = self
            .skin
            .as_ref()
            .map(|skin| skin.lcd_black)
            .unwrap_or([0x22, 0x2e, 0x31]);
        let pixels = (view.width as usize).saturating_mul(view.height as usize);
        if let Some(skin) = self.skin.as_ref() {
            if view.width > 0 && view.plane.len() == pixels {
                self.composed =
                    skin::paint_frame(skin, &view.plane, view.width, view.height, view.contrast);
            } else {
                self.composed.clone_from(&skin.rgba);
            }
            self.composed_size = [skin.width, skin.height];
        } else if view.width > 0 && view.plane.len() == pixels {
            self.composed = colorize(&view.plane, white, black, view.contrast);
            self.composed_size = [view.width, view.height];
        }
    }

    fn draw_screen(&mut self, ui: &mut egui::Ui) {
        if self.composed.is_empty() || self.composed_size[0] == 0 {
            ui.label("Open a ROM");
            return;
        }
        let [width, height] = self.composed_size;
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [width as usize, height as usize],
            &self.composed,
        );
        if self.texture.is_none() {
            self.texture = Some(ui.ctx().load_texture(
                "calculator",
                image.clone(),
                egui::TextureOptions::NEAREST,
            ));
        }
        let (texture_id, texture_size) = {
            let Some(texture) = self.texture.as_mut() else {
                return;
            };
            texture.set(image, egui::TextureOptions::NEAREST);
            (texture.id(), texture.resolution_vec2())
        };
        let fitted = fitted_size(self.scale, ui.available_size(), width as f32, height as f32);
        let response = ui.add(
            egui::Image::from_texture((texture_id, texture_size))
                .fit_to_exact_size(fitted)
                .sense(egui::Sense::click_and_drag()),
        );
        self.mouse = None;
        if response.is_pointer_button_down_on() {
            if let Some(pos) = response.interact_pointer_pos() {
                let relative = pos - response.rect.min;
                let x = (relative.x / response.rect.width().max(1.0) * width as f32) as u32;
                let y = (relative.y / response.rect.height().max(1.0) * height as f32) as u32;
                self.mouse = self.skin.as_ref().and_then(|skin| skin.key_at(x, y));
            }
        }
        response.context_menu(|ui| self.file_menu(ui));
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Open ROM...").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("ROM image", &["rom", "img", "89u", "9xu", "v2u", "tib"])
                .pick_file()
            {
                self.open_rom(&path);
            }
            ui.close();
        }
        if ui.button("Open upgrade...").clicked() {
            self.open_upgrade();
            ui.close();
        }
        if ui.button("Reset").clicked() {
            let _ = self.tx.send(Command::Reset);
            ui.close();
        }
        if ui.button("Screenshot LCD...").clicked() {
            self.save_lcd();
            ui.close();
        }
        if ui.button("Screenshot skin...").clicked() {
            self.save_skin();
            ui.close();
        }
        if ui.button("Save state...").clicked() {
            self.save_state();
            ui.close();
        }
        if ui.button("Load state...").clicked() {
            self.load_state();
            ui.close();
        }
        if ui.button("Quit").clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn read_keyboard(&mut self, ui: &egui::Ui) {
        let mut pressed = Vec::new();
        let mut released = Vec::new();
        ui.input(|input| {
            for event in &input.events {
                if let egui::Event::Key {
                    key,
                    pressed: down,
                    repeat,
                    ..
                } = event
                {
                    if *repeat {
                        continue;
                    }
                    if let Some(name) = keys::pc_name(*key) {
                        if *down {
                            pressed.push(name.to_string());
                        } else {
                            released.push(name.to_string());
                        }
                    }
                }
            }
        });
        for name in pressed {
            self.pc_down.insert(name);
        }
        for name in released {
            self.pc_down.remove(&name);
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| self.file_menu(ui));
            ui.menu_button("Speed", |ui| {
                if ui
                    .selectable_value(&mut self.unlimited, false, "Real time")
                    .changed()
                {
                    let _ = self.tx.send(Command::Unlimited(false));
                    self.save_settings();
                }
                if ui
                    .selectable_value(&mut self.unlimited, true, "Unlimited")
                    .changed()
                {
                    let _ = self.tx.send(Command::Unlimited(true));
                    self.save_settings();
                }
            });
            ui.menu_button("View", |ui| {
                if ui
                    .selectable_value(&mut self.scale, Scale::One, "1x")
                    .changed()
                {
                    self.save_settings();
                }
                if ui
                    .selectable_value(&mut self.scale, Scale::Two, "2x")
                    .changed()
                {
                    self.save_settings();
                }
                if ui
                    .selectable_value(&mut self.scale, Scale::Fit, "Fit")
                    .changed()
                {
                    self.save_settings();
                }
                if ui.checkbox(&mut self.paused, "Pause").changed() {
                    let _ = self.tx.send(Command::Pause(self.paused));
                }
                if ui
                    .checkbox(&mut self.protect, "Hardware protection")
                    .changed()
                {
                    let _ = self.tx.send(Command::Protect(self.protect));
                    self.save_settings();
                }
            });
            ui.menu_button("Link", |ui| {
                if ui.button("Send file...").clicked() {
                    self.send_file();
                    ui.close();
                }
                if ui.button("Receive file...").clicked() {
                    let _ = self.tx.send(Command::Receive);
                    self.note = "Waiting for the calculator to send".to_string();
                    ui.close();
                }
                if ui.button("Listen on 127.0.0.1:10074").clicked() {
                    let _ = self.tx.send(Command::ListenLink);
                    self.note = "Listening for a virtual link".to_string();
                    ui.close();
                }
                if ui.button("Connect to 127.0.0.1:10074").clicked() {
                    let _ = self.tx.send(Command::ConnectLink);
                    ui.close();
                }
                if ui.button("Probe SilverLink").clicked() {
                    let _ = self.tx.send(Command::ProbeSilver);
                    ui.close();
                }
                let audio = if host::link_audio_compiled() {
                    "Link audio"
                } else {
                    "Link audio (not built)"
                };
                if ui.checkbox(&mut self.link_audio, audio).changed() {
                    let _ = self.tx.send(Command::LinkAudio(self.link_audio));
                }
            });
            ui.menu_button("Debug", |ui| {
                if ui.button("Debugger").clicked() {
                    self.panels.open = !self.panels.open;
                    let _ = self.tx.send(Command::Debug(self.panels.open));
                    ui.close();
                }
                if ui.button("AMS").clicked() {
                    self.ams_open = !self.ams_open;
                    let _ = self.tx.send(Command::Ams(self.ams_open));
                    ui.close();
                }
            });
        });
    }

    fn open_upgrade(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("OS upgrade", &["89u", "9xu", "v2u", "tib"])
            .pick_file()
        else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                let tib = is_tib(&path);
                let _ = self.tx.send(Command::Upgrade(bytes, tib));
                self.note = format!("Installing {}", path.display());
            }
            Err(err) => self.note = err.to_string(),
        }
    }

    fn send_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "TI file",
                &[
                    "89e", "89p", "89g", "89b", "89u", "89k", "89y", "92e", "92p", "92g", "92b",
                    "9xe", "9xp", "9xg", "9xb", "9xu", "9xk", "v2e", "v2p", "v2g", "v2b", "v2u",
                    "v2k", "tig", "tib",
                ],
            )
            .pick_file()
        else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                let _ = self.tx.send(Command::Send(bytes, is_tib(&path)));
                self.note = format!("Sending {}", path.display());
            }
            Err(err) => self.note = err.to_string(),
        }
    }

    fn save_received(&mut self) {
        let bytes = {
            let mut view = lock(&self.shared);
            view.received.take()
        };
        let Some(bytes) = bytes else {
            return;
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("TI variable", &["89g", "9xg", "v2g", "92g"])
            .set_file_name("received.89g")
            .save_file()
        else {
            self.note = "Received a variable and did not save it".to_string();
            return;
        };
        match std::fs::write(&path, bytes) {
            Ok(()) => self.note = format!("Saved {}", path.display()),
            Err(err) => self.note = err.to_string(),
        }
    }

    fn save_lcd(&mut self) {
        let view = self.take_view();
        if view.width == 0 || view.plane.is_empty() {
            self.note = "No screen to save".to_string();
            return;
        }
        let white = self
            .skin
            .as_ref()
            .map(|skin| skin.lcd_white)
            .unwrap_or([0xb0, 0xcc, 0xae]);
        let black = self
            .skin
            .as_ref()
            .map(|skin| skin.lcd_black)
            .unwrap_or([0x22, 0x2e, 0x31]);
        self.save_rgba(
            view.width,
            view.height,
            colorize(&view.plane, white, black, view.contrast),
        );
    }

    fn save_skin(&mut self) {
        let [width, height] = self.composed_size;
        if self.composed.is_empty() {
            self.note = "No skin to save".to_string();
            return;
        }
        self.save_rgba(width, height, self.composed.clone());
    }

    fn save_rgba(&mut self, width: u32, height: u32, rgba: Vec<u8>) {
        let Some(image) = image::RgbaImage::from_raw(width, height, rgba) else {
            self.note = "The screen buffer is the wrong size".to_string();
            return;
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG", &["png"])
            .set_file_name("screen.png")
            .save_file()
        else {
            return;
        };
        self.note = match image.save(&path) {
            Ok(()) => format!("Saved {}", path.display()),
            Err(err) => err.to_string(),
        };
    }

    fn save_state(&mut self) {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self.tx.send(Command::Export(reply_tx)).is_err() {
            return;
        }
        let bytes = match reply_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Ok(bytes)) => bytes,
            Ok(Err(err)) => {
                self.note = err;
                return;
            }
            Err(_) => {
                self.note = "The calculator did not answer".to_string();
                return;
            }
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("tiemu-rs state", &["trstate"])
            .set_file_name("calc.trstate")
            .save_file()
        else {
            return;
        };
        self.note = match std::fs::write(&path, bytes) {
            Ok(()) => format!("Saved {}", path.display()),
            Err(err) => err.to_string(),
        };
    }

    fn load_state(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("tiemu-rs state", &["trstate"])
            .pick_file()
        else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                self.note = format!("Loaded {}", path.display());
                let _ = self.tx.send(Command::Import(bytes));
            }
            Err(err) => self.note = err.to_string(),
        }
    }

    fn save_settings(&self) {
        Settings {
            rom: self.rom_path.clone(),
            scale: self.scale,
            unlimited: self.unlimited,
            protect: self.protect,
        }
        .save();
    }

    fn apply_debug(&mut self, request: debug::Request) {
        if request.step {
            let _ = self.tx.send(Command::Step);
            self.paused = true;
        }
        if request.step_over {
            let _ = self.tx.send(Command::StepOver);
        }
        if request.run {
            self.paused = false;
            let _ = self.tx.send(Command::Run);
        }
        if let (Some(code), Some(access), Some(range)) =
            (request.code, request.access, request.range)
        {
            let _ = self.tx.send(Command::Breaks(code, access, range));
        }
        if let Some(addr) = request.disasm_base {
            self.panels.follow = false;
            let _ = self.tx.send(Command::DisasmBase(addr));
        }
        if let Some(addr) = request.mem_base {
            let _ = self.tx.send(Command::MemBase(addr));
        }
        if let Some(follow) = request.follow {
            let _ = self.tx.send(Command::Follow(follow));
        }
    }
}

impl Desk {
    fn show_ams(&mut self, ctx: &egui::Context, view: &View) {
        if !self.ams_open {
            return;
        }
        let filter = self.ams_filter.to_ascii_lowercase();
        egui::Window::new("ROM calls").show(ctx, |ui| {
            ui.text_edit_singleline(&mut self.ams_filter);
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .show(ui, |ui| {
                    let mut shown = 0;
                    for (id, name) in host::romcalls() {
                        let label = host::romcall_name(*id).unwrap_or(name.as_str());
                        if !filter.is_empty() && !label.to_ascii_lowercase().contains(&filter) {
                            continue;
                        }
                        match view.call_addrs.iter().find(|(call, _)| call == id) {
                            Some((_, addr)) => ui.label(format!("{id:03X} {label} {addr:06X}")),
                            None => ui.label(format!("{id:03X} {label}")),
                        };
                        shown += 1;
                        if shown == 40 {
                            break;
                        }
                    }
                    if shown == 0 {
                        ui.label("No ROM call matches");
                    }
                });
        });
        egui::Window::new("Heap").show(ctx, |ui| {
            ui.label(&view.heap_note);
            if view.heap.is_empty() {
                ui.label("No handles");
            }
            for (handle, addr) in &view.heap {
                ui.label(format!("{handle:04X} {addr:06X}"));
            }
        });
    }
}

impl eframe::App for Desk {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.save_received();
        let view = self.take_view();
        if view.debug_paused {
            self.paused = true;
        }
        self.compose(&view);
        self.read_keyboard(ui);
        self.menu(ui);
        self.draw_screen(ui);
        self.sync_keys();
        ui.label(self.status_line(&view));
        if let Some(snap) = &view.snap {
            let request = debug::show(ui.ctx(), &mut self.panels, snap);
            self.apply_debug(request);
        }
        self.show_ams(ui.ctx(), &view);
    }
}

struct HostIo {
    control_rx: Receiver<host::ControlLine>,
    control_status: Receiver<String>,
    gdb_rx: Receiver<host::GdbLine>,
    gdb_status: Receiver<String>,
    link_tx: Sender<TcpStream>,
    link_rx: Receiver<TcpStream>,
    link_stream: Option<TcpStream>,
    listening: bool,
    taps: VecDeque<Key>,
    held: Option<Key>,
    audio: bool,
    ams: bool,
}

fn emulate(rx: Receiver<Command>, shared: Arc<Mutex<View>>) {
    let (control_tx, control_rx) = mpsc::channel();
    let (gdb_tx, gdb_rx) = mpsc::channel();
    let (link_tx, link_rx) = mpsc::channel();
    let mut host_io = HostIo {
        control_status: host::spawn_control(control_tx),
        gdb_status: host::spawn_gdb(gdb_tx),
        control_rx,
        gdb_rx,
        link_tx,
        link_rx,
        link_stream: None,
        listening: false,
        taps: VecDeque::new(),
        held: None,
        audio: false,
        ams: false,
    };
    let mut machine = None;
    let mut cpu = None;
    let mut paused = false;
    let mut unlimited = false;
    let mut protect = true;
    let mut transfer: Option<tilink::Transfer> = None;
    let mut quiet = 0u32;
    let mut debug_open = false;
    let mut follow = true;
    let mut disasm_base = 0u32;
    let mut mem_base = 0u32;
    let mut oneshot: Option<(u32, bool)> = None;
    loop {
        let started = Instant::now();
        let mut open = false;
        loop {
            match rx.try_recv() {
                Ok(Command::Open(bytes)) => {
                    open = true;
                    load_rom(&bytes, protect, &mut machine, &mut cpu, &shared);
                    if host_io.ams {
                        if let Some(current) = machine.as_ref() {
                            publish_ams(&shared, current);
                        }
                    }
                }
                Ok(Command::Reset) => {
                    if let (Some(machine), Some(cpu)) = (machine.as_mut(), cpu.as_mut()) {
                        if let Err(err) = ti68k::reset_cpu(machine, cpu) {
                            publish_message(&shared, image_error(err));
                        }
                    }
                }
                Ok(Command::Pause(value)) => paused = value,
                Ok(Command::Unlimited(value)) => unlimited = value,
                Ok(Command::Protect(value)) => {
                    protect = value;
                    if let Some(machine) = machine.as_mut() {
                        machine.set_protection_enabled(value);
                    }
                }
                Ok(Command::Keys(changes)) => {
                    if let Some(machine) = machine.as_mut() {
                        for (key, down) in changes {
                            machine.set_key(key, down);
                        }
                    }
                }
                Ok(Command::Export(reply)) => {
                    let result = match (machine.as_ref(), cpu.as_ref()) {
                        (Some(machine), Some(cpu)) => Ok(ti68k::save_state(machine, cpu)),
                        _ => Err("Open a ROM before saving".to_string()),
                    };
                    let _ = reply.send(result);
                }
                Ok(Command::Import(bytes)) => match ti68k::load_state(&bytes) {
                    Ok((next, next_cpu)) => {
                        let model = next.layout().model;
                        {
                            let mut view = lock(&shared);
                            view.model = Some(model);
                            view.message = model_name(model).to_string();
                        }
                        machine = Some(next);
                        cpu = Some(next_cpu);
                    }
                    Err(err) => publish_message(&shared, state_error(err)),
                },
                Ok(Command::Send(bytes, tib)) => match machine.as_ref() {
                    Some(current) => match read_document(&bytes, tib) {
                        Ok(doc) => {
                            match tilink::Transfer::send(file_model(current.layout().model), &doc) {
                                Ok(next) => {
                                    transfer = Some(next);
                                    quiet = 0;
                                }
                                Err(err) => publish_message(&shared, link_error(err)),
                            }
                        }
                        Err(err) => publish_message(&shared, file_error(err)),
                    },
                    None => publish_message(&shared, "Open a ROM before sending".to_string()),
                },
                Ok(Command::Upgrade(bytes, tib)) => match machine.as_mut() {
                    Some(current) => match read_document(&bytes, tib).and_then(|doc| {
                        tifiles::os_image(&doc)
                            .map(|image| image.to_vec())
                            .ok_or(tifiles::FileError::Empty)
                    }) {
                        Ok(image) => {
                            if current.install_upgrade(&image) {
                                if let Some(cpu) = cpu.as_mut() {
                                    if let Err(err) = ti68k::reset_cpu(current, cpu) {
                                        publish_message(&shared, image_error(err));
                                    } else {
                                        publish_message(
                                            &shared,
                                            "Installed the OS upgrade".to_string(),
                                        );
                                    }
                                }
                            } else {
                                publish_message(
                                    &shared,
                                    "The upgrade does not fit in the ROM".to_string(),
                                );
                            }
                        }
                        Err(err) => publish_message(&shared, file_error(err)),
                    },
                    None => publish_message(
                        &shared,
                        "Open a ROM before installing an upgrade".to_string(),
                    ),
                },
                Ok(Command::Receive) => match machine.as_ref() {
                    Some(current) => {
                        transfer = Some(tilink::Transfer::receive(file_model(
                            current.layout().model,
                        )));
                        quiet = 0;
                    }
                    None => publish_message(&shared, "Open a ROM before receiving".to_string()),
                },
                Ok(Command::Debug(open)) => debug_open = open,
                Ok(Command::Step) => {
                    paused = true;
                    if let (Some(machine), Some(cpu)) = (machine.as_mut(), cpu.as_mut()) {
                        ti68k::run_one(machine, cpu);
                    }
                }
                Ok(Command::StepOver) => {
                    if let (Some(machine), Some(cpu)) = (machine.as_mut(), cpu.as_mut()) {
                        step_over(machine, cpu, &mut paused, &mut oneshot);
                    }
                }
                Ok(Command::Run) => paused = false,
                Ok(Command::Breaks(code, access, range)) => {
                    if let Some(machine) = machine.as_mut() {
                        machine.set_code_breaks(code);
                        machine.set_access_breaks(access);
                        machine.set_range_break(range);
                    }
                }
                Ok(Command::DisasmBase(addr)) => {
                    follow = false;
                    disasm_base = addr;
                }
                Ok(Command::MemBase(addr)) => mem_base = addr,
                Ok(Command::Follow(value)) => follow = value,
                Ok(Command::ListenLink) => match host::spawn_link_listener(host_io.link_tx.clone())
                {
                    Ok(()) => {
                        host_io.listening = true;
                        publish_message(
                            &shared,
                            "Virtual link listening on 127.0.0.1:10074".to_string(),
                        );
                    }
                    Err(err) => publish_message(&shared, err),
                },
                Ok(Command::ConnectLink) => match host::connect_link("127.0.0.1:10074") {
                    Ok(stream) => {
                        host_io.link_stream = Some(stream);
                        publish_message(&shared, "Connected the virtual link".to_string());
                    }
                    Err(err) => publish_message(&shared, err),
                },
                Ok(Command::ProbeSilver) => {
                    publish_message(&shared, host::probe_silverlink().unwrap_or_else(|err| err));
                }
                Ok(Command::LinkAudio(enabled)) => {
                    if enabled {
                        match host::start_link_audio() {
                            Ok(()) => host_io.audio = true,
                            Err(err) => {
                                host_io.audio = false;
                                publish_message(&shared, err);
                            }
                        }
                    } else {
                        host_io.audio = false;
                    }
                }
                Ok(Command::Ams(open)) => {
                    host_io.ams = open;
                    if let Some(current) = machine.as_ref() {
                        publish_ams(&shared, current);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        service_host(&mut host_io, &mut machine, &mut cpu, &shared, &mut paused);
        if let (Some(machine), Some(cpu)) = (machine.as_mut(), cpu.as_mut()) {
            let status = transfer.as_mut().map(|active| {
                let mut port = LinkPort { machine };
                active.poll(&mut port)
            });
            match status {
                Some(tilink::Status::Done(bytes)) => {
                    if bytes.is_empty() {
                        publish_message(&shared, "Sent the file".to_string());
                    } else {
                        let mut view = lock(&shared);
                        view.received = Some(bytes);
                        view.message = "Received a variable".to_string();
                    }
                    transfer = None;
                }
                Some(tilink::Status::Failed(err)) => {
                    publish_message(&shared, link_error(err));
                    transfer = None;
                }
                Some(tilink::Status::Running) => quiet = 0,
                Some(tilink::Status::Idle) => {
                    quiet += 1;
                    if quiet > 400 {
                        publish_message(
                            &shared,
                            "The calculator did not answer the link".to_string(),
                        );
                        transfer = None;
                    }
                }
                None => {}
            }
            exchange_link(&mut host_io, machine, transfer.is_some());
            press_tap(&mut host_io, machine);
            if !paused || transfer.is_some() {
                let budget = machine.hardware().clocks().cycles_per_slice;
                let elapsed = ti68k::run_slice(machine, cpu);
                if elapsed < budget {
                    paused = true;
                    clear_oneshot(machine, cpu.pc(), &mut oneshot);
                    publish_message(&shared, format!("Stopped at {:06x}", cpu.pc()));
                }
            }
            release_tap(&mut host_io, machine);
            if host_io.audio {
                let (d0, d1) = machine.link_wires();
                lock(&shared).tone = host::link_sample(d0, d1);
            } else {
                lock(&shared).tone = 0;
            }
            if host_io.ams {
                let (note, blocks) = refresh_heap(machine);
                let mut view = lock(&shared);
                view.heap_note = note;
                view.heap = blocks;
            }
            publish_plane(&shared, machine);
            let base = if follow { cpu.pc() } else { disasm_base };
            publish_debug(&shared, machine, cpu, debug_open, base, mem_base, paused);
        }
        let idle = paused || cpu.is_none() || !unlimited;
        if idle && !open {
            let slice = Duration::from_millis(30);
            if let Some(rest) = slice.checked_sub(started.elapsed()) {
                thread::sleep(rest);
            }
        }
    }
}

fn service_host(
    io: &mut HostIo,
    machine: &mut Option<ti68k::Machine>,
    cpu: &mut Option<m68k::Core>,
    shared: &Arc<Mutex<View>>,
    paused: &mut bool,
) {
    if let Ok(note) = io.control_status.try_recv() {
        if note.contains("did not bind") {
            publish_message(shared, note);
        }
    }
    if let Ok(note) = io.gdb_status.try_recv() {
        if note.contains("did not bind") {
            publish_message(shared, note);
        }
    }
    while let Ok(request) = io.control_rx.try_recv() {
        let reply = control_reply(&request.line, machine, &mut io.taps);
        let _ = request.reply.send(reply);
    }
    while let Ok(request) = io.gdb_rx.try_recv() {
        let reply = gdb_reply(request.command, machine, cpu, paused);
        let _ = request.reply.send(reply);
    }
    if let Ok(stream) = io.link_rx.try_recv() {
        io.link_stream = Some(stream);
        publish_message(shared, "A virtual link client connected".to_string());
    }
}

fn control_reply(
    line: &str,
    machine: &mut Option<ti68k::Machine>,
    taps: &mut VecDeque<Key>,
) -> String {
    let parsed = host::parse_control(line);
    if machine.is_none() && !matches!(parsed, Ok(host::Control::Ping)) {
        return "ERR no image\n".to_string();
    }
    match parsed {
        Err(err) => host::control_error(err),
        Ok(host::Control::Ping) => "OK\n".to_string(),
        Ok(host::Control::Key { name, down, tap }) => {
            let Some(current) = machine.as_mut() else {
                return "ERR no image\n".to_string();
            };
            let Some(key) = host::lookup_key(&name) else {
                return "ERR unknown key\n".to_string();
            };
            if tap {
                taps.push_back(key);
            } else {
                current.set_key(key, down);
            }
            "OK\n".to_string()
        }
        Ok(host::Control::Type(text)) => {
            if text.is_empty() {
                return "ERR type failed\n".to_string();
            }
            let mut keys = Vec::new();
            for ch in text.chars() {
                let Some(key) = host::lookup_key(&ch.to_string()) else {
                    return "ERR type failed\n".to_string();
                };
                keys.push(key);
            }
            taps.extend(keys);
            "OK\n".to_string()
        }
        Ok(host::Control::Screenshot(path)) => {
            let Some(current) = machine.as_mut() else {
                return "ERR no image\n".to_string();
            };
            save_control_png(current, &path)
        }
    }
}

fn save_control_png(machine: &mut ti68k::Machine, path: &str) -> String {
    let (width, height) = machine.lcd_size();
    if width == 0 || height == 0 {
        return "ERR no lcd\n".to_string();
    }
    let rgba = colorize(
        &machine.lcd_frame(),
        [0xb0, 0xcc, 0xae],
        [0x22, 0x2e, 0x31],
        machine.contrast(),
    );
    let Some(image) = image::RgbaImage::from_raw(u32::from(width), u32::from(height), rgba) else {
        return "ERR save failed\n".to_string();
    };
    match image.save(path) {
        Ok(()) => "OK\n".to_string(),
        Err(_) => "ERR save failed\n".to_string(),
    }
}

fn gdb_reply(
    command: host::Gdb,
    machine: &mut Option<ti68k::Machine>,
    cpu: &mut Option<m68k::Core>,
    paused: &mut bool,
) -> String {
    match command {
        host::Gdb::Status => "S05".to_string(),
        host::Gdb::Supported => "PacketSize=100".to_string(),
        host::Gdb::Registers => match cpu.as_ref() {
            Some(cpu) => host::gdb_registers(&cpu.d, &cpu.a, cpu.sr, cpu.pc()),
            None => "E01".to_string(),
        },
        host::Gdb::Memory { addr, len } => match machine.as_ref() {
            Some(current) => {
                let bytes: Vec<u8> = (0..len.min(64))
                    .map(|index| current.peek(addr.wrapping_add(index as u32)))
                    .collect();
                host::gdb_memory(&bytes)
            }
            None => "E01".to_string(),
        },
        host::Gdb::Step => {
            *paused = true;
            if let (Some(current), Some(cpu)) = (machine.as_mut(), cpu.as_mut()) {
                ti68k::run_one(current, cpu);
                "S05".to_string()
            } else {
                "E01".to_string()
            }
        }
        host::Gdb::Continue => {
            *paused = false;
            "OK".to_string()
        }
        host::Gdb::Other(_) => String::new(),
    }
}

fn exchange_link(io: &mut HostIo, machine: &mut ti68k::Machine, transfer_busy: bool) {
    if transfer_busy {
        return;
    }
    let Some(stream) = io.link_stream.as_mut() else {
        return;
    };
    for byte in host::read_ready(stream, 64) {
        machine.push_rx(byte);
    }
    let mut out = Vec::new();
    while out.len() < 64 {
        let Some(byte) = machine.pop_tx() else {
            break;
        };
        out.push(byte);
    }
    if !out.is_empty() {
        host::write_all_nonblocking(stream, &host::encode_link(&out, false));
    }
}

fn press_tap(io: &mut HostIo, machine: &mut ti68k::Machine) {
    if io.held.is_some() {
        return;
    }
    let Some(key) = io.taps.pop_front() else {
        return;
    };
    machine.set_key(key, true);
    io.held = Some(key);
}

fn release_tap(io: &mut HostIo, machine: &mut ti68k::Machine) {
    let Some(key) = io.held.take() else {
        return;
    };
    machine.set_key(key, false);
}

fn publish_ams(shared: &Arc<Mutex<View>>, machine: &ti68k::Machine) {
    let mut addrs = Vec::new();
    for (id, _) in host::romcalls() {
        if let Some(addr) = host::romcall_address(machine.rom(), u32::from(*id)) {
            addrs.push((*id, addr));
        }
    }
    let (note, blocks) = refresh_heap(machine);
    let mut view = lock(shared);
    view.call_addrs = addrs;
    view.heap_note = note;
    view.heap = blocks;
}

fn refresh_heap(machine: &ti68k::Machine) -> (String, Vec<(u16, u32)>) {
    let Some(table) = host::heap_table(machine.rom()) else {
        return ("Heap table is unavailable".to_string(), Vec::new());
    };
    let blocks = host::heap_blocks(table, |addr| peek_long(machine, addr));
    (format!("Heap table at {table:06x}"), blocks)
}

fn peek_long(machine: &ti68k::Machine, addr: u32) -> u32 {
    let bytes = [
        machine.peek(addr),
        machine.peek(addr.wrapping_add(1)),
        machine.peek(addr.wrapping_add(2)),
        machine.peek(addr.wrapping_add(3)),
    ];
    u32::from_be_bytes(bytes)
}

fn load_rom(
    bytes: &[u8],
    protect: bool,
    machine: &mut Option<ti68k::Machine>,
    cpu: &mut Option<m68k::Core>,
    shared: &Arc<Mutex<View>>,
) {
    match ti68k::load(bytes) {
        Ok(mut loaded) => {
            let mut core = m68k::Core::new();
            match ti68k::reset_cpu(&mut loaded.machine, &mut core) {
                Ok(()) => {
                    loaded.machine.set_protection_enabled(protect);
                    let model = loaded.machine.layout().model;
                    let version = loaded.version.clone();
                    *machine = Some(loaded.machine);
                    *cpu = Some(core);
                    let mut view = lock(shared);
                    view.model = Some(model);
                    view.message = format!("{} {}", model_name(model), version);
                    view.version = version;
                }
                Err(err) => publish_message(shared, image_error(err)),
            }
        }
        Err(err) => publish_message(shared, image_error(err)),
    }
}

fn publish_plane(shared: &Arc<Mutex<View>>, machine: &mut ti68k::Machine) {
    let (width, height) = machine.lcd_size();
    let plane = machine.lcd_frame();
    let contrast = machine.contrast();
    let mut view = lock(shared);
    view.width = u32::from(width);
    view.height = u32::from(height);
    view.plane = plane;
    view.contrast = contrast;
}

fn publish_message(shared: &Arc<Mutex<View>>, message: String) {
    lock(shared).message = message;
}

fn lock(shared: &Arc<Mutex<View>>) -> std::sync::MutexGuard<'_, View> {
    shared.lock().unwrap_or_else(|err| err.into_inner())
}

struct LinkPort<'a> {
    machine: &'a mut ti68k::Machine,
}

impl tilink::Port for LinkPort<'_> {
    fn write(&mut self, byte: u8) {
        self.machine.push_rx(byte);
    }

    fn read(&mut self) -> Option<u8> {
        self.machine.pop_tx()
    }
}

fn is_tib(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("tib"))
}

fn read_document(bytes: &[u8], tib: bool) -> Result<tifiles::Document, tifiles::FileError> {
    if tib {
        tifiles::parse_tib(bytes)
    } else {
        tifiles::parse(bytes)
    }
}

fn file_model(model: Model) -> tifiles::Model {
    match model {
        Model::Ti89 => tifiles::Model::Ti89,
        Model::Ti89t => tifiles::Model::Ti89t,
        Model::Ti92 => tifiles::Model::Ti92,
        Model::Ti92p => tifiles::Model::Ti92p,
        Model::V200 => tifiles::Model::V200,
    }
}

fn file_error(err: tifiles::FileError) -> String {
    match err {
        tifiles::FileError::Truncated => "The TI file is truncated".to_string(),
        tifiles::FileError::BadSignature => {
            "The TI file is not a 68k variable or upgrade".to_string()
        }
        tifiles::FileError::Checksum => "The TI file checksum did not match".to_string(),
        tifiles::FileError::TooLarge => "The TI file is too large".to_string(),
        tifiles::FileError::Empty => "The TI file has nothing to send".to_string(),
        tifiles::FileError::Compressed => "A compressed group file is not supported".to_string(),
    }
}

fn link_error(err: tilink::LinkError) -> String {
    match err {
        tilink::LinkError::Timeout => "The calculator did not answer the link".to_string(),
        tilink::LinkError::Rejected(_) => "The calculator rejected the transfer".to_string(),
        tilink::LinkError::Unexpected(_) => {
            "The calculator sent an unexpected link packet".to_string()
        }
        tilink::LinkError::Checksum => "The link checksum did not match".to_string(),
        tilink::LinkError::TooLarge => "The variable is larger than one link packet".to_string(),
        tilink::LinkError::Empty => "The file has nothing to send".to_string(),
    }
}

fn step_over(
    machine: &mut ti68k::Machine,
    cpu: &mut m68k::Core,
    paused: &mut bool,
    oneshot: &mut Option<(u32, bool)>,
) {
    let pc = cpu.pc();
    let insn = m68k::disassemble(pc, &mut |addr| peek_word(machine, addr));
    let call = insn.text.starts_with("jsr") || insn.text.starts_with("bsr");
    if !call {
        ti68k::run_one(machine, cpu);
        *paused = true;
        return;
    }
    let next = pc.wrapping_add(insn.words.saturating_mul(2)) & 0x00ff_fffe;
    let owned = !machine.code_breaks().contains(&next);
    if owned {
        let mut breaks = machine.code_breaks().to_vec();
        breaks.push(next);
        machine.set_code_breaks(breaks);
    }
    *oneshot = Some((next, owned));
    *paused = false;
}

fn clear_oneshot(machine: &mut ti68k::Machine, pc: u32, oneshot: &mut Option<(u32, bool)>) {
    let Some((addr, owned)) = *oneshot else {
        return;
    };
    if pc != addr {
        return;
    }
    if owned {
        let breaks = machine
            .code_breaks()
            .iter()
            .copied()
            .filter(|item| *item != addr)
            .collect();
        machine.set_code_breaks(breaks);
    }
    *oneshot = None;
}

fn publish_debug(
    shared: &Arc<Mutex<View>>,
    machine: &ti68k::Machine,
    cpu: &m68k::Core,
    open: bool,
    disasm_base: u32,
    mem_base: u32,
    paused: bool,
) {
    let mut view = lock(shared);
    view.debug_paused = paused;
    view.snap = open.then(|| debug::snapshot(machine, cpu, disasm_base, mem_base));
}

fn peek_word(machine: &ti68k::Machine, addr: u32) -> u16 {
    let hi = u16::from(machine.peek(addr));
    let lo = u16::from(machine.peek(addr.wrapping_add(1)));
    (hi << 8) | lo
}

fn state_error(err: ti68k::StateError) -> String {
    match err {
        ti68k::StateError::MissingFlash => "State file has no flash image".to_string(),
        ti68k::StateError::Truncated => "State file is truncated".to_string(),
        ti68k::StateError::BadMagic => "State file is not a tiemu-rs save".to_string(),
        ti68k::StateError::BadVersion => "State file version is not supported".to_string(),
        ti68k::StateError::BadModel => "State file has an unknown calculator".to_string(),
        ti68k::StateError::TooLarge => "State file is too large".to_string(),
    }
}

fn image_error(err: ti68k::ImageError) -> String {
    match err {
        ti68k::ImageError::TooSmall => "ROM image is too small".to_string(),
        ti68k::ImageError::TooLarge => "ROM image is too large".to_string(),
        ti68k::ImageError::BadImage => "ROM image is not a recognized calculator".to_string(),
        ti68k::ImageError::NoResetVector => "ROM image has no reset vector".to_string(),
    }
}

fn model_name(model: Model) -> &'static str {
    match model {
        Model::Ti89 => "TI-89",
        Model::Ti89t => "TI-89 Titanium",
        Model::Ti92 => "TI-92",
        Model::Ti92p => "TI-92 Plus",
        Model::V200 => "V200",
    }
}

fn files_for(model: Model) -> (&'static str, &'static str) {
    match model {
        Model::Ti89 => ("ti89.skn", "ti89.map"),
        Model::Ti89t => ("ti89t.skn", "ti89.map"),
        Model::Ti92 | Model::Ti92p => ("ti92.skn", "ti92.map"),
        Model::V200 => ("v200plt.skn", "ti92.map"),
    }
}

fn find_file(name: &str) -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("TIEMU_RS_SKIN_DIR") {
        dirs.push(PathBuf::from(dir));
    }
    dirs.push(PathBuf::from("skins"));
    dirs.push(PathBuf::from("../skins"));
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../skins"));
    dirs.into_iter()
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

fn fitted_size(scale: Scale, available: egui::Vec2, width: f32, height: f32) -> egui::Vec2 {
    match scale {
        Scale::One => egui::vec2(width, height),
        Scale::Two => egui::vec2(width * 2.0, height * 2.0),
        Scale::Fit => {
            let aspect = width / height.max(1.0);
            if available.x / available.y.max(1.0) > aspect {
                egui::vec2(available.y * aspect, available.y)
            } else {
                egui::vec2(available.x, available.x / aspect)
            }
        }
    }
}

fn colorize(plane: &[u8], white: [u8; 3], black: [u8; 3], contrast: u8) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(plane.len() * 4);
    for pixel in plane {
        let color = skin::shade(*pixel, contrast, white, black);
        rgba.extend_from_slice(&[color[0], color[1], color[2], 255]);
    }
    rgba
}

fn key_from_index(index: usize) -> Key {
    match index {
        0 => Key::Down,
        1 => Key::Right,
        2 => Key::Up,
        3 => Key::Left,
        4 => Key::Hand,
        5 => Key::Shift,
        6 => Key::Diamond,
        7 => Key::Second,
        8 => Key::D3,
        9 => Key::D2,
        10 => Key::D1,
        11 => Key::F8,
        12 => Key::W,
        13 => Key::S,
        14 => Key::Z,
        15 => Key::D6,
        16 => Key::D5,
        17 => Key::D4,
        18 => Key::F3,
        19 => Key::E,
        20 => Key::D,
        21 => Key::X,
        22 => Key::D9,
        23 => Key::D8,
        24 => Key::D7,
        25 => Key::F7,
        26 => Key::R,
        27 => Key::F,
        28 => Key::C,
        29 => Key::Store,
        30 => Key::Comma,
        31 => Key::RParen,
        32 => Key::LParen,
        33 => Key::F2,
        34 => Key::T,
        35 => Key::G,
        36 => Key::V,
        37 => Key::Space,
        38 => Key::Tan,
        39 => Key::Cos,
        40 => Key::Sin,
        41 => Key::F6,
        42 => Key::Y,
        43 => Key::H,
        44 => Key::B,
        45 => Key::Divide,
        46 => Key::P,
        47 => Key::Enter2,
        48 => Key::Ln,
        49 => Key::F1,
        50 => Key::U,
        51 => Key::J,
        52 => Key::N,
        53 => Key::Power,
        54 => Key::Multiply,
        55 => Key::Apps,
        56 => Key::Clear,
        57 => Key::F5,
        58 => Key::I,
        59 => Key::K,
        60 => Key::M,
        61 => Key::Equals,
        62 => Key::Nu,
        63 => Key::Escape,
        64 => Key::Mode,
        65 => Key::Plus,
        66 => Key::O,
        67 => Key::L,
        68 => Key::Theta,
        69 => Key::Backspace,
        70 => Key::Negate,
        71 => Key::Period,
        72 => Key::D0,
        73 => Key::F4,
        74 => Key::Q,
        75 => Key::A,
        76 => Key::Enter1,
        77 => Key::Minus,
        78 => Key::On,
        79 => Key::Alpha,
        80 => Key::Ee,
        81 => Key::Catalog,
        82 => Key::Home,
        83 => Key::Pipe,
        _ => Key::Void,
    }
}

struct Settings {
    rom: Option<PathBuf>,
    scale: Scale,
    unlimited: bool,
    protect: bool,
}

impl Settings {
    fn load() -> Self {
        let mut settings = Self {
            rom: None,
            scale: Scale::Fit,
            unlimited: false,
            protect: true,
        };
        let Ok(text) = std::fs::read_to_string(config_path()) else {
            return settings;
        };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key {
                "rom" if !value.is_empty() => settings.rom = Some(PathBuf::from(value)),
                "scale" => settings.scale = scale_from(value),
                "speed" => settings.unlimited = value == "unlimited",
                "protect" => settings.protect = value != "0",
                _ => {}
            }
        }
        settings
    }

    fn save(&self) {
        let path = config_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let rom = self
            .rom
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        let scale = match self.scale {
            Scale::One => "1",
            Scale::Two => "2",
            Scale::Fit => "fit",
        };
        let speed = if self.unlimited {
            "unlimited"
        } else {
            "realtime"
        };
        let protect = if self.protect { "1" } else { "0" };
        let text = format!(
            "rom={rom}\nscale={scale}\nspeed={speed}\nprotect={protect}\nskin=\nlink=internal\n"
        );
        let _ = std::fs::write(path, text);
    }
}

fn scale_from(value: &str) -> Scale {
    match value {
        "1" => Scale::One,
        "2" => Scale::Two,
        _ => Scale::Fit,
    }
}

fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("tiemu-rs").join("config.txt")
}

#[cfg(test)]
mod tests {
    use super::key_from_index;
    use ti68k::Key;

    #[test]
    fn key_index_round_trips() {
        for key in [Key::Down, Key::Enter1, Key::On, Key::Alpha, Key::Void] {
            assert_eq!(key_from_index(key as usize), key);
        }
    }
}
