//! What the window looks like: setting pages picked in a sidebar, with a preview and the list of
//! changes always in view on the right.
use super::{pick, App, FlashState, IMAGE_EXT};
use crate::logo::{logo_to_rgba, Fit};
use eframe::egui::{
    self, Align, Align2, Button, Color32, FontData, FontFamily, FontId, Frame, Id, Layout, Margin,
    Pos2, Rect, RichText, Sense, Stroke, TextStyle, Ui, Vec2,
};
use t90_core::color::{c565_to_hex, c565_to_rgb, rgb_to_565};
use t90_core::*;

const ACCENT: Color32 = Color32::from_rgb(0xff, 0x8c, 0x18);
/// The accent for text: a little lighter, so small text stays readable.
const ACCENT_TEXT: Color32 = Color32::from_rgb(0xff, 0xa2, 0x4a);
const BG: Color32 = Color32::from_rgb(0x17, 0x19, 0x1d);
const SIDE: Color32 = Color32::from_rgb(0x1c, 0x1f, 0x24);
const CONTROL: Color32 = Color32::from_rgb(0x28, 0x2c, 0x34);
const SELECTED: Color32 = Color32::from_rgb(0x30, 0x35, 0x3e);
const BORDER: Color32 = Color32::from_rgb(0x43, 0x49, 0x54);
const LINE: Color32 = Color32::from_rgb(0x30, 0x34, 0x3c);
const TEXT: Color32 = Color32::from_rgb(0xec, 0xee, 0xf1);
const NAV_TEXT: Color32 = Color32::from_rgb(0xc3, 0xc8, 0xd0);
const MUTED: Color32 = Color32::from_rgb(0xa4, 0xab, 0xb6);
const DONE: Color32 = Color32::from_rgb(0x8f, 0xb8, 0xa0);
const ERR: Color32 = Color32::from_rgb(0xff, 0x7b, 0x72);

/// The right-hand panel shows from this window width; narrower windows get a bar at the bottom.
const PANEL_FROM: f32 = 1080.0;
const CONTROL_W: f32 = 232.0;

const SNAP_CHOICES: [(Snap, &str); 6] = [
    (Snap::Stock, "Stock"),
    (Snap::Within(0), "Off: always real"),
    (Snap::Within(1), "Within ±1 °C"),
    (Snap::Within(2), "Within ±2 °C"),
    (Snap::Within(3), "Within ±3 °C"),
    (Snap::Within(5), "Within ±5 °C"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Temperature,
    Heater,
    Colors,
    Logo,
    Version,
    Timing,
    Tools,
    Rotation,
    Flash,
}

impl Page {
    const SETTINGS: [(Page, &'static str); 8] = [
        (Page::Temperature, "Temperature"),
        (Page::Heater, "Heater"),
        (Page::Colors, "Colors"),
        (Page::Logo, "Boot logo"),
        (Page::Version, "Version text"),
        (Page::Timing, "Timing"),
        (Page::Tools, "Tools screen"),
        (Page::Rotation, "Auto-rotation"),
    ];
}

/// One setting, as listed under "changes from stock".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Snap,
    Smooth,
    Min,
    Max,
    PresetStep,
    Settle,
    SetHeat,
    Protect,
    Color(usize),
    Logo,
    Ver,
    Boot,
    SetpointTimeout,
    MenuTimeout,
    Tools,
    Rot,
}

impl Field {
    const ALL: [Field; 19] = [
        Field::Snap,
        Field::Smooth,
        Field::Min,
        Field::Max,
        Field::PresetStep,
        Field::Settle,
        Field::SetHeat,
        Field::Protect,
        Field::Color(0),
        Field::Color(1),
        Field::Color(2),
        Field::Color(3),
        Field::Logo,
        Field::Ver,
        Field::Boot,
        Field::SetpointTimeout,
        Field::MenuTimeout,
        Field::Tools,
        Field::Rot,
    ];

    fn page(self) -> Page {
        match self {
            Field::Snap | Field::Smooth | Field::Min | Field::Max | Field::PresetStep => {
                Page::Temperature
            }
            Field::Settle | Field::SetHeat | Field::Protect => Page::Heater,
            Field::Color(_) => Page::Colors,
            Field::Logo => Page::Logo,
            Field::Ver => Page::Version,
            Field::Boot | Field::SetpointTimeout | Field::MenuTimeout => Page::Timing,
            Field::Tools => Page::Tools,
            Field::Rot => Page::Rotation,
        }
    }

    /// Name in the list of changes.
    fn label(self) -> &'static str {
        match self {
            Field::Snap => "Snap to setpoint",
            Field::Smooth => "Smoothing",
            Field::Min => "Lowest setpoint",
            Field::Max => "Highest setpoint",
            Field::PresetStep => "Preset step",
            Field::Settle => "Less overshoot",
            Field::SetHeat => "Heat while adjusting",
            Field::Protect => "Heater protection",
            Field::Color(0) => "Main color",
            Field::Color(1) => "Setpoint color",
            Field::Color(2) => "Panel color",
            Field::Color(_) => "Label color",
            Field::Logo => "Boot logo",
            Field::Ver => "Version text",
            Field::Boot => "Logo pause",
            Field::SetpointTimeout => "Setpoint closes",
            Field::MenuTimeout => "Menu closes",
            Field::Tools => "Tools screen",
            Field::Rot => "Accelerometer",
        }
    }

    /// The value, short enough for the list of changes.
    fn text(self, s: &Settings) -> String {
        let on = |v: bool| if v { "on" } else { "off" }.to_string();
        let custom = |v: bool| if v { "custom" } else { "stock" }.to_string();
        let ticks = |t: u32| t as f64 * 0.05;
        match self {
            Field::Snap => match s.snap {
                Snap::Stock => "stock".into(),
                Snap::Within(0) => "off".into(),
                Snap::Within(n) => format!("±{n} °C"),
            },
            Field::Smooth => format!("{}/16", s.smooth),
            Field::Min => format!("{} °C", s.min),
            Field::Max => format!("{} °C", s.max),
            Field::PresetStep => format!("{} °C", s.pstep),
            Field::Settle => on(s.settle),
            Field::SetHeat => on(s.setheat),
            Field::Protect => on(s.protect),
            Field::Color(i) => c565_to_hex(s.colors[i]).to_uppercase(),
            Field::Logo => custom(s.logo.is_some()),
            Field::Ver => custom(s.ver.is_some()),
            Field::Boot => format!("{:.2} s", ticks(s.boot + 1)),
            Field::SetpointTimeout => format!("{:.1} s", ticks(s.tsp)),
            Field::MenuTimeout => format!("{:.1} s", ticks(s.tmenu)),
            Field::Tools => on(s.tools),
            Field::Rot => match s.rot {
                Rot::Stock => "stock".into(),
                Rot::Swapped => "swapped".into(),
            },
        }
    }

    fn changed(self, s: &Settings) -> bool {
        self.text(s) != self.text(&Settings::stock())
    }

    pub fn reset(self, s: &mut Settings) {
        let st = Settings::stock();
        match self {
            Field::Snap => s.snap = st.snap,
            Field::Smooth => s.smooth = st.smooth,
            Field::Min => s.min = st.min,
            Field::Max => s.max = st.max,
            Field::PresetStep => s.pstep = st.pstep,
            Field::Settle => s.settle = st.settle,
            Field::SetHeat => s.setheat = st.setheat,
            Field::Protect => s.protect = st.protect,
            Field::Color(i) => s.colors[i] = st.colors[i],
            Field::Logo => s.logo = st.logo,
            Field::Ver => s.ver = st.ver,
            Field::Boot => s.boot = st.boot,
            Field::SetpointTimeout => s.tsp = st.tsp,
            Field::MenuTimeout => s.tmenu = st.tmenu,
            Field::Tools => s.tools = st.tools,
            Field::Rot => s.rot = st.rot,
        }
    }
}

