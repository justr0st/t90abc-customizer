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
            .with_inner_size([920.0, 900.0])
            .with_min_inner_size([640.0, 420.0])
            .with_drag_and_drop(true),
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
        let r = std::fs::read(path)
            .map_err(|e| Error(format!("Cannot read the file: {e}")))
            .and_then(|b| parse_atk(&b))
            .and_then(|atk| inspect(&atk.payload).map(|i| (atk, i)));
        match r {
            Ok((atk, info)) => {
                self.s = info.settings;
                if info.stock {
                    self.s.snap = Snap::Within(1);
                }
                self.sync_from_settings();
                self.loaded = Some(Loaded { atk });
                self.ok(format!(
                    "{name}: {}",
                    if info.stock {
                        "stock V217, recognized."
                    } else {
                        "V217 with earlier changes from this tool; its current settings are loaded."
                    }
                ));
            }
            Err(e) => {
                self.loaded = None;
                self.err(e.0);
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

fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong().size(15.0));
            ui.add_space(4.0);
            add(ui);
        });
    ui.add_space(12.0);
}

fn hint(ui: &mut egui::Ui, t: &str) {
    ui.label(RichText::new(t).color(MUTED).size(12.5));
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
                    ui.vertical_centered(|ui| {
                        ui.set_max_width(880.0);
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            self.page(ui, &ctx)
                        });
                    });
                });
        });
    }
}

impl App {
    fn page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.add_space(16.0);
        ui.label(RichText::new("T90ABC Customizer").size(22.0).strong());
        hint(
            ui,
            "For the ALIENTEK T90, stock firmware v1.1.6 (internally V217). Works entirely offline.",
        );
        ui.add_space(12.0);

        section(ui, "1. Open your firmware", |ui| {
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

        self.flash_section(ui, ctx);

        let enabled = self.loaded.is_some();
        ui.add_enabled_ui(enabled, |ui| self.editor(ui));
    }

    fn flash_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "Flash to the iron", |ui| {
            let (running, progress, msg, err) = {
                let f = self.flash.lock().unwrap();
                (f.running, f.progress, f.msg.clone(), f.err)
            };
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
            warn(ui, "Put the iron in update mode first: hold B, plug it into this computer with a USB-C data cable, keep holding about 4 s until the screen shows update mode. Don't unplug while it writes. If anything goes wrong, nothing is lost: the bootloader stays intact, so enter update mode again and flash the stock t90.atk.");
        });
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.s;
        section(ui, "Temperature readout", |ui| {
            ui.horizontal(|ui| {
                ui.label("Snap to setpoint");
                let text = SNAP_CHOICES
                    .iter()
                    .find(|(v, _)| *v == s.snap)
                    .map(|(_, t)| t.to_string())
                    .unwrap_or_else(|| match s.snap {
                        Snap::Within(n) => format!("Within ±{n} °C"),
                        Snap::Stock => "Stock".into(),
                    });
                egui::ComboBox::from_id_salt("snap")
                    .selected_text(text)
                    .width(380.0)
                    .show_ui(ui, |ui| {
                        for (v, t) in SNAP_CHOICES {
                            ui.selectable_value(&mut s.snap, v, t);
                        }
                    });
            });
            hint(ui, "Only changes the number on the screen. The heater control loop uses its own reading and is not affected. The \"temperature reached\" beep follows the shown value, so it may sound slightly later.");
        });

        section(ui, "Readout smoothing", |ui| {
            ui.horizontal(|ui| {
                ui.label("How fast the number follows the tip");
                ui.add(egui::Slider::new(&mut s.smooth, 1..=16).show_value(false));
                hint(
                    ui,
                    &format!("{}/16 new{}", s.smooth, stock_mark(s.smooth == 6)),
                );
            });
            hint(ui, "Each update mixes the new reading with the previous shown value. Stock is 6/16 new. Higher is faster but jumpier; 16/16 shows every raw reading.");
        });

