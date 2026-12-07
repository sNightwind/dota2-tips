use crate::config::{Bars, DEFAULT_LAYOUT_KEY, HudConfig, HudLayout, WidgetId, WidgetStyle};
use crate::ui::paint;
use crate::ui::theme::{self, PanelPalette, UiTheme, rgba};
use eframe::egui::{self, Align2, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::HashMap;

const SNAP_THRESHOLD: f32 = 8.0;

pub enum EditAction {
    None,
    SaveAndLock(HudConfig),
    DiscardAndLock,
    OpenSettings,
    SetTheme(UiTheme),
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
    snap_lock_x: Option<SnapLock>,
    snap_lock_y: Option<SnapLock>,
    unsaved_warning: bool,
}

impl EditModeState {
    pub fn new(current: &HudConfig) -> Self {
        Self {
            draft: current.clone(),
            original: current.clone(),
            selected: WidgetId::TimerCamp,
            dragging: None,
            new_layout_name: String::new(),
            layout_name_error: None,
            snap_x: Vec::new(),
            snap_y: Vec::new(),
            snap_lock_x: None,
            snap_lock_y: None,
            unsaved_warning: false,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.draft != self.original
    }

    /// 托盘已经把当前方案写进配置。方案切换本身不再算未保存改动。
    pub fn accept_saved_scheme(&mut self, key: &str) {
        self.original.active_layout = key.to_string();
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
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        screen: Rect,
        widget_rects: &HashMap<WidgetId, Rect>,
        bars: &Bars,
        current_theme: UiTheme,
        en: bool,
        notices: &EditNotices<'_>,
    ) -> EditAction {
        self.snap_x.clear();
        self.snap_y.clear();
        let palette = theme::palette(current_theme);

        // 1. 框体拖拽与命中检测（先处理交互，再分层绘制以保证选中/悬停框体永远在最顶层）
        let painter = ui.painter().clone();
        let mut hovered_id: Option<WidgetId> = None;

        for id in WidgetId::ALL {
            let Some(&rect) = widget_rects.get(&id) else {
                continue;
            };
            let hit_rect = rect.expand(2.0);
            let resp = ui.interact(
                hit_rect,
                ui.id().with(("edit-widget", id)),
                Sense::click_and_drag(),
            );

            if resp.hovered() {
                hovered_id = Some(id);
            }
            if resp.clicked() || resp.drag_started() {
                self.selected = id;
                self.unsaved_warning = false;
            }
            if resp.drag_started()
                && let Some(pointer) = resp.interact_pointer_pos()
            {
                self.dragging = Some((id, pointer - rect.min));
                self.snap_lock_x = None;
                self.snap_lock_y = None;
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
                if id.supports_grow_up() && layout.grow_up {
                    layout.y = ((clamped_y + rect.height() - screen.min.y) / h).clamp(0.02, 1.0);
                } else {
                    layout.y = ((clamped_y - screen.min.y) / h).clamp(0.0, 0.98);
                }
            }
            if resp.drag_stopped() {
                self.dragging = None;
                self.snap_lock_x = None;
                self.snap_lock_y = None;
            }
        }

        // 先画普通框体，再画悬停框体，最后画选中框体，确保选中框体标签不被遮挡
        for id in WidgetId::ALL {
            if id == self.selected || Some(id) == hovered_id {
                continue;
            }
            if let Some(&rect) = widget_rects.get(&id) {
                paint::draw_edit_widget_frame(&painter, rect, id.label(en), false, false);
            }
        }
        if let Some(hid) = hovered_id
            && hid != self.selected
            && let Some(&rect) = widget_rects.get(&hid)
        {
            paint::draw_edit_widget_frame(&painter, rect, hid.label(en), false, true);
        }
        if let Some(&rect) = widget_rects.get(&self.selected) {
            paint::draw_edit_widget_frame(
                &painter,
                rect,
                self.selected.label(en),
                true,
                hovered_id == Some(self.selected),
            );
        }

        if !self.snap_x.is_empty() || !self.snap_y.is_empty() {
            paint::draw_snap_guides(&painter, screen, &self.snap_x, &self.snap_y);
        }

        // 2. 顶部轻提示横幅
        self.draw_top_banner(&painter, screen, palette, en, notices.first_run_tip);

        // 3. 「HUD 编辑模式」浮动控制面板
        self.show_control_panel(
            ui.ctx(),
            screen,
            widget_rects,
            bars,
            current_theme,
            palette,
            en,
            notices,
        )
    }

    fn apply_snap(
        &mut self,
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

        let mut snapped_x = false;
        let mut snapped_y = false;

        if self.draft.snap_to_elements {
            let mut target_xs = vec![SnapTarget {
                pos: screen.center().x,
                edge: false,
            }];
            let mut target_ys = vec![SnapTarget {
                pos: screen.center().y,
                edge: false,
            }];
            for id in WidgetId::ALL {
                if id == moving_id {
                    continue;
                }
                let Some(other) = rects.get(&id) else {
                    continue;
                };
                target_xs.extend(edge_and_center(other.min.x, other.max.x));
                target_ys.extend(edge_and_center(other.min.y, other.max.y));
            }
            let target_xs = dedupe_targets(target_xs);
            let target_ys = dedupe_targets(target_ys);

            let (snapped, guide, lock) = snap_axis(x, size.x, &target_xs, self.snap_lock_x);
            self.snap_lock_x = lock;
            if let Some(guide) = guide {
                x = snapped;
                gx.push(guide);
                snapped_x = true;
            }

            let (snapped, guide, lock) = snap_axis(y, size.y, &target_ys, self.snap_lock_y);
            self.snap_lock_y = lock;
            if let Some(guide) = guide {
                y = snapped;
                gy.push(guide);
                snapped_y = true;
            }
        } else {
            self.snap_lock_x = None;
            self.snap_lock_y = None;
        }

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

    fn draw_top_banner(
        &self,
        painter: &egui::Painter,
        screen: Rect,
        palette: &PanelPalette,
        en: bool,
        first_run_tip: bool,
    ) {
        let text = if first_run_tip {
            tr(
                en,
                "HUD 编辑模式 — 每个计时与道具槽均可单独拖动与切换「计时条/方格」；点「保存并锁定」后穿透覆盖游戏",
                "HUD Edit Mode — Drag each timer or item slot independently and choose Bar/Tile; click Save & Lock for click-through",
            )
        } else {
            tr(
                en,
                "HUD 编辑模式 — 每个计时与道具槽已拆分为独立框体，拖动调整位置，点击框体切换条/方格形态",
                "HUD Edit Mode — Every timer and item slot is an independent frame; drag to place, click to switch Bar/Tile",
            )
        };
        let bar_w = (screen.width() * 0.70).clamp(440.0, 840.0);
        let rect = Rect::from_center_size(
            Pos2::new(screen.center().x, screen.min.y + 24.0),
            Vec2::new(bar_w, 30.0),
        );
        painter.rect_filled(rect, 5.0, palette.banner_bg);
        painter.rect_stroke(
            rect,
            5.0,
            Stroke::new(1.3, palette.banner_border),
            StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(12.5),
            palette.banner_text,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn show_control_panel(
        &mut self,
        ctx: &egui::Context,
        screen: Rect,
        widget_rects: &HashMap<WidgetId, Rect>,
        bars: &Bars,
        current_theme: UiTheme,
        palette: &PanelPalette,
        en: bool,
        notices: &EditNotices<'_>,
    ) -> EditAction {
        let mut action = EditAction::None;
        let default_pos = Pos2::new(
            (screen.center().x - 205.0).max(20.0),
            (screen.min.y + 64.0).max(48.0),
        );

        egui::Window::new(
            RichText::new(tr(en, "HUD 编辑模式", "HUD Edit Mode"))
                .color(palette.title_text)
                .strong(),
        )
        .id(egui::Id::new("wow-hud-edit-window"))
        .default_pos(default_pos)
        .default_width(400.0)
        .resizable(false)
        .collapsible(false)
        .frame(theme::panel_window_frame(palette))
        .show(ctx, |ui| {
            ui.set_min_width(376.0);

            let max_body_h = (screen.height() * 0.70).clamp(300.0, 620.0);
            egui::ScrollArea::vertical()
                .id_salt("hud-edit-body-scroll")
                .auto_shrink([false, true])
                .max_height(max_body_h)
                .show(ui, |ui| {
                    // --- 面板主题与布局预设 ---
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tr(en, "布局预设", "Layout Profile"))
                                .color(palette.section_text)
                                .strong()
                                .size(12.5),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .selectable_label(
                                    current_theme == UiTheme::Light,
                                    tr(en, "浅色", "Light"),
                                )
                                .clicked()
                                && current_theme != UiTheme::Light
                            {
                                action = EditAction::SetTheme(UiTheme::Light);
                            }
                            if ui
                                .selectable_label(
                                    current_theme == UiTheme::Dark,
                                    tr(en, "深色", "Dark"),
                                )
                                .clicked()
                                && current_theme != UiTheme::Dark
                            {
                                action = EditAction::SetTheme(UiTheme::Dark);
                            }
                            ui.label(
                                RichText::new(tr(en, "主题：", "Theme:"))
                                    .color(palette.text_muted)
                                    .size(12.0),
                            );
                        });
                    });

                    ui.horizontal(|ui| {
                        let current_key = self.draft.active_layout.clone();
                        let current_name =
                            HudConfig::layout_display_name(&current_key, en).to_string();
                        egui::ComboBox::from_id_salt("hud-layout-combo")
                            .width(185.0)
                            .selected_text(current_name)
                            .show_ui(ui, |ui| {
                                let keys = self.draft.ordered_layout_keys();
                                for key in keys {
                                    let label =
                                        HudConfig::layout_display_name(&key, en).to_string();
                                    if ui
                                        .selectable_label(self.draft.active_layout == key, label)
                                        .clicked()
                                    {
                                        self.draft.active_layout = key;
                                    }
                                }
                            });

                        if ui.button(tr(en, "重置预设", "Reset")).clicked() {
                            let preset = HudLayout::preset_for_key(&self.draft.active_layout)
                                .unwrap_or_else(HudLayout::standard_preset);
                            *self.draft.current_layout_mut() = preset;
                        }

                        let can_delete = !HudConfig::is_builtin_layout(&self.draft.active_layout)
                            && self.draft.layouts.len() > 1;
                        if ui
                            .add_enabled(can_delete, egui::Button::new(tr(en, "删除", "Delete")))
                            .clicked()
                        {
                            let key = self.draft.active_layout.clone();
                            self.draft.layouts.remove(&key);
                            self.draft.active_layout = self
                                .draft
                                .ordered_layout_keys()
                                .into_iter()
                                .next()
                                .unwrap_or_else(|| DEFAULT_LAYOUT_KEY.to_string());
                        }
                    });

                    ui.horizontal(|ui| {
                        let edit_resp = ui.add(
                            egui::TextEdit::singleline(&mut self.new_layout_name)
                                .desired_width(185.0)
                                .char_limit(48)
                                .hint_text(tr(en, "新布局名称…", "New layout name…")),
                        );
                        if edit_resp.changed() {
                            self.layout_name_error = None;
                        }
                        let trimmed = self.new_layout_name.trim();
                        let can_create = !trimmed.is_empty();
                        if ui
                            .add_enabled(
                                can_create,
                                egui::Button::new(tr(en, "复制为新布局", "Duplicate")),
                            )
                            .clicked()
                        {
                            let name = trimmed.to_string();
                            if HudConfig::is_builtin_layout(&name)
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
                        ui.label(RichText::new(err).color(palette.status_error).size(11.5));
                    }
                    ui.label(
                        RichText::new(tr(
                            en,
                            "右键托盘的「布局方案」列出当前方案，点一下即可切换。未保存的框体改动仍要点「保存并锁定」。",
                            "Right-click the tray, open Layout, and pick a scheme. Unsaved frame edits still need Save & Lock.",
                        ))
                        .color(palette.text_muted)
                        .size(12.0),
                    );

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
                        ui.checkbox(
                            &mut self.draft.snap_to_grid,
                            tr(en, "吸附网格", "Snap to Grid"),
                        );
                        ui.checkbox(
                            &mut self.draft.snap_to_elements,
                            tr(en, "贴附到界面元素上", "Snap to Elements"),
                        );
                    });
                    ui.checkbox(
                        &mut self.draft.show_tenths,
                        tr(
                            en,
                            "剩余低于 60 秒显示小数位 (如 9.4)",
                            "Show tenths under 60s (e.g. 9.4)",
                        ),
                    );

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // --- 分组独立框体列表（地图计时 7 / 道具冷却 8 / 预警与敌方 4）---
                    ui.label(
                        RichText::new(tr(
                            en,
                            "独立 HUD 框体（勾选显隐，点名称单独编辑形态与尺寸）",
                            "Independent HUD Frames (toggle visibility, click to edit style)",
                        ))
                        .color(palette.section_text)
                        .strong()
                        .size(12.5),
                    );

                    ui.add_space(4.0);
                    self.render_widget_group(
                        ui,
                        "group-timers",
                        tr(en, "地图计时（7 项独立）", "Map Timers (7)"),
                        &WidgetId::TIMERS,
                        palette,
                        en,
                        true,
                    );

                    ui.add_space(4.0);
                    self.render_widget_group(
                        ui,
                        "group-items",
                        tr(en, "道具冷却（8 槽位独立）", "Item Cooldowns (8 Slots)"),
                        &WidgetId::ITEMS,
                        palette,
                        en,
                        true,
                    );

                    ui.add_space(4.0);
                    self.render_widget_group(
                        ui,
                        "group-others",
                        tr(en, "预警、小地图与角标", "Alerts & Minimap"),
                        &WidgetId::OTHERS,
                        palette,
                        en,
                        false,
                    );

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // --- 选中框体的属性检查器 ---
                    let sel_id = self.selected;
                    ui.label(
                        RichText::new(format!(
                            "{}: {}",
                            tr(en, "当前选中框体", "Selected Frame"),
                            sel_id.label(en)
                        ))
                        .color(palette.section_text)
                        .strong()
                        .size(12.5),
                    );

                    if !sel_id.is_feature_enabled(bars) {
                        ui.label(
                            RichText::new(tr(
                                en,
                                "提示：该项当前在「功能设置」中已关闭，对局时不会显示。",
                                "Note: Disabled in Settings; won't appear in-match until enabled.",
                            ))
                            .color(palette.status_warn)
                            .size(11.5),
                        );
                    }

                    {
                        let cfg = self.draft.current_layout_mut().get_mut(sel_id);

                        if sel_id.supports_tile_style() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr(en, "展示形态", "Style"))
                                        .color(palette.text_muted),
                                );
                                ui.selectable_value(
                                    &mut cfg.style,
                                    WidgetStyle::Bar,
                                    tr(en, "计时条", "Timer Bar"),
                                );
                                ui.selectable_value(
                                    &mut cfg.style,
                                    WidgetStyle::Tile,
                                    tr(en, "倒计时方格", "Countdown Tile"),
                                );
                            });
                        } else if sel_id.supports_row_style() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr(en, "排列方式", "Layout"))
                                        .color(palette.text_muted),
                                );
                                ui.selectable_value(
                                    &mut cfg.style,
                                    WidgetStyle::Row,
                                    tr(en, "横向标签", "Horizontal Tags"),
                                );
                                ui.selectable_value(
                                    &mut cfg.style,
                                    WidgetStyle::Bar,
                                    tr(en, "纵向列表", "Vertical List"),
                                );
                            });
                        }

                        let single = sel_id.is_single_entity();
                        egui::Grid::new("widget-props-grid")
                            .num_columns(2)
                            .spacing([10.0, 4.0])
                            .show(ui, |ui| {
                                if !single || cfg.style != WidgetStyle::Tile {
                                    ui.label(
                                        RichText::new(tr(en, "宽度", "Width"))
                                            .color(palette.text_muted),
                                    );
                                    ui.add(
                                        egui::Slider::new(&mut cfg.width, 120.0..=520.0)
                                            .fixed_decimals(0)
                                            .suffix(" px"),
                                    );
                                    ui.end_row();
                                }

                                if cfg.style == WidgetStyle::Tile {
                                    ui.label(
                                        RichText::new(tr(en, "方格边长", "Tile Size"))
                                            .color(palette.text_muted),
                                    );
                                    ui.add(
                                        egui::Slider::new(&mut cfg.tile_size, 38.0..=88.0)
                                            .fixed_decimals(0)
                                            .suffix(" px"),
                                    );
                                    ui.end_row();
                                } else {
                                    ui.label(
                                        RichText::new(tr(en, "条高", "Bar Height"))
                                            .color(palette.text_muted),
                                    );
                                    ui.add(
                                        egui::Slider::new(&mut cfg.bar_height, 16.0..=42.0)
                                            .fixed_decimals(0)
                                            .suffix(" px"),
                                    );
                                    ui.end_row();
                                }

                                ui.label(
                                    RichText::new(tr(en, "缩放", "Scale"))
                                        .color(palette.text_muted),
                                );
                                ui.add(egui::Slider::new(&mut cfg.scale, 0.7..=1.6).step_by(0.05));
                                ui.end_row();

                                ui.label(
                                    RichText::new(tr(en, "透明度", "Opacity"))
                                        .color(palette.text_muted),
                                );
                                ui.add(
                                    egui::Slider::new(&mut cfg.opacity, 0.35..=1.0).step_by(0.02),
                                );
                                ui.end_row();

                                if !single && sel_id != WidgetId::IdleBadge {
                                    ui.label(
                                        RichText::new(tr(en, "间距", "Spacing"))
                                            .color(palette.text_muted),
                                    );
                                    ui.add(
                                        egui::Slider::new(&mut cfg.spacing, 0.0..=12.0)
                                            .fixed_decimals(0)
                                            .suffix(" px"),
                                    );
                                    ui.end_row();
                                }
                            });

                        if sel_id.supports_grow_up() || sel_id.supports_sort() {
                            ui.horizontal(|ui| {
                                if sel_id.supports_grow_up() {
                                    let prev_grow_up = cfg.grow_up;
                                    if ui
                                        .checkbox(&mut cfg.grow_up, tr(en, "向上堆叠", "Grow Up"))
                                        .changed()
                                        && prev_grow_up != cfg.grow_up
                                        && let Some(&rect) = widget_rects.get(&sel_id)
                                    {
                                        let h = screen.height().max(1.0);
                                        if cfg.grow_up {
                                            cfg.y = ((rect.max.y - screen.min.y) / h)
                                                .clamp(0.02, 1.0);
                                        } else {
                                            cfg.y = ((rect.min.y - screen.min.y) / h)
                                                .clamp(0.0, 0.98);
                                        }
                                    }
                                }
                                if sel_id.supports_sort() {
                                    ui.checkbox(
                                        &mut cfg.sort_by_remaining,
                                        tr(en, "按剩余时间排序", "Sort by Time"),
                                    );
                                }
                            });
                        }
                    }

                    if let Some(err) = notices.listen_error {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "{}{err}",
                                tr(en, "GSI 监听异常：", "GSI listener error: ")
                            ))
                            .color(palette.status_error)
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
                            .color(palette.status_error)
                            .size(12.0),
                        );
                    }
                    if let Some(err) = notices.save_error {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err).color(palette.status_error).size(12.0));
                    }
                    if self.unsaved_warning {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(tr(
                                en,
                                "当前有未保存的布局改动，请点击「保存并锁定」或「撤销变更」。",
                                "Unsaved changes: click Save & Lock or Revert All.",
                            ))
                            .color(palette.status_warn)
                            .size(12.0),
                        );
                    }
                });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);

            // --- 底部操作栏（始终固定可见）---
            ui.horizontal(|ui| {
                let revert = ui.add_enabled(
                    self.is_dirty(),
                    egui::Button::new(tr(en, "撤销变更", "Revert")),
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
                            .color(palette.save_btn_text)
                            .strong(),
                    )
                    .fill(palette.save_btn_bg);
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

    #[allow(clippy::too_many_arguments)]
    fn render_widget_group(
        &mut self,
        ui: &mut egui::Ui,
        grid_id: &str,
        title: &str,
        ids: &[WidgetId],
        palette: &PanelPalette,
        en: bool,
        batch_style_buttons: bool,
    ) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(title)
                    .color(palette.text_muted)
                    .strong()
                    .size(11.5),
            );
            if batch_style_buttons {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(RichText::new(tr(en, "全切方格", "All Tiles")).size(11.5))
                        .clicked()
                    {
                        let layout = self.draft.current_layout_mut();
                        for &id in ids {
                            layout.get_mut(id).style = WidgetStyle::Tile;
                        }
                    }
                    if ui
                        .button(RichText::new(tr(en, "全切计时条", "All Bars")).size(11.5))
                        .clicked()
                    {
                        let layout = self.draft.current_layout_mut();
                        for &id in ids {
                            layout.get_mut(id).style = WidgetStyle::Bar;
                        }
                    }
                });
            }
        });

        egui::Grid::new(grid_id)
            .num_columns(2)
            .min_col_width(172.0)
            .spacing([8.0, 3.0])
            .show(ui, |ui| {
                for (idx, &id) in ids.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let (style, enabled_mut) = {
                            let w = self.draft.current_layout_mut().get_mut(id);
                            (w.style, &mut w.enabled)
                        };
                        ui.checkbox(enabled_mut, "");
                        let selected = self.selected == id;
                        let tag = if id.supports_tile_style() {
                            match style {
                                WidgetStyle::Tile => tr(en, " [格]", " [T]"),
                                _ => tr(en, " [条]", " [B]"),
                            }
                        } else {
                            ""
                        };
                        let label = format!("{}{tag}", id.label(en));
                        if ui.selectable_label(selected, label).clicked() {
                            self.selected = id;
                        }
                    });
                    if idx % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
    }
}

