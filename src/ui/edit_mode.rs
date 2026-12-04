use crate::config::{
    COMPACT_LAYOUT_KEY, DEFAULT_LAYOUT_KEY, HudConfig, HudLayout, WidgetId, WidgetStyle,
};
use crate::ui::paint;
use crate::ui::theme::*;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Vec2};
use std::collections::HashMap;

const SNAP_THRESHOLD: f32 = 8.0;

pub enum EditAction {
    None,
    SaveAndLock(HudConfig),
    DiscardAndLock,
    OpenSettings,
    Quit,
}

pub struct EditNotices<'a> {
    pub first_run_tip: bool,
    pub save_error: Option<&'a str>,
    pub listen_error: Option<&'a str>,
    pub tray_error: Option<&'a str>,
}

pub struct EditModeState {
    pub draft: HudConfig,
    original: HudConfig,
    selected: WidgetId,
    dragging: Option<(WidgetId, Vec2)>,
    new_layout_name: String,
    layout_name_error: Option<String>,
    snap_x: Vec<f32>,
    snap_y: Vec<f32>,
    unsaved_warning: bool,
}

impl EditModeState {
    pub fn new(current: &HudConfig) -> Self {
        Self {
            draft: current.clone(),
            original: current.clone(),
            selected: WidgetId::Timers,
            dragging: None,
            new_layout_name: String::new(),
            layout_name_error: None,
            snap_x: Vec::new(),
            snap_y: Vec::new(),
            unsaved_warning: false,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.draft != self.original
    }

    pub fn handle_escape(&mut self) -> EditAction {
        if self.is_dirty() {
            self.unsaved_warning = true;
            EditAction::None
        } else {
            EditAction::DiscardAndLock
        }
    }

    /// 渲染编辑模式底层半透明蒙版与网格（应在 HUD 框体之前绘制）
    pub fn draw_backdrop(&self, painter: &egui::Painter, screen: Rect) {
        painter.rect_filled(screen, 0.0, rgba(8, 10, 16, 56));
        if self.draft.show_grid {
            paint::draw_edit_grid(painter, screen, self.draft.grid_size);
        }
    }

    /// 绘制所有框体的魔兽蓝高亮边框、处理拖拽吸附，并弹出 HUD 编辑模式控制窗
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        screen: Rect,
        widget_rects: &HashMap<WidgetId, Rect>,
        en: bool,
        notices: &EditNotices<'_>,
    ) -> EditAction {
        self.snap_x.clear();
        self.snap_y.clear();

        // 1. 框体拖拽与蓝色选中框交互层
        let painter = ui.painter().clone();
        for id in WidgetId::ALL {
            let Some(&rect) = widget_rects.get(&id) else {
                continue;
            };
            let hit_rect = rect.expand(5.0);
            let resp = ui.interact(
                hit_rect,
                ui.id().with(("edit-widget", id)),
                Sense::click_and_drag(),
            );

            if resp.clicked() || resp.drag_started() {
                self.selected = id;
                self.unsaved_warning = false;
            }
            if resp.drag_started()
                && let Some(pointer) = resp.interact_pointer_pos()
            {
                self.dragging = Some((id, pointer - rect.min));
            }
            if resp.dragged()
                && let Some((drag_id, offset)) = self.dragging
                && drag_id == id
                && let Some(pointer) = ui.ctx().pointer_interact_pos()
            {
                let raw_pos = pointer - offset;
                let (snapped, gx, gy) =
                    self.apply_snap(raw_pos, rect.size(), id, screen, widget_rects);
                self.snap_x = gx;
                self.snap_y = gy;
                let max_x = (screen.max.x - rect.width()).max(screen.min.x);
                let max_y = (screen.max.y - rect.height()).max(screen.min.y);
                let clamped_x = snapped.x.clamp(screen.min.x, max_x);
                let clamped_y = snapped.y.clamp(screen.min.y, max_y);
                let w = screen.width().max(1.0);
                let h = screen.height().max(1.0);
                let layout = self.draft.current_layout_mut().get_mut(id);
                layout.x = ((clamped_x - screen.min.x) / w).clamp(0.0, 0.98);
                if layout.grow_up {
                    layout.y = ((clamped_y + rect.height() - screen.min.y) / h).clamp(0.02, 1.0);
                } else {
                    layout.y = ((clamped_y - screen.min.y) / h).clamp(0.0, 0.98);
                }
            }
            if resp.drag_stopped() {
                self.dragging = None;
            }

            paint::draw_edit_widget_frame(
                &painter,
                rect,
                id.label(en),
                self.selected == id,
                resp.hovered(),
            );
        }

        if !self.snap_x.is_empty() || !self.snap_y.is_empty() {
            paint::draw_snap_guides(&painter, screen, &self.snap_x, &self.snap_y);
        }

        // 2. 顶部轻提示横幅（告知当前为编辑模式及托盘唤起方式）
        self.draw_top_banner(&painter, screen, en, notices.first_run_tip);

        // 3. 魔兽风格「HUD 编辑模式」浮动控制面板（对应参考图 2 左侧窗口）
        self.show_control_panel(ui.ctx(), screen, widget_rects, en, notices)
    }

