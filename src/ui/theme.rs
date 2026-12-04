use eframe::egui::{self, Color32, Stroke};

/// 从未预乘 RGBA 常量安全构造 `Color32`（避免误用 `from_rgba_premultiplied` 产生加法过曝）
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

// 魔兽插件暗黑/金属金主题色板（参考 WoW HUD Edit Mode / BigWigs / DBM / WeakAuras）
pub const PANEL_BG: Color32 = rgba(16, 18, 24, 240);
pub const PANEL_HEADER_BG: Color32 = rgba(24, 28, 38, 246);
pub const PANEL_BORDER: Color32 = Color32::from_rgb(138, 114, 68);
pub const PANEL_BORDER_SUBTLE: Color32 = Color32::from_rgb(56, 62, 76);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(242, 244, 248);
pub const TEXT_GOLD: Color32 = Color32::from_rgb(244, 206, 112);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(154, 162, 178);
pub const TEXT_OUTLINE: Color32 = rgba(0, 0, 0, 225);

pub const BAR_TRACK: Color32 = rgba(12, 15, 22, 205);
pub const BAR_BORDER: Color32 = rgba(0, 0, 0, 235);
pub const BAR_INNER_HIGHLIGHT: Color32 = rgba(255, 255, 255, 36);

// 编辑模式标志性魔兽蓝高亮框 & 磁吸辅助线
pub const EDIT_BOX_FILL: Color32 = rgba(68, 176, 238, 42);
pub const EDIT_BOX_FILL_SELECTED: Color32 = rgba(92, 198, 255, 76);
pub const EDIT_BOX_STROKE: Color32 = rgba(116, 212, 255, 210);
pub const EDIT_BOX_STROKE_SELECTED: Color32 = Color32::from_rgb(255, 218, 108);
pub const EDIT_GRID_LINE: Color32 = rgba(120, 185, 235, 34);
pub const EDIT_GRID_MAJOR: Color32 = rgba(135, 205, 255, 68);
pub const EDIT_SNAP_GUIDE: Color32 = rgba(255, 208, 72, 220);

// 类别语义颜色（用于左侧色条、进度条填充、WA 方格边框）
pub const COLOR_CAMP: Color32 = Color32::from_rgb(188, 146, 72);
pub const COLOR_STACK_IDLE: Color32 = Color32::from_rgb(84, 158, 228);
pub const COLOR_STACK_WINDOW: Color32 = Color32::from_rgb(245, 194, 48);
pub const COLOR_BOUNTY: Color32 = Color32::from_rgb(232, 176, 52);
pub const COLOR_WATER: Color32 = Color32::from_rgb(56, 186, 235);
pub const COLOR_POWER: Color32 = Color32::from_rgb(168, 92, 242);
pub const COLOR_LOTUS: Color32 = Color32::from_rgb(52, 198, 148);
pub const COLOR_WISDOM: Color32 = Color32::from_rgb(214, 78, 174);

pub const COLOR_ITEM_CD: Color32 = Color32::from_rgb(44, 128, 232);
pub const COLOR_READY: Color32 = Color32::from_rgb(76, 208, 118);

pub const COLOR_WARN: Color32 = Color32::from_rgb(228, 66, 52);
pub const COLOR_WARN_BRIGHT: Color32 = Color32::from_rgb(255, 112, 82);
pub const COLOR_URGENT_TEXT: Color32 = Color32::from_rgb(255, 86, 72);

pub const COLOR_ENEMY_VISIBLE: Color32 = Color32::from_rgb(64, 196, 168);
pub const COLOR_ENEMY_MISSING: Color32 = Color32::from_rgb(224, 126, 44);
pub const COLOR_ENEMY_MISSING_LONG: Color32 = Color32::from_rgb(212, 56, 48);

pub const COLOR_ERROR: Color32 = Color32::from_rgb(235, 108, 108);

/// 将颜色乘以透明度系数 (0.0..=1.0)
pub fn with_opacity(color: Color32, opacity: f32) -> Color32 {
    let factor = opacity.clamp(0.0, 1.0);
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, ((a as f32) * factor).round() as u8)
}

/// 轻微提亮或压暗颜色（用于魔兽 StatusBar 纵向渐变与游标发光）
pub fn scale_rgb(color: Color32, factor: f32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(
        ((r as f32) * factor).clamp(0.0, 255.0) as u8,
        ((g as f32) * factor).clamp(0.0, 255.0) as u8,
        ((b as f32) * factor).clamp(0.0, 255.0) as u8,
        a,
    )
}

pub fn install_fonts(ctx: &egui::Context) {
    let bytes = [
        r"C:\Windows\Fonts\msyhbd.ttc",
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
    ]
    .into_iter()
    .find_map(|path| std::fs::read(path).ok());
    let Some(bytes) = bytes else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "ui".to_owned(),
        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "ui".to_owned());
    }
    ctx.set_fonts(fonts);
}

pub fn apply_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = PANEL_BG;
    visuals.window_stroke = Stroke::new(1.0, PANEL_BORDER);
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.extreme_bg_color = Color32::from_rgb(14, 16, 22);
    visuals.faint_bg_color = Color32::from_rgb(26, 30, 40);
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = Color32::from_rgb(56, 128, 214);
    visuals.selection.stroke = Stroke::new(1.0, TEXT_GOLD);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, PANEL_BORDER_SUBTLE);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(32, 37, 48);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(32, 37, 48);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, PANEL_BORDER_SUBTLE);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(46, 54, 70);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(46, 54, 70);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, PANEL_BORDER);
    visuals.widgets.active.bg_fill = Color32::from_rgb(58, 120, 192);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, TEXT_GOLD);
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.interaction.selectable_labels = false;
    });
}

pub fn wow_window_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL_BG)
        .stroke(Stroke::new(1.5, PANEL_BORDER))
        .corner_radius(4.0)
        .inner_margin(12.0)
}
