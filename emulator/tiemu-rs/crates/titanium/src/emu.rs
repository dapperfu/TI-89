//! A running calculator: pacing, key queue, link transfers, rewind, and saves.

use std::collections::VecDeque;

use m68k::Core;
use ti68k::{Hardware, Key, Machine, Model};
use tilink::{LinkError, Port, Status, Transfer};

use crate::typing;

/// PedroM 0.81, the GPL operating system distributed with TiEmu. AMS is never bundled.
const PEDROM: &[u8] = include_bytes!("../../../../pedrom/pedrom89ti.tib");

pub const LCD_W: usize = 160;
pub const LCD_H: usize = 100;

/// Emulated milliseconds a key is held, and left up, so that every OS scan sees it.
/// AMS drops about one tap in a thousand at 40 and none at 50; this leaves some margin.
const KEY_DOWN_MS: u32 = 60;
const KEY_UP_MS: u32 = 60;
const REWIND_EVERY_MS: u32 = 1000;
const REWIND_DEPTH: usize = 60;
/// Give up on a link transfer after this much emulated silence.
const LINK_TIMEOUT_MS: u32 = 15_000;

enum Step {
    Press(Key),
    Release(Key),
    Wait(u32),
}

struct LinkPort<'a>(&'a mut Machine);

impl Port for LinkPort<'_> {
    fn write(&mut self, byte: u8) {
        self.0.push_rx(byte);
    }

    fn read(&mut self) -> Option<u8> {
        self.0.pop_tx()
    }
}

/// AMS starts in about 8 seconds.
const STUCK_MS: u32 = 15_000;

/// AMS refuses to overwrite a variable that is in the archive.
const IN_ARCHIVE: u8 = 5;

/// After a refusal AMS misses a request that comes at once. 20 ms was enough in tests.
const REFUSAL_REST_MS: u32 = 200;

/// Outcome of a link transfer.
pub enum LinkEvent {
    Sent(String),
    /// An archived variable of this name exists, so the calculator kept that one.
    Kept(String),
    Received(Vec<u8>),
    Failed(String),
}

struct Link {
    transfer: Transfer,
    name: String,
    quiet_ms: u32,
    receiving: bool,
}

pub struct Emu {
    pub machine: Machine,
    pub cpu: Core,
    pub os_version: String,
    pub is_pedrom: bool,
    pub paused: bool,
    steps: VecDeque<Step>,
    wait_ms: u32,
    /// How many holders each key has: pointer, keyboard, and the typing queue may overlap.
    held: Vec<(Key, u32)>,
    /// Keys released before the calculator could have seen them, and when to let go.
    lingering: Vec<(Key, u32)>,
    pressed_at: Vec<(Key, u32)>,
    now_ms: u32,
    /// Climbs while the processor sleeps and drops quickly while it works. An OS that waits for
    /// keys still wakes for its timers, so a plain count of sleeping milliseconds would not do.
    idle_ms: u32,
    /// How long it has been since the calculator last waited for input.
    busy_ms: u32,
    carry: f64,
    link: Option<Link>,
    outbox: VecDeque<(tifiles::Document, String)>,
    /// Leave the link alone for this long.
    link_rest_ms: u32,
    pub events: Vec<LinkEvent>,
    rewind: VecDeque<(u64, Vec<u8>)>,
    rewind_ms: u32,
    /// Set whenever something worth saving may have happened.
    pub dirty: bool,
    pub frame: Vec<u8>,
    history: VecDeque<Vec<u8>>,
}

impl Emu {
    /// A calculator running the bundled PedroM.
    pub fn pedrom() -> Self {
        let image = ti68k::from_upgrade(PEDROM, Model::Ti89t, Hardware::Hw3)
            .expect("bundled PedroM image");
        Self::start(image).expect("bundled PedroM boots")
    }

