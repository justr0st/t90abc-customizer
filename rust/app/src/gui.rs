//! The window: its state and actions. What it looks like is in `gui/view.rs`.
mod view;

use crate::logo::{image_to_logo, Fit};
use eframe::egui::{self, TextureHandle};
use image::DynamicImage;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use t90_core::flash::{check_image, FlashResult};
use t90_core::*;

const IMAGE_EXT: [&str; 7] = ["png", "jpg", "jpeg", "bmp", "gif", "webp", "ico"];

pub fn run(file: Option<PathBuf>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("T90ABC Customizer")
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([760.0, 520.0])
            .with_drag_and_drop(true)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/t90abc.png"))
                    .expect("embedded app icon is a valid PNG"),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "T90ABC Customizer",
        options,
        Box::new(move |cc| {
            view::style(&cc.egui_ctx);
            let mut app = App::new();
            if let Some(f) = file {
                app.open_file(&f);
            }
            Ok(Box::new(app))
        }),
    )
}

struct Loaded {
    atk: Atk,
    /// File name, for display.
    name: String,
    /// Version and build date read from the file.
    id: String,
    /// Whether the file was unmodified when it was opened.
    stock: bool,
}

/// How often the flash page checks whether an iron is plugged in, in update mode.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Whether an iron in update mode is plugged in, looked up in the background.
#[derive(Default)]
struct Look {
    busy: bool,
    last: Option<Instant>,
    found: bool,
}

#[derive(Default)]
struct FlashState {
    running: bool,
    progress: f32,
    msg: String,
    err: bool,
    done: bool,
}

struct App {
    loaded: Option<Loaded>,
    s: Settings,
    page: view::Page,
    /// Last result to show above the page: whether it went well, and the text.
    status: Option<(bool, String)>,
    /// Settings before "Reset all", until something else happens.
    undo: Option<Settings>,
    ver_text: String,
    logo_img: Option<DynamicImage>,
    fit: Fit,
    logo_tex: Option<TextureHandle>,
    logo_dirty: bool,
    flash: Arc<Mutex<FlashState>>,
    look: Arc<Mutex<Look>>,
}

fn pick(title: &str, name: &str, ext: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter(name, ext)
        .pick_file()
}

