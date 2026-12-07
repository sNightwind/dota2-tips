use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const DEFAULT_LAYOUT_KEY: &str = "default";
pub const COMPACT_LAYOUT_KEY: &str = "compact";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 缺省按旧文件处理，读到 1 时改成 7.42 的神符时间并写成当前版本。
    #[serde(default = "previous_schema")]
    pub schema: u32,
    pub language: String,
    /// 设置与编辑面板主题：dark 或 light。
    pub theme: String,
    pub hero_name: String,
    /// 计时进度条剩余低于该秒数时变预警色。0 表示关闭。道具冷却保持蓝色。
    pub warn_under_sec: u32,
    /// 对局中计时的详略，以及拉野、神符、道具就绪的短提示音。
    pub attention: Attention,
    /// 手动选定的 Steam AccountID（None 表示自动选择最近登录或唯一账号）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_account_id: Option<u32>,
    pub bars: Bars,
    pub rules: Rules,
    pub hud: HudConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bars {
    pub camp: BarCfg,
    pub bounty: BarCfg,
    pub water: BarCfg,
    pub power: BarCfg,
    pub lotus: BarCfg,
    pub wisdom: BarCfg,
    pub stack: BarCfg,
    pub items: BarCfg,
    pub enemies: EnemyCfg,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarCfg {
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnemyCfg {
    pub visible: bool,
    pub missing: bool,
    pub missing_after_sec: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub camp_first_sec: u32,
    pub camp_interval_sec: u32,
    pub bounty_first_sec: u32,
    pub bounty_interval_sec: u32,
    pub water_first_sec: u32,
    pub water_second_sec: u32,
    pub power_first_sec: u32,
    pub power_interval_sec: u32,
    pub lotus_first_sec: u32,
    pub lotus_interval_sec: u32,
    pub wisdom_first_sec: u32,
    pub wisdom_interval_sec: u32,
    pub stack_left_sec: u32,
    pub stack_right_sec: u32,
}

/// 对局中地图计时占屏幕的方式。编辑模式始终按完整尺寸绘制，方便摆放。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerPresence {
    /// 从刷新到预警都显示完整计时条或方格。
    Always,
    /// 远离刷新时收成细条，进入预警或拉野窗口后恢复完整尺寸。
    #[default]
    Compact,
    /// 平时不画，进入预警或拉野窗口后才出现。
    AlertOnly,
}

/// 对局注意力：计时详略与可选短提示音。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attention {
    pub timer_presence: TimerPresence,
    /// 总开关。关闭时下面三类都不会出声，状态仍会继续记录，避免再次打开时补响一串。
    pub sound_enabled: bool,
    /// 0..=100。
    pub sound_volume: u8,
    pub sound_stack: bool,
    pub sound_power: bool,
    pub sound_items: bool,
}