    fn apply_snap(
        &self,
        raw_pos: Pos2,
        size: Vec2,
        moving_id: WidgetId,
        screen: Rect,
        rects: &HashMap<WidgetId, Rect>,
    ) -> (Pos2, Vec<f32>, Vec<f32>) {
        let mut x = raw_pos.x;
        let mut y = raw_pos.y;
        let mut gx = Vec::new();
        let mut gy = Vec::new();

        // 元素边缘与屏幕中心磁吸优先
        let mut snapped_x = false;
        let mut snapped_y = false;

        if self.draft.snap_to_elements {
            let mut target_xs = vec![screen.center().x];
            let mut target_ys = vec![screen.center().y];
            for (&other_id, &other) in rects {
                if other_id == moving_id {
                    continue;
                }
                target_xs.extend([other.min.x, other.max.x, other.center().x]);
                target_ys.extend([other.min.y, other.max.y, other.center().y]);
            }

            let mut best_dx = SNAP_THRESHOLD + 1.0;
            let mut best_x = x;
            let mut best_gx = None;
            for &tx in &target_xs {
                for &(anchor_offset, candidate_edge) in &[
                    (0.0, x),
                    (size.x * 0.5, x + size.x * 0.5),
                    (size.x, x + size.x),
                ] {
                    let dist = (candidate_edge - tx).abs();
                    if dist <= SNAP_THRESHOLD && dist < best_dx {
                        best_dx = dist;
                        best_x = tx - anchor_offset;
                        best_gx = Some(tx);
                    }
                }
            }
            if let Some(guide) = best_gx {
                x = best_x;
                gx.push(guide);
                snapped_x = true;
            }

            let mut best_dy = SNAP_THRESHOLD + 1.0;
            let mut best_y = y;
            let mut best_gy = None;
            for &ty in &target_ys {
                for &(anchor_offset, candidate_edge) in &[
                    (0.0, y),
                    (size.y * 0.5, y + size.y * 0.5),
                    (size.y, y + size.y),
                ] {
                    let dist = (candidate_edge - ty).abs();
                    if dist <= SNAP_THRESHOLD && dist < best_dy {
                        best_dy = dist;
                        best_y = ty - anchor_offset;
                        best_gy = Some(ty);
                    }
                }
            }
            if let Some(guide) = best_gy {
                y = best_y;
                gy.push(guide);
                snapped_y = true;
            }
        }

        // 若未贴附元素，则贴附网格
        if self.draft.snap_to_grid {
            let step = self.draft.grid_size.clamp(12.0, 96.0);
            if !snapped_x {
                let rel_x = ((x - screen.min.x) / step).round() * step;
                if ((screen.min.x + rel_x) - x).abs() <= SNAP_THRESHOLD {
                    x = screen.min.x + rel_x;
                }
            }
            if !snapped_y {
                let rel_y = ((y - screen.min.y) / step).round() * step;
                if ((screen.min.y + rel_y) - y).abs() <= SNAP_THRESHOLD {
                    y = screen.min.y + rel_y;
                }
            }
        }

        (Pos2::new(x, y), gx, gy)
    }

