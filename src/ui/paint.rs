use crate::ui::theme::*;
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};

/// 绘制带 1px 黑色描边的清晰魔兽 HUD 字体（仅排版一次 Galley，复用偏移绘制）
pub fn draw_outlined_text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    opacity: f32,
) {
    let outline = with_opacity(TEXT_OUTLINE, opacity);
    let fg = with_opacity(color, opacity);
    let galley = painter.layout_no_wrap(text.to_owned(), font, fg);
    let rect = align.anchor_size(pos, galley.size());
    let origin = rect.min;
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 1.0)] {
        painter.galley_with_override_text_color(
            origin + Vec2::new(dx, dy),
            galley.clone(),
            outline,
        );
    }
    painter.galley(origin, galley, fg);
}

pub struct WowBarSpec<'a> {
    pub rect: Rect,
    pub left_text: &'a str,
    pub right_text: &'a str,
    pub ratio: f32,
    pub stripe_color: Color32,
    pub fill_color: Color32,
    pub right_color: Color32,
    pub opacity: f32,
    pub urgent: bool,
    pub emphasized: bool,
    pub quiet: bool,
    pub time_sec: f64,
}

/// 魔兽 BigWigs / DBM / Raven 风格横向进度计时条（纯文字 + 类别色条 + 纵向光泽 + 发光游标）
pub fn draw_wow_bar(painter: &Painter, spec: &WowBarSpec<'_>) {
    let rect = spec.rect;
    let op = spec.opacity;
    let corner = if spec.emphasized { 3.0 } else { 2.0 };

    // 外底轨道
    painter.rect_filled(rect, corner, with_opacity(BAR_TRACK, op));

    let inner = rect.shrink(1.0);
    let stripe_w = if spec.emphasized { 5.0 } else { 4.0 };
    let stripe_rect = Rect::from_min_max(
        inner.min,
        Pos2::new((inner.min.x + stripe_w).min(inner.max.x), inner.max.y),
    );
    let content_rect =
        Rect::from_min_max(Pos2::new(stripe_rect.max.x + 1.0, inner.min.y), inner.max);

    // 左侧高饱和类别色条（无图标时的核心辨识锚点）
    painter.rect_filled(stripe_rect, 1.0, with_opacity(spec.stripe_color, op));

    // 主进度填充（魔兽 StatusBar 双段纵向高光质感）
    let ratio = spec.ratio.clamp(0.0, 1.0);
    let fill_w = (content_rect.width() * ratio).max(0.0);
    if fill_w > 0.5 {
        let fill_rect =
            Rect::from_min_size(content_rect.min, Vec2::new(fill_w, content_rect.height()));
        let mid_y = fill_rect.center().y;
        let top_half = Rect::from_min_max(fill_rect.min, Pos2::new(fill_rect.max.x, mid_y));
        let bot_half = Rect::from_min_max(Pos2::new(fill_rect.min.x, mid_y), fill_rect.max);

        let top_col = with_opacity(scale_rgb(spec.fill_color, 1.14), op * 0.92);
        let bot_col = with_opacity(scale_rgb(spec.fill_color, 0.80), op * 0.95);
        painter.rect_filled(top_half, 0.0, top_col);
        painter.rect_filled(bot_half, 0.0, bot_col);

        // 顶部 1px 高光细线
        let gloss = Rect::from_min_size(fill_rect.min, Vec2::new(fill_rect.width(), 1.2));
        painter.rect_filled(gloss, 0.0, with_opacity(BAR_INNER_HIGHLIGHT, op));

        // 进度右边缘发光游标。细条状态去掉高光，避免远离刷新时仍然抢视线。
        if !spec.quiet && ratio > 0.02 && ratio < 0.995 {
            let edge_x = fill_rect.max.x;
            let glow_w = if spec.emphasized { 14.0 } else { 9.0 };
            let outer_glow = Rect::from_min_max(
                Pos2::new(
                    (edge_x - glow_w).max(content_rect.min.x),
                    content_rect.min.y,
                ),
                Pos2::new((edge_x + 3.0).min(content_rect.max.x), content_rect.max.y),
            );
            painter.rect_filled(
                outer_glow,
                0.0,
                with_opacity(scale_rgb(spec.fill_color, 1.45), op * 0.28),
            );
            let inner_glow = Rect::from_min_max(
                Pos2::new((edge_x - 3.5).max(content_rect.min.x), content_rect.min.y),
                Pos2::new((edge_x + 1.5).min(content_rect.max.x), content_rect.max.y),
            );
            painter.rect_filled(
                inner_glow,
                0.0,
                with_opacity(Color32::from_rgb(255, 245, 224), op * 0.55),
            );
            let spark_core = Rect::from_min_max(
                Pos2::new((edge_x - 1.0).max(content_rect.min.x), content_rect.min.y),
                Pos2::new((edge_x + 0.8).min(content_rect.max.x), content_rect.max.y),
            );
            painter.rect_filled(spark_core, 0.0, with_opacity(Color32::WHITE, op * 0.88));
        }
    }

    // 暗黑硬朗外框 + 预警脉冲高光框
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(1.0, with_opacity(BAR_BORDER, op)),
        StrokeKind::Inside,
    );
    if spec.urgent {
        let pulse = (((spec.time_sec * 6.5).sin() * 0.5 + 0.5) as f32) * 0.55 + 0.45;
        let glow_color = with_opacity(scale_rgb(spec.fill_color, 1.35), op * pulse);
        painter.rect_stroke(
            rect.expand(0.5),
            corner + 0.5,
            Stroke::new(if spec.emphasized { 2.0 } else { 1.4 }, glow_color),
            StrokeKind::Outside,
        );
    }

    // 内嵌描边文字：左侧标题 + 右侧倒计时
    let font_size = (rect.height() * if spec.emphasized { 0.54 } else { 0.58 }).clamp(10.5, 22.0);
    let time_font_size = (font_size * 1.04).clamp(11.0, 23.0);
    let text_clip = painter.with_clip_rect(content_rect.shrink2(Vec2::new(4.0, 0.0)));

    let right_pos = Pos2::new(content_rect.max.x - 6.0, content_rect.center().y);
    draw_outlined_text(
        &text_clip,
        right_pos,
        Align2::RIGHT_CENTER,
        spec.right_text,
        FontId::proportional(time_font_size),
        spec.right_color,
        op,
    );

    let left_pos = Pos2::new(content_rect.min.x + 6.0, content_rect.center().y);
    // 为右侧时间留出空间避免重叠
    let right_reserve = (spec.right_text.chars().count() as f32 * time_font_size * 0.62 + 14.0)
        .min(content_rect.width() * 0.45);
    let left_clip_rect = Rect::from_min_max(
        Pos2::new(content_rect.min.x + 2.0, content_rect.min.y),
        Pos2::new(
            (content_rect.max.x - right_reserve).max(content_rect.min.x + 12.0),
            content_rect.max.y,
        ),
    );
    let left_clip = painter.with_clip_rect(left_clip_rect);
    draw_outlined_text(
        &left_clip,
        left_pos,
        Align2::LEFT_CENTER,
        spec.left_text,
        FontId::proportional(font_size),
        TEXT_PRIMARY,
        op,
    );
}