fn changes(s: &Settings) -> Vec<Field> {
    Field::ALL.into_iter().filter(|f| f.changed(s)).collect()
}

fn changes_title(n: usize) -> String {
    match n {
        0 => "No changes from stock".into(),
        1 => "1 change from stock".into(),
        n => format!("{n} changes from stock"),
    }
}

fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut semi = fonts.families[&FontFamily::Proportional].clone();
    for (name, bytes) in [
        (
            "plex",
            include_bytes!("../../assets/fonts/IBMPlexSans-Regular.ttf").as_slice(),
        ),
        (
            "plex-semibold",
            include_bytes!("../../assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(bytes).into());
    }
    semi.insert(0, "plex-semibold".into());
    fonts.families.insert(semibold(), semi);
    if let Some(f) = fonts.families.get_mut(&FontFamily::Proportional) {
        f.insert(0, "plex".into());
    }
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SIDE;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.extreme_bg_color = Color32::from_rgb(0x0f, 0x11, 0x14);
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, BG);
    v.hyperlink_color = ACCENT_TEXT;
    v.slider_trailing_fill = true;
    let w = &mut v.widgets;
    w.noninteractive.fg_stroke.color = TEXT;
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    for (s, fill, line) in [
        (&mut w.inactive, CONTROL, BORDER),
        (&mut w.hovered, SELECTED, MUTED),
        (&mut w.active, SELECTED, ACCENT),
        (&mut w.open, SELECTED, MUTED),
    ] {
        s.bg_fill = fill;
        s.weak_bg_fill = fill;
        s.bg_stroke = Stroke::new(1.0, line);
        s.fg_stroke.color = TEXT;
        s.corner_radius = 6.into();
        s.expansion = 0.0;
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        for (t, size) in [
            (TextStyle::Body, 14.5),
            (TextStyle::Button, 14.5),
            (TextStyle::Small, 13.0),
        ] {
            s.text_styles.insert(t, FontId::proportional(size));
        }
        s.spacing.item_spacing = Vec2::new(10.0, 8.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.slider_width = CONTROL_W;
    });
}

fn strong(t: impl Into<String>) -> RichText {
    RichText::new(t).family(semibold())
}

fn hint(ui: &mut Ui, t: &str) {
    // Keep a number and its unit on one line.
    let t = t.replace(" °C", "\u{a0}°C");
    ui.add(egui::Label::new(RichText::new(t).color(MUTED).size(13.5)).wrap());
}

