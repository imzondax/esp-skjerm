//! Colours, fonts, pictures and the few widgets egui doesn't have. Pictures come from assets/make_assets.py.

use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, TextureFilter, TextureHandle, TextureId, TextureOptions, Ui, Vec2, epaint::RectShape, pos2, vec2,
};

pub const TEXT: Color32 = Color32::from_rgb(0xDD, 0xE1, 0xF7);
pub const MUTED: Color32 = Color32::from_rgb(0x97, 0x9F, 0xC6);
pub const ACCENT: Color32 = Color32::from_rgb(0x3B, 0x9D, 0xFF);
pub const PURPLE: Color32 = Color32::from_rgb(0x8F, 0x55, 0xFA);
pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x2D, 0x52);
pub const GOOD: Color32 = Color32::from_rgb(0x1F, 0xD1, 0x55);
pub const BAD: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x7E);
const PILL: Color32 = Color32::from_rgb(0x1D, 0x22, 0x40);
const PILL_HOVER: Color32 = Color32::from_rgb(0x2A, 0x31, 0x5C);
const WELL: Color32 = Color32::from_rgb(0x0C, 0x0F, 0x20);

/// Same order as ICONS in assets/make_assets.py.
#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Logo,
    Layers,
    Clock,
    Monitor,
    Music,
    Gamepad,
    Signal,
    Page,
    Plus,
    Windows,
    Gear,
    Shown,
    Wrench,
    Log,
    Globe,
    Refresh,
    Sun,
    Up,
    Down,
    Previous,
    Play,
    Pause,
    Next,
    Pin,
    Check,
    Minimize,
    Maximize,
    Close,
    Trash,
    Trophy,
    Flag,
}

#[derive(Clone, Copy)]
pub struct Art {
    icons: TextureId,
    pub background: TextureId,
    pub waves: TextureId,
    /// Left to right, blue to purple.
    accent: TextureId,
    /// Top to bottom.
    card: TextureId,
}

/// The handles must be kept, or the textures are freed.
pub fn load(ctx: &egui::Context) -> (Art, Vec<TextureHandle>) {
    apply(ctx);
    let mut handles = Vec::new();
    let mut add = |name: &str, image: ColorImage, options| {
        handles.push(ctx.load_texture(name, image, options));
        handles.last().unwrap().id()
    };
    let png = |bytes| {
        let image = image::load_from_memory(bytes).expect("bundled picture").to_rgba8();
        ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], &image)
    };
    let small = TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR };
    let two = |size, a, b| ColorImage::new(size, vec![a, b]);
    let art = Art {
        icons: add("icons", png(include_bytes!("../../assets/icons.png")), small),
        background: add("background", png(include_bytes!("../../assets/background.png")), TextureOptions::LINEAR),
        waves: add("waves", png(include_bytes!("../../assets/waves.png")), TextureOptions::LINEAR),
        accent: add("accent", two([2, 1], ACCENT, PURPLE), TextureOptions::LINEAR),
        card: add("card", two([1, 2], Color32::from_rgb(0x12, 0x17, 0x32), Color32::from_rgb(0x0A, 0x0D, 0x1E)), TextureOptions::LINEAR),
    };
    (art, handles)
}

fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut bold = fonts.families[&FontFamily::Proportional].clone();
    // Segoe UI comes with Windows; without it the built-in font is used.
    for (name, file) in [("segoe", "segoeui.ttf"), ("segoe-bold", "seguisb.ttf")] {
        if let Ok(data) = std::fs::read(format!(r"C:\Windows\Fonts\{file}")) {
            fonts.font_data.insert(name.into(), FontData::from_owned(data).into());
            let family = if name == "segoe" { fonts.families.get_mut(&FontFamily::Proportional).unwrap() } else { &mut bold };
            family.insert(0, name.into());
        }
    }
    fonts.families.insert(FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        for (_, font) in style.text_styles.iter_mut() {
            font.size += 1.0;
        }
        let v = &mut style.visuals;
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = Color32::from_rgb(0x14, 0x19, 0x34);
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.menu_corner_radius = CornerRadius::same(12);
        v.extreme_bg_color = WELL;
        v.selection.bg_fill = Color32::from_rgb(0x2B, 0x7B, 0xF5);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.slider_trailing_fill = true;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        v.widgets.noninteractive.fg_stroke.color = TEXT;
        let look = [
            (&mut v.widgets.inactive, PILL, BORDER, TEXT),
            (&mut v.widgets.hovered, PILL_HOVER, ACCENT, Color32::WHITE),
            (&mut v.widgets.active, PILL_HOVER, PURPLE, Color32::WHITE),
            (&mut v.widgets.open, PILL_HOVER, ACCENT, Color32::WHITE),
        ];
        for (w, fill, border, text) in look {
            w.weak_bg_fill = fill;
            w.bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, border);
            w.fg_stroke.color = text;
            w.corner_radius = CornerRadius::same(10);
            w.expansion = 0.0;
        }
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.icon_width = 18.0;
        style.spacing.icon_width_inner = 11.0;
    });
}

