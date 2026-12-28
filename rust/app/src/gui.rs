//! The window: same sections and options as the HTML tool.
use crate::logo::{image_to_logo, logo_to_rgba, Fit};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, RichText, Stroke, TextureHandle, Vec2,
};
use image::DynamicImage;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use t90_core::color::{c565_to_hex, c565_to_rgb, rgb_to_565};
use t90_core::flash::{check_image, FlashResult};
use t90_core::*;

const ACCENT: Color32 = Color32::from_rgb(0xff, 0x8c, 0x18);
const BG: Color32 = Color32::from_rgb(0x16, 0x18, 0x1c);
const PANEL: Color32 = Color32::from_rgb(0x1f, 0x22, 0x28);
const LINE: Color32 = Color32::from_rgb(0x2e, 0x33, 0x3b);
const MUTED: Color32 = Color32::from_rgb(0x9a, 0xa1, 0xab);
const OK: Color32 = Color32::from_rgb(0x3f, 0xb9, 0x50);
const ERR: Color32 = Color32::from_rgb(0xf8, 0x51, 0x49);

const SNAP_CHOICES: [(Snap, &str); 6] = [
    (
        Snap::Stock,
        "Stock (±2 °C snap, others pulled 3 °C toward setpoint)",
    ),
    (Snap::Within(0), "Off: always show the real temperature"),
    (Snap::Within(1), "Within ±1 °C"),
    (Snap::Within(2), "Within ±2 °C"),
    (Snap::Within(3), "Within ±3 °C"),
    (Snap::Within(5), "Within ±5 °C"),
];
const IMAGE_EXT: [&str; 7] = ["png", "jpg", "jpeg", "bmp", "gif", "webp", "ico"];

pub fn run(file: Option<PathBuf>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("T90ABC Customizer")
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([640.0, 420.0])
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
            style(&cc.egui_ctx);
            let mut app = App::new();
            if let Some(f) = file {
                app.open_file(&f);
            }
            Ok(Box::new(app))
        }),
    )
}

fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(0x0d, 0x0f, 0x12);
    v.selection.bg_fill = ACCENT.linear_multiply(0.6);
    v.hyperlink_color = ACCENT;
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(10.0, 8.0);
        s.spacing.button_padding = Vec2::new(12.0, 5.0);
        s.spacing.slider_width = 220.0;
    });
}

struct Loaded {
    atk: Atk,
}

#[derive(Default)]
struct FlashState {
    running: bool,
    progress: f32,
    msg: String,
    err: bool,
}

struct App {
    loaded: Option<Loaded>,
    s: Settings,
    status: Option<(bool, String)>,
    ver_text: String,
    logo_img: Option<DynamicImage>,
    fit: Fit,
    logo_tex: Option<TextureHandle>,
    logo_dirty: bool,
    flash: Arc<Mutex<FlashState>>,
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
            status: None,
            ver_text: STOCK_VER_TEXT.into(),
            logo_img: None,
            fit: Fit::Contain,
            logo_tex: None,
            logo_dirty: true,
            flash: Arc::new(Mutex::new(FlashState::default())),
        }
    }

    fn ok(&mut self, m: String) {
        self.status = Some((true, m));
    }
    fn err(&mut self, m: String) {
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
                self.loaded = Some(Loaded { atk });
                self.ok(format!(
                    "{name}: firmware {id}. {}",
                    if info.stock {
                        "Stock, recognized."
                    } else {
                        "Changed earlier by this tool; its current settings are loaded."
                    }
                ));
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
                    "Settings loaded from {name}. Check them below, then save the .atk."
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
        let st = self.flash.clone();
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
            let mut f = st.lock().unwrap();
            f.running = false;
            match r {
                Ok(FlashResult::Confirmed) => {
                    f.msg = format!("Done in {} s. {label} is flashed and the iron is restarting.", t0.elapsed().as_secs())
                }
                Ok(FlashResult::Unconfirmed) => {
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
                e if IMAGE_EXT.contains(&e) && self.loaded.is_some() => self.load_logo(&p),
                _ => self.err(format!("Don't know what to do with {}.", p.display())),
            }
        }
    }
}

/// Windows at least this wide show the cards in two columns.
const TWO_COLUMNS_FROM: f32 = 1180.0;

/// A section method: draws one card.
type Card = fn(&mut App, &mut egui::Ui);