fn heading(ui: &mut Ui, title: &str, sub: &str) {
    ui.label(strong(title).size(26.0));
    hint(ui, sub);
    ui.add_space(12.0);
}

fn line(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0, LINE);
}

/// Small text that acts as a button.
fn text_button(ui: &mut Ui, t: impl Into<String>) -> egui::Response {
    ui.add(egui::Link::new(
        RichText::new(t).color(MUTED).size(13.5).underline(),
    ))
}

fn primary(t: &str) -> Button<'_> {
    Button::new(strong(t).color(BG)).fill(ACCENT)
}

/// Runs `add` in a column of a fixed width.
fn column(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

/// The rows of one page: each has a name and explanation on the left, the control on the right,
/// and a way back to stock when it differs.
struct Rows<'a> {
    s: &'a mut Settings,
    reset: Option<Field>,
}

impl Rows<'_> {
    /// `show_value` writes the value under the control, for controls that don't show it themselves.
    fn row(
        &mut self,
        ui: &mut Ui,
        f: Field,
        label: &str,
        desc: &str,
        show_value: bool,
        control: impl FnOnce(&mut Ui, &mut Settings, Id),
    ) {
        let changed = f.changed(self.s);
        line(ui);
        ui.add_space(8.0);
        let w = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 28.0;
            let mut id = Id::NULL;
            column(ui, w - CONTROL_W - 28.0, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                id = ui.label(strong(label).size(15.0)).id;
                hint(ui, desc);
            });
            column(ui, CONTROL_W, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                control(ui, self.s, id);
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 20.0;
                    if show_value {
                        let c = if changed { ACCENT_TEXT } else { TEXT };
                        ui.label(RichText::new(f.text(self.s)).color(c));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if changed {
                            let stock = f.text(&Settings::stock());
                            let t = if stock == "stock" {
                                "Back to stock".into()
                            } else {
                                format!("Stock: {stock}")
                            };
                            if text_button(ui, t)
                                .on_hover_text("Set back to stock")
                                .clicked()
                            {
                                self.reset = Some(f);
                            }
                        } else {
                            ui.label(RichText::new("Stock").color(MUTED).size(13.5));
                        }
                    });
                });
            });
        });
        ui.add_space(8.0);
    }

    fn on_off(
        &mut self,
        ui: &mut Ui,
        f: Field,
        label: &str,
        desc: &str,
        get: fn(&mut Settings) -> &mut bool,
    ) {
        self.row(ui, f, label, desc, false, |ui, s, id| {
            let v = get(s);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (val, t) in [(false, "Off"), (true, "On")] {
                    let on = *v == val;
                    let text = if on && val {
                        strong(t).color(BG)
                    } else if on {
                        strong(t)
                    } else {
                        RichText::new(t).color(MUTED)
                    };
                    let b = Button::new(text)
                        .fill(match (on, val) {
                            (true, true) => ACCENT,
                            (true, false) => SELECTED,
                            _ => BG,
                        })
                        .corner_radius(if val {
                            egui::CornerRadius {
                                ne: 6,
                                se: 6,
                                ..Default::default()
                            }
                        } else {
                            egui::CornerRadius {
                                nw: 6,
                                sw: 6,
                                ..Default::default()
                            }
                        })
                        .min_size(Vec2::new(64.0, 32.0));
                    if ui.add(b).labelled_by(id).clicked() {
                        *v = val;
                    }
                }
            });
        });
    }
}

fn slider(ui: &mut Ui, id: Id, v: &mut u32, range: std::ops::RangeInclusive<u32>, step: f64) {
    ui.add(
        egui::Slider::new(v, range)
            .step_by(step)
            .handle_shape(egui::style::HandleShape::Circle)
            .show_value(false),
    )
    .labelled_by(id);
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let running = self.flash.lock().unwrap().running;
        if !running {
            self.handle_drops(&ctx);
        }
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
        let wide = ui.available_width() >= PANEL_FROM;
        let loaded = self.loaded.is_some();

        egui::Panel::left("nav")
            .exact_size(if wide { 236.0 } else { 214.0 })
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(SIDE)
                    .inner_margin(Margin::symmetric(14, 18)),
            )
            .show(ui, |ui| {
                ui.add_enabled_ui(!running, |ui| self.sidebar(ui));
            });
        if loaded && wide {
            egui::Panel::right("changes")
                .exact_size(348.0)
                .resizable(false)
                .frame(Frame::new().fill(SIDE).inner_margin(20))
                .show(ui, |ui| {
                    ui.add_enabled_ui(!running, |ui| self.side_panel(ui));
                });
        } else if loaded {
            egui::Panel::bottom("actions")
                .resizable(false)
                .frame(
                    Frame::new()
                        .fill(SIDE)
                        .inner_margin(Margin::symmetric(20, 12)),
                )
                .show(ui, |ui| {
                    ui.add_enabled_ui(!running, |ui| self.bottom_bar(ui));
                });
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(self.page as usize)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(if wide {
                                Margin::symmetric(36, 26)
                            } else {
                                Margin::symmetric(24, 20)
                            })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width().min(860.0));
                                self.banner(ui);
                                self.page(ui, &ctx, wide);
                            });
                    });
            });
        if !running && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            drop_overlay(&ctx);
        }
    }
}