        section(ui, "Boot and timeouts", |ui| {
            egui::Grid::new("timeouts")
                .num_columns(3)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Logo pause after boot");
                    ui.add(egui::Slider::new(&mut s.boot, 0..=24).show_value(false));
                    hint(
                        ui,
                        &format!(
                            "~ {:.2} s{}",
                            (s.boot + 1) as f64 * 0.05,
                            stock_mark(s.boot == 0x18)
                        ),
                    );
                    ui.end_row();
                    ui.label("Setpoint screen closes after");
                    ui.add(
                        egui::Slider::new(&mut s.tsp, 10..=250)
                            .step_by(10.0)
                            .show_value(false),
                    );
                    hint(
                        ui,
                        &format!(
                            "~ {:.1} s{}",
                            s.tsp as f64 * 0.05,
                            stock_mark(s.tsp == 0x32)
                        ),
                    );
                    ui.end_row();
                    ui.label("Menu and editors close after");
                    ui.add(
                        egui::Slider::new(&mut s.tmenu, 20..=250)
                            .step_by(10.0)
                            .show_value(false),
                    );
                    hint(
                        ui,
                        &format!(
                            "~ {:.1} s{}",
                            s.tmenu as f64 * 0.05,
                            stock_mark(s.tmenu == 0x64)
                        ),
                    );
                    ui.end_row();
                });
            hint(
                ui,
                "Times are counted in the firmware's 50 ms screen ticks, so they are approximate.",
            );
        });

        section(ui, "Temperature range", |ui| {
            egui::Grid::new("range")
                .num_columns(2)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Lowest setpoint");
                    ui.add(
                        egui::DragValue::new(&mut s.min)
                            .range(50..=200)
                            .suffix(" °C"),
                    );
                    ui.end_row();
                    ui.label("Highest setpoint");
                    ui.add(
                        egui::DragValue::new(&mut s.max)
                            .range(300..=450)
                            .speed(2)
                            .suffix(" °C"),
                    );
                    s.max -= s.max % 2;
                    ui.end_row();
                    ui.label("Preset editor step");
                    ui.add(
                        egui::DragValue::new(&mut s.pstep)
                            .range(1..=50)
                            .suffix(" °C"),
                    );
                    ui.end_row();
                });
            hint(ui, "Applies to the setpoint screen and the Temp Preset editor. The maximum cannot go above the stock 450 °C and must be even. The setpoint screen step is already in the menu (2. Temp Step).");
        });

        let ver_text = &mut self.ver_text;
        section(ui, "Version screen text", |ui| {
            ui.horizontal(|ui| {
                ui.label("Text on 16. Ver Info");
                if ui
                    .add(
                        egui::TextEdit::singleline(ver_text)
                            .char_limit(40)
                            .desired_width(320.0),
                    )
                    .changed()
                {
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
                    Ok(f) => hint(ui, &format!("{} of 23 bytes used", f.len())),
                    Err(e) => {
                        ui.label(RichText::new(e.0).color(ERR).size(12.5));
                    }
                },
            }
            hint(ui, "Plain ASCII. Use {model} for the A/B/C letter and {version} for the version number; {version} needs {model} somewhere before it. Stock text is T90{model}  V:{version}.");
        });

        let mut logo_action = None;
        let fit = &mut self.fit;
        let tex = self.logo_tex.clone();
        section(ui, "Boot logo", |ui| {
            ui.horizontal(|ui| {
                if ui.button("Choose image…").clicked() {
                    logo_action = Some(0);
                }
                egui::ComboBox::from_id_salt("fit")
                    .selected_text(fit.label())
                    .show_ui(ui, |ui| {
                        for (f, t) in Fit::ALL {
                            if ui.selectable_value(fit, f, t).changed() {
                                logo_action = Some(1);
                            }
                        }
                    });
                if ui.button("Stock logo").clicked() {
                    logo_action = Some(2);
                }
            });
            if let Some(t) = &tex {
                let w = ui.available_width().min(640.0);
                ui.add(
                    egui::Image::new(t)
                        .fit_to_exact_size(Vec2::new(w, w / 4.0))
                        .corner_radius(6),
                );
            }
            hint(ui, "160 × 40 pixels, shown on black. Any image is scaled to fit. You can also drop an image on the window.");
        });

        section(ui, "Tools screen (spirit level + debug)", |ui| {
            ui.horizontal(|ui| {
                ui.label("Replace 16. Ver Info with Tools");
                egui::ComboBox::from_id_salt("tools")
                    .selected_text(if s.tools { "Yes" } else { "No (stock)" })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.tools, false, "No (stock)");
                        ui.selectable_value(&mut s.tools, true, "Yes");
                    });
            });
            hint(ui, "Adds about 1.8 KB of new code in unused flash. The menu entry becomes 16.Tools (English menu; other languages keep their label). Inside: A switches pages (Version, Level, Debug), hold A on the Level page sets the current position as vertical, B goes back to the menu. Level is a plumb indicator for jobs like heat inserts: it shows how far the tip is from pointing straight down (0.1° steps, green within 0.5°), with a target that shows which way it leans. Auto-rotation is paused while it is open. Debug shows tip temperature, setpoint, raw ADC, cold-junction temperature, input voltage and current, PWM, tip resistance, fault flags and raw accelerometer values.");
        });

        section(ui, "Auto-rotation", |ui| {
            ui.horizontal(|ui| {
                ui.label("Accelerometer axes");
                egui::ComboBox::from_id_salt("rot")
                    .selected_text(if s.rot == Rot::Swapped {
                        "Swapped (fixes a 90° shifted flip point)"
                    } else {
                        "Stock"
                    })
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

        section(ui, "Screen colors", |ui| {
            egui::Grid::new("colors")
                .num_columns(3)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    for (i, (_, stock, name)) in COLOR_KEYS.iter().enumerate() {
                        ui.label(*name);
                        let mut rgb = c565_to_rgb(s.colors[i]);
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            s.colors[i] = rgb_to_565(rgb[0], rgb[1], rgb[2]);
                        }
                        let v = s.colors[i];
                        hint(
                            ui,
                            &format!(
                                "{}  (0x{v:04X}){}",
                                c565_to_hex(v).to_uppercase(),
                                if v == *stock { "  stock" } else { "" }
                            ),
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

        let mut action = None;
        section(ui, "Save", |ui| {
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
            let changed = (0..4).filter(|&i| s.colors[i] != STOCK_COLORS[i]).count();
            let readout = match s.snap {
                Snap::Stock => "stock".to_string(),
                Snap::Within(0) => "real temperature".into(),
                Snap::Within(n) => format!("snap ±{n} °C"),
            };
            hint(
                ui,
                &format!(
                    "Readout: {readout}; rotation: {}; tools screen: {}; colors changed: {changed} of 4",
                    s.rot.as_str(),
                    if s.tools { "yes" } else { "no" }
                ),
            );
            warn(ui, "Flashing modified firmware is at your own risk. Keep your stock t90.atk. The updater never overwrites the bootloader, so if the iron misbehaves: hold B while plugging in USB to enter update mode, then flash the stock file again.");
        });

        match logo_action {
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