    /// Boot an OS upgrade (`.89u`, `.tib`), a ROM dump, or a TiEmu image.
    pub fn from_file(bytes: &[u8]) -> Result<Self, String> {
        let image = if bytes.starts_with(b"**TIFL**") {
            let doc = tifiles::parse(bytes).map_err(|e| format!("Unreadable OS file: {e:?}"))?;
            if let tifiles::Document::Flash { model, .. } = &doc {
                if *model != tifiles::Model::Ti89t && !is_titanium(&doc) {
                    return Err("This OS is for a different model, not the TI-89 Titanium.".into());
                }
            }
            let os = tifiles::os_image(&doc)
                .ok_or("This file holds an application, not an operating system.")?;
            ti68k::from_upgrade(os, Model::Ti89t, Hardware::Hw3)
        } else if bytes.starts_with(b"TiEmu img") || bytes.len() >= 0x20_0000 {
            ti68k::load(bytes)
        } else if bytes.get(8) == Some(&9) {
            ti68k::from_upgrade(bytes, Model::Ti89t, Hardware::Hw3)
        } else {
            return Err("Not a TI-89 Titanium OS, ROM dump, or TiEmu image.".into());
        };
        let image = image.map_err(|e| format!("Unusable image: {e:?}"))?;
        if image.machine.layout().model != Model::Ti89t {
            return Err("This image is for a different model, not the TI-89 Titanium.".into());
        }
        Self::start(image)
    }

    fn start(image: ti68k::LoadedImage) -> Result<Self, String> {
        let mut machine = image.machine;
        let mut cpu = Core::new();
        ti68k::reset_cpu(&mut machine, &mut cpu).map_err(|e| format!("Cannot boot: {e:?}"))?;
        Ok(Self::wrap(machine, cpu))
    }

    fn wrap(machine: Machine, cpu: Core) -> Self {
        let mut emu = Self {
            os_version: String::new(),
            is_pedrom: false,
            machine,
            cpu,
            paused: false,
            steps: VecDeque::new(),
            wait_ms: 0,
            held: Vec::new(),
            lingering: Vec::new(),
            pressed_at: Vec::new(),
            now_ms: 0,
            idle_ms: 0,
            busy_ms: 0,
            carry: 0.0,
            link: None,
            outbox: VecDeque::new(),
            link_rest_ms: 0,
            events: Vec::new(),
            rewind: VecDeque::new(),
            rewind_ms: 0,
            dirty: true,
            frame: vec![0; LCD_W * LCD_H],
            history: VecDeque::new(),
        };
        emu.identify();
        emu
    }

    fn identify(&mut self) {
        let rom = self.machine.rom();
        self.is_pedrom = rom.windows(6).take(0x4_0000).any(|w| w == b"PedroM");
        self.os_version = if self.is_pedrom {
            "PedroM 0.81".into()
        } else {
            format!("AMS {}", ti68k::os_version(rom))
        };
    }

    // ---- Time ----

    pub fn cycles_per_ms(&self) -> u32 {
        self.machine.hardware().clocks().cpu_hz / 1000
    }

    /// Run `ms` of calculator time, a millisecond at a time so queued keys keep their rhythm.
    pub fn run_ms(&mut self, ms: f64) {
        if self.paused {
            return;
        }
        self.carry += ms;
        while self.carry >= 1.0 {
            self.carry -= 1.0;
            self.tick_ms();
        }
    }

    fn tick_ms(&mut self) {
        self.now_ms = self.now_ms.wrapping_add(1);
        self.pump_keys();
        self.pump_link();
        if !self.cpu.stopped {
            self.dirty = true;
        }
        let cycles = self.cycles_per_ms();
        ti68k::run_cycles(&mut self.machine, &mut self.cpu, cycles);
        self.idle_ms = if self.cpu.stopped {
            (self.idle_ms + 1).min(1000)
        } else {
            self.idle_ms.saturating_sub(20)
        };
        self.busy_ms = if self.idle() { 0 } else { self.busy_ms.saturating_add(1) };
        self.rewind_ms += 1;
        if self.rewind_ms >= REWIND_EVERY_MS {
            self.rewind_ms = 0;
            self.remember();
        }
    }

    /// The calculator has been waiting for input for a while and nothing else is going on.
    pub fn idle(&self) -> bool {
        self.idle_ms >= 500 && self.link.is_none() && self.outbox.is_empty() && !self.typing()
    }