    fn draw_top_banner(&self, painter: &egui::Painter, screen: Rect, en: bool, first_run_tip: bool) {
        let text = if first_run_tip {
            tr(
                en,
                "HUD 编辑模式 — 拖动蓝色框体自由排版；点「保存并锁定」后穿透覆盖游戏，右键系统托盘可随时重新打开",
                "HUD Edit Mode — Drag blue frames to arrange. Click Save & Lock for click-through overlay; use system tray to reopen",
            )
        } else {
            tr(
                en,
                "HUD 编辑模式 — 拖动任意蓝色框体调整位置，点击框体在面板中微调样式",
                "HUD Edit Mode — Drag blue frames to reposition, click any frame to customize",
            )
        };
        let bar_w = (screen.width() * 0.68).clamp(420.0, 780.0);
        let rect = Rect::from_center_size(Pos2::new(screen.center().x, screen.min.y + 24.0), Vec2::new(bar_w, 28.0));
        painter.rect_filled(rect, 4.0, PANEL_HEADER_BG);
        painter.rect_stroke(
            rect,
            4.0,
            egui::Stroke::new(1.2, PANEL_BORDER),
            egui::StrokeKind::Inside,
        );
        paint::draw_outlined_text(
            painter,
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(12.5),
            TEXT_GOLD,
            1.0,
        );
    }

