use crate::config::{Config, HudLayout, WidgetId, WidgetLayout, WidgetStyle};
use crate::heroes;
use crate::model::{self, Live};
use crate::ui::paint::{self, WowBarSpec, WowTileSpec};
use crate::ui::theme::*;
use eframe::egui::{Color32, FontId, Painter, Pos2, Rect, Vec2};
use std::collections::HashMap;

/// 统一的 HUD 条目渲染模型。预留 `icon_key` 供后续图标扩展使用，当前纯文字版不占用额外空间。
#[derive(Debug, Clone)]
pub struct HudEntry {
    pub title: String,
    pub short_title: String,
    pub remaining: f64,
    pub ratio: f32,
    pub stripe_color: Color32,
    pub fill_color: Color32,
    pub right_text: String,
    pub tile_text: String,
    pub right_color: Color32,
    pub urgent: bool,
    pub badge_color: Option<Color32>,
    #[allow(dead_code)]
    pub icon_key: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MissingEntry {
    pub hero_name: String,
    pub gone_sec: f64,
    #[allow(dead_code)]
    pub icon_key: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HudFrameData {
    pub in_match: bool,
    pub status_text: String,
    pub timers: Vec<HudEntry>,
    pub alerts: Vec<HudEntry>,
    pub items: Vec<HudEntry>,
    pub visible_enemies: Vec<String>,
    pub missing_enemies: Vec<MissingEntry>,
}

/// 从真实 GSI `Live` 状态组装 HUD 视图数据；在编辑模式且未在对局时注入预览数据方便调布局
pub fn collect_frame_data(
    config: &Config,
    live: &Live,
    preview_when_idle: bool,
    show_tenths: bool,
    listen_error: Option<&str>,
) -> HudFrameData {
    let en = config.language_is_en();
    let status_text = if let Some(err) = listen_error {
        if en {
            format!("Listener error: {err}")
        } else {
            format!("监听失败：{err}")
        }
    } else if live.showing_match() {
        let paused = live.clock.as_ref().is_some_and(|c| c.paused);
        if paused {
            tr(en, "对局已暂停", "Match Paused").to_string()
        } else {
            tr(en, "对局进行中", "In Match").to_string()
        }
    } else if live.seen_payload {
        tr(en, "等待对局", "Waiting for a match").to_string()
    } else {
        tr(en, "等待 Dota", "Waiting for Dota").to_string()
    };

    if !live.showing_match() {
        if preview_when_idle {
            return build_preview_data(config, status_text, show_tenths);
        }
        return HudFrameData {
            in_match: false,
            status_text,
            timers: Vec::new(),
            alerts: Vec::new(),
            items: Vec::new(),
            visible_enemies: Vec::new(),
            missing_enemies: Vec::new(),
        };
    }

    let paused = live.clock.as_ref().is_some_and(|clock| clock.paused);
    let now = live.clock.as_ref().map(|c| c.game_now()).unwrap_or(0.0);
    let warn_under = config.warn_under_sec;

    let mut timers = Vec::new();
    let mut alerts = Vec::new();

    let mut push_timer = |title: &str,
                          short_title: &str,
                          icon_key: &str,
                          remaining: f64,
                          total: f64,
                          category_color: Color32,
                          force_urgent: bool,
                          override_fill: Option<Color32>,
                          badge: Option<Color32>| {
        let urgent = force_urgent || (warn_under > 0 && remaining < f64::from(warn_under));
        let fill_color = if let Some(c) = override_fill {
            c
        } else if urgent {
            COLOR_WARN
        } else {
            category_color
        };
        let entry = HudEntry {
            title: title.to_string(),
            short_title: short_title.to_string(),
            remaining,
            ratio: model::ratio(remaining, total),
            stripe_color: category_color,
            fill_color,
            right_text: paint::format_bar_remaining(remaining, show_tenths),
            tile_text: paint::format_tile_remaining(remaining, show_tenths),
            right_color: if urgent { COLOR_URGENT_TEXT } else { TEXT_PRIMARY },
            urgent,
            badge_color: badge.or(if urgent { Some(COLOR_WARN_BRIGHT) } else { None }),
            icon_key: Some(icon_key.to_string()),
        };
        if urgent {
            alerts.push(entry.clone());
        }
        timers.push(entry);
    };

    if config.bars.camp.enabled {
        let (rem, total) = model::cycle_remaining(
            now,
            config.rules.camp_first_sec as f64,
            config.rules.camp_interval_sec as f64,
        );
        push_timer(
            tr(en, "野怪刷新", "Neutral Camps"),
            tr(en, "野怪", "Camp"),
            "timer_camp",
            rem,
            total,
            COLOR_CAMP,
            false,
            None,
            None,
        );
    }

    if config.bars.stack.enabled
        && let Some(window) = model::stack_window(
            now,
            config.rules.camp_first_sec as f64,
            config.rules.camp_interval_sec as f64,
            config.rules.stack_left_sec as f64,
            config.rules.stack_right_sec as f64,
        )
    {
        push_timer(
            tr(en, "拉野窗口", "Stack Window"),
            tr(en, "拉野", "Stck"),
            "timer_stack",
            window.remaining,
            window.total,
            if window.inside {
                COLOR_STACK_WINDOW
            } else {
                COLOR_STACK_IDLE
            },
            window.inside,
            if window.inside {
                Some(COLOR_STACK_WINDOW)
            } else {
                None
            },
            if window.inside {
                Some(COLOR_STACK_WINDOW)
            } else {
                None
            },
        );
    }

    if config.bars.bounty.enabled {
        let (rem, total) = model::cycle_remaining(
            now,
            config.rules.bounty_first_sec as f64,
            config.rules.bounty_interval_sec as f64,
        );
        push_timer(
            tr(en, "野区赏金", "Jungle Bounty"),
            tr(en, "赏金", "Bnty"),
            "timer_bounty",
            rem,
            total,
            COLOR_BOUNTY,
            false,
            None,
            None,
        );
    }

    if config.bars.water.enabled
        && let Some((rem, total)) = model::water_remaining(
            now,
            config.rules.water_first_sec as f64,
            config.rules.water_second_sec as f64,
        )
    {
        push_timer(
            tr(en, "中路圣水", "Water Rune"),
            tr(en, "圣水", "Wtr"),
            "timer_water",
            rem,
            total,
            COLOR_WATER,
            false,
            None,
            None,
        );
    }

    if config.bars.power.enabled {
        let (rem, total) = model::cycle_remaining(
            now,
            config.rules.power_first_sec as f64,
            config.rules.power_interval_sec as f64,
        );
        push_timer(
            tr(en, "中路神符", "Power Rune"),
            tr(en, "神符", "Rune"),
            "timer_power",
            rem,
            total,
            COLOR_POWER,
            false,
            None,
            None,
        );
    }

    if config.bars.lotus.enabled {
        let (rem, total) = model::cycle_remaining(
            now,
            config.rules.lotus_first_sec as f64,
            config.rules.lotus_interval_sec as f64,
        );
        push_timer(
            tr(en, "莲花池", "Lotus Pool"),
            tr(en, "莲花", "Lts"),
            "timer_lotus",
            rem,
            total,
            COLOR_LOTUS,
            false,
            None,
            None,
        );
    }

    if config.bars.wisdom.enabled {
        let (rem, total) = model::cycle_remaining(
            now,
            config.rules.wisdom_first_sec as f64,
            config.rules.wisdom_interval_sec as f64,
        );
        push_timer(
            tr(en, "智慧神龛", "Wisdom Shrine"),
            tr(en, "神龛", "Exp"),
            "timer_wisdom",
            rem,
            total,
            COLOR_WISDOM,
            false,
            None,
            None,
        );
    }

    let mut items = Vec::new();
    if config.bars.items.enabled {
        let ready_label = tr(en, "已就绪", "Ready");
        for item in &live.items {
            let remaining = item.remaining_now(paused);
            let is_ready = remaining <= 0.05;
            let title = heroes::display_item(&item.name);
            let short_title = heroes::short_item_name(&item.name, &title);
            items.push(HudEntry {
                title,
                short_title,
                remaining,
                ratio: if is_ready {
                    1.0
                } else {
                    model::ratio(remaining, item.max)
                },
                stripe_color: if is_ready { COLOR_READY } else { COLOR_ITEM_CD },
                fill_color: if is_ready { COLOR_READY } else { COLOR_ITEM_CD },
                right_text: if is_ready {
                    ready_label.to_string()
                } else {
                    paint::format_bar_remaining(remaining, show_tenths)
                },
                tile_text: if is_ready {
                    tr(en, "就绪", "OK").to_string()
                } else {
                    paint::format_tile_remaining(remaining, show_tenths)
                },
                right_color: if is_ready { COLOR_READY } else { TEXT_PRIMARY },
                urgent: false,
                badge_color: if is_ready { Some(COLOR_READY) } else { None },
                icon_key: Some(item.name.clone()),
            });
        }
    }

    let visible_enemies = if config.bars.enemies.visible {
        live.visible
            .iter()
            .map(|unit| heroes::display_hero(unit, &config.language, &config.hero_name))
            .collect()
    } else {
        Vec::new()
    };

    let mut missing_enemies = Vec::new();
    if config.bars.enemies.missing {
        for hero in &live.missing {
            let gone = (now - hero.gone_at).max(0.0);
            if gone >= f64::from(config.bars.enemies.missing_after_sec) {
                missing_enemies.push(MissingEntry {
                    hero_name: heroes::display_hero(
                        &hero.unit,
                        &config.language,
                        &config.hero_name,
                    ),
                    gone_sec: gone,
                    icon_key: Some(hero.unit.clone()),
                });
            }
        }
        missing_enemies.sort_by(|a, b| b.gone_sec.total_cmp(&a.gone_sec));
    }

    HudFrameData {
        in_match: true,
        status_text,
        timers,
        alerts,
        items,
        visible_enemies,
        missing_enemies,
    }
}

fn build_preview_data(config: &Config, status_text: String, tenths: bool) -> HudFrameData {
    let en = config.language_is_en();

    let sample_timer = |title: &str,
                        short: &str,
                        rem: f64,
                        total: f64,
                        stripe: Color32,
                        urgent: bool| HudEntry {
        title: title.to_string(),
        short_title: short.to_string(),
        remaining: rem,
        ratio: model::ratio(rem, total),
        stripe_color: stripe,
        fill_color: if urgent { COLOR_WARN } else { stripe },
        right_text: paint::format_bar_remaining(rem, tenths),
        tile_text: paint::format_tile_remaining(rem, tenths),
        right_color: if urgent { COLOR_URGENT_TEXT } else { TEXT_PRIMARY },
        urgent,
        badge_color: if urgent { Some(COLOR_WARN_BRIGHT) } else { None },
        icon_key: None,
    };

    let mut timers = Vec::new();
    let mut alerts = Vec::new();
    if config.bars.stack.enabled {
        let e = sample_timer(
            tr(en, "拉野窗口", "Stack Window"),
            tr(en, "拉野", "Stck"),
            2.4,
            55.0,
            COLOR_STACK_WINDOW,
            true,
        );
        alerts.push(e.clone());
        timers.push(e);
    }
    if config.bars.power.enabled {
        let e = sample_timer(
            tr(en, "中路神符", "Power Rune"),
            tr(en, "神符", "Rune"),
            7.8,
            120.0,
            COLOR_POWER,
            true,
        );
        alerts.push(e.clone());
        timers.push(e);
    }
    if config.bars.camp.enabled {
        timers.push(sample_timer(
            tr(en, "野怪刷新", "Neutral Camps"),
            tr(en, "野怪", "Camp"),
            28.5,
            60.0,
            COLOR_CAMP,
            false,
        ));
    }
    if config.bars.lotus.enabled {
        timers.push(sample_timer(
            tr(en, "莲花池", "Lotus Pool"),
            tr(en, "莲花", "Lts"),
            74.0,
            180.0,
            COLOR_LOTUS,
            false,
        ));
    }
    if config.bars.bounty.enabled {
        timers.push(sample_timer(
            tr(en, "野区赏金", "Jungle Bounty"),
            tr(en, "赏金", "Bnty"),
            136.0,
            240.0,
            COLOR_BOUNTY,
            false,
        ));
    }
    if config.bars.wisdom.enabled {
        timers.push(sample_timer(
            tr(en, "智慧神龛", "Wisdom Shrine"),
            tr(en, "神龛", "Exp"),
            245.0,
            420.0,
            COLOR_WISDOM,
            false,
        ));
    }

    let items = if config.bars.items.enabled {
        vec![
            HudEntry {
                title: "Blink".to_string(),
                short_title: "BLK".to_string(),
                remaining: 3.6,
                ratio: 3.6 / 15.0,
                stripe_color: COLOR_ITEM_CD,
                fill_color: COLOR_ITEM_CD,
                right_text: paint::format_bar_remaining(3.6, tenths),
                tile_text: paint::format_tile_remaining(3.6, tenths),
                right_color: TEXT_PRIMARY,
                urgent: false,
                badge_color: None,
                icon_key: Some("item_blink".to_string()),
            },
            HudEntry {
                title: "Black King Bar".to_string(),
                short_title: "BKB".to_string(),
                remaining: 42.0,
                ratio: 42.0 / 90.0,
                stripe_color: COLOR_ITEM_CD,
                fill_color: COLOR_ITEM_CD,
                right_text: paint::format_bar_remaining(42.0, tenths),
                tile_text: paint::format_tile_remaining(42.0, tenths),
                right_color: TEXT_PRIMARY,
                urgent: false,
                badge_color: None,
                icon_key: Some("item_black_king_bar".to_string()),
            },
            HudEntry {
                title: "Tpscroll".to_string(),
                short_title: "TP".to_string(),
                remaining: 0.0,
                ratio: 1.0,
                stripe_color: COLOR_READY,
                fill_color: COLOR_READY,
                right_text: tr(en, "已就绪", "Ready").to_string(),
                tile_text: tr(en, "就绪", "OK").to_string(),
                right_color: COLOR_READY,
                urgent: false,
                badge_color: Some(COLOR_READY),
                icon_key: Some("item_tpscroll".to_string()),
            },
        ]
    } else {
        Vec::new()
    };

    let visible_enemies = if config.bars.enemies.visible {
        vec![
            heroes::display_hero("npc_dota_hero_axe", &config.language, &config.hero_name),
            heroes::display_hero("npc_dota_hero_zuus", &config.language, &config.hero_name),
            heroes::display_hero("npc_dota_hero_lion", &config.language, &config.hero_name),
        ]
    } else {
        Vec::new()
    };

    let missing_enemies = if config.bars.enemies.missing {
        vec![
            MissingEntry {
                hero_name: heroes::display_hero(
                    "npc_dota_hero_phantom_assassin",
                    &config.language,
                    &config.hero_name,
                ),
                gone_sec: 26.0,
                icon_key: None,
            },
            MissingEntry {
                hero_name: heroes::display_hero(
                    "npc_dota_hero_pudge",
                    &config.language,
                    &config.hero_name,
                ),
                gone_sec: 12.0,
                icon_key: None,
            },
        ]
    } else {
        Vec::new()
    };

    HudFrameData {
        in_match: true,
        status_text,
        timers,
        alerts,
        items,
        visible_enemies,
        missing_enemies,
    }
}

struct RenderCtx<'a> {
    painter: &'a Painter,
    screen: Rect,
    data: &'a HudFrameData,
    en: bool,
    editing: bool,
    time_sec: f64,
}

struct WidgetDims {
    width: f32,
    bar_h: f32,
    tile_s: f32,
    gap: f32,
}

/// 渲染所有启用中的 HUD 框体，并返回每个框体的屏幕包围盒（供 HUD 编辑模式交互与磁吸对齐使用）
pub fn render_hud_widgets(
    painter: &Painter,
    screen: Rect,
    layout: &HudLayout,
    data: &HudFrameData,
    en: bool,
    editing: bool,
    time_sec: f64,
) -> HashMap<WidgetId, Rect> {
    let rctx = RenderCtx {
        painter,
        screen,
        data,
        en,
        editing,
        time_sec,
    };
    let mut rects = HashMap::new();

    for id in WidgetId::ALL {
        let cfg = layout.get(id);
        if !cfg.enabled {
            continue;
        }
        // 待机角标仅在非对局或编辑模式下显示
        if id == WidgetId::IdleBadge && data.in_match && !editing {
            continue;
        }
        if let Some(rect) = render_single_widget(&rctx, id, cfg) {
            rects.insert(id, rect);
        }
    }

    rects
}

fn render_single_widget(rctx: &RenderCtx<'_>, id: WidgetId, cfg: &WidgetLayout) -> Option<Rect> {
    let scale = cfg.scale.clamp(0.6, 2.0);
    let dims = WidgetDims {
        width: cfg.width * scale,
        bar_h: cfg.bar_height * scale,
        tile_s: cfg.tile_size * scale,
        gap: cfg.spacing * scale,
    };

    match id {
        WidgetId::Timers => {
            let mut entries = rctx.data.timers.clone();
            if cfg.sort_by_remaining {
                entries.sort_by(|a, b| a.remaining.total_cmp(&b.remaining));
            }
            if entries.is_empty() && !rctx.editing {
                return None;
            }
            Some(render_entry_group(rctx, cfg, &entries, &dims, false))
        }
        WidgetId::Alerts => {
            let mut entries = rctx.data.alerts.clone();
            if cfg.sort_by_remaining {
                entries.sort_by(|a, b| a.remaining.total_cmp(&b.remaining));
            }
            if entries.is_empty() && !rctx.editing {
                return None;
            }
            Some(render_entry_group(rctx, cfg, &entries, &dims, true))
        }
        WidgetId::Items => {
            let mut entries = rctx.data.items.clone();
            if cfg.sort_by_remaining {
                entries.sort_by(|a, b| {
                    let a_ready = a.remaining <= 0.05;
                    let b_ready = b.remaining <= 0.05;
                    a_ready
                        .cmp(&b_ready)
                        .then_with(|| a.remaining.total_cmp(&b.remaining))
                });
            }
            if entries.is_empty() && !rctx.editing {
                return None;
            }
            Some(render_entry_group(rctx, cfg, &entries, &dims, false))
        }
        WidgetId::EnemiesVisible => {
            if rctx.data.visible_enemies.is_empty() && !rctx.editing {
                return None;
            }
            Some(render_visible_enemies(
                rctx,
                cfg,
                &rctx.data.visible_enemies,
                &dims,
            ))
        }
        WidgetId::EnemiesMissing => {
            if rctx.data.missing_enemies.is_empty() && !rctx.editing {
                return None;
            }
            Some(render_missing_enemies(
                rctx,
                cfg,
                &rctx.data.missing_enemies,
                &dims,
            ))
        }
        WidgetId::IdleBadge => {
            let size = Vec2::new(dims.width, dims.bar_h.max(24.0 * scale));
            let origin = anchored_origin(rctx.screen, cfg.x, cfg.y, size, false);
            let rect = Rect::from_min_size(origin, size);
            paint::draw_wow_bar(
                rctx.painter,
                &WowBarSpec {
                    rect,
                    left_text: "dota2-tips",
                    right_text: &rctx.data.status_text,
                    ratio: 0.0,
                    stripe_color: TEXT_GOLD,
                    fill_color: COLOR_ITEM_CD,
                    right_color: TEXT_MUTED,
                    opacity: cfg.opacity,
                    urgent: false,
                    emphasized: false,
                    time_sec: rctx.time_sec,
                },
            );
            Some(rect)
        }
    }
}

fn render_entry_group(
    rctx: &RenderCtx<'_>,
    cfg: &WidgetLayout,
    entries: &[HudEntry],
    dims: &WidgetDims,
    emphasized: bool,
) -> Rect {
    let WidgetDims {
        width,
        bar_h,
        tile_s,
        gap,
    } = *dims;
    if entries.is_empty() {
        let placeholder_size = if cfg.style == WidgetStyle::Tile {
            Vec2::new(tile_s * 3.0 + gap * 2.0, tile_s)
        } else {
            Vec2::new(width, bar_h * 2.0 + gap)
        };
        let origin = anchored_origin(rctx.screen, cfg.x, cfg.y, placeholder_size, cfg.grow_up);
        return Rect::from_min_size(origin, placeholder_size);
    }

    if cfg.style == WidgetStyle::Tile {
        let cols = ((width + gap) / (tile_s + gap)).floor().max(1.0) as usize;
        let cols = cols.min(entries.len().max(1));
        let rows = entries.len().div_ceil(cols);
        let total_w = cols as f32 * tile_s + (cols.saturating_sub(1)) as f32 * gap;
        let total_h = rows as f32 * tile_s + (rows.saturating_sub(1)) as f32 * gap;
        let origin = anchored_origin(
            rctx.screen,
            cfg.x,
            cfg.y,
            Vec2::new(total_w, total_h),
            cfg.grow_up,
        );

        for (idx, entry) in entries.iter().enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            let draw_row = if cfg.grow_up {
                rows.saturating_sub(1).saturating_sub(row)
            } else {
                row
            };
            let pos = Pos2::new(
                origin.x + col as f32 * (tile_s + gap),
                origin.y + draw_row as f32 * (tile_s + gap),
            );
            let rect = Rect::from_min_size(pos, Vec2::splat(tile_s));
            paint::draw_wow_tile(
                rctx.painter,
                &WowTileSpec {
                    rect,
                    short_title: &entry.short_title,
                    value_text: &entry.tile_text,
                    ratio: entry.ratio,
                    border_color: if entry.urgent {
                        COLOR_WARN_BRIGHT
                    } else {
                        entry.stripe_color
                    },
                    fill_color: entry.fill_color,
                    value_color: entry.right_color,
                    badge_color: entry.badge_color,
                    opacity: cfg.opacity,
                    urgent: entry.urgent,
                    time_sec: rctx.time_sec,
                },
            );
        }
        return Rect::from_min_size(origin, Vec2::new(total_w, total_h));
    }