fn drop_overlay(ctx: &egui::Context) {
    let p = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        Id::unique("drop"),
    ));
    let r = ctx.content_rect();
    p.rect_filled(r, 0, BG.gamma_multiply(0.9));
    p.rect_stroke(
        r.shrink(16.0),
        10,
        Stroke::new(2.0, ACCENT),
        egui::StrokeKind::Inside,
    );
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        "Drop a firmware file, a settings file or a logo image",
        FontId::new(20.0, semibold()),
        TEXT,
    );
}

impl App {
    fn go(&mut self, p: Page) {
        self.page = p;
        self.status = None;
        self.undo = None;
    }

    fn choose_firmware(&mut self) {
        if let Some(p) = pick("Open T90 firmware", "T90 firmware", &["atk"]) {
            self.open_file(&p);
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let mut open = false;
        egui::Panel::bottom("file")
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new())
            .show(ui, |ui| {
                let Some(l) = &self.loaded else { return };
                line(ui);
                ui.add_space(4.0);
                Frame::new()
                    .inner_margin(Margin::symmetric(12, 0))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        hint(ui, "Firmware file");
                        ui.add(egui::Label::new(strong(&l.name)).truncate())
                            .on_hover_text(&l.name);
                        hint(ui, &l.id);
                        hint(
                            ui,
                            if l.stock {
                                "Stock, recognized"
                            } else {
                                "Changed earlier by this tool, its settings are loaded"
                            },
                        );
                        ui.add_space(4.0);
                        open = ui.button("Open another…").clicked();
                    });
            });
        if open {
            self.choose_firmware();
        }
        Frame::new()
            .inner_margin(Margin::symmetric(12, 0))
            .show(ui, |ui| ui.label(strong("T90ABC Customizer").size(17.0)));
        ui.add_space(10.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        let ch = if self.loaded.is_some() {
            changes(&self.s)
        } else {
            Vec::new()
        };
        ui.add_enabled_ui(self.loaded.is_some(), |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (p, t) in Page::SETTINGS {
                    let sel = self.page == p && self.loaded.is_some();
                    let n = ch.iter().filter(|f| f.page() == p).count();
                    let count = if n > 0 {
                        format!("{n} changed")
                    } else {
                        String::new()
                    };
                    let b = Button::new(if sel {
                        strong(t).color(TEXT)
                    } else {
                        RichText::new(t).color(NAV_TEXT)
                    })
                    .right_text(RichText::new(count).color(ACCENT_TEXT).size(12.5))
                    .fill(if sel { SELECTED } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .min_size(Vec2::new(ui.available_width(), 36.0));
                    if ui.add(b).clicked() {
                        self.go(p);
                    }
                }
            });
        });
    }

    fn side_panel(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("side_actions")
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(Margin {
                top: 12,
                ..Default::default()
            }))
            .show(ui, |ui| {
                let w = ui.available_width();
                if self.page != Page::Flash
                    && ui
                        .add_sized([w, 44.0], primary("Flash to the iron…"))
                        .clicked()
                {
                    self.go(Page::Flash);
                }
                ui.horizontal(|ui| {
                    let half = Vec2::new((w - ui.spacing().item_spacing.x) / 2.0, 36.0);
                    if ui.add(Button::new("Save .atk…").min_size(half)).clicked() {
                        self.save();
                    }
                    self.settings_menu(ui, half);
                });
            });
        ui.label(strong("On the iron"));
        preview(ui, &self.s.colors);
        hint(ui, "Rough preview, not pixel-exact");
        ui.add_space(10.0);
        let ch = changes(&self.s);
        ui.horizontal(|ui| {
            ui.label(strong(changes_title(ch.len())));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !ch.is_empty() && text_button(ui, "Reset all").clicked() {
                    self.reset_all();
                }
            });
        });
        if ch.is_empty() {
            hint(ui, "Saving now gives back the original firmware.");
        }
        let stock = Settings::stock();
        egui::ScrollArea::vertical()
            .id_salt("changes")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 24.0;
                for f in ch {
                    line(ui);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let link = egui::Link::new(RichText::new(f.label()).color(TEXT));
                        if ui.add(link).on_hover_text("Go to this setting").clicked() {
                            self.go(f.page());
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(f.text(&self.s)).color(ACCENT_TEXT));
                            ui.label(RichText::new(format!("{} →", f.text(&stock))).color(MUTED));
                        });
                    });
                }
            });
    }

    fn bottom_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let n = changes(&self.s).len();
            ui.label(strong(format!("{n} changed")));
            if n > 0 && text_button(ui, "Reset all").clicked() {
                self.reset_all();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.page != Page::Flash && ui.add(primary("Flash…")).clicked() {
                    self.go(Page::Flash);
                }
                if ui.button("Save .atk…").clicked() {
                    self.save();
                }
                self.settings_menu(ui, Vec2::ZERO);
            });
        });
    }

    fn settings_menu(&mut self, ui: &mut Ui, min: Vec2) {
        let b = Button::new("Settings file…").min_size(min);
        egui::containers::menu::MenuButton::from_button(b).ui(ui, |ui| {
            if ui.button("Export settings…").clicked() {
                ui.close();
                self.export_settings();
            }
            if ui.button("Import settings…").clicked() {
                ui.close();
                if let Some(p) = pick("Import settings", "Settings", &["json"]) {
                    self.import_settings(&p);
                }
            }
        });
    }

    /// The last result (saved, imported, or what went wrong), until it is closed.
    fn banner(&mut self, ui: &mut Ui) {
        let Some((ok, m)) = self.status.clone() else {
            return;
        };
        let c = if ok { DONE } else { ERR };
        Frame::new()
            .fill(c.gamma_multiply(0.12))
            .stroke(Stroke::new(1.0, c.gamma_multiply(0.6)))
            .corner_radius(6)
            .inner_margin(Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().interact_size.y = 20.0;
                    let buttons = if self.undo.is_some() { 130.0 } else { 70.0 };
                    let w = ui.available_width() - buttons;
                    column(ui, w, |ui| {
                        ui.add(egui::Label::new(&m).wrap());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if text_button(ui, "Close").clicked() {
                            self.status = None;
                            self.undo = None;
                        }
                        if self.undo.is_some() && text_button(ui, "Undo").clicked() {
                            self.undo_reset();
                        }
                    });
                });
            });
        ui.add_space(12.0);
    }

    fn page(&mut self, ui: &mut Ui, ctx: &egui::Context, wide: bool) {
        if self.page == Page::Flash {
            return self.flash_page(ui, ctx);
        }
        if self.loaded.is_none() {
            return self.start_page(ui);
        }
        match self.page {
            Page::Logo => return self.logo_page(ui),
            Page::Version => return self.version_page(ui),
            _ => {}
        }
        let mut r = Rows {
            s: &mut self.s,
            reset: None,
        };
        match self.page {
            Page::Temperature => temperature_page(ui, &mut r),
            Page::Heater => heater_page(ui, &mut r),
            Page::Colors => colors_page(ui, &mut r, !wide),
            Page::Timing => timing_page(ui, &mut r),
            Page::Tools => tools_page(ui, &mut r),
            Page::Rotation => rotation_page(ui, &mut r),
            Page::Logo | Page::Version | Page::Flash => {}
        }
        if let Some(f) = r.reset {
            self.reset(f);
        }
    }

    fn start_page(&mut self, ui: &mut Ui) {
        heading(
            ui,
            "Open your firmware",
            "Choose ALIENTEK's stock t90.atk, version v1.1.7 (built 2026-11-30), or a file you changed with this tool before. You can also drop it on this window.",
        );
        ui.horizontal(|ui| {
            if ui
                .add(primary("Open t90.atk…").min_size(Vec2::new(150.0, 44.0)))
                .clicked()
            {
                self.choose_firmware();
            }
            if ui
                .add(Button::new("Just flash a file…").min_size(Vec2::new(0.0, 44.0)))
                .clicked()
            {
                self.go(Page::Flash);
            }
        });
        ui.add_space(8.0);
        hint(
            ui,
            "Works entirely offline. Your original file is never changed.",
        );
    }

    fn version_page(&mut self, ui: &mut Ui) {
        heading(
            ui,
            "Version text",
            "The text on the iron's 16. Ver Info page.",
        );
        line(ui);
        ui.add_space(8.0);
        let label = ui.label(strong("Text").size(15.0));
        let edit = ui
            .add(
                egui::TextEdit::singleline(&mut self.ver_text)
                    .char_limit(40)
                    .margin(Margin::symmetric(10, 8))
                    .desired_width(380.0),
            )
            .labelled_by(label.id);
        if edit.changed() {
            self.s.ver = (self.ver_text != STOCK_VER_TEXT).then(|| self.ver_text.clone());
        }
        let mut reset = false;
        ui.horizontal(|ui| match &self.s.ver {
            None => hint(ui, "Stock"),
            Some(t) => {
                match ver_to_format(t) {
                    Ok(f) => ui.label(
                        RichText::new(format!("{} of 23 bytes used", f.len())).color(ACCENT_TEXT),
                    ),
                    Err(e) => ui.label(RichText::new(e.0).color(ERR)),
                };
                reset = text_button(ui, "Back to stock").clicked();
            }
        });
        if reset {
            self.reset(Field::Ver);
        }
        ui.add_space(8.0);
        hint(ui, "Plain ASCII. Use {model} for the A/B/C letter and {version} for the version number; {version} needs {model} somewhere before it. Stock text is T90{model}  V:{version}.");
    }

    fn logo_page(&mut self, ui: &mut Ui) {
        heading(
            ui,
            "Boot logo",
            "The picture shown when the iron starts: 160 × 40 pixels, on black. Any image is scaled to fit. You can also drop one on this window.",
        );
        let custom = self.s.logo.is_some();
        if let Some(t) = &self.logo_tex {
            let w = ui.available_width().min(640.0);
            ui.add(
                egui::Image::new(t)
                    .fit_to_exact_size(Vec2::new(w, w / 4.0))
                    .corner_radius(6),
            );
        }
        ui.horizontal(|ui| {
            if ui.button("Choose image…").clicked() {
                if let Some(p) = pick("Choose a logo image", "Images", &IMAGE_EXT) {
                    self.load_logo(&p);
                }
            }
            let mut refit = false;
            // Only an image picked in this session can be fitted again.
            ui.add_enabled_ui(self.logo_img.is_some(), |ui| {
                egui::ComboBox::from_id_salt("fit")
                    .selected_text(self.fit.label())
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for (f, t) in Fit::ALL {
                            refit |= ui.selectable_value(&mut self.fit, f, t).changed();
                        }
                    });
            });
            if refit {
                self.render_logo();
            }
            if custom {
                if text_button(ui, "Back to stock").clicked() {
                    self.reset(Field::Logo);
                }
            } else {
                hint(ui, "Stock");
            }
        });
    }

    fn flash_page(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        self.look_for_iron(ctx);
        let found = self.look.lock().unwrap().found;
        let (running, progress, msg, err, done) = {
            let f = self.flash.lock().unwrap();
            (f.running, f.progress, f.msg.clone(), f.err, f.done)
        };
        let loaded = self.loaded.is_some();
        ui.add_enabled_ui(!running, |ui| {
            let t = if loaded { "Back to settings" } else { "Back" };
            if text_button(ui, t).clicked() {
                self.go(Page::Temperature);
            }
        });
        let sub = if loaded {
            format!("{}.", changes_title(changes(&self.s).len()))
        } else {
            "Flash an .atk file as it is.".into()
        };
        heading(ui, "Flash to the iron", &sub);
        line(ui);
        ui.add_space(4.0);
        let ready = found || running || done;
        for (i, (t, state)) in [
            ("Unplug the iron from USB", Step::when(ready, true)),
            (
                "Press and hold button B, the one nearest the screen",
                Step::when(ready, true),
            ),
            (
                "Keep holding it and plug in a USB-C data cable (a charge-only cable won't work)",
                Step::when(ready, true),
            ),
            (
                "Let go when the screen shows update mode, after about 4 seconds",
                Step::when(ready, true),
            ),
            (
                if running {
                    "Writing the firmware"
                } else if done {
                    "Firmware written"
                } else {
                    "Press Flash below"
                },
                Step::when(done, ready),
            ),
            ("Wait until the iron restarts", Step::when(done, false)),
        ]
        .into_iter()
        .enumerate()
        {
            step(ui, i + 1, t, state);
        }
        ui.add_space(4.0);
        line(ui);
        ui.add_space(12.0);

        if running {
            ui.horizontal(|ui| {
                ui.label(strong("Don't unplug the iron").size(18.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:.0}%", progress * 100.0))
                            .color(ACCENT_TEXT)
                            .size(26.0),
                    );
                });
            });
            bar(ui, progress);
            hint(ui, &msg);
        } else {
            let (t, c) = if err {
                (msg, ERR)
            } else if done {
                (msg, DONE)
            } else if found {
                ("The iron is in update mode and ready.".into(), DONE)
            } else {
                ("Looking for the iron…".into(), TEXT)
            };
            ui.add(egui::Label::new(strong(t).size(17.0).color(c)).wrap());
        }
        ui.add_space(4.0);
        ui.add_enabled_ui(!running, |ui| {
            ui.horizontal_wrapped(|ui| {
                let size = Vec2::new(0.0, 40.0);
                if loaded
                    && ui
                        .add(primary("Flash modified firmware").min_size(size))
                        .clicked()
                {
                    match self.build() {
                        Ok(out) => self.start_flash(ctx, out, "Modified firmware".into()),
                        Err(e) => self.flash_error(format!("Could not build the firmware: {e}")),
                    }
                }
                if ui
                    .add(Button::new("Flash an .atk file…").min_size(size))
                    .clicked()
                {
                    self.flash_file(ctx);
                }
            });
        });
        ui.add_space(8.0);
        hint(ui, "Flashing modified firmware is at your own risk. If something goes wrong, the bootloader stays intact: enter update mode again and flash the stock t90.atk, so keep that file.");
    }

    fn flash_error(&self, msg: String) {
        *self.flash.lock().unwrap() = FlashState {
            msg,
            err: true,
            ..Default::default()
        };
    }

    fn flash_file(&mut self, ctx: &egui::Context) {
        let Some(p) = pick("Flash an .atk file", "T90 firmware", &["atk"]) else {
            return;
        };
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match std::fs::read(&p) {
            Ok(b) => self.start_flash(ctx, b, name),
            Err(e) => self.flash_error(format!("Cannot read the file: {e}")),
        }
    }
}

