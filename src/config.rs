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
    pub hero_name: String,
    /// 计时进度条剩余低于该秒数时变预警色。0 表示关闭。道具冷却保持蓝色。
    pub warn_under_sec: u32,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetId {
    Timers,
    Alerts,
    Items,
    EnemiesVisible,
    EnemiesMissing,
    IdleBadge,
}

impl WidgetId {
    pub const ALL: [WidgetId; 6] = [
        WidgetId::Timers,
        WidgetId::Alerts,
        WidgetId::Items,
        WidgetId::EnemiesVisible,
        WidgetId::EnemiesMissing,
        WidgetId::IdleBadge,
    ];

    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (Self::Timers, false) => "地图计时",
            (Self::Timers, true) => "Map Timers",
            (Self::Alerts, false) => "关键预警强调",
            (Self::Alerts, true) => "Critical Alerts",
            (Self::Items, false) => "道具冷却",
            (Self::Items, true) => "Item Cooldowns",
            (Self::EnemiesVisible, false) => "敌方已出现",
            (Self::EnemiesVisible, true) => "Visible Enemies",
            (Self::EnemiesMissing, false) => "敌方未出现",
            (Self::EnemiesMissing, true) => "Missing Enemies",
            (Self::IdleBadge, false) => "待机状态角标",
            (Self::IdleBadge, true) => "Idle Status Badge",
        }
    }

    pub fn supports_tile_style(self) -> bool {
        matches!(self, Self::Timers | Self::Items)
    }

    pub fn supports_row_style(self) -> bool {
        matches!(self, Self::EnemiesVisible)
    }

    pub fn supports_sort(self) -> bool {
        matches!(self, Self::Timers | Self::Alerts | Self::Items)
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
            width: 248.0,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudLayout {
    pub timers: WidgetLayout,
    pub alerts: WidgetLayout,
    pub items: WidgetLayout,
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
            timers: WidgetLayout {
                enabled: true,
                x: 0.016,
                y: 0.15,
                width: 252.0,
                bar_height: 22.0,
                tile_size: 56.0,
                scale: 1.0,
                opacity: 0.92,
                style: WidgetStyle::Bar,
                grow_up: false,
                sort_by_remaining: true,
                spacing: 3.0,
            },
            alerts: WidgetLayout {
                enabled: true,
                x: 0.37,
                y: 0.22,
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
            items: WidgetLayout {
                enabled: true,
                x: 0.36,
                y: 0.72,
                width: 240.0,
                bar_height: 22.0,
                tile_size: 54.0,
                scale: 1.0,
                opacity: 0.92,
                style: WidgetStyle::Tile,
                grow_up: false,
                sort_by_remaining: true,
                spacing: 5.0,
            },
            enemies_visible: WidgetLayout {
                enabled: true,
                x: 0.016,
                y: 0.44,
                width: 252.0,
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
                y: 0.54,
                width: 252.0,
                bar_height: 22.0,
                tile_size: 52.0,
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
        layout.timers.style = WidgetStyle::Tile;
        layout.timers.tile_size = 56.0;
        layout.timers.width = 250.0;
        layout.timers.spacing = 5.0;
        layout.alerts.width = 280.0;
        layout.alerts.bar_height = 26.0;
        layout.items.tile_size = 48.0;
        layout.enemies_visible.y = 0.36;
        layout.enemies_missing.y = 0.45;
        layout
    }

    pub fn get(&self, id: WidgetId) -> &WidgetLayout {
        match id {
            WidgetId::Timers => &self.timers,
            WidgetId::Alerts => &self.alerts,
            WidgetId::Items => &self.items,
            WidgetId::EnemiesVisible => &self.enemies_visible,
            WidgetId::EnemiesMissing => &self.enemies_missing,
            WidgetId::IdleBadge => &self.idle_badge,
        }
    }

    pub fn get_mut(&mut self, id: WidgetId) -> &mut WidgetLayout {
        match id {
            WidgetId::Timers => &mut self.timers,
            WidgetId::Alerts => &mut self.alerts,
            WidgetId::Items => &mut self.items,
            WidgetId::EnemiesVisible => &mut self.enemies_visible,
            WidgetId::EnemiesMissing => &mut self.enemies_missing,
            WidgetId::IdleBadge => &mut self.idle_badge,
        }
    }

    fn normalize(&mut self) {
        for id in WidgetId::ALL {
            let widget = self.get_mut(id);
            widget.x = widget.x.clamp(0.0, 0.98);
            let max_y = if widget.grow_up { 1.0 } else { 0.98 };
            widget.y = widget.y.clamp(0.0, max_y);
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
        layouts.insert(
            DEFAULT_LAYOUT_KEY.to_string(),
            HudLayout::standard_preset(),
        );
        layouts.insert(
            COMPACT_LAYOUT_KEY.to_string(),
            HudLayout::compact_preset(),
        );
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

    pub fn normalize(&mut self) {
        self.grid_size = self.grid_size.clamp(12.0, 96.0);
        if self.layouts.is_empty() {
            self.layouts.insert(
                DEFAULT_LAYOUT_KEY.to_string(),
                HudLayout::standard_preset(),
            );
            self.layouts.insert(
                COMPACT_LAYOUT_KEY.to_string(),
                HudLayout::compact_preset(),
            );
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
            hero_name: "full".to_string(),
            warn_under_sec: 10,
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

    pub fn hero_name_is_short(&self) -> bool {
        self.hero_name == "short"
    }

    pub fn hero_name_is_both(&self) -> bool {
        self.hero_name == "both"
    }
}

const CURRENT_SCHEMA: u32 = 5;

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
    if !matches!(config.hero_name.as_str(), "full" | "short" | "both") {
        config.hero_name = "full".to_string();
    }
    config.warn_under_sec = config.warn_under_sec.min(600);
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
    if config.schema < 5 {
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
        "# dota2-tips 玩家配置。HUD 编辑模式与设置界面会写回这个文件。\n# language: zh 或 en。hero_name: full、short 或 both。\n# warn_under_sec: 计时条剩余低于该秒数时进入预警态。0 表示关闭。道具冷却保持蓝色。\n# 7.42：野区赏金 0:00 起每 240 秒；中路圣水 120 与 240 秒；中路神符 360 秒起每 120 秒。\n# 莲花池 180 秒起每 180 秒一朵；智慧神龛 420 秒起每 420 秒激活一次。\n\n{body}"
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
        let mut config = Config::default();
        config.hud.grid_size = 2.0;
        let timers = config.hud.current_layout_mut().get_mut(WidgetId::Timers);
        timers.x = -0.5;
        timers.y = 2.0;
        timers.scale = 9.0;
        timers.opacity = 0.01;
        timers.style = WidgetStyle::Row;
        normalize(&mut config);
        assert!((config.hud.grid_size - 12.0).abs() < 0.001);
        let timers = config.hud.current_layout().get(WidgetId::Timers);
        assert!((timers.x - 0.0).abs() < 0.001);
        assert!((timers.y - 0.98).abs() < 0.001);
        assert!((timers.scale - 2.0).abs() < 0.001);
        assert!((timers.opacity - 0.25).abs() < 0.001);
        assert_eq!(timers.style, WidgetStyle::Bar);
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

        let without: Config = toml::from_str("schema = 5\n").unwrap();
        assert_eq!(without.setup_account_id, None);
    }
}
