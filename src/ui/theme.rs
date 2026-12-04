use eframe::egui::{self, Color32, Stroke};

/// 从未预乘 RGBA 常量安全构造 `Color32`（避免误用 `from_rgba_premultiplied` 产生加法过曝）
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiTheme {
    Dark,
    Light,
}

impl UiTheme {
    pub fn from_config(value: &str) -> Self {
        if value == "light" {
            Self::Light
        } else {
            Self::Dark
        }
    }
}

/// 设置面板与 HUD 编辑控制窗的高对比护眼色板（按 dark / light 主题独立调优）
#[derive(Debug, Clone, Copy)]
pub struct PanelPalette {
    pub dark_mode: bool,
    pub window_bg: Color32,
    pub title_bar_bg: Color32,
    pub panel_border: Color32,
    pub border_subtle: Color32,
    pub title_text: Color32,
    pub section_text: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub widget_bg: Color32,
    pub widget_border: Color32,
    pub widget_hover_bg: Color32,
    pub widget_hover_border: Color32,
    pub selected_bg: Color32,
    pub selected_text: Color32,
    pub selected_border: Color32,
    pub input_bg: Color32,
    pub faint_bg: Color32,
    pub status_ok: Color32,
    pub status_warn: Color32,
    pub status_error: Color32,
    pub save_btn_bg: Color32,
    pub save_btn_text: Color32,
    pub banner_bg: Color32,
    pub banner_border: Color32,
    pub banner_text: Color32,
}

/// Dark-A：深海石板蓝（Slate Ocean）— 低眩光深蓝灰 + 冰川白标题 + 钴蓝纯白选中态
pub const DARK_PALETTE: PanelPalette = PanelPalette {
    dark_mode: true,
    window_bg: Color32::from_rgb(26, 31, 43),          // #1A1F2B
    title_bar_bg: Color32::from_rgb(37, 44, 61),       // #252C3D
    panel_border: Color32::from_rgb(84, 102, 136),     // #546688
    border_subtle: Color32::from_rgb(60, 72, 96),      // #3C4860
    title_text: Color32::from_rgb(243, 247, 255),      // #F3F7FF
    section_text: Color32::from_rgb(124, 196, 250),    // #7CC4FA
    text_primary: Color32::from_rgb(230, 236, 245),    // #E6ECF5
    text_muted: Color32::from_rgb(168, 181, 201),      // #A8B5C9
    widget_bg: Color32::from_rgb(40, 49, 68),          // #283144
    widget_border: Color32::from_rgb(70, 83, 110),     // #46536E
    widget_hover_bg: Color32::from_rgb(53, 66, 92),    // #35425C
    widget_hover_border: Color32::from_rgb(104, 152, 216), // #6898D8
    selected_bg: Color32::from_rgb(37, 99, 235),       // #2563EB
    selected_text: Color32::WHITE,                     // #FFFFFF
    selected_border: Color32::from_rgb(147, 197, 253), // #93C5FD
    input_bg: Color32::from_rgb(19, 23, 33),           // #131721
    faint_bg: Color32::from_rgb(33, 39, 54),           // #212736
    status_ok: Color32::from_rgb(82, 214, 138),        // #52D68A
    status_warn: Color32::from_rgb(250, 204, 85),      // #FACC55
    status_error: Color32::from_rgb(248, 128, 128),    // #F88080
    save_btn_bg: Color32::from_rgb(30, 134, 84),       // #1E8654
    save_btn_text: Color32::WHITE,
    banner_bg: rgba(26, 31, 43, 246),
    banner_border: Color32::from_rgb(104, 152, 216),
    banner_text: Color32::from_rgb(243, 247, 255),
};

/// Light-A：云雾纸白 + 钴蓝（Soft Paper Blue）— 柔雾浅灰白 + 深墨蓝字 + 钴蓝纯白选中态
pub const LIGHT_PALETTE: PanelPalette = PanelPalette {
    dark_mode: false,
    window_bg: Color32::from_rgb(244, 246, 249),       // #F4F6F9
    title_bar_bg: Color32::from_rgb(227, 232, 240),    // #E3E8F0
    panel_border: Color32::from_rgb(156, 171, 194),    // #9CABC2
    border_subtle: Color32::from_rgb(200, 209, 222),   // #C8D1DE
    title_text: Color32::from_rgb(20, 27, 41),         // #141B29
    section_text: Color32::from_rgb(29, 78, 216),      // #1D4ED8
    text_primary: Color32::from_rgb(30, 38, 52),       // #1E2634
    text_muted: Color32::from_rgb(78, 91, 110),        // #4E5B6E
    widget_bg: Color32::from_rgb(228, 234, 244),       // #E4EAF4
    widget_border: Color32::from_rgb(184, 195, 212),   // #B8C3D4
    widget_hover_bg: Color32::from_rgb(212, 224, 245), // #D4E0F5
    widget_hover_border: Color32::from_rgb(59, 130, 246), // #3B82F6
    selected_bg: Color32::from_rgb(37, 99, 235),       // #2563EB
    selected_text: Color32::WHITE,                     // #FFFFFF
    selected_border: Color32::from_rgb(29, 78, 216),   // #1D4ED8
    input_bg: Color32::WHITE,                          // #FFFFFF
    faint_bg: Color32::from_rgb(235, 239, 245),        // #EBEFF5
    status_ok: Color32::from_rgb(21, 128, 61),         // #15803D
    status_warn: Color32::from_rgb(180, 83, 9),        // #B45309
    status_error: Color32::from_rgb(185, 28, 28),      // #B91C1C
    save_btn_bg: Color32::from_rgb(22, 130, 76),       // #16824C
    save_btn_text: Color32::WHITE,
    banner_bg: rgba(244, 246, 249, 248),
    banner_border: Color32::from_rgb(59, 130, 246),
    banner_text: Color32::from_rgb(20, 27, 41),
};