    // 默认 Bar 堆叠模式
    let count = entries.len();
    let total_h = count as f32 * bar_h + (count.saturating_sub(1)) as f32 * gap;
    let origin = anchored_origin(
        rctx.screen,
        cfg.x,
        cfg.y,
        Vec2::new(width, total_h),
        cfg.grow_up,
    );

    for (idx, entry) in entries.iter().enumerate() {
        let draw_idx = if cfg.grow_up {
            count.saturating_sub(1).saturating_sub(idx)
        } else {
            idx
        };
        let y = origin.y + draw_idx as f32 * (bar_h + gap);
        let rect = Rect::from_min_size(Pos2::new(origin.x, y), Vec2::new(width, bar_h));
        paint::draw_wow_bar(
            rctx.painter,
            &WowBarSpec {
                rect,
                left_text: &entry.title,
                right_text: &entry.right_text,
                ratio: entry.ratio,
                stripe_color: entry.stripe_color,
                fill_color: entry.fill_color,
                right_color: entry.right_color,
                opacity: cfg.opacity,
                urgent: entry.urgent,
                emphasized,
                time_sec: rctx.time_sec,
            },
        );
    }

    Rect::from_min_size(origin, Vec2::new(width, total_h))
}

fn render_visible_enemies(
    rctx: &RenderCtx<'_>,
    cfg: &WidgetLayout,
    names: &[String],
    dims: &WidgetDims,
) -> Rect {
    let WidgetDims {
        width, bar_h, gap, ..
    } = *dims;
    let header_h = (bar_h * 0.80).clamp(14.0, 22.0);
    if names.is_empty() {
        let size = Vec2::new(width, header_h + bar_h + gap);
        let origin = anchored_origin(rctx.screen, cfg.x, cfg.y, size, false);
        return Rect::from_min_size(origin, size);
    }

    if cfg.style == WidgetStyle::Row {
        // 横向流式紧凑标签
        let font_size = (bar_h * 0.58).clamp(10.5, 18.0);
        let mut cursor_x = 0.0_f32;
        let mut cursor_y = header_h + gap;
        let mut placements = Vec::with_capacity(names.len());
        let mut max_w = width.min(180.0);

        for name in names {
            let est_w = (estimate_text_width(name, font_size) + 18.0).clamp(54.0, width);
            if cursor_x > 0.0 && cursor_x + est_w > width {
                cursor_x = 0.0;
                cursor_y += bar_h + gap;
            }
            placements.push((Pos2::new(cursor_x, cursor_y), Vec2::new(est_w, bar_h), name.as_str()));
            cursor_x += est_w + gap;
            max_w = max_w.max(cursor_x - gap);
        }
        let total_h = cursor_y + bar_h;
        let box_size = Vec2::new(width.max(max_w), total_h);
        let origin = anchored_origin(rctx.screen, cfg.x, cfg.y, box_size, false);

        draw_section_header(
            rctx.painter,
            Rect::from_min_size(origin, Vec2::new(box_size.x, header_h)),
            tr(rctx.en, "小地图已出现", "Visible"),
            COLOR_ENEMY_VISIBLE,
            cfg.opacity,
        );
        for (rel, sz, name) in placements {
            paint::draw_enemy_pill(
                rctx.painter,
                Rect::from_min_size(origin + rel.to_vec2(), sz),
                name,
                COLOR_ENEMY_VISIBLE,
                cfg.opacity,
            );
        }
        return Rect::from_min_size(origin, box_size);
    }

    // 纵向条状列表
    let total_h = header_h + gap + names.len() as f32 * bar_h + (names.len().saturating_sub(1)) as f32 * gap;
    let origin = anchored_origin(rctx.screen, cfg.x, cfg.y, Vec2::new(width, total_h), false);
    draw_section_header(
        rctx.painter,
        Rect::from_min_size(origin, Vec2::new(width, header_h)),
        tr(rctx.en, "小地图已出现", "Visible"),
        COLOR_ENEMY_VISIBLE,
        cfg.opacity,
    );
    for (idx, name) in names.iter().enumerate() {
        let y = origin.y + header_h + gap + idx as f32 * (bar_h + gap);
        paint::draw_enemy_pill(
            rctx.painter,
            Rect::from_min_size(Pos2::new(origin.x, y), Vec2::new(width, bar_h)),
            name,
            COLOR_ENEMY_VISIBLE,
            cfg.opacity,
        );
    }
    Rect::from_min_size(origin, Vec2::new(width, total_h))
}

