//! Colours, fonts, pictures and the few widgets egui doesn't have. Pictures come from assets/make_assets.py.

use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Rect, RichText, Sense,
    Stroke, StrokeKind, TextureFilter, TextureHandle, TextureId, TextureOptions, Ui, Vec2, pos2, vec2,
};

// The window has no colours of its own: white is what is on or pressed, and the colours belong to the pages.
pub const TEXT: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF5);
pub const MUTED: Color32 = Color32::from_rgb(0xA3, 0xA3, 0xAB);
pub const BACK: Color32 = Color32::from_rgb(0x0F, 0x0F, 0x11);
pub const PANEL: Color32 = Color32::from_rgb(0x19, 0x19, 0x1C);
pub const PILL: Color32 = Color32::from_rgb(0x28, 0x28, 0x2C);
pub const BORDER: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x33);
pub const GOOD: Color32 = Color32::from_rgb(0x35, 0xD6, 0x7F);
pub const BAD: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x5E);
const PILL_HOVER: Color32 = Color32::from_rgb(0x38, 0x38, 0x3E);

/// Same order as ICONS in assets/make_assets.py.
#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Logo,
    Clock,
    Monitor,
    Music,
    Gamepad,
    Signal,
    Page,
    Plus,
    Windows,
    Gear,
    Log,
    Cloud,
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
    Plane,
}

#[derive(Clone, Copy)]
pub struct Art {
    icons: TextureId,
}

/// The handle must be kept, or the texture is freed.
pub fn load(ctx: &egui::Context) -> (Art, TextureHandle) {
    apply(ctx);
    let image = image::load_from_memory(include_bytes!("../../assets/icons.png")).expect("bundled picture").to_rgba8();
    let image = ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], &image);
    let small = TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR };
    let handle = ctx.load_texture("icons", image, small);
    (Art { icons: handle.id() }, handle)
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
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.menu_corner_radius = CornerRadius::same(12);
        v.extreme_bg_color = BACK;
        v.selection.bg_fill = Color32::WHITE;
        v.selection.stroke = Stroke::new(1.0, BACK);
        v.slider_trailing_fill = true;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        v.widgets.noninteractive.fg_stroke.color = TEXT;
        let look = [
            (&mut v.widgets.inactive, PILL, PILL, TEXT),
            (&mut v.widgets.hovered, PILL_HOVER, PILL_HOVER, Color32::WHITE),
            (&mut v.widgets.active, PILL_HOVER, Color32::WHITE, Color32::WHITE),
            (&mut v.widgets.open, PILL_HOVER, PILL_HOVER, Color32::WHITE),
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

impl Art {
    pub fn icon(&self, icon: Icon, size: f32) -> egui::Image<'static> {
        let (column, row) = ((icon as u8 % 8) as f32, (icon as u8 / 8) as f32);
        // The sheet has 8 x 4 squares, each with an empty edge of 1/8.
        let inset = 0.09;
        let min = pos2((column + inset) / 8.0, (row + inset) / 4.0);
        let max = pos2((column + 1.0 - inset) / 8.0, (row + 1.0 - inset) / 4.0);
        egui::Image::new((self.icons, Vec2::splat(size))).uv(Rect::from_min_max(min, max))
    }

    /// A picture on a square in the page's own colour.
    pub fn tile(&self, ui: &Ui, rect: Rect, icon: Icon, color: Color32) {
        ui.painter().rect_filled(rect, rect.width() * 0.3, color);
        self.icon(icon, rect.width()).paint_at(ui, rect.shrink(rect.width() * 0.2));
    }

    pub fn button(&self, icon: Icon, text: &str) -> egui::Button<'static> {
        egui::Button::image_and_text(self.icon(icon, 18.0), text.to_owned()).min_size(vec2(0.0, 36.0)).corner_radius(18)
    }

    /// The filled white button, also for something that is on.
    pub fn white(&self, icon: Icon, text: &str) -> egui::Button<'static> {
        let label = RichText::new(text).color(BACK);
        egui::Button::image_and_text(self.icon(icon, 18.0).tint(BACK), label).min_size(vec2(0.0, 36.0)).corner_radius(18).fill(Color32::WHITE)
    }

    /// A button that fills up from the left; `part` goes from 0 to 1.
    pub fn filling(&self, ui: &mut Ui, icon: Icon, text: &str, part: f32) -> egui::Response {
        let (back, fill) = (ui.painter().add(egui::Shape::Noop), ui.painter().add(egui::Shape::Noop));
        let response = ui.add(self.button(icon, text).fill(Color32::TRANSPARENT).stroke(Stroke::NONE));
        let rect = response.rect;
        let color = if response.hovered() { PILL_HOVER } else { PILL };
        ui.painter().set(back, egui::Shape::rect_filled(rect, 18, color));
        // Cutting off a full button keeps the round corners right at every width.
        let done = rect.with_max_x(rect.left() + rect.width() * part.clamp(0.0, 1.0));
        let grey = Color32::from_gray(0x62); // keeps the white text readable
        ui.painter().with_clip_rect(done.intersect(ui.clip_rect())).set(fill, egui::Shape::rect_filled(rect, 18, grey));
        response
    }

    pub fn toggle(&self, ui: &mut Ui, on: &mut bool, name: &str) -> egui::Response {
        let (rect, mut response) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
        if response.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
        let part = ui.ctx().animate_bool(response.id, *on);
        let painter = ui.painter();
        painter.rect_filled(rect, 11, PILL_HOVER.lerp_to_gamma(Color32::WHITE, part));
        if response.has_focus() || response.hovered() {
            painter.rect_stroke(rect, 11, Stroke::new(1.0, Color32::WHITE), StrokeKind::Outside);
        }
        let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, part);
        painter.circle_filled(pos2(x, rect.center().y), 8.0, Color32::WHITE.lerp_to_gamma(BACK, part));
        response
    }

    /// A rounded box; returns the room inside it.
    pub fn card(&self, ui: &Ui, rect: Rect) -> Rect {
        ui.painter().rect_filled(rect, 20, PANEL);
        rect.shrink(18.0)
    }
}