pub struct WowTileSpec<'a> {
    pub rect: Rect,
    pub short_title: &'a str,
    pub value_text: &'a str,
    pub ratio: f32,
    pub border_color: Color32,
    pub fill_color: Color32,
    pub value_color: Color32,
    pub badge_color: Option<Color32>,
    pub opacity: f32,
    pub urgent: bool,
    pub time_sec: f64,
}

/// WeakAuras 风格紧凑倒计时文字方格（对齐参考图 1：彩色硬边框 + 中央大号描边倒计时 + 右上角标）
pub fn draw_wow_tile(painter: &Painter, spec: &WowTileSpec<'_>) {
    let rect = spec.rect;
    let op = spec.opacity;
    let corner = 4.0;

    // 暗黑底板
    painter.rect_filled(rect, corner, with_opacity(rgba(14, 18, 28, 225), op));

    let inner = rect.shrink(2.0);
    // 顶部微弱光泽底色
    painter.rect_filled(
        inner,
        2.0,
        with_opacity(scale_rgb(spec.fill_color, 0.32), op * 0.72),
    );

    // 垂直进度填充（直观反馈剩余占比）
    let ratio = spec.ratio.clamp(0.0, 1.0);
    let fill_h = inner.height() * ratio;
    if fill_h > 0.5 {
        let fill_rect = Rect::from_min_max(Pos2::new(inner.min.x, inner.max.y - fill_h), inner.max);
        painter.rect_filled(
            fill_rect,
            1.5,
            with_opacity(scale_rgb(spec.fill_color, 0.86), op * 0.58),
        );
        // 进度分界高亮线
        let line_rect = Rect::from_min_size(fill_rect.min, Vec2::new(fill_rect.width(), 1.4));
        painter.rect_filled(
            line_rect,
            0.0,
            with_opacity(scale_rgb(spec.fill_color, 1.4), op * 0.85),
        );
    }

    // 彩色粗边框（类似参考图 1 的蓝/紫/白/绿边框）
    let border_col = if spec.urgent {
        let pulse = (((spec.time_sec * 7.0).sin() * 0.5 + 0.5) as f32) * 0.45 + 0.55;
        with_opacity(scale_rgb(spec.border_color, 1.25), op * pulse)
    } else {
        with_opacity(spec.border_color, op)
    };
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(2.2, border_col),
        StrokeKind::Inside,
    );
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(0.8, with_opacity(BAR_BORDER, op)),
        StrokeKind::Outside,
    );

    // 顶部小标题（2-4字简称）
    let title_size = (rect.height() * 0.215).clamp(9.5, 16.0);
    let clipped = painter.with_clip_rect(inner);
    draw_outlined_text(
        &clipped,
        Pos2::new(inner.center().x, inner.min.y + title_size * 0.72),
        Align2::CENTER_CENTER,
        spec.short_title,
        FontId::proportional(title_size),
        TEXT_PRIMARY,
        op,
    );

    // 中央大号倒计时数字（高辨识度，预警时变红）
    let len = spec.value_text.chars().count();
    let num_factor = if len <= 2 {
        0.44
    } else if len == 3 {
        0.37
    } else {
        0.30
    };
    let num_size = (rect.height() * num_factor).clamp(11.0, 30.0);
    draw_outlined_text(
        &clipped,
        Pos2::new(inner.center().x, inner.min.y + inner.height() * 0.64),
        Align2::CENTER_CENTER,
        spec.value_text,
        FontId::proportional(num_size),
        spec.value_color,
        op,
    );

    // 右上角状态徽章圆点（对齐参考图 1 右上角蓝/紫角标视觉）
    if let Some(badge) = spec.badge_color {
        let r = (rect.width() * 0.11).clamp(4.0, 7.5);
        let center = Pos2::new(rect.max.x - r * 0.55, rect.min.y + r * 0.55);
        painter.circle_filled(center, r + 1.0, with_opacity(BAR_BORDER, op));
        painter.circle_filled(center, r, with_opacity(badge, op));
        painter.circle_filled(
            center - Vec2::splat(r * 0.25),
            r * 0.35,
            with_opacity(Color32::WHITE, op * 0.65),
        );
    }
}