fn render_missing_enemies(
    rctx: &RenderCtx<'_>,
    cfg: &WidgetLayout,
    entries: &[MissingEntry],
    dims: &WidgetDims,
) -> Rect {
    let WidgetDims {
        width, bar_h, gap, ..
    } = *dims;
    let header_h = (bar_h * 0.80).clamp(14.0, 22.0);
    if entries.is_empty() {
        let size = Vec2::new(width, header_h + bar_h + gap);
        let origin = anchored_origin(rctx.screen, cfg.x, cfg.y, size, cfg.grow_up);
        return Rect::from_min_size(origin, size);
    }

    let count = entries.len();
    let total_h = header_h + gap + count as f32 * bar_h + (count.saturating_sub(1)) as f32 * gap;
    let origin = anchored_origin(
        rctx.screen,
        cfg.x,
        cfg.y,
        Vec2::new(width, total_h),
        cfg.grow_up,
    );

    draw_section_header(
        rctx.painter,
        Rect::from_min_size(origin, Vec2::new(width, header_h)),
        tr(rctx.en, "敌方消失警戒", "Missing"),
        COLOR_ENEMY_MISSING,
        cfg.opacity,
    );

    for (idx, item) in entries.iter().enumerate() {
        let draw_idx = if cfg.grow_up {
            count.saturating_sub(1).saturating_sub(idx)
        } else {
            idx
        };
        let y = origin.y + header_h + gap + draw_idx as f32 * (bar_h + gap);
        let rect = Rect::from_min_size(Pos2::new(origin.x, y), Vec2::new(width, bar_h));
        let gone_int = item.gone_sec.floor() as i64;
        let long_missing = item.gone_sec >= 20.0;
        let ratio = (item.gone_sec / 30.0).clamp(0.15, 1.0) as f32;
        let color = if long_missing {
            COLOR_ENEMY_MISSING_LONG
        } else {
            COLOR_ENEMY_MISSING
        };
        let right = format!("{gone_int}s");
        paint::draw_wow_bar(
            rctx.painter,
            &WowBarSpec {
                rect,
                left_text: &item.hero_name,
                right_text: &right,
                ratio,
                stripe_color: color,
                fill_color: color,
                right_color: if long_missing {
                    COLOR_WARN_BRIGHT
                } else {
                    TEXT_GOLD
                },
                opacity: cfg.opacity,
                urgent: long_missing,
                emphasized: false,
                time_sec: rctx.time_sec,
            },
        );
    }

    Rect::from_min_size(origin, Vec2::new(width, total_h))
}