fn temperature_page(ui: &mut Ui, r: &mut Rows) {
    heading(
        ui,
        "Temperature",
        "What the readout shows, and which setpoints you can pick.",
    );
    r.row(
        ui,
        Field::Snap,
        "Snap to setpoint",
        "Shows the setpoint when the tip is this close to it. Stock does so within 2 °C and pulls other readings 3 °C toward it. Only the number changes, not the heating. The \"temperature reached\" beep follows the shown number, so it may sound slightly later.",
        false,
        |ui, s, id| {
            let text = SNAP_CHOICES
                .iter()
                .find(|(v, _)| *v == s.snap)
                .map(|(_, t)| t.to_string())
                .unwrap_or_else(|| Field::Snap.text(s));
            egui::ComboBox::from_id_salt("snap")
                .selected_text(text)
                .width(CONTROL_W)
                .show_ui(ui, |ui| {
                    for (v, t) in SNAP_CHOICES {
                        ui.selectable_value(&mut s.snap, v, t);
                    }
                })
                .response
                .labelled_by(id);
        },
    );
    r.row(
        ui,
        Field::Smooth,
        "Readout smoothing",
        "How much of each new reading goes into the shown number. Higher is faster but jumpier; 16/16 shows every raw reading.",
        true,
        |ui, s, id| slider(ui, id, &mut s.smooth, 1..=16, 1.0),
    );
    r.row(
        ui,
        Field::Min,
        "Lowest setpoint",
        "Applies to the setpoint screen and the Temp Preset editor.",
        false,
        |ui, s, id| degrees(ui, id, &mut s.min, 50..=200, 1.0),
    );
    r.row(
        ui,
        Field::Max,
        "Highest setpoint",
        "Can't go above the stock 450 °C, and must be even.",
        false,
        |ui, s, id| {
            degrees(ui, id, &mut s.max, 300..=450, 2.0);
            s.max -= s.max % 2;
        },
    );
    r.row(
        ui,
        Field::PresetStep,
        "Preset editor step",
        "The setpoint screen has its own step in the iron's menu, 2. Temp Step.",
        false,
        |ui, s, id| degrees(ui, id, &mut s.pstep, 1..=50, 1.0),
    );
}