/// 敌方已出现紧凑标签胶囊
pub fn draw_enemy_pill(
    painter: &Painter,
    rect: Rect,
    text: &str,
    stripe_color: Color32,
    opacity: f32,
) {
    painter.rect_filled(rect, 2.5, with_opacity(BAR_TRACK, opacity));
    let stripe = Rect::from_min_size(
        rect.min + Vec2::new(1.0, 1.0),
        Vec2::new(3.0, rect.height() - 2.0),
    );
    painter.rect_filled(stripe, 1.0, with_opacity(stripe_color, opacity));
    painter.rect_stroke(
        rect,
        2.5,
        Stroke::new(1.0, with_opacity(PANEL_BORDER_SUBTLE, opacity)),
        StrokeKind::Inside,
    );
    let font_size = (rect.height() * 0.58).clamp(10.5, 18.0);
    let clip = painter.with_clip_rect(rect.shrink2(Vec2::new(5.0, 0.0)));
    draw_outlined_text(
        &clip,
        Pos2::new(rect.min.x + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(font_size),
        TEXT_PRIMARY,
        opacity,
    );
}

/// 绘制 HUD 编辑模式背景网格（参考图 2）
pub fn draw_edit_grid(painter: &Painter, screen: Rect, grid_size: f32) {
    let step = grid_size.clamp(12.0, 96.0);
    let cx = screen.center().x;
    let cy = screen.center().y;

    let mut x = screen.min.x;
    let mut col = 0_usize;
    while x <= screen.max.x {
        let color = if col.is_multiple_of(4) {
            EDIT_GRID_MAJOR
        } else {
            EDIT_GRID_LINE
        };
        painter.line_segment(
            [Pos2::new(x, screen.min.y), Pos2::new(x, screen.max.y)],
            Stroke::new(1.0, color),
        );
        x += step;
        col += 1;
    }

    let mut y = screen.min.y;
    let mut row = 0_usize;
    while y <= screen.max.y {
        let color = if row.is_multiple_of(4) {
            EDIT_GRID_MAJOR
        } else {
            EDIT_GRID_LINE
        };
        painter.line_segment(
            [Pos2::new(screen.min.x, y), Pos2::new(screen.max.x, y)],
            Stroke::new(1.0, color),
        );
        y += step;
        row += 1;
    }

    // 屏幕十字中心基准线
    let center_stroke = Stroke::new(1.2, rgba(244, 206, 112, 110));
    painter.line_segment(
        [Pos2::new(cx, screen.min.y), Pos2::new(cx, screen.max.y)],
        center_stroke,
    );
    painter.line_segment(
        [Pos2::new(screen.min.x, cy), Pos2::new(screen.max.x, cy)],
        center_stroke,
    );
}

/// 绘制 HUD 编辑模式组件天蓝色高亮框（选中或悬停时显示顶部标题徽章，避免多框体堆叠遮挡）
pub fn draw_edit_widget_frame(
    painter: &Painter,
    rect: Rect,
    title: &str,
    selected: bool,
    hovered: bool,
) {
    let fill = if selected {
        EDIT_BOX_FILL_SELECTED
    } else if hovered {
        rgba(80, 190, 250, 58)
    } else {
        EDIT_BOX_FILL
    };
    let stroke = if selected {
        Stroke::new(2.0, EDIT_BOX_STROKE_SELECTED)
    } else if hovered {
        Stroke::new(1.6, Color32::from_rgb(156, 224, 255))
    } else {
        Stroke::new(1.2, EDIT_BOX_STROKE)
    };
    let box_rect = rect.expand(2.5);
    painter.rect_filled(box_rect, 3.5, fill);
    painter.rect_stroke(box_rect, 3.5, stroke, StrokeKind::Inside);

    // 四角小抓手方块
    let handle_color = if selected {
        EDIT_BOX_STROKE_SELECTED
    } else {
        EDIT_BOX_STROKE
    };
    let hs = if selected { 4.5 } else { 3.5 };
    for corner in [
        box_rect.left_top(),
        box_rect.right_top(),
        box_rect.left_bottom(),
        box_rect.right_bottom(),
    ] {
        painter.rect_filled(
            Rect::from_center_size(corner, Vec2::splat(hs)),
            1.0,
            handle_color,
        );
    }

    if !selected && !hovered {
        return;
    }

    // 仅在选中或悬停时绘制顶部高对比标签条
    let tag_h = 18.0;
    let tag_w =
        (title.chars().count() as f32 * 10.5 + 16.0).clamp(72.0, box_rect.width().max(116.0));
    let tag_y = if box_rect.min.y >= tag_h + 2.0 {
        box_rect.min.y - tag_h - 2.0
    } else {
        box_rect.max.y + 2.0
    };
    let tag_rect = Rect::from_min_size(Pos2::new(box_rect.min.x, tag_y), Vec2::new(tag_w, tag_h));
    let tag_bg = if selected {
        rgba(176, 128, 32, 245)
    } else {
        rgba(30, 88, 152, 240)
    };
    painter.rect_filled(tag_rect, 3.0, tag_bg);
    painter.rect_stroke(
        tag_rect,
        3.0,
        Stroke::new(1.0, handle_color),
        StrokeKind::Inside,
    );
    draw_outlined_text(
        painter,
        tag_rect.center(),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(11.5),
        Color32::WHITE,
        1.0,
    );
}

/// 磁吸对齐参考线
pub fn draw_snap_guides(painter: &Painter, screen: Rect, x_guides: &[f32], y_guides: &[f32]) {
    let stroke = Stroke::new(1.3, EDIT_SNAP_GUIDE);
    for &x in x_guides {
        painter.line_segment(
            [Pos2::new(x, screen.min.y), Pos2::new(x, screen.max.y)],
            stroke,
        );
    }
    for &y in y_guides {
        painter.line_segment(
            [Pos2::new(screen.min.x, y), Pos2::new(screen.max.x, y)],
            stroke,
        );
    }
}

pub fn format_bar_remaining(seconds: f64, show_tenths: bool) -> String {
    let s = seconds.max(0.0);
    if show_tenths {
        let tenths = (s * 10.0).round() as i64;
        if tenths < 600 {
            return format!("{}.{}", tenths / 10, tenths % 10);
        }
        let total = s.ceil() as i64;
        return format!("{}:{:02}", total / 60, total % 60);
    }
    let total = s.ceil() as i64;
    if total >= 60 {
        format!("{}:{:02}", total / 60, total % 60)
    } else {
        format!("{total}s")
    }
}

pub fn format_tile_remaining(seconds: f64, show_tenths: bool) -> String {
    let s = seconds.max(0.0);
    if show_tenths {
        let tenths = (s * 10.0).round() as i64;
        if tenths < 100 {
            return format!("{}.{}", tenths / 10, tenths % 10);
        }
    }
    let total = s.ceil() as i64;
    if total >= 60 {
        format!("{}:{:02}", total / 60, total % 60)
    } else {
        format!("{total}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_formats_match_wow_style() {
        assert_eq!(format_bar_remaining(125.0, true), "2:05");
        assert_eq!(format_bar_remaining(59.96, true), "1:00");
        assert_eq!(format_bar_remaining(59.96, false), "1:00");
        assert_eq!(format_bar_remaining(9.44, true), "9.4");
        assert_eq!(format_bar_remaining(9.44, false), "10s");
        assert_eq!(format_tile_remaining(59.96, true), "1:00");
        assert_eq!(format_tile_remaining(47.0, true), "47");
        assert_eq!(format_tile_remaining(9.96, true), "10");
        assert_eq!(format_tile_remaining(2.94, true), "2.9");
        assert_eq!(format_tile_remaining(2.94, false), "3");
    }
}