fn tr(en: bool, zh: &'static str, english: &'static str) -> &'static str {
    if en { english } else { zh }
}

const SNAP_MERGE: f32 = 0.75;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SnapAnchor {
    Start,
    Center,
    End,
}

impl SnapAnchor {
    const ALL: [SnapAnchor; 3] = [SnapAnchor::Start, SnapAnchor::Center, SnapAnchor::End];

    fn offset(self, size: f32) -> f32 {
        match self {
            Self::Start => 0.0,
            Self::Center => size * 0.5,
            Self::End => size,
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::Start => 0,
            Self::Center => 1,
            Self::End => 2,
        }
    }
}

#[derive(Clone, Copy)]
struct SnapLock {
    guide: f32,
    anchor: SnapAnchor,
}

#[derive(Clone, Copy)]
struct SnapTarget {
    pos: f32,
    edge: bool,
}

fn edge_and_center(min: f32, max: f32) -> [SnapTarget; 3] {
    [
        SnapTarget {
            pos: min,
            edge: true,
        },
        SnapTarget {
            pos: (min + max) * 0.5,
            edge: false,
        },
        SnapTarget {
            pos: max,
            edge: true,
        },
    ]
}

/// 把几乎重合的边（例如两条进度条紧贴时的下底与上底）收成一条，避免辅助线在两条线上跳动。
fn dedupe_targets(mut targets: Vec<SnapTarget>) -> Vec<SnapTarget> {
    targets.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    let mut merged: Vec<SnapTarget> = Vec::new();
    for target in targets {
        if let Some(last) = merged.last_mut()
            && (target.pos - last.pos).abs() <= SNAP_MERGE
        {
            if target.edge {
                last.edge = true;
            }
            continue;
        }
        merged.push(target);
    }
    merged
}