/// A slider with a number box, for values worth typing exactly.
fn degrees(ui: &mut Ui, id: Id, v: &mut u32, range: std::ops::RangeInclusive<u32>, step: f64) {
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = CONTROL_W - 80.0;
        slider(ui, id, v, range.clone(), step);
        ui.add_sized(
            [72.0, 32.0],
            egui::DragValue::new(v)
                .range(range)
                .speed(step)
                .suffix(" °C"),
        )
        .labelled_by(id);
    });
}

fn heater_page(ui: &mut Ui, r: &mut Rows) {
    heading(
        ui,
        "Heater",
        "Changes to how the iron heats. Tested in an emulator only, not yet on an iron.",
    );
    r.on_off(
        ui,
        Field::Settle,
        "Less overshoot",
        "Stops the tip shooting past the setpoint after a big temperature step. In simulation a T90B overshot by about 1 °C instead of 8 °C, just as fast. It helps the T90A too. Leave it off on a T90C, where it did not help and held the temperature slightly less steadily.",
        |s| &mut s.settle,
    );
    r.on_off(
        ui,
        Field::SetHeat,
        "Keep heating while adjusting",
        "Stock switches the heater off while the setpoint screen is open, so the tip cools by about 20 °C. With this on, it holds the old setpoint until the new one is set.",
        |s| &mut s.setheat,
    );
    r.on_off(
        ui,
        Field::Protect,
        "Extra heater protection",
        "Check tip: stops heating if the heater runs at full power for 6 to 12 seconds without the measured temperature moving. Take the tip out and put it back to clear it.\n\nMOS Err with a repeating alarm: the tip reads 500 °C or more for a second. The heater is stuck on, so unplug the iron.\n\nNTC Err: the handle sensor reads above 80 °C or below -40 °C. Stock restarts over and over instead.\n\nThis turns off the firmware's debug log, which only comes out on an internal pin.",
        |s| &mut s.protect,
    );
}