pub fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, FontFamily::Name("bold".into()))).color(Color32::WHITE)
}

/// The down arrow of a drop-down menu.
pub fn chevron(ui: &Ui, rect: Rect, visuals: &egui::style::WidgetVisuals, _: bool) {
    let (c, stroke) = (rect.center(), Stroke::new(1.8, visuals.fg_stroke.color));
    ui.painter().line(vec![c + vec2(-4.0, -2.0), c + vec2(0.0, 2.0), c + vec2(4.0, -2.0)], stroke);
}

pub const FULL: Rect = Rect { min: Pos2::ZERO, max: Pos2 { x: 1.0, y: 1.0 } };

impl Art {
    pub fn icon(&self, icon: Icon, size: f32) -> egui::Image<'static> {
        let (column, row) = ((icon as u8 % 8) as f32, (icon as u8 / 8) as f32);
        // The sheet has 8 x 4 squares, each with an empty edge of 1/8.
        let inset = 0.09;
        let min = pos2((column + inset) / 8.0, (row + inset) / 4.0);
        let max = pos2((column + 1.0 - inset) / 8.0, (row + 1.0 - inset) / 4.0);
        egui::Image::new((self.icons, Vec2::splat(size))).uv(Rect::from_min_max(min, max))
    }

    pub fn button(&self, icon: Icon, text: &str) -> egui::Button<'static> {
        egui::Button::image_and_text(self.icon(icon, 18.0), text.to_owned()).min_size(vec2(0.0, 36.0)).corner_radius(12)
    }

    /// The filled blue button.
    pub fn primary(&self, ui: &mut Ui, icon: Icon, text: &str) -> egui::Response {
        let back = ui.painter().add(egui::Shape::Noop);
        let clear = Color32::TRANSPARENT;
        let label = RichText::new(text).color(Color32::WHITE);
        let button = egui::Button::image_and_text(self.icon(icon, 18.0), label).min_size(vec2(0.0, 36.0)).corner_radius(12);
        let response = ui.add(button.fill(clear).stroke(Stroke::NONE));
        // Only the blue half of the gradient, as white text is hard to read on the purple.
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(0.6, 1.0));
        let tint = if response.hovered() { Color32::WHITE } else { Color32::from_gray(225) };
        ui.painter().set(back, RectShape::filled(response.rect, 12, tint).with_texture(self.accent, uv));
        response
    }

    /// A button that fills up from the left; `part` goes from 0 to 1.
    pub fn filling(&self, ui: &mut Ui, icon: Icon, text: &str, part: f32) -> egui::Response {
        let (back, fill) = (ui.painter().add(egui::Shape::Noop), ui.painter().add(egui::Shape::Noop));
        let response = ui.add(self.button(icon, text).fill(Color32::TRANSPARENT));
        let rect = response.rect;
        let color = if response.hovered() { PILL_HOVER } else { PILL };
        ui.painter().set(back, RectShape::filled(rect, 12, color));
        // Cutting off a full button keeps the round corners right at every width.
        let done = rect.with_max_x(rect.left() + rect.width() * part.clamp(0.0, 1.0));
        let tint = Color32::from_gray(190); // keeps the white text readable
        let shape = RectShape::filled(rect, 12, tint).with_texture(self.accent, FULL);
        ui.painter().with_clip_rect(done.intersect(ui.clip_rect())).set(fill, shape);
        response
    }

    pub fn toggle(&self, ui: &mut Ui, on: &mut bool, name: &str) -> egui::Response {
        let (rect, mut response) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
        if response.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
        let painter = ui.painter();
        if *on {
            painter.add(RectShape::filled(rect, 11, Color32::WHITE).with_texture(self.accent, FULL));
        } else {
            painter.rect_filled(rect, 11, PILL_HOVER);
        }
        if response.has_focus() || response.hovered() {
            painter.rect_stroke(rect, 11, Stroke::new(1.0, Color32::WHITE), StrokeKind::Outside);
        }
        let x = if *on { rect.right() - 11.0 } else { rect.left() + 11.0 };
        painter.circle_filled(pos2(x, rect.center().y), 8.0, Color32::WHITE);
        response
    }

    /// A rounded box; returns the room inside it.
    pub fn card(&self, ui: &Ui, rect: Rect) -> Rect {
        let painter = ui.painter();
        painter.add(RectShape::filled(rect, 20, Color32::WHITE).with_texture(self.card, FULL));
        painter.rect_stroke(rect, 20, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        rect.shrink(18.0)
    }

    /// The row that is selected.
    pub fn glow(&self, ui: &Ui, rect: Rect) {
        let tint = Color32::from_rgba_unmultiplied(110, 130, 255, 150);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(0.4, 1.0));
        ui.painter().add(RectShape::filled(rect, 12, tint).with_texture(self.accent, uv));
    }
}