fn draw_section_header(
    painter: &Painter,
    rect: Rect,
    title: &str,
    accent: Color32,
    opacity: f32,
) {
    let font_size = (rect.height() * 0.72).clamp(10.0, 15.0);
    paint::draw_outlined_text(
        painter,
        Pos2::new(rect.min.x + 2.0, rect.center().y),
        eframe::egui::Align2::LEFT_CENTER,
        title,
        FontId::proportional(font_size),
        accent,
        opacity,
    );
}

/// 根据 `grow_up` 计算框体左上角屏幕坐标：`grow_up == true` 时 `norm_y` 锚定框体底边，条目增加时向上生长。
pub fn anchored_origin(
    screen: Rect,
    norm_x: f32,
    norm_y: f32,
    size: Vec2,
    grow_up: bool,
) -> Pos2 {
    let max_x = (screen.max.x - size.x).max(screen.min.x);
    let max_y = (screen.max.y - size.y).max(screen.min.y);
    let x = (screen.min.x + norm_x * screen.width()).clamp(screen.min.x, max_x);
    let raw_y = if grow_up {
        screen.min.y + norm_y * screen.height() - size.y
    } else {
        screen.min.y + norm_y * screen.height()
    };
    Pos2::new(x, raw_y.clamp(screen.min.y, max_y))
}