pub fn palette(theme: UiTheme) -> &'static PanelPalette {
    match theme {
        UiTheme::Dark => &DARK_PALETTE,
        UiTheme::Light => &LIGHT_PALETTE,
    }
}

// --- 游戏内透明 HUD 覆盖层色板（始终保持高对比黑描边 + 语义色彩）---
pub const PANEL_BORDER_SUBTLE: Color32 = Color32::from_rgb(56, 62, 76);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(245, 247, 252);
pub const TEXT_GOLD: Color32 = Color32::from_rgb(248, 214, 118);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(174, 184, 200);
pub const TEXT_OUTLINE: Color32 = rgba(0, 0, 0, 230);

pub const BAR_TRACK: Color32 = rgba(12, 15, 22, 205);
pub const BAR_BORDER: Color32 = rgba(0, 0, 0, 235);
pub const BAR_INNER_HIGHLIGHT: Color32 = rgba(255, 255, 255, 36);

// 编辑模式标志性魔兽蓝高亮框 & 磁吸辅助线
pub const EDIT_BOX_FILL: Color32 = rgba(68, 176, 238, 40);
pub const EDIT_BOX_FILL_SELECTED: Color32 = rgba(92, 198, 255, 76);
pub const EDIT_BOX_STROKE: Color32 = rgba(116, 212, 255, 215);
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
pub const COLOR_URGENT_TEXT: Color32 = Color32::from_rgb(255, 96, 82);

pub const COLOR_ENEMY_VISIBLE: Color32 = Color32::from_rgb(64, 196, 168);
pub const COLOR_ENEMY_MISSING: Color32 = Color32::from_rgb(224, 126, 44);
pub const COLOR_ENEMY_MISSING_LONG: Color32 = Color32::from_rgb(212, 56, 48);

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

fn build_visuals(p: &PanelPalette) -> egui::Visuals {
    let mut visuals = if p.dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.window_fill = p.window_bg;
    visuals.window_stroke = Stroke::new(1.5, p.panel_border);
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.extreme_bg_color = p.input_bg;
    visuals.faint_bg_color = p.faint_bg;
    visuals.hyperlink_color = p.section_text;
    // 不设置 override_text_color，保证选中态（蓝底白字）不会被覆盖成正文颜色
    visuals.override_text_color = None;

    visuals.selection.bg_fill = p.selected_bg;
    visuals.selection.stroke = Stroke::new(1.0, p.selected_text);

    // 所有控件状态统一 expansion = 0.0、inactive.bg_stroke = Stroke::NONE、
    // 悬停/激活/展开描边严格取整数 1.0，防止 egui 0.35 在 selectable_label / button
    // 划过或选中时因 Frame 边距与整数截断不一致产生 1~2px 抖动。
    visuals.widgets.noninteractive.bg_fill = p.window_bg;
    visuals.widgets.noninteractive.weak_bg_fill = p.faint_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = p.widget_bg;
    visuals.widgets.inactive.weak_bg_fill = p.widget_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = p.widget_hover_bg;
    visuals.widgets.hovered.weak_bg_fill = p.widget_hover_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.widget_hover_border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = p.selected_bg;
    visuals.widgets.active.weak_bg_fill = p.selected_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.selected_border);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.selected_text);
    visuals.widgets.active.expansion = 0.0;

    // egui::Window 活跃标题栏读取 widgets.open.weak_bg_fill
    visuals.widgets.open.bg_fill = p.widget_hover_bg;
    visuals.widgets.open.weak_bg_fill = p.title_bar_bg;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, p.widget_hover_border);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.open.expansion = 0.0;

    visuals
}

/// 强制锁定用户所选主题并同步 Dark / Light 两套 Visuals，彻底避免系统主题回退导致文字失真
pub fn apply_style(ctx: &egui::Context, theme: UiTheme) {
    ctx.set_visuals_of(egui::Theme::Dark, build_visuals(&DARK_PALETTE));
    ctx.set_visuals_of(egui::Theme::Light, build_visuals(&LIGHT_PALETTE));
    ctx.set_theme(match theme {
        UiTheme::Dark => egui::Theme::Dark,
        UiTheme::Light => egui::Theme::Light,
    });
    ctx.all_styles_mut(|style| {
        style.interaction.selectable_labels = false;
        style.spacing.button_padding = egui::vec2(6.0, 2.0);
    });
}

pub fn panel_window_frame(p: &PanelPalette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.window_bg)
        .stroke(Stroke::new(1.5, p.panel_border))
        .corner_radius(6.0)
        .inner_margin(12.0)
}