    /// Press ON and ESC if the calculator has been busy for far longer than an OS takes to start.
    ///
    /// Memory saved in the middle of a transfer comes back waiting for a sender that is gone.
    pub fn interrupt_if_stuck(&mut self) {
        if self.busy_ms > STUCK_MS {
            self.busy_ms = 0;
            self.tap(&[Key::On]);
            self.tap(&[Key::Escape]);
        }
    }

    /// Execute exactly one instruction, for the debugger.
    pub fn step(&mut self) {
        ti68k::run_one(&mut self.machine, &mut self.cpu);
        self.dirty = true;
    }

    /// Compose the picture shown since the last call, 0 for clear and 255 for fully dark.
    ///
    /// Grayscale programs flip planes at about 90 Hz, which beats against a 60 Hz display. Averaging
    /// four frames while planes are flipping does what the slow liquid crystal does.
    pub fn compose(&mut self) {
        let next = self.machine.lcd_frame();
        let gray = next.iter().any(|v| *v != 0 && *v != 255);
        self.history.push_back(next);
        while self.history.len() > if gray { 4 } else { 1 } {
            self.history.pop_front();
        }
        let count = self.history.len() as u32;
        for (i, out) in self.frame.iter_mut().enumerate() {
            let sum: u32 = self.history.iter().map(|f| u32::from(f[i])).sum();
            *out = (sum / count) as u8;
        }
    }

    // ---- Keys ----

