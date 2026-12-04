use eframe::egui;
use std::sync::{Arc, Mutex, mpsc};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleEditHud,
    OpenSettings,
    ToggleVisible,
    Quit,
}

pub struct TrayController {
    _tray: TrayIcon,
    edit_item: MenuItem,
    settings_item: MenuItem,
    visibility_item: MenuItem,
    quit_item: MenuItem,
    rx: mpsc::Receiver<TrayAction>,
    last_tooltip: String,
    last_en: bool,
    last_hud_hidden: bool,
    last_editing: bool,
}

impl TrayController {
    pub fn new(ctx: egui::Context, en: bool) -> Result<Self, String> {
        let menu = Menu::new();
        let edit_item = MenuItem::new(label_edit(en, false), true, None);
        let settings_item = MenuItem::new(label_settings(en), true, None);
        let visibility_item = MenuItem::new(label_visibility(en, false), true, None);
        let quit_item = MenuItem::new(label_quit(en), true, None);

        let edit_id_cb = edit_item.id().clone();
        let settings_id_cb = settings_item.id().clone();
        let visibility_id_cb = visibility_item.id().clone();
        let quit_id_cb = quit_item.id().clone();

        menu.append(&edit_item)
            .map_err(|e| format!("托盘菜单初始化失败：{e}"))?;
        menu.append(&settings_item)
            .map_err(|e| format!("托盘菜单初始化失败：{e}"))?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| format!("托盘菜单初始化失败：{e}"))?;
        menu.append(&visibility_item)
            .map_err(|e| format!("托盘菜单初始化失败：{e}"))?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| format!("托盘菜单初始化失败：{e}"))?;
        menu.append(&quit_item)
            .map_err(|e| format!("托盘菜单初始化失败：{e}"))?;

        let icon = build_procedural_icon()?;
        let tooltip = if en {
            "dota2-tips - Right-click for HUD Edit / Settings"
        } else {
            "dota2-tips - 右键菜单进入 HUD 编辑模式或设置"
        };

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(tooltip)
            .with_icon(icon)
            .build()
            .map_err(|e| format!("创建系统托盘失败：{e}"))?;

        let (tx, rx) = mpsc::channel();

        let menu_tx = Arc::new(Mutex::new(tx.clone()));
        let menu_ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = if event.id == edit_id_cb {
                Some(TrayAction::ToggleEditHud)
            } else if event.id == settings_id_cb {
                Some(TrayAction::OpenSettings)
            } else if event.id == visibility_id_cb {
                Some(TrayAction::ToggleVisible)
            } else if event.id == quit_id_cb {
                Some(TrayAction::Quit)
            } else {
                None
            };
            if let Some(action) = action {
                if let Ok(sender) = menu_tx.lock() {
                    let _ = sender.send(action);
                }
                menu_ctx.request_repaint();
            }
        })));

        let click_tx = tx;
        let click_ctx = ctx;
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = click_tx.send(TrayAction::ToggleEditHud);
                click_ctx.request_repaint();
            }
        }));

        Ok(Self {
            _tray: tray,
            edit_item,
            settings_item,
            visibility_item,
            quit_item,
            rx,
            last_tooltip: tooltip.to_string(),
            last_en: en,
            last_hud_hidden: false,
            last_editing: false,
        })
    }

    pub fn poll(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(action) = self.rx.try_recv() {
            actions.push(action);
        }
        actions
    }

    pub fn sync_state(&mut self, en: bool, editing: bool, hud_hidden: bool, status_text: &str) {
        if en != self.last_en || editing != self.last_editing || hud_hidden != self.last_hud_hidden {
            self.edit_item.set_text(label_edit(en, editing));
            self.settings_item.set_text(label_settings(en));
            self.visibility_item
                .set_text(label_visibility(en, hud_hidden));
            self.quit_item.set_text(label_quit(en));
            self.last_en = en;
            self.last_editing = editing;
            self.last_hud_hidden = hud_hidden;
        }
        let tooltip = format!("dota2-tips | {status_text}");
        if tooltip != self.last_tooltip {
            let _ = self._tray.set_tooltip(Some(&tooltip));
            self.last_tooltip = tooltip;
        }
    }
}

fn label_edit(en: bool, editing: bool) -> &'static str {
    match (en, editing) {
        (false, false) => "HUD 编辑模式",
        (false, true) => "退出 HUD 编辑模式",
        (true, false) => "HUD Edit Mode",
        (true, true) => "Exit HUD Edit Mode",
    }
}

fn label_settings(en: bool) -> &'static str {
    if en { "Settings" } else { "设置" }
}

fn label_visibility(en: bool, hidden: bool) -> &'static str {
    match (en, hidden) {
        (false, false) => "隐藏 HUD 显示",
        (false, true) => "恢复 HUD 显示",
        (true, false) => "Hide HUD Overlay",
        (true, true) => "Show HUD Overlay",
    }
}

fn label_quit(en: bool) -> &'static str {
    if en { "Quit" } else { "退出" }
}

/// 纯内存绘制 32x32 RGBA 魔兽暗金菱形徽章图标（零外部资源依赖）
fn build_procedural_icon() -> Result<Icon, String> {
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = (y * SIZE + x) * 4;
            let dx = (x as f32) - 15.5;
            let dy = (y as f32) - 15.5;
            let manhattan = dx.abs() + dy.abs();
            let edge_box = dx.abs().max(dy.abs());

            let pixel = if (12.2..=14.5).contains(&edge_box) {
                // 暗金外框
                [214, 174, 88, 255]
            } else if edge_box < 12.2 {
                if manhattan <= 8.5 {
                    if (dx + dy).abs() <= 2.3 {
                        // 斜向 Dota 河道亮蓝光带
                        [76, 198, 255, 255]
                    } else if dx < 0.0 && dy < 0.0 {
                        // 左上亮红阵营点
                        [228, 86, 68, 255]
                    } else if dx > 0.0 && dy > 0.0 {
                        // 右下亮绿阵营点
                        [78, 206, 126, 255]
                    } else {
                        [30, 38, 54, 255]
                    }
                } else {
                    // 深蓝底板
                    [18, 22, 32, 255]
                }
            } else {
                [0, 0, 0, 0]
            };

            rgba[idx..idx + 4].copy_from_slice(&pixel);
        }
    }
    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32).map_err(|e| format!("生成托盘图标失败：{e}"))
}