/// One card. `changed` outlines it in the accent color and marks it "changed".
fn section(ui: &mut egui::Ui, title: &str, changed: bool, add: impl FnOnce(&mut egui::Ui)) {
    let stroke = if changed {
        Stroke::new(1.5, ACCENT.linear_multiply(0.8))
    } else {
        Stroke::new(1.0, LINE)
    };
    egui::Frame::new()
        .fill(PANEL)
        .stroke(stroke)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).strong().size(15.0));
                if changed {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("changed from stock").color(ACCENT).size(12.0));
                    });
                }
            });
            ui.add_space(4.0);
            add(ui);
        });
    ui.add_space(12.0);
}

/// Column contents in a plain top-down layout (egui's columns justify wrapped text otherwise).
fn plain(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), add);
}

/// A numbered list of instructions, in the order they are done.
fn steps(ui: &mut egui::Ui, items: &[&str]) {
    for (i, t) in items.iter().enumerate() {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let n = RichText::new(format!("{}.", i + 1)).color(ACCENT).strong();
            ui.add_sized([16.0, 16.0], egui::Label::new(n));
            ui.add(egui::Label::new(*t).wrap());
        });
    }
    ui.add_space(4.0);
}

fn hint(ui: &mut egui::Ui, t: &str) {
    ui.label(RichText::new(t).color(MUTED).size(12.5));
}

/// Row label, in the accent color when its value differs from stock.
fn name(ui: &mut egui::Ui, t: &str, changed: bool) {
    let r = RichText::new(t);
    ui.label(if changed { r.color(ACCENT) } else { r });
}

/// Value text next to a control, in the accent color when it differs from stock.
fn value(ui: &mut egui::Ui, t: &str, changed: bool) {
    let r = RichText::new(t).size(12.5);
    ui.label(if changed {
        r.color(ACCENT).strong()
    } else {
        r.color(MUTED)
    });
}

fn choice(t: impl Into<String>, changed: bool) -> RichText {
    let r = RichText::new(t);
    if changed {
        r.color(ACCENT)
    } else {
        r
    }
}

fn warn(ui: &mut egui::Ui, t: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(3.0, 36.0), egui::Sense::hover());
        ui.painter().rect_filled(r, 0, ACCENT);
        ui.add(egui::Label::new(RichText::new(t).color(MUTED).size(12.5)).wrap());
    });
}

fn stock_mark(is: bool) -> &'static str {
    if is {
        "  (stock)"
    } else {
        ""
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_drops(&ctx);
        if self.logo_dirty {
            let src = self
                .s
                .logo
                .clone()
                .unwrap_or_else(|| data::data().stock("logo").to_vec());
            let img =
                egui::ColorImage::from_rgba_unmultiplied([LOGO_W, LOGO_H], &logo_to_rgba(&src));
            self.logo_tex = Some(ctx.load_texture("logo", img, egui::TextureOptions::NEAREST));
            self.logo_dirty = false;
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    let total = ui.available_width();
                    let wide = total >= TWO_COLUMNS_FROM;
                    let w = total.min(if wide { 1560.0 } else { 880.0 });
                    ui.horizontal_top(|ui| {
                        ui.add_space(((total - w) / 2.0).floor());
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            self.page(ui, &ctx, wide);
                        });
                    });
                });
        });
    }
}

impl App {
    /// Whether highlighting applies: only with a file loaded, so the greyed-out editor stays plain.
    fn hl(&self, changed: bool) -> bool {
        self.loaded.is_some() && changed
    }

