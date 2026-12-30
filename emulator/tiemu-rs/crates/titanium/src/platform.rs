//! Storage, files, clipboard, and clocks for the browser and the desktop.

use std::cell::RefCell;
use std::rc::Rc;

/// Something that finished in the background.
pub enum Done {
    /// The autosave: RAM then flash, if there is one.
    Autosave(Option<(Vec<u8>, Vec<u8>)>),
    Slot(usize, Option<Vec<u8>>),
    Files(Vec<(String, Vec<u8>)>),
    /// The file a link asked for: name, contents, and whether it is on the page's own site.
    Linked(String, Vec<u8>, bool),
    Saved,
    SaveFailed(String),
    /// Another window already runs this calculator, so this one must not save over it.
    NotOwner,
    Notice(String),
    Problem(String),
}

/// Results posted by background work and drained once per frame.
#[derive(Clone, Default)]
pub struct Mailbox(Rc<RefCell<Vec<Done>>>);

impl Mailbox {
    pub fn post(&self, done: Done) {
        self.0.borrow_mut().push(done);
    }

    pub fn take(&self) -> Vec<Done> {
        std::mem::take(&mut self.0.borrow_mut())
    }
}

pub const OS_FILES: &str = ".89u,.tib,.rom,.img,.titanium";
pub const CALC_FILES: &str = ".89p,.89f,.89s,.89e,.89l,.89m,.89t,.89i,.89c,.89d,.89z,.89g,.89k,.89y,.89a,.89x,.9xk,.9xz";

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::{Done, Mailbox};
    use js_sys::{Array, Uint8Array};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::spawn_local;

    #[wasm_bindgen(module = "/web/glue.js")]
    extern "C" {
        #[wasm_bindgen(catch, js_name = idbPut)]
        async fn idb_put(keys: Array, values: Array) -> Result<JsValue, JsValue>;
        #[wasm_bindgen(catch, js_name = idbGet)]
        async fn idb_get(keys: Array) -> Result<JsValue, JsValue>;
        #[wasm_bindgen(js_name = claim)]
        async fn js_claim() -> JsValue;
        #[wasm_bindgen(js_name = keepStorage)]
        pub fn keep_storage();
        #[wasm_bindgen(catch, js_name = linkedFile)]
        async fn js_linked() -> Result<JsValue, JsValue>;
        #[wasm_bindgen(js_name = download)]
        fn js_download(name: &str, mime: &str, bytes: &[u8]);
        #[wasm_bindgen(js_name = pickFiles)]
        async fn js_pick(accept: &str) -> JsValue;
        #[wasm_bindgen(catch, js_name = copyPng)]
        async fn js_copy(bytes: Vec<u8>) -> Result<JsValue, JsValue>;
        #[wasm_bindgen(js_name = localMs)]
        fn js_local_ms() -> f64;
        #[wasm_bindgen(js_name = monotonicMs)]
        pub fn monotonic_ms() -> f64;
        #[wasm_bindgen(js_name = onHide)]
        fn js_on_hide(save: &Closure<dyn FnMut()>);
    }

    pub fn local_ms() -> u64 {
        js_local_ms() as u64
    }

    pub fn on_hide(save: impl FnMut() + 'static) {
        let closure = Closure::new(save);
        js_on_hide(&closure);
        closure.forget();
    }

    fn put(mail: &Mailbox, pairs: Vec<(String, &[u8])>, done: Done) {
        let (keys, values) = (Array::new(), Array::new());
        for (key, value) in pairs {
            keys.push(&key.into());
            values.push(&Uint8Array::from(value));
        }
        let mail = mail.clone();
        spawn_local(async move {
            mail.post(match (idb_put(keys, values).await, done) {
                (Ok(_), done) => done,
                (Err(e), Done::Saved) => Done::SaveFailed(reason(&e)),
                (Err(e), _) => Done::Problem(format!("The browser could not save: {}", reason(&e))),
            });
        });
    }

    async fn get(keys: &[String]) -> Result<Vec<Option<Vec<u8>>>, String> {
        let list: Array = keys.iter().map(|k| JsValue::from_str(k)).collect();
        let found = idb_get(list).await.map_err(|e| reason(&e))?;
        Ok(Array::from(&found)
            .iter()
            .map(|v| v.dyn_into::<Uint8Array>().ok().map(|a| a.to_vec()))
            .collect())
    }

    fn reason(e: &JsValue) -> String {
        e.dyn_ref::<js_sys::Error>().map_or_else(|| format!("{e:?}"), |e| String::from(e.message()))
    }

    pub fn save_auto(mail: &Mailbox, ram: &[u8], flash: Option<&[u8]>) {
        let mut pairs = vec![("ram".to_string(), ram)];
        pairs.extend(flash.map(|f| ("flash".to_string(), f)));
        put(mail, pairs, Done::Saved);
    }

    pub fn load_auto(mail: &Mailbox) {
        let mail = mail.clone();
        spawn_local(async move {
            if !js_claim().await.is_truthy() {
                mail.post(Done::NotOwner);
            }
            match get(&["ram".into(), "flash".into()]).await {
                Ok(mut v) => {
                    let (flash, ram) = (v.pop().flatten(), v.pop().flatten());
                    mail.post(Done::Autosave(ram.zip(flash)));
                }
                Err(e) => {
                    mail.post(Done::Problem(format!("Saved memory is unavailable: {e}")));
                    mail.post(Done::Autosave(None));
                }
            }
        });
    }

    /// Fetch the file named in the page's address.
    pub fn load_linked(mail: &Mailbox) {
        let mail = mail.clone();
        spawn_local(async move {
            match js_linked().await {
                Ok(found) if found.is_undefined() => {}
                Ok(found) => {
                    let found = Array::from(&found);
                    let name = found.get(0).as_string().unwrap_or_default();
                    let bytes = Uint8Array::new(&found.get(1)).to_vec();
                    mail.post(Done::Linked(name, bytes, found.get(2).is_truthy()));
                }
                Err(e) => mail.post(Done::Problem(format!("The linked file did not load: {}", reason(&e)))),
            }
        });
    }

    pub fn save_slot(mail: &Mailbox, slot: usize, bytes: &[u8]) {
        let done = Done::Notice(format!("Saved to slot {}", slot + 1));
        put(mail, vec![(format!("slot{slot}"), bytes)], done);
    }

    pub fn load_slot(mail: &Mailbox, slot: usize) {
        let mail = mail.clone();
        spawn_local(async move {
            mail.post(match get(&[format!("slot{slot}")]).await {
                Ok(mut v) => Done::Slot(slot, v.pop().flatten()),
                Err(e) => Done::Problem(e),
            });
        });
    }

    pub fn save_file(_mail: &Mailbox, name: &str, mime: &str, bytes: &[u8]) {
        js_download(name, mime, bytes);
    }

    pub fn pick_files(mail: &Mailbox, accept: &str) {
        let (mail, accept) = (mail.clone(), accept.to_string());
        spawn_local(async move {
            let files = Array::from(&js_pick(&accept).await)
                .iter()
                .map(|pair| {
                    let pair = Array::from(&pair);
                    (pair.get(0).as_string().unwrap_or_default(), Uint8Array::new(&pair.get(1)).to_vec())
                })
                .collect();
            mail.post(Done::Files(files));
        });
    }

    /// True when the image went to the clipboard here, false when the caller should use egui.
    pub fn copy_png(mail: &Mailbox, png: Vec<u8>) -> bool {
        let mail = mail.clone();
        spawn_local(async move {
            mail.post(match js_copy(png).await {
                Ok(_) => Done::Notice("Screenshot copied".into()),
                Err(e) => Done::Problem(format!("The browser refused the copy: {}", reason(&e))),
            });
        });
        true
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::{Done, Mailbox};
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use std::time::Instant;

    pub fn keep_storage() {}

    pub fn on_hide(_save: impl FnMut() + 'static) {}

    /// Open the files named on the command line.
    pub fn load_linked(mail: &Mailbox) {
        for path in std::env::args_os().skip(1).map(PathBuf::from) {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            mail.post(match std::fs::read(&path) {
                Ok(bytes) => Done::Linked(name, bytes, true),
                Err(e) => Done::Problem(format!("{}: {e}", path.display())),
            });
        }
    }

    pub fn local_ms() -> u64 {
        use std::time::{SystemTime, UNIX_EPOCH};
        // The standard library has no time zones, so ask `date` once for the offset.
        static OFFSET: OnceLock<i64> = OnceLock::new();
        let offset = *OFFSET.get_or_init(|| {
            let out = std::process::Command::new("date").arg("+%z").output().ok();
            let text = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
            let hhmm = text.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
            (hhmm / 100 * 60 + hhmm % 100) * 60_000
        });
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        (now + offset).max(0) as u64
    }

    pub fn monotonic_ms() -> f64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
    }

    fn dir() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_DATA_HOME")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))?;
        Some(base.join("titanium"))
    }

    /// Replace a file in one step, so a crash leaves the old one whole.
    fn put(name: &str, bytes: &[u8]) -> Result<(), String> {
        let dir = dir().ok_or("no data directory")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let temp = dir.join(format!("{name}.new"));
        std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&temp, dir.join(name)).map_err(|e| e.to_string())
    }

    fn get(name: &str) -> Option<Vec<u8>> {
        std::fs::read(dir()?.join(name)).ok()
    }

    pub fn save_auto(mail: &Mailbox, ram: &[u8], flash: Option<&[u8]>) {
        // Flash goes first: an older RAM image beside it still boots, the reverse may not.
        let result = flash.map_or(Ok(()), |f| put("flash", f)).and_then(|()| put("ram", ram));
        mail.post(match result {
            Ok(()) => Done::Saved,
            Err(e) => Done::SaveFailed(e),
        });
    }

    /// Hold a lock file for as long as this process runs.
    fn claim() -> bool {
        static LOCK: OnceLock<Option<std::fs::File>> = OnceLock::new();
        LOCK.get_or_init(|| {
            let dir = dir()?;
            std::fs::create_dir_all(&dir).ok()?;
            let file = std::fs::File::create(dir.join("lock")).ok()?;
            file.try_lock().ok()?;
            Some(file)
        })
        .is_some()
    }

    pub fn load_auto(mail: &Mailbox) {
        if !claim() {
            mail.post(Done::NotOwner);
        }
        mail.post(Done::Autosave(get("ram").zip(get("flash"))));
    }

    pub fn save_slot(mail: &Mailbox, slot: usize, bytes: &[u8]) {
        mail.post(match put(&format!("slot{slot}"), bytes) {
            Ok(()) => Done::Notice(format!("Saved to slot {}", slot + 1)),
            Err(e) => Done::Problem(format!("Could not save the slot: {e}")),
        });
    }

    pub fn load_slot(mail: &Mailbox, slot: usize) {
        mail.post(Done::Slot(slot, get(&format!("slot{slot}"))));
    }

    pub fn save_file(mail: &Mailbox, name: &str, _mime: &str, bytes: &[u8]) {
        if let Some(path) = rfd::FileDialog::new().set_file_name(name).save_file() {
            mail.post(match std::fs::write(&path, bytes) {
                Ok(()) => Done::Notice(format!("Saved {}", path.display())),
                Err(e) => Done::Problem(format!("Could not write {}: {e}", path.display())),
            });
        }
    }

    pub fn pick_files(mail: &Mailbox, accept: &str) {
        let exts: Vec<&str> = accept.split(',').map(|e| e.trim_start_matches('.')).collect();
        let picked = rfd::FileDialog::new().add_filter("Calculator files", &exts).pick_files();
        let mut files = Vec::new();
        for path in picked.unwrap_or_default() {
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    files.push((name, bytes));
                }
                Err(e) => mail.post(Done::Problem(format!("{}: {e}", path.display()))),
            }
        }
        mail.post(Done::Files(files));
    }

    pub fn copy_png(_mail: &Mailbox, _png: Vec<u8>) -> bool {
        false
    }
}

pub use imp::*;

/// `(year, month, day, hour, minute, second)` of a local timestamp.
pub fn civil(ms: u64) -> (i64, i64, i64, i64, i64, i64) {
    let secs = (ms / 1000) as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to a date with the year starting in March, so the leap day comes last.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, doy - (153 * mp + 2) / 5 + 1, rest / 3600, rest / 60 % 60, rest % 60)
}

pub fn stamp(ms: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(ms);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_are_civil() {
        assert_eq!(super::stamp(852_076_800_000), "19970101-000000");
        assert_eq!(super::stamp(1_709_210_096_000), "20240229-123456");
    }
}