impl Default for Attention {
    fn default() -> Self {
        Self {
            timer_presence: TimerPresence::Compact,
            sound_enabled: false,
            sound_volume: 70,
            sound_stack: true,
            sound_power: true,
            sound_items: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetId {
    // 7 个独立地图计时
    TimerCamp,
    TimerStack,
    TimerBounty,
    TimerWater,
    TimerPower,
    TimerLotus,
    TimerWisdom,
    // 8 个独立道具冷却槽位
    ItemSlot0,
    ItemSlot1,
    ItemSlot2,
    ItemSlot3,
    ItemSlot4,
    ItemSlot5,
    ItemTeleport,
    ItemNeutral,
    // 预警、敌方小地图与待机角标
    Alerts,
    EnemiesVisible,
    EnemiesMissing,
    IdleBadge,
}

impl WidgetId {
    pub const TIMERS: [WidgetId; 7] = [
        WidgetId::TimerCamp,
        WidgetId::TimerStack,
        WidgetId::TimerBounty,
        WidgetId::TimerWater,
        WidgetId::TimerPower,
        WidgetId::TimerLotus,
        WidgetId::TimerWisdom,
    ];

    pub const ITEMS: [WidgetId; 8] = [
        WidgetId::ItemSlot0,
        WidgetId::ItemSlot1,
        WidgetId::ItemSlot2,
        WidgetId::ItemSlot3,
        WidgetId::ItemSlot4,
        WidgetId::ItemSlot5,
        WidgetId::ItemTeleport,
        WidgetId::ItemNeutral,
    ];

    pub const OTHERS: [WidgetId; 4] = [
        WidgetId::Alerts,
        WidgetId::EnemiesVisible,
        WidgetId::EnemiesMissing,
        WidgetId::IdleBadge,
    ];

    pub const ALL: [WidgetId; 19] = [
        WidgetId::TimerCamp,
        WidgetId::TimerStack,
        WidgetId::TimerBounty,
        WidgetId::TimerWater,
        WidgetId::TimerPower,
        WidgetId::TimerLotus,
        WidgetId::TimerWisdom,
        WidgetId::ItemSlot0,
        WidgetId::ItemSlot1,
        WidgetId::ItemSlot2,
        WidgetId::ItemSlot3,
        WidgetId::ItemSlot4,
        WidgetId::ItemSlot5,
        WidgetId::ItemTeleport,
        WidgetId::ItemNeutral,
        WidgetId::Alerts,
        WidgetId::EnemiesVisible,
        WidgetId::EnemiesMissing,
        WidgetId::IdleBadge,
    ];

    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (Self::TimerCamp, false) => "野怪刷新",
            (Self::TimerCamp, true) => "Neutral Camps",
            (Self::TimerStack, false) => "拉野窗口",
            (Self::TimerStack, true) => "Stack Window",
            (Self::TimerBounty, false) => "野区赏金",
            (Self::TimerBounty, true) => "Jungle Bounty",
            (Self::TimerWater, false) => "中路圣水",
            (Self::TimerWater, true) => "Water Rune",
            (Self::TimerPower, false) => "中路神符",
            (Self::TimerPower, true) => "Power Rune",
            (Self::TimerLotus, false) => "莲花池",
            (Self::TimerLotus, true) => "Lotus Pool",
            (Self::TimerWisdom, false) => "智慧神龛",
            (Self::TimerWisdom, true) => "Wisdom Shrine",
            (Self::ItemSlot0, false) => "物品栏 1",
            (Self::ItemSlot0, true) => "Item Slot 1",
            (Self::ItemSlot1, false) => "物品栏 2",
            (Self::ItemSlot1, true) => "Item Slot 2",
            (Self::ItemSlot2, false) => "物品栏 3",
            (Self::ItemSlot2, true) => "Item Slot 3",
            (Self::ItemSlot3, false) => "物品栏 4",
            (Self::ItemSlot3, true) => "Item Slot 4",
            (Self::ItemSlot4, false) => "物品栏 5",
            (Self::ItemSlot4, true) => "Item Slot 5",
            (Self::ItemSlot5, false) => "物品栏 6",
            (Self::ItemSlot5, true) => "Item Slot 6",
            (Self::ItemTeleport, false) => "回城卷轴",
            (Self::ItemTeleport, true) => "TP Scroll",
            (Self::ItemNeutral, false) => "中立装备",
            (Self::ItemNeutral, true) => "Neutral Item",
            (Self::Alerts, false) => "关键预警强调",
            (Self::Alerts, true) => "Critical Alerts",
            (Self::EnemiesVisible, false) => "敌方已出现",
            (Self::EnemiesVisible, true) => "Visible Enemies",
            (Self::EnemiesMissing, false) => "敌方未出现",
            (Self::EnemiesMissing, true) => "Missing Enemies",
            (Self::IdleBadge, false) => "待机状态角标",
            (Self::IdleBadge, true) => "Idle Status Badge",
        }
    }

    pub fn is_single_entity(self) -> bool {
        matches!(
            self,
            Self::TimerCamp
                | Self::TimerStack
                | Self::TimerBounty
                | Self::TimerWater
                | Self::TimerPower
                | Self::TimerLotus
                | Self::TimerWisdom
                | Self::ItemSlot0
                | Self::ItemSlot1
                | Self::ItemSlot2
                | Self::ItemSlot3
                | Self::ItemSlot4
                | Self::ItemSlot5
                | Self::ItemTeleport
                | Self::ItemNeutral
        )
    }

    pub fn supports_tile_style(self) -> bool {
        self.is_single_entity() || matches!(self, Self::Alerts | Self::EnemiesMissing)
    }

    pub fn supports_row_style(self) -> bool {
        matches!(self, Self::EnemiesVisible)
    }

    pub fn supports_sort(self) -> bool {
        matches!(self, Self::Alerts)
    }

    pub fn supports_grow_up(self) -> bool {
        matches!(self, Self::Alerts | Self::EnemiesMissing)
    }

    pub fn is_feature_enabled(self, bars: &Bars) -> bool {
        match self {
            Self::EnemiesVisible => bars.enemies.visible,
            Self::EnemiesMissing => bars.enemies.missing,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetStyle {
    Bar,
    Tile,
    Row,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetLayout {
    pub enabled: bool,
    /// 屏幕宽度归一化坐标 (0.0..=1.0)
    pub x: f32,
    /// 屏幕高度归一化坐标 (0.0..=1.0)
    pub y: f32,
    pub width: f32,
    pub bar_height: f32,
    pub tile_size: f32,
    pub scale: f32,
    pub opacity: f32,
    pub style: WidgetStyle,
    pub grow_up: bool,
    pub sort_by_remaining: bool,
    pub spacing: f32,
}

impl Default for WidgetLayout {
    fn default() -> Self {
        Self {
            enabled: true,
            x: 0.02,
            y: 0.16,
            width: 224.0,
            bar_height: 22.0,
            tile_size: 54.0,
            scale: 1.0,
            opacity: 0.92,
            style: WidgetStyle::Bar,
            grow_up: false,
            sort_by_remaining: true,
            spacing: 3.0,
        }
    }
}

impl WidgetLayout {
    fn single_timer(x: f32, y: f32, style: WidgetStyle) -> Self {
        Self {
            enabled: true,
            x,
            y,
            width: 224.0,
            bar_height: 22.0,
            tile_size: 56.0,
            scale: 1.0,
            opacity: 0.92,
            style,
            grow_up: false,
            sort_by_remaining: false,
            spacing: 3.0,
        }
    }

    fn single_item(x: f32, y: f32, style: WidgetStyle, tile_size: f32) -> Self {
        Self {
            enabled: true,
            x,
            y,
            width: 190.0,
            bar_height: 22.0,
            tile_size,
            scale: 1.0,
            opacity: 0.92,
            style,
            grow_up: false,
            sort_by_remaining: false,
            spacing: 3.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudLayout {
    pub timer_camp: WidgetLayout,
    pub timer_stack: WidgetLayout,
    pub timer_bounty: WidgetLayout,
    pub timer_water: WidgetLayout,
    pub timer_power: WidgetLayout,
    pub timer_lotus: WidgetLayout,
    pub timer_wisdom: WidgetLayout,
    pub item_slot0: WidgetLayout,
    pub item_slot1: WidgetLayout,
    pub item_slot2: WidgetLayout,
    pub item_slot3: WidgetLayout,
    pub item_slot4: WidgetLayout,
    pub item_slot5: WidgetLayout,
    pub item_teleport: WidgetLayout,
    pub item_neutral: WidgetLayout,
    pub alerts: WidgetLayout,
    pub enemies_visible: WidgetLayout,
    pub enemies_missing: WidgetLayout,
    pub idle_badge: WidgetLayout,
}

impl Default for HudLayout {
    fn default() -> Self {
        Self::standard_preset()
    }
}

impl HudLayout {
    pub fn standard_preset() -> Self {
        Self {
            timer_camp: WidgetLayout::single_timer(0.016, 0.120, WidgetStyle::Bar),
            timer_stack: WidgetLayout::single_timer(0.016, 0.148, WidgetStyle::Bar),
            timer_bounty: WidgetLayout::single_timer(0.016, 0.176, WidgetStyle::Bar),
            timer_water: WidgetLayout::single_timer(0.016, 0.204, WidgetStyle::Bar),
            timer_power: WidgetLayout::single_timer(0.016, 0.232, WidgetStyle::Bar),
            timer_lotus: WidgetLayout::single_timer(0.016, 0.260, WidgetStyle::Bar),
            timer_wisdom: WidgetLayout::single_timer(0.016, 0.288, WidgetStyle::Bar),
            item_slot0: WidgetLayout::single_item(0.368, 0.740, WidgetStyle::Tile, 54.0),
            item_slot1: WidgetLayout::single_item(0.402, 0.740, WidgetStyle::Tile, 54.0),
            item_slot2: WidgetLayout::single_item(0.436, 0.740, WidgetStyle::Tile, 54.0),
            item_slot3: WidgetLayout::single_item(0.470, 0.740, WidgetStyle::Tile, 54.0),
            item_slot4: WidgetLayout::single_item(0.504, 0.740, WidgetStyle::Tile, 54.0),
            item_slot5: WidgetLayout::single_item(0.538, 0.740, WidgetStyle::Tile, 54.0),
            item_teleport: WidgetLayout::single_item(0.578, 0.740, WidgetStyle::Tile, 54.0),
            item_neutral: WidgetLayout::single_item(0.612, 0.740, WidgetStyle::Tile, 54.0),
            alerts: WidgetLayout {
                enabled: true,
                x: 0.370,
                y: 0.180,
                width: 320.0,
                bar_height: 28.0,
                tile_size: 62.0,
                scale: 1.0,
                opacity: 0.95,
                style: WidgetStyle::Bar,
                grow_up: false,
                sort_by_remaining: true,
                spacing: 4.0,
            },
            enemies_visible: WidgetLayout {
                enabled: true,
                x: 0.016,
                y: 0.360,
                width: 236.0,
                bar_height: 22.0,
                tile_size: 52.0,
                scale: 1.0,
                opacity: 0.90,
                style: WidgetStyle::Row,
                grow_up: false,
                sort_by_remaining: false,
                spacing: 4.0,
            },
            enemies_missing: WidgetLayout {
                enabled: true,
                x: 0.016,
                y: 0.460,
                width: 236.0,
                bar_height: 22.0,
                tile_size: 54.0,
                scale: 1.0,
                opacity: 0.92,
                style: WidgetStyle::Bar,
                grow_up: false,
                sort_by_remaining: false,
                spacing: 3.0,
            },
            idle_badge: WidgetLayout {
                enabled: false,
                x: 0.016,
                y: 0.025,
                width: 196.0,
                bar_height: 24.0,
                tile_size: 48.0,
                scale: 1.0,
                opacity: 0.88,
                style: WidgetStyle::Bar,
                grow_up: false,
                sort_by_remaining: false,
                spacing: 2.0,
            },
        }
    }

    pub fn compact_preset() -> Self {
        let mut layout = Self::standard_preset();
        layout.timer_camp = WidgetLayout::single_timer(0.016, 0.120, WidgetStyle::Tile);
        layout.timer_stack = WidgetLayout::single_timer(0.052, 0.120, WidgetStyle::Tile);
        layout.timer_bounty = WidgetLayout::single_timer(0.088, 0.120, WidgetStyle::Tile);
        layout.timer_water = WidgetLayout::single_timer(0.124, 0.120, WidgetStyle::Tile);
        layout.timer_power = WidgetLayout::single_timer(0.016, 0.184, WidgetStyle::Tile);
        layout.timer_lotus = WidgetLayout::single_timer(0.052, 0.184, WidgetStyle::Tile);
        layout.timer_wisdom = WidgetLayout::single_timer(0.088, 0.184, WidgetStyle::Tile);
        layout.item_slot0 = WidgetLayout::single_item(0.382, 0.750, WidgetStyle::Tile, 48.0);
        layout.item_slot1 = WidgetLayout::single_item(0.412, 0.750, WidgetStyle::Tile, 48.0);
        layout.item_slot2 = WidgetLayout::single_item(0.442, 0.750, WidgetStyle::Tile, 48.0);
        layout.item_slot3 = WidgetLayout::single_item(0.472, 0.750, WidgetStyle::Tile, 48.0);
        layout.item_slot4 = WidgetLayout::single_item(0.502, 0.750, WidgetStyle::Tile, 48.0);
        layout.item_slot5 = WidgetLayout::single_item(0.532, 0.750, WidgetStyle::Tile, 48.0);
        layout.item_teleport = WidgetLayout::single_item(0.568, 0.750, WidgetStyle::Tile, 48.0);
        layout.item_neutral = WidgetLayout::single_item(0.598, 0.750, WidgetStyle::Tile, 48.0);
        layout.alerts.width = 280.0;
        layout.alerts.bar_height = 26.0;
        layout.enemies_visible.y = 0.280;
        layout.enemies_missing.y = 0.370;
        layout
    }

    pub fn preset_for_key(key: &str) -> Option<Self> {
        match key {
            DEFAULT_LAYOUT_KEY => Some(Self::standard_preset()),
            COMPACT_LAYOUT_KEY => Some(Self::compact_preset()),
            _ => None,
        }
    }

    pub fn get(&self, id: WidgetId) -> &WidgetLayout {
        match id {
            WidgetId::TimerCamp => &self.timer_camp,
            WidgetId::TimerStack => &self.timer_stack,
            WidgetId::TimerBounty => &self.timer_bounty,
            WidgetId::TimerWater => &self.timer_water,
            WidgetId::TimerPower => &self.timer_power,
            WidgetId::TimerLotus => &self.timer_lotus,
            WidgetId::TimerWisdom => &self.timer_wisdom,
            WidgetId::ItemSlot0 => &self.item_slot0,
            WidgetId::ItemSlot1 => &self.item_slot1,
            WidgetId::ItemSlot2 => &self.item_slot2,
            WidgetId::ItemSlot3 => &self.item_slot3,
            WidgetId::ItemSlot4 => &self.item_slot4,
            WidgetId::ItemSlot5 => &self.item_slot5,
            WidgetId::ItemTeleport => &self.item_teleport,
            WidgetId::ItemNeutral => &self.item_neutral,
            WidgetId::Alerts => &self.alerts,
            WidgetId::EnemiesVisible => &self.enemies_visible,
            WidgetId::EnemiesMissing => &self.enemies_missing,
            WidgetId::IdleBadge => &self.idle_badge,
        }
    }

    pub fn get_mut(&mut self, id: WidgetId) -> &mut WidgetLayout {
        match id {
            WidgetId::TimerCamp => &mut self.timer_camp,
            WidgetId::TimerStack => &mut self.timer_stack,
            WidgetId::TimerBounty => &mut self.timer_bounty,
            WidgetId::TimerWater => &mut self.timer_water,
            WidgetId::TimerPower => &mut self.timer_power,
            WidgetId::TimerLotus => &mut self.timer_lotus,
            WidgetId::TimerWisdom => &mut self.timer_wisdom,
            WidgetId::ItemSlot0 => &mut self.item_slot0,
            WidgetId::ItemSlot1 => &mut self.item_slot1,
            WidgetId::ItemSlot2 => &mut self.item_slot2,
            WidgetId::ItemSlot3 => &mut self.item_slot3,
            WidgetId::ItemSlot4 => &mut self.item_slot4,
            WidgetId::ItemSlot5 => &mut self.item_slot5,
            WidgetId::ItemTeleport => &mut self.item_teleport,
            WidgetId::ItemNeutral => &mut self.item_neutral,
            WidgetId::Alerts => &mut self.alerts,
            WidgetId::EnemiesVisible => &mut self.enemies_visible,
            WidgetId::EnemiesMissing => &mut self.enemies_missing,
            WidgetId::IdleBadge => &mut self.idle_badge,
        }
    }

    fn normalize(&mut self) {
        for id in WidgetId::ALL {
            let widget = self.get_mut(id);
            widget.x = widget.x.clamp(0.0, 0.98);
            let max_y = if id.supports_grow_up() && widget.grow_up {
                1.0
            } else {
                0.98
            };
            widget.y = widget.y.clamp(0.0, max_y);
            if !id.supports_grow_up() {
                widget.grow_up = false;
            }
            widget.width = widget.width.clamp(120.0, 640.0);
            widget.bar_height = widget.bar_height.clamp(16.0, 48.0);
            widget.tile_size = widget.tile_size.clamp(38.0, 96.0);
            widget.scale = widget.scale.clamp(0.6, 2.0);
            widget.opacity = widget.opacity.clamp(0.25, 1.0);
            widget.spacing = widget.spacing.clamp(0.0, 16.0);
            if !id.supports_tile_style() && widget.style == WidgetStyle::Tile {
                widget.style = WidgetStyle::Bar;
            }
            if !id.supports_row_style() && widget.style == WidgetStyle::Row {
                widget.style = WidgetStyle::Bar;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudConfig {
    pub active_layout: String,
    pub show_grid: bool,
    pub grid_size: f32,
    pub snap_to_grid: bool,
    pub snap_to_elements: bool,
    pub show_tenths: bool,
    pub layouts: BTreeMap<String, HudLayout>,
}

impl Default for HudConfig {
    fn default() -> Self {
        let mut layouts = BTreeMap::new();
        layouts.insert(DEFAULT_LAYOUT_KEY.to_string(), HudLayout::standard_preset());
        layouts.insert(COMPACT_LAYOUT_KEY.to_string(), HudLayout::compact_preset());
        Self {
            active_layout: DEFAULT_LAYOUT_KEY.to_string(),
            show_grid: true,
            grid_size: 32.0,
            snap_to_grid: true,
            snap_to_elements: true,
            show_tenths: true,
            layouts,
        }
    }
}

impl HudConfig {
    pub fn current_layout(&self) -> &HudLayout {
        self.layouts
            .get(&self.active_layout)
            .or_else(|| self.layouts.get(DEFAULT_LAYOUT_KEY))
            .or_else(|| self.layouts.values().next())
            .expect("hud layouts must not be empty")
    }

    pub fn current_layout_mut(&mut self) -> &mut HudLayout {
        if !self.layouts.contains_key(&self.active_layout) {
            self.layouts
                .entry(DEFAULT_LAYOUT_KEY.to_string())
                .or_insert_with(HudLayout::standard_preset);
            self.active_layout = DEFAULT_LAYOUT_KEY.to_string();
        }
        self.layouts
            .get_mut(&self.active_layout)
            .expect("active layout exists")
    }

    pub fn layout_display_name(key: &str, en: bool) -> &str {
        match (key, en) {
            (DEFAULT_LAYOUT_KEY, false) => "标准魔兽布局",
            (DEFAULT_LAYOUT_KEY, true) => "Standard WoW",
            (COMPACT_LAYOUT_KEY, false) => "紧凑方格布局",
            (COMPACT_LAYOUT_KEY, true) => "Compact Tiles",
            _ => key,
        }
    }

    pub fn is_builtin_layout(key: &str) -> bool {
        key == DEFAULT_LAYOUT_KEY || key == COMPACT_LAYOUT_KEY
    }

    /// 内置方案在前，自定义方案按名称排序。托盘和编辑面板共用这个顺序。
    pub fn ordered_layout_keys(&self) -> Vec<String> {
        let mut builtins = Vec::new();
        let mut custom = Vec::new();
        for key in self.layouts.keys() {
            if Self::is_builtin_layout(key) {
                builtins.push(key.clone());
            } else {
                custom.push(key.clone());
            }
        }
        builtins.sort_by_key(|key| match key.as_str() {
            DEFAULT_LAYOUT_KEY => 0,
            COMPACT_LAYOUT_KEY => 1,
            _ => 2,
        });
        builtins.extend(custom);
        builtins
    }

    pub fn normalize(&mut self) {
        self.grid_size = self.grid_size.clamp(12.0, 96.0);
        if self.layouts.is_empty() {
            self.layouts
                .insert(DEFAULT_LAYOUT_KEY.to_string(), HudLayout::standard_preset());
            self.layouts
                .insert(COMPACT_LAYOUT_KEY.to_string(), HudLayout::compact_preset());
        }
        if !self.layouts.contains_key(&self.active_layout) {
            self.active_layout = self
                .layouts
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| DEFAULT_LAYOUT_KEY.to_string());
        }
        for layout in self.layouts.values_mut() {
            layout.normalize();
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema: CURRENT_SCHEMA,
            language: "zh".to_string(),
            theme: "dark".to_string(),
            hero_name: "full".to_string(),
            warn_under_sec: 10,
            attention: Attention::default(),
            setup_account_id: None,
            bars: Bars::default(),
            rules: Rules::default(),
            hud: HudConfig::default(),
        }
    }
}

impl Default for Bars {
    fn default() -> Self {
        Self {
            camp: BarCfg::on(),
            bounty: BarCfg::on(),
            water: BarCfg::on(),
            power: BarCfg::on(),
            lotus: BarCfg::on(),
            wisdom: BarCfg::on(),
            stack: BarCfg::on(),
            items: BarCfg::on(),
            enemies: EnemyCfg {
                visible: true,
                missing: true,
                missing_after_sec: 5,
            },
        }
    }
}

impl Default for BarCfg {
    fn default() -> Self {
        Self::on()
    }
}

impl BarCfg {
    fn on() -> Self {
        Self { enabled: true }
    }
}

impl Default for EnemyCfg {
    fn default() -> Self {
        Self {
            visible: true,
            missing: true,
            missing_after_sec: 5,
        }
    }
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            camp_first_sec: 60,
            camp_interval_sec: 60,
            bounty_first_sec: 0,
            bounty_interval_sec: 240,
            water_first_sec: 120,
            water_second_sec: 240,
            power_first_sec: 360,
            power_interval_sec: 120,
            lotus_first_sec: 180,
            lotus_interval_sec: 180,
            wisdom_first_sec: 420,
            wisdom_interval_sec: 420,
            stack_left_sec: 53,
            stack_right_sec: 55,
        }
    }
}

impl Config {
    pub fn language_is_en(&self) -> bool {
        self.language == "en"
    }

    pub fn theme_is_light(&self) -> bool {
        self.theme == "light"
    }

    pub fn hero_name_is_short(&self) -> bool {
        self.hero_name == "short"
    }

    pub fn hero_name_is_both(&self) -> bool {
        self.hero_name == "both"
    }
}

const CURRENT_SCHEMA: u32 = 7;

pub fn beside_exe() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|dir| dir.join("config.toml")))
        .unwrap_or_else(|| PathBuf::from("config.toml"))
}

fn previous_schema() -> u32 {
    1
}

/// 生成缺失的配置，或按当前版本补上新字段并去掉失效字段。
/// 返回值第二个布尔表示文件是否被改写。
pub fn repair(path: &Path) -> Result<(Config, bool), String> {
    if !path.exists() {
        let config = Config::default();
        save(path, &config)?;
        return Ok((config, true));
    }
    let text = fs::read_to_string(path).map_err(|error| format!("无法读取配置：{error}"))?;
    let mut config: Config =
        toml::from_str(&text).map_err(|error| format!("配置无法解析：{error}"))?;
    normalize(&mut config);
    let changed = stored_value(&text)? != stored_value(&render(&config)?)?;
    if changed {
        save(path, &config)?;
    }
    Ok((config, changed))
}

pub fn normalize(config: &mut Config) {
    if config.language != "en" {
        config.language = "zh".to_string();
    }
    if config.theme != "light" {
        config.theme = "dark".to_string();
    }
    if !matches!(config.hero_name.as_str(), "full" | "short" | "both") {
        config.hero_name = "full".to_string();
    }
    config.warn_under_sec = config.warn_under_sec.min(600);
    config.attention.sound_volume = config.attention.sound_volume.min(100);
    if config.rules.stack_left_sec > config.rules.stack_right_sec {
        std::mem::swap(
            &mut config.rules.stack_left_sec,
            &mut config.rules.stack_right_sec,
        );
    }
    if config.rules.water_first_sec > config.rules.water_second_sec {
        std::mem::swap(
            &mut config.rules.water_first_sec,
            &mut config.rules.water_second_sec,
        );
    }
    config.rules.camp_interval_sec = config.rules.camp_interval_sec.max(1);
    config.rules.bounty_interval_sec = config.rules.bounty_interval_sec.max(1);
    config.rules.power_interval_sec = config.rules.power_interval_sec.max(1);
    config.rules.lotus_interval_sec = config.rules.lotus_interval_sec.max(1);
    config.rules.wisdom_interval_sec = config.rules.wisdom_interval_sec.max(1);
    // 计时与道具冷却的显隐统一由 HUD 编辑模式的各独立框体控制，此处确保数据源全部开启
    config.bars.camp.enabled = true;
    config.bars.stack.enabled = true;
    config.bars.bounty.enabled = true;
    config.bars.water.enabled = true;
    config.bars.power.enabled = true;
    config.bars.lotus.enabled = true;
    config.bars.wisdom.enabled = true;
    config.bars.items.enabled = true;
    if config.schema < 2 {
        config.rules.bounty_first_sec = 0;
        config.rules.bounty_interval_sec = 240;
        config.rules.water_first_sec = 120;
        config.rules.water_second_sec = 240;
        config.rules.power_first_sec = 360;
        config.rules.power_interval_sec = 120;
    }
    if config.schema < 4 {
        config.rules.lotus_first_sec = 180;
        config.rules.lotus_interval_sec = 180;
        config.rules.wisdom_first_sec = 420;
        config.rules.wisdom_interval_sec = 420;
    }
    if config.schema < 6 {
        config.hud = HudConfig::default();
    }
    config.hud.normalize();
    config.schema = CURRENT_SCHEMA;
}

fn stored_value(text: &str) -> Result<toml::Value, String> {
    toml::from_str(text).map_err(|error| format!("配置无法解析：{error}"))
}

fn render(config: &Config) -> Result<String, String> {
    toml::to_string_pretty(config).map_err(|error| format!("配置无法序列化：{error}"))
}

pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    let body = render(config)?;
    let text = format!(
        "# dota2-tips 玩家配置。HUD 编辑模式与设置界面会写回这个文件。\n# language: zh 或 en。theme: dark 或 light。hero_name: full、short 或 both。\n# warn_under_sec: 计时条剩余低于该秒数时进入预警态。0 表示关闭。道具冷却保持蓝色。\n# attention.timer_presence: always、compact 或 alert_only。默认 compact，远离刷新时收成细条。\n# attention.sound_enabled: 短提示音总开关，默认关闭。sound_volume: 0 到 100。\n# sound_stack、sound_power、sound_items: 拉野窗口、中路神符、道具就绪。\n# 7.42：野区赏金 0:00 起每 240 秒；中路圣水 120 与 240 秒；中路神符 360 秒起每 120 秒。\n# 莲花池 180 秒起每 180 秒一朵；智慧神龛 420 秒起每 420 秒激活一次。\n\n{body}"
    );
    write_atomic(path, text.as_bytes()).map_err(|error| format!("无法写入配置：{error}"))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, bytes)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip_and_missing_fields_stay_enabled() {
        let text = toml::to_string_pretty(&Config::default()).unwrap();
        let loaded: Config = toml::from_str(&text).unwrap();
        assert_eq!(loaded, Config::default());

        let partial: Config = toml::from_str("language = \"en\"\n").unwrap();
        assert_eq!(partial.language, "en");
        assert!(partial.bars.camp.enabled);
        assert_eq!(partial.warn_under_sec, 10);
        assert_eq!(partial.attention.timer_presence, TimerPresence::Compact);
        assert!(!partial.attention.sound_enabled);
        assert_eq!(partial.attention.sound_volume, 70);
        assert!(partial.attention.sound_stack);
        assert!(partial.attention.sound_power);
        assert!(partial.attention.sound_items);
        assert_eq!(partial.rules.power_first_sec, 360);
        assert_eq!(partial.rules.lotus_first_sec, 180);
        assert_eq!(partial.rules.wisdom_interval_sec, 420);
        assert!(partial.bars.lotus.enabled);
        assert!(partial.bars.wisdom.enabled);
        assert_eq!(partial.hud.active_layout, DEFAULT_LAYOUT_KEY);
        assert!(partial.hud.layouts.contains_key(DEFAULT_LAYOUT_KEY));
        assert!(partial.hud.layouts.contains_key(COMPACT_LAYOUT_KEY));
    }

    #[test]
    fn repair_removes_obsolete_fields_and_is_stable() {
        let dir = std::env::temp_dir().join("dota2-tips-config-repair");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        fs::write(
            &path,
            "schema = 2\nhero_name = \"short\"\n[bars.camp]\nenabled = true\nstyle = \"ring\"\n",
        )
        .unwrap();
        let (config, changed) = repair(&path).unwrap();
        assert!(changed);
        assert_eq!(config.schema, CURRENT_SCHEMA);
        assert_eq!(config.hero_name, "short");
        assert!(config.bars.water.enabled);
        assert_eq!(config.rules.lotus_first_sec, 180);
        assert_eq!(config.rules.wisdom_first_sec, 420);
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("ring"));
        let (_, again) = repair(&path).unwrap();
        assert!(!again);
    }

    #[test]
    fn schema_4_migrates_to_5_with_default_hud_and_preserves_rules() {
        let mut config: Config = toml::from_str(
            "schema = 4\nlanguage = \"en\"\nwarn_under_sec = 15\n[rules]\ncamp_first_sec = 55\nlotus_first_sec = 180\n",
        )
        .unwrap();
        normalize(&mut config);
        assert_eq!(config.schema, CURRENT_SCHEMA);
        assert_eq!(config.language, "en");
        assert_eq!(config.warn_under_sec, 15);
        assert_eq!(config.rules.camp_first_sec, 55);
        assert_eq!(config.hud.active_layout, DEFAULT_LAYOUT_KEY);
        assert!(config.hud.layouts.contains_key(DEFAULT_LAYOUT_KEY));
        assert!(config.hud.layouts.contains_key(COMPACT_LAYOUT_KEY));
    }

    #[test]
    fn older_rules_gain_lotus_and_wisdom_times() {
        let mut config: Config = toml::from_str(
            "schema = 3\n[rules]\ncamp_first_sec = 60\ncamp_interval_sec = 60\nbounty_first_sec = 0\nbounty_interval_sec = 240\nwater_first_sec = 120\nwater_second_sec = 240\npower_first_sec = 360\npower_interval_sec = 120\nstack_left_sec = 53\nstack_right_sec = 55\n",
        )
        .unwrap();
        assert_eq!(config.rules.lotus_first_sec, 180);
        assert_eq!(config.rules.camp_first_sec, 60);
        normalize(&mut config);
        assert_eq!(config.schema, CURRENT_SCHEMA);
        assert_eq!(config.rules.camp_first_sec, 60);
        assert_eq!(config.rules.lotus_first_sec, 180);
        assert_eq!(config.rules.lotus_interval_sec, 180);
        assert_eq!(config.rules.wisdom_first_sec, 420);
        assert_eq!(config.rules.wisdom_interval_sec, 420);
        assert!(config.bars.lotus.enabled);
    }

    #[test]
    fn hud_layout_clamps_invalid_values() {
        let mut config = Config {
            theme: "unknown".to_string(),
            ..Default::default()
        };
        config.hud.grid_size = 2.0;
        let camp = config.hud.current_layout_mut().get_mut(WidgetId::TimerCamp);
        camp.x = -0.5;
        camp.y = 2.0;
        camp.scale = 9.0;
        camp.opacity = 0.01;
        camp.style = WidgetStyle::Row;
        let slot0 = config.hud.current_layout_mut().get_mut(WidgetId::ItemSlot0);
        slot0.style = WidgetStyle::Bar;
        normalize(&mut config);
        assert_eq!(config.theme, "dark");
        assert!((config.hud.grid_size - 12.0).abs() < 0.001);
        let camp = config.hud.current_layout().get(WidgetId::TimerCamp);
        assert!((camp.x - 0.0).abs() < 0.001);
        assert!((camp.y - 0.98).abs() < 0.001);
        assert!((camp.scale - 2.0).abs() < 0.001);
        assert!((camp.opacity - 0.25).abs() < 0.001);
        assert_eq!(camp.style, WidgetStyle::Bar);
        assert_eq!(
            config.hud.current_layout().get(WidgetId::ItemSlot0).style,
            WidgetStyle::Bar
        );
    }

    #[test]
    fn theme_and_individual_timer_styles_persist() {
        let mut config = Config {
            theme: "light".to_string(),
            ..Default::default()
        };
        config
            .hud
            .current_layout_mut()
            .get_mut(WidgetId::TimerPower)
            .style = WidgetStyle::Tile;
        config
            .hud
            .current_layout_mut()
            .get_mut(WidgetId::ItemTeleport)
            .style = WidgetStyle::Bar;
        let text = toml::to_string_pretty(&config).unwrap();
        let mut loaded: Config = toml::from_str(&text).unwrap();
        normalize(&mut loaded);
        assert!(loaded.theme_is_light());
        assert_eq!(
            loaded.hud.current_layout().get(WidgetId::TimerPower).style,
            WidgetStyle::Tile
        );
        assert_eq!(
            loaded
                .hud
                .current_layout()
                .get(WidgetId::ItemTeleport)
                .style,
            WidgetStyle::Bar
        );
    }

    #[test]
    fn setup_account_id_persists_and_stays_optional() {
        let mut config = Config::default();
        assert_eq!(config.setup_account_id, None);
        config.setup_account_id = Some(12345678);
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("setup_account_id = 12345678"));
        let loaded: Config = toml::from_str(&text).unwrap();
        assert_eq!(loaded.setup_account_id, Some(12345678));

        let without: Config = toml::from_str("schema = 6\n").unwrap();
        assert_eq!(without.setup_account_id, None);
    }

    #[test]
    fn attention_defaults_to_compact_and_clamps_volume() {
        let mut config = Config::default();
        assert_eq!(config.attention.timer_presence, TimerPresence::Compact);
        assert!(!config.attention.sound_enabled);
        config.attention.timer_presence = TimerPresence::Always;
        config.attention.sound_enabled = true;
        config.attention.sound_volume = 250;
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("timer_presence = \"always\""));
        let mut loaded: Config = toml::from_str(&text).unwrap();
        normalize(&mut loaded);
        assert_eq!(loaded.attention.timer_presence, TimerPresence::Always);
        assert!(loaded.attention.sound_enabled);
        assert_eq!(loaded.attention.sound_volume, 100);
        assert_eq!(loaded.schema, CURRENT_SCHEMA);
    }

    #[test]
    fn layout_keys_list_builtins_before_saved_custom_names() {
        let mut hud = HudConfig::default();
        hud.layouts
            .insert("边路".to_string(), HudLayout::standard_preset());
        hud.layouts
            .insert("alpha".to_string(), HudLayout::standard_preset());
        assert_eq!(
            hud.ordered_layout_keys(),
            vec![
                DEFAULT_LAYOUT_KEY.to_string(),
                COMPACT_LAYOUT_KEY.to_string(),
                "alpha".to_string(),
                "边路".to_string()
            ]
        );
        assert!(HudConfig::is_builtin_layout(DEFAULT_LAYOUT_KEY));
        assert!(!HudConfig::is_builtin_layout("alpha"));
        assert!(HudLayout::preset_for_key(COMPACT_LAYOUT_KEY).is_some());
        assert!(HudLayout::preset_for_key("alpha").is_none());
    }
}