    fn page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, wide: bool) {
        ui.add_space(16.0);
        ui.label(RichText::new("T90ABC Customizer").size(22.0).strong());
        hint(
            ui,
            "For the ALIENTEK T90, stock firmware v1.1.7 (built 2026-11-30). Works entirely offline.",
        );
        ui.add_space(12.0);

        if wide {
            ui.columns(2, |c| {
                plain(&mut c[0], |ui| self.open_section(ui));
                plain(&mut c[1], |ui| self.flash_section(ui, ctx));
            });
        } else {
            self.open_section(ui);
            self.flash_section(ui, ctx);
        }

        let enabled = self.loaded.is_some();
        ui.add_enabled_ui(enabled, |ui| {
            if wide {
                let left: [Card; 7] = [
                    App::readout_card,
                    App::smoothing_card,
                    App::timeouts_card,
                    App::range_card,
                    App::heater_card,
                    App::version_card,
                    App::rotation_card,
                ];
                let right: [Card; 3] = [App::logo_card, App::colors_card, App::tools_card];
                ui.columns(2, |c| {
                    plain(&mut c[0], |ui| left.iter().for_each(|f| f(self, ui)));
                    plain(&mut c[1], |ui| right.iter().for_each(|f| f(self, ui)));
                });
            } else {
                let all: [Card; 10] = [
                    App::readout_card,
                    App::smoothing_card,
                    App::timeouts_card,
                    App::range_card,
                    App::heater_card,
                    App::version_card,
                    App::logo_card,
                    App::tools_card,
                    App::rotation_card,
                    App::colors_card,
                ];
                for f in all {
                    f(self, ui);
                }
            }
            self.save_card(ui);
        });
    }

    fn open_section(&mut self, ui: &mut egui::Ui) {
        section(ui, "1. Open your firmware", false, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Open t90.atk…").clicked() {
                    if let Some(p) = pick("Open T90 firmware", "T90 firmware", &["atk"]) {
                        self.open_file(&p);
                    }
                }
                hint(ui, "or drop it on this window");
            });
            if let Some((ok, m)) = &self.status {
                let c = if *ok { OK } else { ERR };
                egui::Frame::new()
                    .fill(c.linear_multiply(0.12))
                    .stroke(Stroke::new(1.0, c.linear_multiply(0.45)))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(egui::Label::new(m.as_str()).wrap());
                    });
            }
        });
    }

    fn flash_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "Flash to the iron", false, |ui| {
            let (running, progress, msg, err) = {
                let f = self.flash.lock().unwrap();
                (f.running, f.progress, f.msg.clone(), f.err)
            };
            steps(
                ui,
                &[
                    "Unplug the iron from USB.",
                    "Press and hold button B, the button nearest the screen.",
                    "Keep holding B and plug the iron into this computer with a USB-C data cable (a charge-only cable won't work).",
                    "Keep holding B for about 4 seconds, until the screen shows update mode, then let go.",
                    "Press Flash modified firmware (or Flash an .atk file…). The app finds the iron by itself.",
                    "Wait for \"Done\". Don't unplug while it writes.",
                ],
            );
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.loaded.is_some() && !running,
                        egui::Button::new("Flash modified firmware")
                            .fill(ACCENT.linear_multiply(0.8)),
                    )
                    .clicked()
                {
                    match self.build() {
                        Ok(out) => self.start_flash(ctx, out, "Modified firmware".into()),
                        Err(e) => {
                            *self.flash.lock().unwrap() = FlashState {
                                msg: format!("Could not build the firmware: {e}"),
                                err: true,
                                ..Default::default()
                            }
                        }
                    }
                }
                if ui
                    .add_enabled(!running, egui::Button::new("Flash an .atk file…"))
                    .clicked()
                {
                    if let Some(p) = pick("Flash an .atk file", "T90 firmware", &["atk"]) {
                        let name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        match std::fs::read(&p) {
                            Ok(b) => self.start_flash(ctx, b, name),
                            Err(e) => {
                                *self.flash.lock().unwrap() = FlashState {
                                    msg: format!("Cannot read the file: {e}"),
                                    err: true,
                                    ..Default::default()
                                }
                            }
                        }
                    }
                }
            });
            ui.add(
                egui::ProgressBar::new(progress)
                    .show_percentage()
                    .desired_height(14.0),
            );
            if !msg.is_empty() {
                ui.label(RichText::new(msg).color(if err {
                    ERR
                } else {
                    ui.visuals().text_color()
                }));
            }
            warn(ui, "If anything goes wrong, nothing is lost: the bootloader stays intact, so enter update mode again and flash the stock t90.atk.");
        });
    }

    fn readout_card(&mut self, ui: &mut egui::Ui) {
        let ch = self.hl(self.s.snap != Snap::Stock);
        let s = &mut self.s;
        section(ui, "Temperature readout", ch, |ui| {
            ui.horizontal(|ui| {
                name(ui, "Snap to setpoint", ch);
                let text = SNAP_CHOICES
                    .iter()
                    .find(|(v, _)| *v == s.snap)
                    .map(|(_, t)| t.to_string())
                    .unwrap_or_else(|| match s.snap {
                        Snap::Within(n) => format!("Within ±{n} °C"),
                        Snap::Stock => "Stock".into(),
                    });
                egui::ComboBox::from_id_salt("snap")
                    .selected_text(choice(text, ch))
                    .width(380.0)
                    .show_ui(ui, |ui| {
                        for (v, t) in SNAP_CHOICES {
                            ui.selectable_value(&mut s.snap, v, t);
                        }
                    });
            });
            hint(ui, "Only changes the number on the screen. The heater control loop uses its own reading and is not affected. The \"temperature reached\" beep follows the shown value, so it may sound slightly later.");
        });
    }

    fn smoothing_card(&mut self, ui: &mut egui::Ui) {
        let ch = self.hl(self.s.smooth != 6);
        let s = &mut self.s;
        section(ui, "Readout smoothing", ch, |ui| {
            ui.horizontal(|ui| {
                name(ui, "How fast the number follows the tip", ch);
                ui.add(egui::Slider::new(&mut s.smooth, 1..=16).show_value(false));
                value(
                    ui,
                    &format!("{}/16 new{}", s.smooth, stock_mark(s.smooth == 6)),
                    ch,
                );
            });
            hint(ui, "Each update mixes the new reading with the previous shown value. Stock is 6/16 new. Higher is faster but jumpier; 16/16 shows every raw reading.");
        });
    }

    fn timeouts_card(&mut self, ui: &mut egui::Ui) {
        let st = Settings::stock();
        let (cb, ct, cm) = (
            self.hl(self.s.boot != st.boot),
            self.hl(self.s.tsp != st.tsp),
            self.hl(self.s.tmenu != st.tmenu),
        );
        let s = &mut self.s;
        section(ui, "Boot and timeouts", cb || ct || cm, |ui| {
            egui::Grid::new("timeouts")
                .num_columns(3)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    name(ui, "Logo pause after boot", cb);
                    ui.add(egui::Slider::new(&mut s.boot, 0..=24).show_value(false));
                    value(
                        ui,
                        &format!("~ {:.2} s{}", (s.boot + 1) as f64 * 0.05, stock_mark(!cb)),
                        cb,
                    );
                    ui.end_row();
                    name(ui, "Setpoint screen closes after", ct);
                    ui.add(
                        egui::Slider::new(&mut s.tsp, 10..=250)
                            .step_by(10.0)
                            .show_value(false),
                    );
                    value(
                        ui,
                        &format!("~ {:.1} s{}", s.tsp as f64 * 0.05, stock_mark(!ct)),
                        ct,
                    );
                    ui.end_row();
                    name(ui, "Menu and editors close after", cm);
                    ui.add(
                        egui::Slider::new(&mut s.tmenu, 20..=250)
                            .step_by(10.0)
                            .show_value(false),
                    );
                    value(
                        ui,
                        &format!("~ {:.1} s{}", s.tmenu as f64 * 0.05, stock_mark(!cm)),
                        cm,
                    );
                    ui.end_row();
                });
            hint(
                ui,
                "Times are counted in the firmware's 50 ms screen ticks, so they are approximate.",
            );
        });
    }

    fn range_card(&mut self, ui: &mut egui::Ui) {
        let st = Settings::stock();
        let (c1, c2, c3) = (
            self.hl(self.s.min != st.min),
            self.hl(self.s.max != st.max),
            self.hl(self.s.pstep != st.pstep),
        );
        let s = &mut self.s;
        section(ui, "Temperature range", c1 || c2 || c3, |ui| {
            egui::Grid::new("range")
                .num_columns(3)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    name(ui, "Lowest setpoint", c1);
                    ui.add(
                        egui::DragValue::new(&mut s.min)
                            .range(50..=200)
                            .suffix(" °C"),
                    );
                    value(ui, if c1 { "stock 80 °C" } else { "(stock)" }, c1);
                    ui.end_row();
                    name(ui, "Highest setpoint", c2);
                    ui.add(
                        egui::DragValue::new(&mut s.max)
                            .range(300..=450)
                            .speed(2)
                            .suffix(" °C"),
                    );
                    s.max -= s.max % 2;
                    value(ui, if c2 { "stock 450 °C" } else { "(stock)" }, c2);
                    ui.end_row();
                    name(ui, "Preset editor step", c3);
                    ui.add(
                        egui::DragValue::new(&mut s.pstep)
                            .range(1..=50)
                            .suffix(" °C"),
                    );
                    value(ui, if c3 { "stock 10 °C" } else { "(stock)" }, c3);
                    ui.end_row();
                });
            hint(ui, "Applies to the setpoint screen and the Temp Preset editor. The maximum cannot go above the stock 450 °C and must be even. The setpoint screen step is already in the menu (2. Temp Step).");
        });
    }

    fn heater_card(&mut self, ui: &mut egui::Ui) {
        let (c1, c2, c3) = (
            self.hl(self.s.settle),
            self.hl(self.s.setheat),
            self.hl(self.s.protect),
        );
        let s = &mut self.s;
        let yes_no = |ui: &mut egui::Ui, label: &str, id: &str, v: &mut bool, ch: bool| {
            ui.horizontal(|ui| {
                name(ui, label, ch);
                egui::ComboBox::from_id_salt(id)
                    .selected_text(choice(if *v { "Yes" } else { "No (stock)" }, ch))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(v, false, "No (stock)");
                        ui.selectable_value(v, true, "Yes");
                    });
            });
        };
        section(ui, "Heater", c1 || c2 || c3, |ui| {
            yes_no(ui, "Less overshoot", "settle", &mut s.settle, c1);
            hint(ui, "Stops the tip shooting past the setpoint after a big temperature step. In simulation a T90B overshot by about 1 °C instead of 8 °C, just as fast. It helps the T90A too. Leave it off on a T90C, where it did not help and held the temperature slightly less steadily.");
            yes_no(
                ui,
                "Keep heating while adjusting",
                "setheat",
                &mut s.setheat,
                c2,
            );
            hint(ui, "Stock switches the heater off while the setpoint screen is open, so the tip cools by about 20 °C. With this on, it holds the old setpoint until the new one is set.");
            yes_no(ui, "Extra heater protection", "protect", &mut s.protect, c3);
            hint(ui, "Stops heating and shows Check tip if the heater runs at full power for 6 to 12 seconds without the measured temperature moving (take the tip out and put it back to clear it). Shows MOS Err with a repeating alarm if the tip reads 500 °C or more for a second: the heater is stuck on, so unplug the iron. Shows NTC Err instead of restarting over and over when the handle sensor reads above 80 °C or below -40 °C. Turns off the firmware's debug log, which only comes out on an internal pin. Tested in an emulator only, not yet on an iron.");
        });
    }

    fn version_card(&mut self, ui: &mut egui::Ui) {
        let ch = self.hl(self.s.ver.is_some());
        let (s, ver_text) = (&mut self.s, &mut self.ver_text);
        section(ui, "Version screen text", ch, |ui| {
            ui.horizontal(|ui| {
                name(ui, "Text on 16. Ver Info", ch);
                let edit = egui::TextEdit::singleline(ver_text)
                    .char_limit(40)
                    .desired_width(300.0);
                let edit = if ch { edit.text_color(ACCENT) } else { edit };
                if ui.add(edit).changed() {
                    s.ver = if ver_text == STOCK_VER_TEXT {
                        None
                    } else {
                        Some(ver_text.clone())
                    };
                }
                if ui.button("Reset to stock").clicked() {
                    s.ver = None;
                    *ver_text = STOCK_VER_TEXT.into();
                }
            });
            match &s.ver {
                None => hint(ui, "stock text"),
                Some(t) => match ver_to_format(t) {
                    Ok(f) => value(ui, &format!("{} of 23 bytes used", f.len()), ch),
                    Err(e) => {
                        ui.label(RichText::new(e.0).color(ERR).size(12.5));
                    }
                },
            }
            hint(ui, "Plain ASCII. Use {model} for the A/B/C letter and {version} for the version number; {version} needs {model} somewhere before it. Stock text is T90{model}  V:{version}.");
        });
    }

    fn logo_card(&mut self, ui: &mut egui::Ui) {
        let ch = self.hl(self.s.logo.is_some());
        let mut action = None;
        let fit = &mut self.fit;
        let tex = self.logo_tex.clone();
        section(ui, "Boot logo", ch, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Choose image…").clicked() {
                    action = Some(0);
                }
                egui::ComboBox::from_id_salt("fit")
                    .selected_text(fit.label())
                    .show_ui(ui, |ui| {
                        for (f, t) in Fit::ALL {
                            if ui.selectable_value(fit, f, t).changed() {
                                action = Some(1);
                            }
                        }
                    });
                if ui.button("Stock logo").clicked() {
                    action = Some(2);
                }
                value(ui, if ch { "custom logo" } else { "stock logo" }, ch);
            });
            if let Some(t) = &tex {
                let w = ui.available_width().min(640.0);
                let r = ui.add(
                    egui::Image::new(t)
                        .fit_to_exact_size(Vec2::new(w, w / 4.0))
                        .corner_radius(6),
                );
                if ch {
                    ui.painter().rect_stroke(
                        r.rect,
                        6,
                        Stroke::new(1.5, ACCENT),
                        egui::StrokeKind::Outside,
                    );
                }
            }
            hint(ui, "160 × 40 pixels, shown on black. Any image is scaled to fit. You can also drop an image on the window.");
        });
        match action {
            Some(0) => {
                if let Some(p) = pick("Choose a logo image", "Images", &IMAGE_EXT) {
                    self.load_logo(&p);
                }
            }
            Some(1) => self.render_logo(),
            Some(2) => {
                self.logo_img = None;
                self.s.logo = None;
                self.logo_dirty = true;
            }
            _ => {}
        }
    }

    fn tools_card(&mut self, ui: &mut egui::Ui) {
        let ch = self.hl(self.s.tools);
        let s = &mut self.s;
        section(ui, "Tools screen (spirit level + debug)", ch, |ui| {
            ui.horizontal(|ui| {
                name(ui, "Replace 16. Ver Info with Tools", ch);
                egui::ComboBox::from_id_salt("tools")
                    .selected_text(choice(if s.tools { "Yes" } else { "No (stock)" }, ch))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.tools, false, "No (stock)");
                        ui.selectable_value(&mut s.tools, true, "Yes");
                    });
            });
            hint(ui, "Adds about 1.8 KB of new code in unused flash. The menu entry becomes 16.Tools (English menu; other languages keep their label). Inside: A switches pages (Version, Level, Debug), hold A on the Level page sets the current position as vertical, B goes back to the menu. Level is a plumb indicator for jobs like heat inserts: it shows how far the tip is from pointing straight down (0.1° steps, green within 0.5°), with a target that shows which way it leans. Auto-rotation is paused while it is open. Debug shows tip temperature, setpoint, raw ADC, cold-junction temperature, input voltage and current, PWM, tip resistance, fault flags and raw accelerometer values.");
        });
    }

    fn rotation_card(&mut self, ui: &mut egui::Ui) {
        let ch = self.hl(self.s.rot != Rot::Stock);
        let s = &mut self.s;
        section(ui, "Auto-rotation", ch, |ui| {
            ui.horizontal(|ui| {
                name(ui, "Accelerometer axes", ch);
                egui::ComboBox::from_id_salt("rot")
                    .selected_text(choice(
                        if s.rot == Rot::Swapped {
                            "Swapped (fixes a 90° shifted flip point)"
                        } else {
                            "Stock"
                        },
                        ch,
                    ))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.rot, Rot::Stock, "Stock");
                        ui.selectable_value(
                            &mut s.rot,
                            Rot::Swapped,
                            "Swapped (fixes a 90° shifted flip point)",
                        );
                    });
            });
            hint(ui, "The firmware picks the axis order from the hardware version stored on your iron. If auto-rotation flips at the wrong angle, choose Swapped. This only matters when the rotation setting is on Auto.");
        });
    }

    fn colors_card(&mut self, ui: &mut egui::Ui) {
        let loaded = self.loaded.is_some();
        let any = self.hl(self.s.colors != STOCK_COLORS);
        let s = &mut self.s;
        section(ui, "Screen colors", any, |ui| {
            egui::Grid::new("colors")
                .num_columns(3)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    for (i, (_, stock, label)) in COLOR_KEYS.iter().enumerate() {
                        let ch = loaded && s.colors[i] != *stock;
                        name(ui, label, ch);
                        let mut rgb = c565_to_rgb(s.colors[i]);
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            s.colors[i] = rgb_to_565(rgb[0], rgb[1], rgb[2]);
                        }
                        let v = s.colors[i];
                        let txt = format!("{}  (0x{v:04X})", c565_to_hex(v).to_uppercase());
                        value(
                            ui,
                            &if ch {
                                format!("{txt}  stock {}", c565_to_hex(*stock).to_uppercase())
                            } else {
                                format!("{txt}  stock")
                            },
                            ch,
                        );
                        ui.end_row();
                    }
                });
            if ui.button("Reset colors to stock").clicked() {
                s.colors = STOCK_COLORS;
            }
            hint(ui, "The screen uses 16-bit color (RGB565), so your pick is rounded to the nearest color it can show. Icons, the boot logo and other pictures keep their own colors.");
            preview(ui, &s.colors);
            hint(ui, "Rough preview of the main screen, not pixel-exact.");
        });
    }

    fn save_card(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let s = &self.s;
        let st = Settings::stock();
        let changed: Vec<&str> = [
            (s.snap != st.snap, "readout"),
            (s.smooth != st.smooth, "smoothing"),
            (
                s.boot != st.boot || s.tsp != st.tsp || s.tmenu != st.tmenu,
                "timeouts",
            ),
            (
                s.min != st.min || s.max != st.max || s.pstep != st.pstep,
                "temperature range",
            ),
            (s.settle, "less overshoot"),
            (s.setheat, "heating while adjusting"),
            (s.protect, "heater protection"),
            (s.ver.is_some(), "version text"),
            (s.logo.is_some(), "boot logo"),
            (s.tools, "Tools screen"),
            (s.rot != st.rot, "auto-rotation"),
            (s.colors != st.colors, "colors"),
        ]
        .into_iter()
        .filter_map(|(c, n)| c.then_some(n))
        .collect();
        section(ui, "Save", false, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Save modified .atk")
                                .color(Color32::from_rgb(0x11, 0x11, 0x11))
                                .strong(),
                        )
                        .fill(ACCENT),
                    )
                    .clicked()
                {
                    action = Some(0);
                }
                if ui.button("Export settings").clicked() {
                    action = Some(1);
                }
                if ui.button("Import settings…").clicked() {
                    action = Some(2);
                }
            });
            if changed.is_empty() {
                hint(
                    ui,
                    "Everything is stock: saving gives back the original firmware.",
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    hint(ui, "Changed from stock:");
                    ui.label(RichText::new(changed.join(", ")).color(ACCENT).size(12.5));
                });
            }
            warn(ui, "Flashing modified firmware is at your own risk. Keep your stock t90.atk. The updater never overwrites the bootloader, so if the iron misbehaves: enter update mode again (steps 1 to 4 under Flash to the iron), then flash the stock file.");
        });
        match action {
            Some(0) => self.save(),
            Some(1) => self.export_settings(),
            Some(2) => {
                if let Some(p) = pick("Import settings", "Settings", &["json"]) {
                    self.import_settings(&p);
                }
            }
            _ => {}
        }
    }
}