    fn show_control_panel(
        &mut self,
        ctx: &egui::Context,
        screen: Rect,
        widget_rects: &HashMap<WidgetId, Rect>,
        en: bool,
        notices: &EditNotices<'_>,
    ) -> EditAction {
        let mut action = EditAction::None;
        let default_pos = Pos2::new(
            (screen.center().x - 190.0).max(20.0),
            (screen.min.y + 72.0).max(52.0),
        );

        egui::Window::new(RichText::new(tr(en, "HUD 编辑模式", "HUD Edit Mode")).color(TEXT_GOLD).strong())
            .id(egui::Id::new("wow-hud-edit-window"))
            .default_pos(default_pos)
            .default_width(370.0)
            .resizable(false)
            .collapsible(false)
            .frame(wow_window_frame())
            .show(ctx, |ui| {
                ui.set_min_width(346.0);

                // --- 布局预设选择与管理 ---
                ui.label(RichText::new(tr(en, "布局预设", "Layout Profile")).color(TEXT_GOLD).size(12.5));
                ui.horizontal(|ui| {
                    let current_key = self.draft.active_layout.clone();
                    let current_name = HudConfig::layout_display_name(&current_key, en).to_string();
                    egui::ComboBox::from_id_salt("hud-layout-combo")
                        .width(175.0)
                        .selected_text(current_name)
                        .show_ui(ui, |ui| {
                            let keys: Vec<String> = self.draft.layouts.keys().cloned().collect();
                            for key in keys {
                                let label = HudConfig::layout_display_name(&key, en).to_string();
                                if ui
                                    .selectable_label(self.draft.active_layout == key, label)
                                    .clicked()
                                {
                                    self.draft.active_layout = key;
                                }
                            }
                        });

                    if ui.button(tr(en, "重置预设", "Reset")).clicked() {
                        let preset = if self.draft.active_layout == COMPACT_LAYOUT_KEY {
                            HudLayout::compact_preset()
                        } else {
                            HudLayout::standard_preset()
                        };
                        *self.draft.current_layout_mut() = preset;
                    }

                    let is_builtin = matches!(
                        self.draft.active_layout.as_str(),
                        DEFAULT_LAYOUT_KEY | COMPACT_LAYOUT_KEY
                    );
                    let can_delete = !is_builtin && self.draft.layouts.len() > 1;
                    if ui
                        .add_enabled(can_delete, egui::Button::new(tr(en, "删除", "Delete")))
                        .clicked()
                    {
                        let key = self.draft.active_layout.clone();
                        self.draft.layouts.remove(&key);
                        self.draft.active_layout = if self.draft.layouts.contains_key(DEFAULT_LAYOUT_KEY) {
                            DEFAULT_LAYOUT_KEY.to_string()
                        } else {
                            self.draft
                                .layouts
                                .keys()
                                .next()
                                .cloned()
                                .unwrap_or_else(|| DEFAULT_LAYOUT_KEY.to_string())
                        };
                    }
                });

                ui.horizontal(|ui| {
                    let edit_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.new_layout_name)
                            .desired_width(175.0)
                            .char_limit(48)
                            .hint_text(tr(en, "新布局名称…", "New layout name…")),
                    );
                    if edit_resp.changed() {
                        self.layout_name_error = None;
                    }
                    let trimmed = self.new_layout_name.trim();
                    let can_create = !trimmed.is_empty();
                    if ui
                        .add_enabled(can_create, egui::Button::new(tr(en, "复制为新布局", "Duplicate")))
                        .clicked()
                    {
                        let name = trimmed.to_string();
                        if matches!(name.as_str(), DEFAULT_LAYOUT_KEY | COMPACT_LAYOUT_KEY)
                            || self.draft.layouts.contains_key(&name)
                        {
                            self.layout_name_error = Some(
                                tr(
                                    en,
                                    "该名称已被占用或为内置预设名，请换一个名称。",
                                    "Name already exists or is reserved. Choose another name.",
                                )
                                .to_string(),
                            );
                        } else {
                            let cloned = self.draft.current_layout().clone();
                            self.draft.layouts.insert(name.clone(), cloned);
                            self.draft.active_layout = name;
                            self.new_layout_name.clear();
                            self.layout_name_error = None;
                        }
                    }
                });
                if let Some(err) = &self.layout_name_error {
                    ui.label(RichText::new(err).color(COLOR_ERROR).size(11.5));
                }

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // --- 网格与磁吸选项 ---
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.draft.show_grid, tr(en, "显示网格", "Show Grid"));
                    ui.add(
                        egui::Slider::new(&mut self.draft.grid_size, 12.0..=96.0)
                            .fixed_decimals(0)
                            .suffix(" px"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.draft.snap_to_grid, tr(en, "吸附网格", "Snap to Grid"));
                    ui.checkbox(
                        &mut self.draft.snap_to_elements,
                        tr(en, "贴附到界面元素上", "Snap to Elements"),
                    );
                });
                ui.checkbox(
                    &mut self.draft.show_tenths,
                    tr(en, "剩余低于 60 秒显示小数位 (如 9.4)", "Show tenths under 60s (e.g. 9.4)"),
                );

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // --- 框体开关列表（双列，对齐参考图 2）---
                ui.label(RichText::new(tr(en, "HUD 框体（勾选显隐，点名称编辑）", "HUD Frames")).color(TEXT_GOLD).size(12.5));
                egui::Grid::new("hud-widgets-grid")
                    .num_columns(2)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for (idx, id) in WidgetId::ALL.iter().copied().enumerate() {
                            ui.horizontal(|ui| {
                                let enabled = &mut self.draft.current_layout_mut().get_mut(id).enabled;
                                ui.checkbox(enabled, "");
                                let selected = self.selected == id;
                                if ui.selectable_label(selected, id.label(en)).clicked() {
                                    self.selected = id;
                                }
                            });
                            if idx % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // --- 选中框体的属性检查器 ---
                let sel_id = self.selected;
                ui.label(
                    RichText::new(format!(
                        "{}: {}",
                        tr(en, "框体属性", "Selected Frame"),
                        sel_id.label(en)
                    ))
                    .color(TEXT_GOLD)
                    .size(12.5),
                );
                {
                    let cfg = self.draft.current_layout_mut().get_mut(sel_id);

                    // 样式切换
                    if sel_id.supports_tile_style() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr(en, "形态", "Style")).color(TEXT_MUTED));
                            ui.selectable_value(&mut cfg.style, WidgetStyle::Bar, tr(en, "计时条", "Timer Bars"));
                            ui.selectable_value(&mut cfg.style, WidgetStyle::Tile, tr(en, "倒计时方格", "Aura Tiles"));
                        });
                    } else if sel_id.supports_row_style() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr(en, "排列", "Layout")).color(TEXT_MUTED));
                            ui.selectable_value(&mut cfg.style, WidgetStyle::Row, tr(en, "横向标签", "Horizontal Tags"));
                            ui.selectable_value(&mut cfg.style, WidgetStyle::Bar, tr(en, "纵向列表", "Vertical List"));
                        });
                    }

                    egui::Grid::new("widget-props-grid")
                        .num_columns(2)
                        .spacing([10.0, 4.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new(tr(en, "宽度", "Width")).color(TEXT_MUTED));
                            ui.add(egui::Slider::new(&mut cfg.width, 140.0..=520.0).fixed_decimals(0).suffix(" px"));
                            ui.end_row();

                            if cfg.style == WidgetStyle::Tile {
                                ui.label(RichText::new(tr(en, "方格边长", "Tile Size")).color(TEXT_MUTED));
                                ui.add(egui::Slider::new(&mut cfg.tile_size, 40.0..=84.0).fixed_decimals(0).suffix(" px"));
                                ui.end_row();
                            } else {
                                ui.label(RichText::new(tr(en, "条高", "Bar Height")).color(TEXT_MUTED));
                                ui.add(egui::Slider::new(&mut cfg.bar_height, 16.0..=40.0).fixed_decimals(0).suffix(" px"));
                                ui.end_row();
                            }

                            ui.label(RichText::new(tr(en, "缩放", "Scale")).color(TEXT_MUTED));
                            ui.add(egui::Slider::new(&mut cfg.scale, 0.7..=1.6).step_by(0.05));
                            ui.end_row();

                            ui.label(RichText::new(tr(en, "透明度", "Opacity")).color(TEXT_MUTED));
                            ui.add(egui::Slider::new(&mut cfg.opacity, 0.35..=1.0).step_by(0.02));
                            ui.end_row();

                            ui.label(RichText::new(tr(en, "间距", "Spacing")).color(TEXT_MUTED));
                            ui.add(egui::Slider::new(&mut cfg.spacing, 0.0..=12.0).fixed_decimals(0).suffix(" px"));
                            ui.end_row();
                        });

                    ui.horizontal(|ui| {
                        if sel_id != WidgetId::IdleBadge && sel_id != WidgetId::EnemiesVisible {
                            let prev_grow_up = cfg.grow_up;
                            if ui
                                .checkbox(&mut cfg.grow_up, tr(en, "向上堆叠", "Grow Up"))
                                .changed()
                                && prev_grow_up != cfg.grow_up
                                && let Some(&rect) = widget_rects.get(&sel_id)
                            {
                                let h = screen.height().max(1.0);
                                if cfg.grow_up {
                                    cfg.y = ((rect.max.y - screen.min.y) / h).clamp(0.02, 1.0);
                                } else {
                                    cfg.y = ((rect.min.y - screen.min.y) / h).clamp(0.0, 0.98);
                                }
                            }
                        }
                        if sel_id.supports_sort() {
                            ui.checkbox(&mut cfg.sort_by_remaining, tr(en, "按剩余时间排序", "Sort by Time"));
                        }
                    });
                }

                if let Some(err) = notices.listen_error {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "{}{err}",
                            tr(en, "GSI 监听异常：", "GSI listener error: ")
                        ))
                        .color(COLOR_ERROR)
                        .size(12.0),
                    );
                }
                if let Some(err) = notices.tray_error {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "{}{err}",
                            tr(
                                en,
                                "系统托盘不可用（锁定后将无法从托盘重新打开）：",
                                "System tray unavailable (cannot reopen from tray after locking): "
                            )
                        ))
                        .color(COLOR_ERROR)
                        .size(12.0),
                    );
                }
                if let Some(err) = notices.save_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).color(COLOR_ERROR).size(12.0));
                }
                if self.unsaved_warning {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr(
                            en,
                            "当前有未保存的布局改动，请点击「保存并锁定」或「撤销变更」。",
                            "Unsaved changes: click Save & Lock or Revert All.",
                        ))
                        .color(COLOR_STACK_WINDOW)
                        .size(12.0),
                    );
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                // --- 底部操作栏 ---
                ui.horizontal(|ui| {
                    let revert = ui.add_enabled(
                        self.is_dirty(),
                        egui::Button::new(tr(en, "撤销所有变更", "Revert All")),
                    );
                    if revert.clicked() {
                        self.draft = self.original.clone();
                        self.unsaved_warning = false;
                    }

                    if ui.button(tr(en, "功能设置…", "Settings…")).clicked() {
                        action = EditAction::OpenSettings;
                    }

                    if notices.tray_error.is_some()
                        && ui.button(tr(en, "退出程序", "Quit")).clicked()
                    {
                        action = EditAction::Quit;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save_btn = egui::Button::new(
                            RichText::new(tr(en, "保存并锁定", "Save & Lock"))
                                .color(TEXT_PRIMARY)
                                .strong(),
                        )
                        .fill(Color32::from_rgb(48, 118, 72));
                        if ui.add(save_btn).clicked() {
                            action = EditAction::SaveAndLock(self.draft.clone());
                        }
                        if !self.is_dirty() && ui.button(tr(en, "关闭", "Close")).clicked() {
                            action = EditAction::DiscardAndLock;
                        }
                    });
                });
            });

        action
    }
}

fn tr(en: bool, zh: &'static str, english: &'static str) -> &'static str {
    if en { english } else { zh }
}