/// 选一条吸附线。已经吸住的线在阈值内保持不变，距离相同时优先贴边而不是贴中线。
fn snap_axis(
    raw_origin: f32,
    size: f32,
    targets: &[SnapTarget],
    lock: Option<SnapLock>,
) -> (f32, Option<f32>, Option<SnapLock>) {
    if let Some(lock) = lock {
        let dist = (raw_origin + lock.anchor.offset(size) - lock.guide).abs();
        if dist <= SNAP_THRESHOLD {
            let origin = lock.guide - lock.anchor.offset(size);
            return (origin, Some(lock.guide), Some(lock));
        }
    }

    let mut best: Option<(i32, u8, i32, u8, SnapLock)> = None;
    for target in targets {
        for anchor in SnapAnchor::ALL {
            let dist = (raw_origin + anchor.offset(size) - target.pos).abs();
            if dist > SNAP_THRESHOLD {
                continue;
            }
            let key = (
                (dist * 100.0).round() as i32,
                if target.edge { 0 } else { 1 },
                (target.pos * 100.0).round() as i32,
                anchor.rank(),
            );
            let choice = SnapLock {
                guide: target.pos,
                anchor,
            };
            let better = best.as_ref().is_none_or(|existing| {
                (key.0, key.1, key.2, key.3) < (existing.0, existing.1, existing.2, existing.3)
            });
            if better {
                best = Some((key.0, key.1, key.2, key.3, choice));
            }
        }
    }

    if let Some((_, _, _, _, lock)) = best {
        let origin = lock.guide - lock.anchor.offset(size);
        (origin, Some(lock.guide), Some(lock))
    } else {
        (raw_origin, None, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flush_neighbors_do_not_flip_the_guide() {
        let height = 22.0;
        let seam = 100.0;
        let targets = dedupe_targets(vec![
            SnapTarget {
                pos: seam - height,
                edge: true,
            },
            SnapTarget {
                pos: seam - height * 0.5,
                edge: false,
            },
            SnapTarget {
                pos: seam,
                edge: true,
            },
            SnapTarget {
                pos: seam + 0.2,
                edge: true,
            },
            SnapTarget {
                pos: seam + height * 0.5,
                edge: false,
            },
            SnapTarget {
                pos: seam + height,
                edge: true,
            },
        ]);
        let raw = seam - height * 0.5;
        let (origin, guide, lock) = snap_axis(raw, height, &targets, None);
        assert_eq!(guide, Some(seam));
        assert!((origin - raw).abs() < 0.01);

        let (_, guide_again, lock_again) = snap_axis(raw + 0.35, height, &targets, lock);
        assert_eq!(guide_again, Some(seam));
        assert!(lock_again.is_some());

        let released = snap_axis(raw - 80.0, height, &targets, lock_again);
        assert_eq!(released.1, None);
    }
}