    pub fn press(&mut self, key: Key) {
        self.dirty = true;
        self.lingering.retain(|(k, _)| *k != key);
        match self.held.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => *n += 1,
            None => {
                self.held.push((key, 1));
                if !self.machine.key_down(key) {
                    self.machine.set_key(key, true);
                }
                self.pressed_at.retain(|(k, _)| *k != key);
                self.pressed_at.push((key, self.now_ms));
            }
        }
    }

    pub fn release(&mut self, key: Key) {
        let Some(i) = self.held.iter().position(|(k, _)| *k == key) else {
            return;
        };
        self.held[i].1 -= 1;
        if self.held[i].1 > 0 {
            return;
        }
        self.held.remove(i);
        let since = self.pressed_at.iter().find(|(k, _)| *k == key).map_or(0, |p| p.1);
        let earliest = since.wrapping_add(KEY_DOWN_MS);
        if (earliest.wrapping_sub(self.now_ms) as i32) > 0 {
            self.lingering.push((key, earliest));
        } else {
            self.machine.set_key(key, false);
        }
    }

    pub fn release_all(&mut self) {
        self.steps.clear();
        self.wait_ms = 0;
        for (key, _) in std::mem::take(&mut self.held) {
            self.machine.set_key(key, false);
        }
        for (key, _) in std::mem::take(&mut self.lingering) {
            self.machine.set_key(key, false);
        }
    }

    pub fn is_down(&self, key: Key) -> bool {
        self.machine.key_down(key)
    }

    /// Queue one tap of keys held together, modifiers first.
    pub fn tap(&mut self, keys: &[Key]) {
        for key in keys {
            self.steps.push_back(Step::Press(*key));
            self.steps.push_back(Step::Wait(KEY_DOWN_MS));
        }
        for key in keys.iter().rev() {
            self.steps.push_back(Step::Release(*key));
            self.steps.push_back(Step::Wait(if keys.len() > 1 { 15 } else { 0 }));
        }
        self.steps.push_back(Step::Wait(KEY_UP_MS));
    }

    /// Queue text. Returns the characters the keypad has no key for.
    pub fn type_text(&mut self, text: &str) -> String {
        let mut unknown = String::new();
        for c in text.replace("\r\n", "\n").chars() {
            match typing::chord(c) {
                Some(keys) => self.tap(&keys),
                None if !unknown.contains(c) => unknown.push(c),
                None => {}
            }
        }
        unknown
    }

    pub fn typing(&self) -> bool {
        !self.steps.is_empty()
    }

    /// Typing has fallen well behind the user, so the calculator should hurry.
    pub fn typing_lags(&self) -> bool {
        self.steps.len() > 24
    }

    pub fn stop_typing(&mut self) {
        self.release_all();
    }

    fn pump_keys(&mut self) {
        let now = self.now_ms;
        let machine = &mut self.machine;
        self.lingering.retain(|(key, at)| {
            let due = now.wrapping_sub(*at) as i32 >= 0;
            if due {
                machine.set_key(*key, false);
            }
            !due
        });
        if self.wait_ms > 0 {
            self.wait_ms -= 1;
            return;
        }
        while let Some(step) = self.steps.pop_front() {
            match step {
                Step::Press(key) => self.press(key),
                Step::Release(key) => self.release(key),
                Step::Wait(ms) if ms > 0 => {
                    self.wait_ms = ms;
                    return;
                }
                Step::Wait(_) => {}
            }
        }
    }

    // ---- Link ----

    /// Queue a variable, group, or flash application for the calculator's link port.
    pub fn send_file(&mut self, bytes: &[u8], name: &str) -> Result<(), String> {
        let doc = tifiles::parse(bytes).map_err(|e| format!("{name}: unreadable ({e:?})"))?;
        self.outbox.push_back((doc, name.to_string()));
        Ok(())
    }

    /// Wait for the calculator to send one variable (VAR-LINK, F3, Send).
    pub fn start_receive(&mut self) {
        self.link = Some(Link {
            transfer: Transfer::receive(tifiles::Model::Ti89t),
            name: String::new(),
            quiet_ms: 0,
            receiving: true,
        });
    }

    pub fn cancel_link(&mut self) {
        self.link = None;
        self.outbox.clear();
    }

    /// What the link is doing, for the status line.
    pub fn link_status(&self) -> Option<String> {
        let link = self.link.as_ref()?;
        Some(if link.receiving {
            "Waiting for the calculator to send. Use VAR-LINK, F3, Send.".into()
        } else {
            format!("Sending {}…", link.name)
        })
    }

    fn pump_link(&mut self) {
        if self.link_rest_ms > 0 {
            self.link_rest_ms -= 1;
            return;
        }
        if self.link.is_none() {
            let Some((doc, name)) = self.outbox.pop_front() else {
                // Nobody is listening, so bytes go out on an unplugged wire.
                while self.machine.pop_tx().is_some() {}
                return;
            };
            match Transfer::send(tifiles::Model::Ti89t, &doc) {
                Ok(transfer) => {
                    self.link = Some(Link { transfer, name, quiet_ms: 0, receiving: false });
                }
                Err(e) => {
                    self.events.push(LinkEvent::Failed(format!("{name}: {e:?}")));
                    return;
                }
            }
        }
        let Some(link) = &mut self.link else { return };
        self.dirty = true;
        match link.transfer.poll(&mut LinkPort(&mut self.machine)) {
            Status::Idle if link.receiving => {}
            Status::Idle => {
                link.quiet_ms += 1;
                if link.quiet_ms > LINK_TIMEOUT_MS {
                    let text = format!(
                        "{}: the calculator did not answer. Go to the home screen and try again.",
                        link.name
                    );
                    self.link = None;
                    self.events.push(LinkEvent::Failed(text));
                }
            }
            Status::Running => link.quiet_ms = 0,
            Status::Done(bytes) => {
                let event = if link.receiving {
                    LinkEvent::Received(bytes)
                } else {
                    LinkEvent::Sent(std::mem::take(&mut link.name))
                };
                self.link = None;
                self.events.push(event);
            }
            Status::Failed(LinkError::Rejected(IN_ARCHIVE)) => {
                let name = std::mem::take(&mut link.name);
                self.link = None;
                self.events.push(LinkEvent::Kept(name));
                self.link_rest_ms = REFUSAL_REST_MS;
            }
            Status::Failed(e) => {
                let text = format!("{}: transfer failed ({e:?})", link.name);
                self.link = None;
                self.events.push(LinkEvent::Failed(text));
            }
        }
    }

    // ---- State ----

    /// Restart from the reset vector. RAM is cleared, the archive is kept.
    pub fn reset(&mut self) {
        self.release_all();
        let mut machine = Machine::new(self.machine.layout());
        machine.set_hardware(self.machine.hardware());
        machine.copy_rom(self.machine.rom());
        machine.resume_flash_writes(self.machine.flash_writes());
        let mut cpu = Core::new();
        if ti68k::reset_cpu(&mut machine, &mut cpu).is_ok() {
            self.machine = machine;
            self.cpu = cpu;
        }
        self.link = None;
        self.rewind.clear();
        self.history.clear();
        self.dirty = true;
    }

    /// Everything but the flash, about 265 KiB.
    pub fn save_ram(&self) -> Vec<u8> {
        ti68k::save_volatile(&self.machine, &self.cpu)
    }

    /// The whole calculator in one compressed file.
    pub fn export(&self) -> Vec<u8> {
        let mut out = b"TITANIUM1".to_vec();
        let raw = ti68k::save_state(&self.machine, &self.cpu);
        out.extend(miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
        out
    }

    pub fn is_export(bytes: &[u8]) -> bool {
        bytes.starts_with(b"TITANIUM1")
    }

    pub fn import(bytes: &[u8]) -> Result<Self, String> {
        let body = bytes.strip_prefix(b"TITANIUM1").ok_or("Not a Titanium state file.")?;
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(body, 8 << 20)
            .map_err(|_| "The state file is damaged.")?;
        let (machine, cpu) =
            ti68k::load_state(&raw).map_err(|e| format!("The state file is unusable: {e:?}"))?;
        Self::resume(machine, cpu)
    }

    /// Rebuild from an autosave.
    pub fn restore(ram: &[u8], flash: Vec<u8>) -> Result<Self, String> {
        let (machine, cpu) =
            ti68k::load_volatile(ram, flash).map_err(|e| format!("Saved memory is unusable: {e:?}"))?;
        Self::resume(machine, cpu)
    }

    fn resume(machine: Machine, cpu: Core) -> Result<Self, String> {
        if machine.layout().model != Model::Ti89t {
            return Err("This state is from a different model.".into());
        }
        let mut emu = Self::wrap(machine, cpu);
        emu.clear_matrix();
        Ok(emu)
    }

    /// Keys held when a state was taken are not held now.
    fn clear_matrix(&mut self) {
        for key in crate::KEYS {
            while self.machine.key_down(key) {
                self.machine.set_key(key, false);
            }
        }
    }

    fn remember(&mut self) {
        let flash = self.machine.flash_writes();
        // RAM from before a flash write no longer describes the archive, so it cannot be restored.
        if self.rewind.back().is_some_and(|(f, _)| *f != flash) {
            self.rewind.clear();
        }
        let ram = self.save_ram();
        if self.rewind.len() == REWIND_DEPTH {
            self.rewind.pop_front();
        }
        self.rewind.push_back((flash, ram));
    }

    pub fn rewind_seconds(&self) -> usize {
        self.rewind.len()
    }

    /// Go back `seconds` of calculator time. False if the archive changed since then.
    pub fn rewind(&mut self, seconds: usize) -> bool {
        let flash = self.machine.flash_writes();
        if self.rewind.back().is_none_or(|(f, _)| *f != flash) {
            self.rewind.clear();
            return false;
        }
        let keep = self.rewind.len().saturating_sub(seconds.max(1));
        self.rewind.truncate(keep + 1);
        let Some((_, ram)) = self.rewind.pop_back() else {
            return false;
        };
        let Ok((mut machine, cpu)) = ti68k::load_volatile(&ram, self.machine.rom().to_vec()) else {
            return false;
        };
        machine.resume_flash_writes(flash);
        self.release_all();
        self.machine = machine;
        self.cpu = cpu;
        self.clear_matrix();
        self.link = None;
        self.history.clear();
        self.rewind_ms = 0;
        self.dirty = true;
        true
    }
}

/// `.89u` headers name the TI-89 family; the hardware id inside separates the Titanium.
fn is_titanium(doc: &tifiles::Document) -> bool {
    tifiles::os_image(doc).is_some_and(|os| os.get(8) == Some(&9))
}