fn estimate_text_width(text: &str, font_size: f32) -> f32 {
    text.chars()
        .map(|ch| if ch.is_ascii() { font_size * 0.58 } else { font_size * 1.02 })
        .sum()
}

fn tr(en: bool, zh: &'static str, english: &'static str) -> &'static str {
    if en { english } else { zh }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preview_data_populates_all_hud_widgets_when_idle_in_edit_mode() {
        let config = Config::default();
        let live = Live::default();
        let idle = collect_frame_data(&config, &live, false, true, None);
        assert!(!idle.in_match);
        assert!(idle.timers.is_empty());

        let preview = collect_frame_data(&config, &live, true, true, None);
        assert!(preview.in_match);
        assert!(!preview.timers.is_empty());
        assert!(!preview.alerts.is_empty());
        assert!(!preview.items.is_empty());
        assert!(!preview.visible_enemies.is_empty());
        assert!(!preview.missing_enemies.is_empty());

        // 关闭开关后预览也同步隐藏对应条目
        let mut custom = Config::default();
        custom.bars.items.enabled = false;
        custom.bars.enemies.visible = false;
        let filtered = collect_frame_data(&custom, &live, true, true, None);
        assert!(filtered.items.is_empty());
        assert!(filtered.visible_enemies.is_empty());
    }

    #[test]
    fn grow_up_anchors_bottom_edge() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let small = anchored_origin(screen, 0.1, 0.8, Vec2::new(200.0, 40.0), true);
        let tall = anchored_origin(screen, 0.1, 0.8, Vec2::new(200.0, 120.0), true);
        assert!((small.y + 40.0 - (tall.y + 120.0)).abs() < 0.01);
        assert!(tall.y < small.y);
    }

    #[test]
    fn urgent_timers_and_stack_window_populate_critical_alerts() {
        let config = Config::default();
        let mut live = Live::default();
        live.apply(&json!({
            "map": {"clock_time": 114, "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "paused": false},
            "items": {"slot0": {"name": "item_black_king_bar", "cooldown": 20, "max_cooldown": 90}},
            "minimap": {"o1": {"image": "minimap_enemyicon", "unitname": "npc_dota_hero_axe"}}
        }));
        let frame = collect_frame_data(&config, &live, false, true, None);
        assert!(frame.in_match);
        assert!(frame.alerts.iter().any(|e| e.icon_key.as_deref() == Some("timer_stack")));
        assert!(frame.alerts.iter().any(|e| e.icon_key.as_deref() == Some("timer_camp")));
        assert_eq!(frame.items.len(), 1);
        assert_eq!(frame.items[0].short_title, "BKB");
        assert_eq!(frame.visible_enemies, vec!["斧王".to_string()]);
    }
}