fn colors_page(ui: &mut Ui, r: &mut Rows, with_preview: bool) {
    heading(
        ui,
        "Colors",
        "The screen uses 16-bit color, so your pick is rounded to the nearest one it can show. Icons and pictures keep their own colors.",
    );
    if with_preview {
        preview(ui, &r.s.colors);
        hint(ui, "Rough preview, not pixel-exact");
        ui.add_space(8.0);
    }
    for (i, (_, _, label)) in COLOR_KEYS.iter().enumerate() {
        let code = format!("Screen color 0x{:04X}", r.s.colors[i]);
        r.row(ui, Field::Color(i), label, &code, true, |ui, s, id| {
            ui.spacing_mut().interact_size.x = CONTROL_W;
            let mut rgb = c565_to_rgb(s.colors[i]);
            let b = ui.color_edit_button_srgb(&mut rgb).labelled_by(id);
            if b.changed() {
                s.colors[i] = rgb_to_565(rgb[0], rgb[1], rgb[2]);
            }
        });
    }
}

fn timing_page(ui: &mut Ui, r: &mut Rows) {
    heading(
        ui,
        "Timing",
        "Counted in the firmware's 50 ms screen ticks, so times are approximate.",
    );
    r.row(
        ui,
        Field::Boot,
        "Logo pause after boot",
        "How long the boot logo stays on the screen.",
        true,
        |ui, s, id| slider(ui, id, &mut s.boot, 0..=24, 1.0),
    );
    r.row(
        ui,
        Field::SetpointTimeout,
        "Setpoint screen closes after",
        "Time without a button press before it goes back to the main screen.",
        true,
        |ui, s, id| slider(ui, id, &mut s.tsp, 10..=250, 10.0),
    );
    r.row(
        ui,
        Field::MenuTimeout,
        "Menu and editors close after",
        "The same for the menu and the pages in it.",
        true,
        |ui, s, id| slider(ui, id, &mut s.tmenu, 20..=250, 10.0),
    );
}