fn ext_of(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

impl App {
    fn new() -> App {
        App {
            loaded: None,
            s: Settings {
                snap: Snap::Within(1),
                ..Settings::stock()
            },
            page: view::Page::Temperature,
            status: None,
            undo: None,
            ver_text: STOCK_VER_TEXT.into(),
            logo_img: None,
            fit: Fit::Contain,
            logo_tex: None,
            logo_dirty: true,
            flash: Arc::new(Mutex::new(FlashState::default())),
            look: Arc::new(Mutex::new(Look::default())),
        }
    }

    fn ok(&mut self, m: String) {
        self.undo = None;
        self.status = Some((true, m));
    }
    fn err(&mut self, m: String) {
        self.undo = None;
        self.status = Some((false, m));
    }

    fn open_file(&mut self, path: &Path) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let atk = match std::fs::read(path)
            .map_err(|e| Error(format!("Cannot read the file: {e}")))
            .and_then(|b| parse_atk(&b))
        {
            Ok(atk) => atk,
            Err(e) => {
                self.loaded = None;
                return self.err(format!("{name}: {e}"));
            }
        };
        let id = identify(&atk).describe();
        match inspect(&atk.payload) {
            Ok(info) => {
                self.s = info.settings;
                if info.stock {
                    self.s.snap = Snap::Within(1);
                }
                self.sync_from_settings();
                self.loaded = Some(Loaded {
                    atk,
                    name,
                    id,
                    stock: info.stock,
                });
                self.status = None;
                self.undo = None;
                if self.page == view::Page::Flash {
                    self.page = view::Page::Temperature;
                }
            }
            Err(e) => {
                self.loaded = None;
                self.err(format!("{name}: firmware {id}. {e}"));
            }
        }
    }

    fn sync_from_settings(&mut self) {
        self.ver_text = self.s.ver.clone().unwrap_or_else(|| STOCK_VER_TEXT.into());
        self.logo_img = None;
        self.logo_dirty = true;
    }

    fn build(&self) -> Result<Vec<u8>, Error> {
        let l = self
            .loaded
            .as_ref()
            .ok_or_else(|| Error::new("Open a firmware file first."))?;
        build_modified(&l.atk, &self.s)
    }

    fn save(&mut self) {
        match self.build() {
            Ok(out) => {
                if let Some(p) = rfd::FileDialog::new()
                    .set_file_name("t90_V217_mod.atk")
                    .add_filter("T90 firmware", &["atk"])
                    .save_file()
                {
                    match std::fs::write(&p, out) {
                        Ok(()) => self.ok(format!("Saved {}.", p.display())),
                        Err(e) => self.err(format!("Could not save the file: {e}")),
                    }
                }
            }
            Err(e) => self.err(format!("Could not build the file: {e}")),
        }
    }

    fn export_settings(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_file_name("t90_mod_settings.json")
            .add_filter("Settings", &["json"])
            .save_file()
        {
            match std::fs::write(&p, export_config(&self.s)) {
                Ok(()) => self.ok(format!("Settings saved to {}.", p.display())),
                Err(e) => self.err(format!("Could not save the settings: {e}")),
            }
        }
    }

    fn import_settings(&mut self, p: &Path) {
        let Some(l) = &self.loaded else {
            return self.err("Open a firmware file first, then import settings.".into());
        };
        let r = std::fs::read_to_string(p)
            .map_err(|e| Error(format!("cannot read the file: {e}")))
            .and_then(|t| import_config(&t, &l.atk.payload));
        match r {
            Ok(s) => {
                self.s = s;
                self.sync_from_settings();
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.ok(format!(
                    "Settings loaded from {name}. Check them, then save or flash."
                ));
            }
            Err(e) => self.err(format!("Could not import settings: {e}")),
        }
    }

    fn load_logo(&mut self, p: &Path) {
        match image::open(p) {
            Ok(img) => {
                self.logo_img = Some(img);
                self.render_logo();
            }
            Err(e) => self.err(format!("Could not read the image: {e}")),
        }
    }

    fn render_logo(&mut self) {
        if let Some(img) = &self.logo_img {
            self.s.logo = Some(image_to_logo(img, self.fit));
            self.logo_dirty = true;
        }
    }

    fn start_flash(&mut self, ctx: &egui::Context, atk: Vec<u8>, label: String) {
        let (st, look) = (self.flash.clone(), self.look.clone());
        if st.lock().unwrap().running {
            return;
        }
        if let Err(e) = check_image(&atk) {
            *st.lock().unwrap() = FlashState {
                msg: e.0,
                err: true,
                ..Default::default()
            };
            return;
        }
        *st.lock().unwrap() = FlashState {
            running: true,
            msg: format!("{label}: looking for the iron…"),
            ..Default::default()
        };
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let (st2, ctx2, label2) = (st.clone(), ctx.clone(), label.clone());
            let r = crate::usb::flash(
                &atk,
                &mut |p| {
                    st.lock().unwrap().progress = p as f32;
                    ctx.request_repaint();
                },
                &mut |m| {
                    st2.lock().unwrap().msg = format!("{label2}: {m}");
                    ctx2.request_repaint();
                },
            );
            if r.is_ok() {
                // It was there, so that seeing it once more doesn't count as plugged in again.
                look.lock().unwrap().found = true;
            }
            let mut f = st.lock().unwrap();
            f.running = false;
            match r {
                Ok(FlashResult::Confirmed) => {
                    f.done = true;
                    f.msg = format!(
                        "Done in {} s. {label} is flashed and the iron is restarting.",
                        t0.elapsed().as_secs()
                    )
                }
                Ok(FlashResult::Unconfirmed) => {
                    f.done = true;
                    f.msg = format!(
                        "{label} was written, but the iron did not confirm the last step. Check that it starts normally; if it stays in update mode, flash again."
                    )
                }
                Err(e) => {
                    f.msg = e.0;
                    f.err = true;
                }
            }
            ctx.request_repaint();
        });
    }

    /// Looks for an iron in update mode, at most once per `LOOK_EVERY` and never while flashing.
    fn look_for_iron(&self, ctx: &egui::Context) {
        ctx.request_repaint_after(LOOK_EVERY);
        let mut l = self.look.lock().unwrap();
        if l.busy
            || l.last.is_some_and(|t| t.elapsed() < LOOK_EVERY)
            || self.flash.lock().unwrap().running
        {
            return;
        }
        l.busy = true;
        let (look, flash, ctx) = (self.look.clone(), self.flash.clone(), ctx.clone());
        std::thread::spawn(move || {
            let found = crate::usb::iron_present();
            let mut l = look.lock().unwrap();
            let appeared = found && !l.found;
            *l = Look {
                busy: false,
                last: Some(Instant::now()),
                found,
            };
            drop(l);
            let mut f = flash.lock().unwrap();
            if appeared && !f.running {
                // Plugged in again: the last result no longer applies.
                *f = FlashState::default();
            }
            drop(f);
            ctx.request_repaint();
        });
    }

    fn reset(&mut self, f: view::Field) {
        f.reset(&mut self.s);
        match f {
            view::Field::Ver => self.ver_text = STOCK_VER_TEXT.into(),
            view::Field::Logo => {
                self.logo_img = None;
                self.logo_dirty = true;
            }
            _ => {}
        }
    }

    fn reset_all(&mut self) {
        let before = std::mem::replace(&mut self.s, Settings::stock());
        self.sync_from_settings();
        self.ok("Everything is back to stock.".into());
        self.undo = Some(before);
    }

    fn undo_reset(&mut self) {
        if let Some(s) = self.undo.take() {
            self.s = s;
            self.sync_from_settings();
            self.status = None;
        }
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            let p = f.path().to_path_buf();
            if p.as_os_str().is_empty() {
                continue;
            }
            match ext_of(&p).as_str() {
                "atk" => self.open_file(&p),
                "json" => self.import_settings(&p),
                e if IMAGE_EXT.contains(&e) && self.loaded.is_some() => {
                    self.load_logo(&p);
                    self.page = view::Page::Logo;
                }
                e if IMAGE_EXT.contains(&e) => {
                    self.err("Open a firmware file first, then drop a logo image.".into())
                }
                _ => self.err(format!("Don't know what to do with {}.", p.display())),
            }
        }
    }
}