/// Rough mock-up of the main screen in the chosen colors (same layout as the HTML tool).
fn preview(ui: &mut egui::Ui, colors: &[u16; 4]) {
    let w = ui.available_width().min(640.0);
    let k = w / 160.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 40.0 * k), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let c = |i: usize| {
        let [r, g, b] = c565_to_rgb(colors[i]);
        Color32::from_rgb(r, g, b)
    };
    let (orange, blue, dark, light) = (c(0), c(1), c(2), c(3));
    let at = |x: f32, y: f32| Pos2::new(rect.min.x + x * k, rect.min.y + y * k);
    let r = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), Vec2::new(w * k, h * k));
    let text = |x: f32, y: f32, t: &str, size: f32, col: Color32| {
        p.text(
            at(x, y + size * 0.2),
            Align2::LEFT_BOTTOM,
            t,
            FontId::proportional(size * k),
            col,
        );
    };
    p.rect_filled(rect, 6, Color32::BLACK);
    p.rect_filled(r(0.0, 0.0, 37.0, 40.0), 0, dark);
    text(10.0, 9.0, "SET", 7.0, light);
    text(6.0, 24.0, "350", 12.0, blue);
    for (i, t) in ["1", "2", "3"].iter().enumerate() {
        text(
            6.0 + i as f32 * 11.0,
            37.0,
            t,
            7.0,
            if i == 0 { blue } else { light },
        );
    }
    text(42.0, 27.0, "348", 24.0, orange);
    text(106.0, 27.0, "°C", 9.0, orange);
    p.rect_stroke(
        r(39.5, 32.5, 83.0, 7.0),
        0,
        Stroke::new(k, light),
        egui::StrokeKind::Middle,
    );
    p.rect_filled(r(41.0, 34.0, 30.0, 4.0), 0, blue);
    for (i, t) in ["20V", "2.1A", "42W"].iter().enumerate() {
        let y = i as f32 * 13.0;
        p.rect_filled(r(125.0, 1.0 + y, 35.0, 12.0), 5.0 * k, dark);
        text(131.0, 10.0 + y, t, 7.0, light);
    }
}