fn tools_page(ui: &mut Ui, r: &mut Rows) {
    heading(
        ui,
        "Tools screen",
        "A spirit level and live readings, in the iron's own menu.",
    );
    r.on_off(
        ui,
        Field::Tools,
        "Replace 16. Ver Info with Tools",
        "The menu entry becomes 16.Tools (other languages keep their label). Inside, A switches pages (Version, Level, Debug) and B goes back to the menu.\n\nLevel is a plumb indicator for jobs like heat inserts. It shows how far the tip is from pointing straight down, in 0.1° steps and green within 0.5°, with a target that shows which way it leans. Hold A to set the current position as vertical. Auto-rotation is paused while it is open.\n\nDebug shows tip temperature, setpoint, raw ADC, cold-junction temperature, input voltage and current, PWM, tip resistance, fault flags and raw accelerometer values.\n\nAdds about 1.8 KB of new code in unused flash.",
        |s| &mut s.tools,
    );
}

fn rotation_page(ui: &mut Ui, r: &mut Rows) {
    heading(
        ui,
        "Auto-rotation",
        "Only matters when the iron's rotation setting is on Auto.",
    );
    r.row(
        ui,
        Field::Rot,
        "Accelerometer axes",
        "The firmware picks the axis order from the hardware version stored on your iron. If the screen flips at the wrong angle, choose Swapped: it fixes a flip point that is off by 90°.",
        false,
        |ui, s, id| {
            egui::ComboBox::from_id_salt("rot")
                .selected_text(if s.rot == Rot::Swapped {
                    "Swapped"
                } else {
                    "Stock"
                })
                .width(CONTROL_W)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut s.rot, Rot::Stock, "Stock");
                    ui.selectable_value(&mut s.rot, Rot::Swapped, "Swapped");
                })
                .response
                .labelled_by(id);
        },
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Later,
    Now,
    Done,
}

impl Step {
    fn when(done: bool, now: bool) -> Step {
        match (done, now) {
            (true, _) => Step::Done,
            (_, true) => Step::Now,
            _ => Step::Later,
        }
    }
}

/// One numbered instruction, ticked off once the app can tell it is done.
fn step(ui: &mut Ui, n: usize, t: &str, state: Step) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
        let (p, c) = (ui.painter(), r.center());
        match state {
            Step::Done => {
                p.circle_filled(c, 13.0, DONE);
                let pts = [(-5.5, 0.5), (-1.5, 4.5), (5.5, -4.0)];
                p.line(
                    pts.map(|(x, y)| c + Vec2::new(x, y)).to_vec(),
                    Stroke::new(2.0, BG),
                );
            }
            _ => {
                let on = state == Step::Now;
                p.circle_stroke(c, 12.5, Stroke::new(1.0, if on { ACCENT } else { BORDER }));
                p.text(
                    c,
                    Align2::CENTER_CENTER,
                    n.to_string(),
                    FontId::new(14.0, semibold()),
                    if on { ACCENT_TEXT } else { MUTED },
                );
            }
        }
        let c = match state {
            Step::Now => TEXT,
            Step::Done => NAV_TEXT,
            Step::Later => MUTED,
        };
        ui.add(egui::Label::new(RichText::new(t).color(c).size(15.5)).wrap());
    });
}

fn bar(ui: &mut Ui, progress: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 12.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 6, SELECTED);
    let w = r.width() * progress.clamp(0.0, 1.0);
    p.rect_filled(Rect::from_min_size(r.min, Vec2::new(w, 12.0)), 6, ACCENT);
}

/// Rough mock-up of the main screen in the chosen colors (same layout as the HTML tool).
fn preview(ui: &mut Ui, colors: &[u16; 4]) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every setting changed. Written out in full so that a new setting doesn't compile until it
    /// is added here, and then fails below until it has a `Field`.
    fn all_changed() -> Settings {
        Settings {
            snap: Snap::Within(0),
            rot: Rot::Swapped,
            tools: true,
            colors: [1, 2, 3, 4],
            smooth: 10,
            boot: 4,
            min: 150,
            max: 420,
            pstep: 5,
            tsp: 80,
            tmenu: 160,
            settle: true,
            setheat: true,
            protect: true,
            ver: Some("Mine {model}".into()),
            logo: Some(vec![0; LOGO_BYTES]),
        }
    }

    #[test]
    fn stock_has_no_changes() {
        assert!(changes(&Settings::stock()).is_empty());
    }

    #[test]
    fn every_setting_is_listed_and_can_be_reset() {
        let mut s = all_changed();
        assert_eq!(changes(&s), Field::ALL);
        for (i, f) in Field::ALL.into_iter().enumerate() {
            f.reset(&mut s);
            assert!(!f.changed(&s), "{f:?}");
            assert_eq!(changes(&s).len(), Field::ALL.len() - i - 1);
        }
        assert!(s == Settings::stock());
    }
}
