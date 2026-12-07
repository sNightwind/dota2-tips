use crate::config::{Config, TimerPresence};
use crate::dota_setup::{
    self, AccountTarget, ActionReport, CfgOutcome, CfgPresence, LaunchOutcome, Note, SetupStatus,
    SteamAccount,
};
use crate::ui::theme::{self, PanelPalette, UiTheme};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};
use std::sync::mpsc;

enum SetupJob {
    Probe,
    Install(Option<AccountTarget>),
    Uninstall(Option<AccountTarget>),
}

enum SetupMsg {
    Probe(SetupStatus),
    Action(ActionReport),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Install,
    Timing,
    Cooldown,
    Minimap,
}

impl SettingsTab {
    fn salt(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Timing => "timing",
            Self::Cooldown => "cooldown",
            Self::Minimap => "minimap",
        }
    }
}

pub enum SettingsAction {
    None,
    Close,
    OpenEditHud,
    ConfigChanged,
    PreviewChime,
}

pub struct SettingsPanel {
    tab: SettingsTab,
    setup_status: Option<SetupStatus>,
    setup_notice: Option<ActionReport>,
    selected_target: Option<AccountTarget>,
    setup_busy: bool,
    setup_latched: bool,
    setup_rx: Option<mpsc::Receiver<SetupMsg>>,
    preview_chime: bool,
}

impl SettingsPanel {
    pub fn new() -> Self {
        Self {
            tab: SettingsTab::Install,
            setup_status: None,
            setup_notice: None,
            selected_target: None,
            setup_busy: false,
            setup_latched: false,
            setup_rx: None,
            preview_chime: false,
        }
    }

    pub fn on_open(&mut self, ctx: &egui::Context) {
        if !self.setup_latched {
            self.setup_latched = true;
            if !self.setup_busy {
                self.setup_notice = None;
                self.start_setup(ctx.clone(), SetupJob::Probe);
            }
        }
    }

    pub fn on_close(&mut self) {
        self.setup_latched = false;
    }

    pub fn poll_setup(&mut self, saved_account_id: Option<u32>) {
        let Some(rx) = &self.setup_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(msg) => {
                self.setup_rx = None;
                self.setup_busy = false;
                match msg {
                    SetupMsg::Probe(status) => {
                        self.reconcile_target(&status, saved_account_id);
                        self.setup_status = Some(status);
                    }
                    SetupMsg::Action(report) => {
                        self.reconcile_target(&report.status, saved_account_id);
                        self.setup_status = Some(report.status.clone());
                        self.setup_notice = Some(report);
                    }
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.setup_rx = None;
                self.setup_busy = false;
            }
        }
    }

    fn reconcile_target(&mut self, status: &SetupStatus, saved_account_id: Option<u32>) {
        match self.selected_target {
            Some(AccountTarget::All) if status.accounts.len() > 1 => {}
            Some(AccountTarget::Single(id)) if status.account_by_id(id).is_some() => {}
            _ => {
                self.selected_target = status
                    .pick_default_account_id(saved_account_id)
                    .map(AccountTarget::Single);
            }
        }
    }

    fn start_setup(&mut self, ctx: egui::Context, job: SetupJob) {
        if self.setup_busy {
            return;
        }
        self.setup_busy = true;
        let (tx, rx) = mpsc::channel();
        self.setup_rx = Some(rx);
        std::thread::spawn(move || {
            let msg = match job {
                SetupJob::Probe => SetupMsg::Probe(dota_setup::probe()),
                SetupJob::Install(target) => SetupMsg::Action(dota_setup::install(target)),
                SetupJob::Uninstall(target) => SetupMsg::Action(dota_setup::uninstall(target)),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        screen: Rect,
        config: &mut Config,
        gsi_seen: bool,
        listen_error: Option<&str>,
        save_error: Option<&str>,
    ) -> SettingsAction {
        let en = config.language_is_en();
        let palette = theme::palette(UiTheme::from_config(&config.theme));
        let mut action = SettingsAction::None;
        let default_pos = Pos2::new(
            (screen.center().x - 225.0).max(20.0),
            (screen.center().y - 255.0).max(40.0),
        );

        egui::Window::new(
            RichText::new(tr(en, "dota2-tips 设置", "dota2-tips Settings"))
                .color(palette.title_text)
                .strong(),
        )
        .id(egui::Id::new("wow-settings-window"))
        .default_pos(default_pos)
        .default_width(460.0)
        .resizable(false)
        .collapsible(false)
        .frame(theme::panel_window_frame(palette))
        .show(ctx, |ui| {
            ui.set_min_width(436.0);
            self.tab_bar(ui, palette, en);
            ui.add_space(6.0);

            let max_h = (screen.height() * 0.65).clamp(260.0, 560.0);
            let tab = self.tab;
            let mut changed = false;
            egui::ScrollArea::vertical()
                .id_salt(("settings-body", tab.salt()))
                .auto_shrink([false, true])
                .max_height(max_h)
                .show(ui, |ui| match tab {
                    SettingsTab::Install => {
                        changed |= self.install_page(ui, config, palette, gsi_seen, listen_error)
                    }
                    SettingsTab::Timing => changed |= self.timing_page(ui, config, palette),
                    SettingsTab::Cooldown => changed |= self.cooldown_page(ui, config, palette),
                    SettingsTab::Minimap => changed |= self.minimap_page(ui, config, palette),
                });

            if changed {
                action = SettingsAction::ConfigChanged;
            }

            if let Some(error) = save_error {
                ui.add_space(6.0);
                ui.label(RichText::new(error).color(palette.status_error));
            }

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                if ui
                    .button(tr(en, "打开 HUD 编辑模式", "Open HUD Edit Mode"))
                    .clicked()
                {
                    action = SettingsAction::OpenEditHud;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr(en, "关闭 (Esc)", "Close (Esc)")).clicked() {
                        action = SettingsAction::Close;
                    }
                });
            });
        });

        if self.preview_chime {
            self.preview_chime = false;
            return SettingsAction::PreviewChime;
        }
        action
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui, palette: &PanelPalette, en: bool) {
        let tabs = [
            (SettingsTab::Install, tr(en, "安装", "Install")),
            (SettingsTab::Timing, tr(en, "计时", "Timers")),
            (SettingsTab::Cooldown, tr(en, "冷却", "Cooldown")),
            (SettingsTab::Minimap, tr(en, "小地图", "Minimap")),
        ];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let gap = ui.spacing().item_spacing.x;
            let width = ((ui.available_width() - gap * (tabs.len() - 1) as f32 - 2.0)
                / tabs.len() as f32)
                .max(64.0);
            for (tab, label) in tabs {
                let selected = self.tab == tab;
                let (bg, border, fg) = if selected {
                    (
                        palette.selected_bg,
                        palette.selected_border,
                        palette.selected_text,
                    )
                } else {
                    (
                        palette.widget_bg,
                        palette.widget_border,
                        palette.text_primary,
                    )
                };
                let text = if selected {
                    RichText::new(label).color(fg).strong()
                } else {
                    RichText::new(label).color(fg)
                };
                let btn = egui::Button::new(text)
                    .fill(bg)
                    .stroke(Stroke::new(1.0, border))
                    .min_size(egui::vec2(width, 28.0));
                if ui.add(btn).clicked() {
                    self.tab = tab;
                }
            }
        });
    }

    fn install_page(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut Config,
        palette: &PanelPalette,
        gsi_seen: bool,
        listen_error: Option<&str>,
    ) -> bool {
        let mut changed = false;
        let en = config.language_is_en();
        changed |= self.dota_setup_section(ui, config, palette, gsi_seen, listen_error, en);

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        ui.label(
            RichText::new(tr(en, "界面外观", "Appearance"))
                .color(palette.section_text)
                .strong(),
        );
        ui.add_space(2.0);

        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(en, "主题颜色", "Theme")).color(palette.text_muted));
            if ui
                .selectable_label(!config.theme_is_light(), tr(en, "深色 (Dark)", "Dark"))
                .clicked()
            {
                config.theme = "dark".to_string();
                changed = true;
            }
            if ui
                .selectable_label(config.theme_is_light(), tr(en, "浅色 (Light)", "Light"))
                .clicked()
            {
                config.theme = "light".to_string();
                changed = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(en, "界面语言", "Language")).color(palette.text_muted));
            if ui
                .selectable_label(config.language == "zh", "中文")
                .clicked()
            {
                config.language = "zh".to_string();
                changed = true;
            }
            if ui
                .selectable_label(config.language == "en", "English")
                .clicked()
            {
                config.language = "en".to_string();
                changed = true;
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(
                en,
                "提示：请将 Dota 2 视频设置设为「无边框窗口」，以获得流畅的透明 HUD 覆盖体验。",
                "Tip: Set Dota 2 display mode to Borderless Window for smooth transparent HUD overlay.",
            ))
            .color(palette.text_muted)
            .size(12.0),
        );
        changed
    }

    fn dota_setup_section(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut Config,
        palette: &PanelPalette,
        gsi_seen: bool,
        listen_error: Option<&str>,
        en: bool,
    ) -> bool {
        let mut config_changed = false;
        ui.label(
            RichText::new(tr(en, "Dota 接入", "Dota setup"))
                .color(palette.section_text)
                .strong(),
        );

        if let Some(err) = listen_error {
            ui.label(
                RichText::new(format!(
                    "{}{err}",
                    tr(
                        en,
                        "本地监听失败（可能已运行另一个实例或端口被占用）：",
                        "Local GSI listener failed (another instance or port conflict): "
                    )
                ))
                .color(palette.status_error)
                .size(12.0),
            );
        } else if gsi_seen {
            ui.label(
                RichText::new(tr(
                    en,
                    "实时连接：已收到 Dota 2 GSI 数据（接入已生效）",
                    "Live GSI: receiving Dota 2 packets (active)",
                ))
                .color(palette.status_ok)
                .size(12.0),
            );
        }

        if self.setup_status.is_none() {
            ui.label(
                RichText::new(tr(
                    en,
                    "正在检查本机 Dota 与 Steam…",
                    "Checking Dota and Steam…",
                ))
                .color(palette.text_muted)
                .size(12.0),
            );
        }

        let mut next_target = self.selected_target;
        if let Some(status) = &self.setup_status {
            let dota = match &status.dota_dir {
                Some(path) => format!("{}{}", tr(en, "Dota：", "Dota: "), path.display()),
                None => tr(en, "Dota：未找到", "Dota: not found").to_string(),
            };
            ui.label(RichText::new(dota).color(palette.text_muted).size(12.0));

            let (cfg_color, cfg_text) = cfg_line(&status.cfg, palette, en);
            ui.label(RichText::new(cfg_text).color(cfg_color).size(12.0));
            if let Some(cfg_file) = &status.cfg_file {
                ui.label(
                    RichText::new(format!(
                        "{}{}",
                        tr(en, "配置路径：", "Cfg path: "),
                        cfg_file.display()
                    ))
                    .color(palette.text_muted)
                    .size(11.0),
                );
            }

            // Steam 账号手动选择下拉框（支持多账号与全部账号模式）
            if !status.accounts.is_empty() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr(en, "安装账号：", "Steam account:"))
                            .color(palette.text_primary)
                            .size(12.5),
                    );
                    let selected_label = target_summary(status, next_target, en);
                    egui::ComboBox::from_id_salt("setup-steam-account-combo")
                        .width(290.0)
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            if status.accounts.len() > 1 {
                                let all_label = if en {
                                    format!("All local accounts ({})", status.accounts.len())
                                } else {
                                    format!("全部本地账号（共 {} 个）", status.accounts.len())
                                };
                                if ui
                                    .selectable_label(
                                        next_target == Some(AccountTarget::All),
                                        all_label,
                                    )
                                    .clicked()
                                {
                                    next_target = Some(AccountTarget::All);
                                }
                                ui.separator();
                            }
                            for acc in &status.accounts {
                                let item_label = account_option_label(acc, en);
                                let is_selected =
                                    next_target == Some(AccountTarget::Single(acc.id));
                                if ui.selectable_label(is_selected, item_label).clicked() {
                                    next_target = Some(AccountTarget::Single(acc.id));
                                    if config.setup_account_id != Some(acc.id) {
                                        config.setup_account_id = Some(acc.id);
                                        config_changed = true;
                                    }
                                }
                            }
                        });
                });
            }

            let (launch_color, launch_text) = launch_line(status, next_target, palette, en);
            ui.label(RichText::new(launch_text).color(launch_color).size(12.0));

            // 显示选中账号对应的 localconfig.vdf 路径便于多机排查
            if let Some(AccountTarget::Single(id)) = next_target
                && let Some(acc) = status.account_by_id(id)
            {
                if let Some(path) = &acc.localconfig {
                    ui.label(
                        RichText::new(format!(
                            "{}{}",
                            tr(en, "启动项文件：", "Launch file: "),
                            path.display()
                        ))
                        .color(palette.text_muted)
                        .size(11.0),
                    );
                }
                if let Some(err) = &acc.error {
                    ui.label(RichText::new(err).color(palette.status_error).size(12.0));
                }
            }

            if status.steam_found && status.steam_running {
                ui.label(
                    RichText::new(tr(
                        en,
                        "Steam 正在运行。可以写入配置文件；启动项要等完全退出 Steam（含托盘）后再点。",
                        "Steam is running. The cfg can be written; exit Steam completely, including the tray icon, before launch options can change.",
                    ))
                    .color(palette.status_warn)
                    .size(12.0),
                );
            }
            for note in &status.notes {
                let (color, text) = note_line(note, palette, en);
                ui.label(RichText::new(text).color(color).size(12.0));
            }
        }
        self.selected_target = next_target;

        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(
                en,
                "安装后请重新打开 Steam，并完全退出后重启 Dota。卸载只移除本工具的配置和启动参数。",
                "After installing, start Steam again and fully restart Dota. Remove setup only deletes this tool's cfg and launch option.",
            ))
            .color(palette.text_muted)
            .size(12.0),
        );

        let windows_only = self.setup_status.as_ref().is_some_and(|status| {
            status
                .notes
                .iter()
                .any(|note| matches!(note, Note::WindowsOnly))
        });
        let ready = self.setup_status.is_some() && !self.setup_busy && !windows_only;
        let mut job = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    ready,
                    egui::Button::new(tr(en, "安装配置", "Install setup")),
                )
                .clicked()
            {
                job = Some(SetupJob::Install(self.selected_target));
            }
            if ui
                .add_enabled(ready, egui::Button::new(tr(en, "卸载配置", "Remove setup")))
                .clicked()
            {
                job = Some(SetupJob::Uninstall(self.selected_target));
            }
            if ui
                .add_enabled(
                    !self.setup_busy,
                    egui::Button::new(tr(en, "重新检查", "Re-check")),
                )
                .clicked()
            {
                self.setup_notice = None;
                job = Some(SetupJob::Probe);
            }
        });
        if self.setup_busy {
            ui.label(
                RichText::new(tr(en, "正在处理…", "Working…"))
                    .color(palette.text_muted)
                    .size(12.0),
            );
        }
        if let Some(report) = &self.setup_notice {
            let (color, text) = describe_setup(report, palette, en);
            ui.label(RichText::new(text).color(color).size(12.0));
        }
        if let Some(job) = job {
            self.start_setup(ui.ctx().clone(), job);
        }
        config_changed
    }

    fn timing_page(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut Config,
        palette: &PanelPalette,
    ) -> bool {
        let mut changed = false;
        let en = config.language_is_en();

        ui.label(
            RichText::new(tr(
                en,
                "各计时的显隐、位置和「计时条 / 方格」仍在 HUD 编辑模式里调。下面决定对局中平时收多干净。",
                "Visibility, position, and Bar/Tile stay in HUD Edit Mode. The options below decide how quiet timers stay during a match.",
            ))
            .color(palette.text_muted)
            .size(12.0),
        );
        ui.add_space(6.0);
        changed |= self.attention_section(ui, config, palette);

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(en, "预警阈值（剩余低于）", "Alert threshold under"))
                    .color(palette.text_primary),
            );
            let suffix = tr(en, " 秒触发红/金预警", " s");
            if ui
                .add(
                    egui::DragValue::new(&mut config.warn_under_sec)
                        .range(0u32..=600)
                        .suffix(suffix),
                )
                .changed()
            {
                changed = true;
            }
        });
        ui.label(
            RichText::new(tr(
                en,
                "低于该秒数时计时变预警色、恢复完整尺寸，并进入「关键预警」。0 表示关闭变色；神符提示音也会跟着关掉。",
                "Under this many seconds the timer turns urgent, expands, and joins Critical Alerts. 0 disables the color change and the rune cue.",
            ))
            .color(palette.text_muted)
            .size(12.0),
        );
        ui.label(
            RichText::new(tr(
                en,
                "7.42：野区赏金每 4 分钟。中路 2:00 和 4:00 两侧圣水，6:00 起每 2 分钟一枚神符。莲花池 3:00 起每 3 分钟，智慧神龛 7:00 起每 7 分钟。",
                "7.42: jungle bounty every 4 min. River water at 2:00 and 4:00. Power rune every 2 min from 6:00. Lotus every 3 min from 3:00. Wisdom every 7 min from 7:00.",
            ))
            .color(palette.text_muted)
            .size(12.0),
        );

        ui.add_space(8.0);
        ui.label(
            RichText::new(tr(en, "刷新周期（秒）", "Cycles (seconds)"))
                .color(palette.section_text)
                .strong()
                .size(12.0),
        );
        egui::Grid::new("timing-rules-grid")
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "野怪首次", "Camp first"),
                    &mut config.rules.camp_first_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "野怪间隔", "Camp every"),
                    &mut config.rules.camp_interval_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "拉野左边界", "Stack from"),
                    &mut config.rules.stack_left_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "拉野右边界", "Stack to"),
                    &mut config.rules.stack_right_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "赏金首次", "Bounty first"),
                    &mut config.rules.bounty_first_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "赏金间隔", "Bounty every"),
                    &mut config.rules.bounty_interval_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "圣水第一次", "Water first"),
                    &mut config.rules.water_first_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "圣水第二次", "Water second"),
                    &mut config.rules.water_second_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "神符首次", "Power first"),
                    &mut config.rules.power_first_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "神符间隔", "Power every"),
                    &mut config.rules.power_interval_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "莲花首次", "Lotus first"),
                    &mut config.rules.lotus_first_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "莲花间隔", "Lotus every"),
                    &mut config.rules.lotus_interval_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "神龛首次", "Shrine first"),
                    &mut config.rules.wisdom_first_sec,
                );
                changed |= rule_row(
                    ui,
                    palette,
                    tr(en, "神龛间隔", "Shrine every"),
                    &mut config.rules.wisdom_interval_sec,
                );
            });
        changed
    }

    fn cooldown_page(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut Config,
        palette: &PanelPalette,
    ) -> bool {
        let en = config.language_is_en();
        ui.label(
            RichText::new(tr(
                en,
                "道具冷却监控已默认启用",
                "Item cooldown tracking is always active",
            ))
            .color(palette.section_text)
            .strong(),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(
                en,
                "自动监控物品栏 1~6、回城卷轴（TP）与中立装备共 8 个独立槽位的冷却与就绪状态。",
                "Automatically tracks cooldown and ready state across item slots 1-6, TP Scroll, and Neutral Item (8 independent slots).",
            ))
            .color(palette.text_primary)
            .size(12.5),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(
                en,
                "如需隐藏特定槽位、调整摆放位置，或将单个槽位切换为「计时条 / 倒计时方格」，请点击下方「打开 HUD 编辑模式」。",
                "To show/hide individual slots, reposition them, or switch between Timer Bar and Countdown Tile, open HUD Edit Mode below.",
            ))
            .color(palette.text_muted)
            .size(12.0),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(
                en,
                "冷却结束时的短提示音在「计时」页开关。空槽位在对局中不占位置。",
                "The ready cue is toggled on the Timers page. Empty slots stay hidden in a match.",
            ))
            .color(palette.text_muted)
            .size(12.0),
        );
        false
    }

    fn attention_section(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut Config,
        palette: &PanelPalette,
    ) -> bool {
        let mut changed = false;
        let en = config.language_is_en();
        ui.label(
            RichText::new(tr(en, "对局注意力", "Match attention"))
                .color(palette.section_text)
                .strong(),
        );
        ui.add_space(2.0);
        ui.label(RichText::new(tr(en, "计时详略", "Timer detail")).color(palette.text_primary));
        let modes = [
            (TimerPresence::Always, tr(en, "始终完整", "Always full")),
            (
                TimerPresence::Compact,
                tr(en, "远离刷新时收成细条", "Thin until the alert"),
            ),
            (
                TimerPresence::AlertOnly,
                tr(en, "仅在预警时出现", "Show only while alerting"),
            ),
        ];
        for (mode, label) in modes {
            let selected = config.attention.timer_presence == mode;
            if ui.selectable_label(selected, label).clicked() && !selected {
                config.attention.timer_presence = mode;
                changed = true;
            }
        }
        ui.label(
            RichText::new(tr(
                en,
                "编辑模式仍按完整尺寸显示，方便摆放。进入对局后，高于预警阈值的计时按上面收起；进入预警，或拉野窗口打开，就恢复完整大小。关键预警条只收集这些紧急项。阈值设为 0 时，普通计时保持收起，只有拉野窗口会展开。",
                "Edit Mode always draws full-size frames. In a match, timers above the alert threshold follow the choice above, then expand when they become urgent or the stack window opens. Critical Alerts only lists those urgent timers. At threshold 0, ordinary timers stay quiet and only the stack window expands.",
            ))
            .color(palette.text_muted)
            .size(12.0),
        );

        ui.add_space(8.0);
        ui.label(
            RichText::new(tr(en, "短提示音", "Cue sounds"))
                .color(palette.section_text)
                .strong(),
        );
        if ui
            .checkbox(
                &mut config.attention.sound_enabled,
                tr(en, "开启短提示音", "Enable cue sounds"),
            )
            .changed()
        {
            changed = true;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(en, "音量", "Volume")).color(palette.text_primary));
            if ui
                .add(
                    egui::DragValue::new(&mut config.attention.sound_volume)
                        .range(0u8..=100)
                        .suffix("%"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .button(tr(en, "试听神符音", "Preview rune cue"))
                .clicked()
            {
                self.preview_chime = true;
            }
        });
        if ui
            .checkbox(
                &mut config.attention.sound_stack,
                tr(en, "拉野窗口打开", "Stack window opens"),
            )
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(
                &mut config.attention.sound_power,
                tr(en, "中路神符进入预警", "Power rune enters alert"),
            )
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(
                &mut config.attention.sound_items,
                tr(en, "道具冷却结束", "Item cooldown finishes"),
            )
            .changed()
        {
            changed = true;
        }
        ui.label(
            RichText::new(tr(
                en,
                "刚进入对局时，已经在倒计时中的事件不会补响。只有之后从平静跨过这些时刻才响一声。暂停和编辑模式里的预览都不会出声。总开关关掉时，这三项不会出声。",
                "Events already counting when you join stay silent. A cue plays only when one later crosses into that moment. Pause and Edit Mode previews stay silent. With the master switch off, none of the three play.",
            ))
            .color(palette.text_muted)
            .size(12.0),
        );
        changed
    }

    fn minimap_page(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut Config,
        palette: &PanelPalette,
    ) -> bool {
        let mut changed = false;
        let en = config.language_is_en();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(en, "英雄名格式", "Hero name")).color(palette.text_muted));
            if ui
                .selectable_label(
                    !config.hero_name_is_short() && !config.hero_name_is_both(),
                    tr(en, "全名", "Full"),
                )
                .clicked()
            {
                config.hero_name = "full".to_string();
                changed = true;
            }
            if ui
                .selectable_label(config.hero_name_is_short(), tr(en, "简称", "Short"))
                .clicked()
            {
                config.hero_name = "short".to_string();
                changed = true;
            }
            if ui
                .selectable_label(
                    config.hero_name_is_both(),
                    tr(en, "全名+简称", "Full+short"),
                )
                .clicked()
            {
                config.hero_name = "both".to_string();
                changed = true;
            }
        });
        ui.label(
            RichText::new(tr(
                en,
                "全名+简称示例：幻影刺客PA",
                "Full+short example: Phantom AssassinPA",
            ))
            .color(palette.text_muted)
            .size(12.0),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui
                .checkbox(
                    &mut config.bars.enemies.visible,
                    tr(en, "已出现", "Visible"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(
                    &mut config.bars.enemies.missing,
                    tr(en, "未出现", "Missing"),
                )
                .changed()
            {
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(en, "消失超过", "Missing after")).color(palette.text_primary),
            );
            let suffix = tr(en, " 秒开始警戒", " s");
            if ui
                .add(
                    egui::DragValue::new(&mut config.bars.enemies.missing_after_sec)
                        .range(0u32..=600)
                        .suffix(suffix),
                )
                .changed()
            {
                changed = true;
            }
        });
        changed
    }
}

fn account_option_label(acc: &SteamAccount, en: bool) -> String {
    let mut tags = Vec::new();
    if acc.most_recent {
        tags.push(tr(en, "最近", "Recent"));
    }
    if acc.localconfig.is_none() {
        tags.push(tr(en, "无配置", "No vdf"));
    } else if !acc.launch_readable {
        tags.push(tr(en, "读取失败", "Unreadable"));
    } else if acc.flag_present {
        tags.push(tr(en, "已开启", "GSI On"));
    } else {
        tags.push(tr(en, "未开启", "GSI Off"));
    }
    format!("{} [{}]", acc.display_name(), tags.join(" / "))
}

fn target_summary(status: &SetupStatus, target: Option<AccountTarget>, en: bool) -> String {
    match target {
        Some(AccountTarget::All) => {
            if en {
                format!("All local accounts ({})", status.accounts.len())
            } else {
                format!("全部本地账号（共 {} 个）", status.accounts.len())
            }
        }
        Some(AccountTarget::Single(id)) => {
            if let Some(acc) = status.account_by_id(id) {
                account_option_label(acc, en)
            } else {
                tr(en, "请选择账号", "Select account").to_string()
            }
        }
        None => tr(en, "未选择账号", "No account").to_string(),
    }
}

fn rule_row(ui: &mut egui::Ui, palette: &PanelPalette, title: &str, value: &mut u32) -> bool {
    ui.label(RichText::new(title).color(palette.text_primary));
    let changed = ui
        .add(egui::DragValue::new(value).range(0u32..=7200).suffix(" s"))
        .changed();
    ui.end_row();
    changed
}

fn tr(en: bool, zh: &'static str, english: &'static str) -> &'static str {
    if en { english } else { zh }
}

fn cfg_line(cfg: &CfgPresence, palette: &PanelPalette, en: bool) -> (Color32, String) {
    match cfg {
        CfgPresence::Same => (
            palette.status_ok,
            tr(en, "配置：已安装", "Config: installed").to_string(),
        ),
        CfgPresence::OtherFile(name) => (
            palette.status_ok,
            if en {
                format!("Config: compatible GSI file detected ({name})")
            } else {
                format!("配置：已检测到等效 GSI 配置文件（{name}）")
            },
        ),
        CfgPresence::Absent => (
            palette.text_muted,
            tr(en, "配置：未安装", "Config: not installed").to_string(),
        ),
        CfgPresence::Different => (
            palette.status_warn,
            tr(
                en,
                "配置：文件在，但内容和当前版本不一致（可点「安装配置」更新）",
                "Config: file differs from this build (click Install to update)",
            )
            .to_string(),
        ),
        CfgPresence::Unreadable(err) => (
            palette.status_error,
            if en {
                format!("Config: unreadable ({err})")
            } else {
                format!("配置：无法读取（{err}）")
            },
        ),
        CfgPresence::Unknown => (
            palette.text_muted,
            tr(en, "配置：未检查", "Config: not checked").to_string(),
        ),
    }
}

fn launch_line(
    status: &SetupStatus,
    target: Option<AccountTarget>,
    palette: &PanelPalette,
    en: bool,
) -> (Color32, String) {
    match target {
        Some(AccountTarget::All) => {
            let total = status.accounts.len();
            let enabled = status
                .accounts
                .iter()
                .filter(|acc| acc.launch_readable && acc.flag_present)
                .count();
            let color = if total > 0 && enabled == total {
                palette.status_ok
            } else if enabled > 0 {
                palette.status_warn
            } else {
                palette.text_muted
            };
            let text = if en {
                format!(
                    "Launch options: {enabled}/{total} local accounts have -gamestateintegration"
                )
            } else {
                format!("启动项：全部本地账号中 {enabled}/{total} 个已包含 -gamestateintegration")
            };
            (color, text)
        }
        Some(AccountTarget::Single(id)) => {
            let Some(acc) = status.account_by_id(id) else {
                return (
                    palette.text_muted,
                    tr(
                        en,
                        "启动项：未选择账号",
                        "Launch options: no account selected",
                    )
                    .to_string(),
                );
            };
            if acc.localconfig.is_none() {
                return (
                    palette.status_warn,
                    tr(
                        en,
                        "启动项：未找到该账号的 localconfig.vdf",
                        "Launch options: localconfig.vdf not found for this account",
                    )
                    .to_string(),
                );
            }
            if !acc.launch_readable {
                return (
                    palette.status_error,
                    tr(en, "启动项：未能读取", "Launch options: unavailable").to_string(),
                );
            }
            if acc.flag_present {
                (
                    palette.status_ok,
                    tr(
                        en,
                        "启动项：已包含 -gamestateintegration",
                        "Launch options: -gamestateintegration is present",
                    )
                    .to_string(),
                )
            } else {
                (
                    palette.text_muted,
                    tr(
                        en,
                        "启动项：未包含 -gamestateintegration",
                        "Launch options: -gamestateintegration is missing",
                    )
                    .to_string(),
                )
            }
        }
        None => (
            palette.text_muted,
            tr(
                en,
                "启动项：未找到可用账号",
                "Launch options: no account found",
            )
            .to_string(),
        ),
    }
}

fn note_line(note: &Note, palette: &PanelPalette, en: bool) -> (Color32, String) {
    match note {
        Note::WindowsOnly => (
            palette.text_muted,
            tr(
                en,
                "仅支持 Windows 自动安装。",
                "Automatic setup is only available on Windows.",
            )
            .to_string(),
        ),
        Note::SteamNotFound => (
            palette.text_muted,
            tr(
                en,
                "未找到 Steam。请确认已安装 Steam，或按说明手动复制配置。",
                "Steam was not found. Install Steam, or copy the cfg and add the launch option manually.",
            )
            .to_string(),
        ),
        Note::DotaNotFound => (
            palette.text_muted,
            tr(
                en,
                "未在 Steam 库中找到已安装的 Dota 2。",
                "Dota 2 is not installed in a Steam library.",
            )
            .to_string(),
        ),
        Note::NoAccount => (
            palette.text_muted,
            tr(en, "未找到 Steam 登录账号。", "No Steam account was found.").to_string(),
        ),
        Note::Error(message) => (palette.status_error, message.clone()),
    }
}

fn describe_setup(report: &ActionReport, palette: &PanelPalette, en: bool) -> (Color32, String) {
    if report.install {
        describe_install(report, palette, en)
    } else {
        describe_uninstall(report, palette, en)
    }
}

fn describe_install(report: &ActionReport, palette: &PanelPalette, en: bool) -> (Color32, String) {
    let cfg_ok = matches!(report.cfg, CfgOutcome::Written | CfgOutcome::Already);
    match &report.launch {
        LaunchOutcome::Added | LaunchOutcome::AlreadyPresent if cfg_ok => {
            let text = if matches!(report.cfg, CfgOutcome::Already)
                && matches!(report.launch, LaunchOutcome::AlreadyPresent)
            {
                tr(
                    en,
                    "配置和启动项都已就绪。若 Dota 正在运行，请完全退出后重新打开。",
                    "The cfg and launch option are already in place. If Dota is running, exit it completely and start it again.",
                )
            } else {
                tr(
                    en,
                    "配置已写入。请重新打开 Steam，并完全退出后重启 Dota。",
                    "Setup is installed. Start Steam again, then fully restart Dota.",
                )
            };
            (palette.status_ok, text.to_string())
        }
        LaunchOutcome::Batch {
            updated,
            already,
            skipped_missing,
            skipped_steam_running,
            failed,
        } if cfg_ok => {
            if !failed.is_empty() {
                let names = failed
                    .iter()
                    .map(|(n, e)| format!("{n}: {e}"))
                    .collect::<Vec<_>>()
                    .join("; ");
                let text = if en {
                    format!("Updated {updated}, already {already}, failed: {names}")
                } else {
                    format!("已更新 {updated} 个，原本就绪 {already} 个，以下账号失败：{names}")
                };
                (palette.status_error, text)
            } else if *skipped_steam_running > 0 {
                let text = if en {
                    format!(
                        "Partial setup: updated {updated}, already {already}, {skipped_steam_running} skipped because Steam started running. Exit Steam completely and run again."
                    )
                } else {
                    format!(
                        "部分完成：已更新 {updated} 个，原本就绪 {already} 个，另有 {skipped_steam_running} 个因 Steam 启动而被跳过。请完全退出 Steam 后再点一次。"
                    )
                };
                (palette.status_warn, text)
            } else {
                let text = if en {
                    format!(
                        "Setup complete: updated {updated} account(s), {already} already had the flag, {skipped_missing} missing localconfig.vdf. Restart Steam and Dota."
                    )
                } else {
                    format!(
                        "批量安装完成：已更新 {updated} 个账号，{already} 个原本已包含启动项，{skipped_missing} 个缺少 localconfig.vdf。请重启 Steam 与 Dota。"
                    )
                };
                (palette.status_ok, text)
            }
        }
        LaunchOutcome::SkippedSteamRunning if cfg_ok => (
            palette.status_warn,
            tr(
                en,
                "配置文件已放入 Dota 目录。启动项尚未修改：请完全退出 Steam（含托盘图标）后再次点击安装配置。",
                "The cfg is in the Dota folder. Launch options are unchanged: exit Steam completely, including the tray icon, then click Install setup again.",
            )
            .to_string(),
        ),
        LaunchOutcome::SkippedNoSteam if cfg_ok => (
            palette.status_warn,
            tr(
                en,
                "配置文件已放入 Dota 目录。未找到 Steam，请手动在启动项加上 -gamestateintegration。",
                "The cfg is in the Dota folder. Steam was not found; add -gamestateintegration to the launch options manually.",
            )
            .to_string(),
        ),
        LaunchOutcome::SkippedNoAccount if cfg_ok => (
            palette.status_warn,
            tr(
                en,
                "配置文件已放入 Dota 目录。未找到可写入的 Steam 账号，启动项未改。",
                "The cfg is in the Dota folder. No Steam account was selected/found, so launch options were left unchanged.",
            )
            .to_string(),
        ),
        LaunchOutcome::SkippedNoFile if cfg_ok => (
            palette.status_warn,
            tr(
                en,
                "配置文件已放入 Dota 目录。所选账号缺少 localconfig.vdf，启动项未改。",
                "The cfg is in the Dota folder. localconfig.vdf was not found for the selected account.",
            )
            .to_string(),
        ),
        LaunchOutcome::Failed(message) if cfg_ok => (
            palette.status_error,
            if en {
                format!("The cfg was written. Launch options could not be updated: {message}")
            } else {
                format!("配置文件已写入。修改启动项失败：{message}")
            },
        ),
        _ => (palette.status_error, join_outcome(report, en, true)),
    }
}

fn describe_uninstall(
    report: &ActionReport,
    palette: &PanelPalette,
    en: bool,
) -> (Color32, String) {
    let cfg_ok = matches!(report.cfg, CfgOutcome::Removed | CfgOutcome::Absent);
    match &report.launch {
        LaunchOutcome::Removed | LaunchOutcome::AlreadyAbsent if cfg_ok => {
            let text = if matches!(report.cfg, CfgOutcome::Absent)
                && matches!(report.launch, LaunchOutcome::AlreadyAbsent)
            {
                tr(en, "没有需要卸载的配置。", "There was nothing to remove.")
            } else {
                tr(
                    en,
                    "已移除本工具的配置文件，并去掉启动项里的 -gamestateintegration。",
                    "Removed this tool's cfg and -gamestateintegration from the launch options.",
                )
            };
            (palette.status_ok, text.to_string())
        }
        LaunchOutcome::Batch {
            updated,
            already,
            skipped_missing,
            skipped_steam_running,
            failed,
        } if cfg_ok => {
            if !failed.is_empty() {
                let names = failed
                    .iter()
                    .map(|(n, e)| format!("{n}: {e}"))
                    .collect::<Vec<_>>()
                    .join("; ");
                let text = if en {
                    format!("Cleaned {updated}, failed: {names}")
                } else {
                    format!("已清理 {updated} 个，以下账号失败：{names}")
                };
                (palette.status_error, text)
            } else if *skipped_steam_running > 0 {
                let text = if en {
                    format!(
                        "Partial removal: cleaned {updated}, already {already}, {skipped_steam_running} skipped because Steam started running. Exit Steam completely and try again."
                    )
                } else {
                    format!(
                        "部分清理：已清理 {updated} 个，原本无该参数 {already} 个，另有 {skipped_steam_running} 个因 Steam 启动而被跳过。请完全退出 Steam 后重试。"
                    )
                };
                (palette.status_warn, text)
            } else {
                let text = if en {
                    format!(
                        "Batch removal complete: cleaned {updated} account(s), {already} already clean, {skipped_missing} missing localconfig.vdf."
                    )
                } else {
                    format!(
                        "批量卸载完成：已清理 {updated} 个账号，{already} 个原本无该启动项，{skipped_missing} 个缺少 localconfig.vdf。"
                    )
                };
                (palette.status_ok, text)
            }
        }
        LaunchOutcome::SkippedSteamRunning if cfg_ok => {
            let text = if matches!(report.cfg, CfgOutcome::Absent) {
                tr(
                    en,
                    "配置文件本来就不在。启动项尚未修改：请完全退出 Steam（含托盘图标）后再次点击卸载配置。",
                    "The cfg was already absent. Launch options are unchanged: exit Steam completely, including the tray icon, then click Remove setup again.",
                )
            } else {
                tr(
                    en,
                    "已删除配置文件。启动项尚未修改：请完全退出 Steam（含托盘图标）后再次点击卸载配置。",
                    "The cfg was deleted. Launch options are unchanged: exit Steam completely, including the tray icon, then click Remove setup again.",
                )
            };
            (palette.status_warn, text.to_string())
        }
        _ => (palette.status_error, join_outcome(report, en, false)),
    }
}

fn join_outcome(report: &ActionReport, en: bool, install: bool) -> String {
    let cfg = match &report.cfg {
        CfgOutcome::Written => tr(en, "配置文件已写入。", "The cfg was written."),
        CfgOutcome::Already => tr(en, "配置文件本来就在。", "The cfg was already installed."),
        CfgOutcome::Removed => tr(en, "已删除配置文件。", "The cfg was deleted."),
        CfgOutcome::Absent => tr(en, "配置文件本来就不在。", "The cfg was already absent."),
        CfgOutcome::SkippedNoDota => tr(en, "未找到 Dota 目录。", "Dota 2 was not found."),
        CfgOutcome::Failed(message) => {
            return if en {
                format!("Setup could not update the cfg: {message}")
            } else {
                format!("配置文件操作失败：{message}")
            };
        }
    };
    let launch = match &report.launch {
        LaunchOutcome::Added => tr(en, "已加上启动项。", "The launch option was added."),
        LaunchOutcome::AlreadyPresent => tr(
            en,
            "启动项里本来就有。",
            "The launch option was already present.",
        ),
        LaunchOutcome::Removed => tr(en, "已去掉启动项。", "The launch option was removed."),
        LaunchOutcome::AlreadyAbsent => tr(
            en,
            "启动项里本来就没有。",
            "The launch option was already absent.",
        ),
        LaunchOutcome::Batch {
            updated, failed, ..
        } => {
            return if en {
                format!(
                    "{cfg} Batch launch update: {updated} updated, {} failed.",
                    failed.len()
                )
            } else {
                format!(
                    "{cfg}批量处理启动项：更新 {updated} 个，失败 {} 个。",
                    failed.len()
                )
            };
        }
        LaunchOutcome::SkippedSteamRunning => tr(
            en,
            "需要先完全退出 Steam 才能改启动项。",
            "Exit Steam completely before launch options can change.",
        ),
        LaunchOutcome::SkippedNoSteam => tr(en, "未找到 Steam。", "Steam was not found."),
        LaunchOutcome::SkippedNoAccount => tr(
            en,
            "未能确定 Steam 账号。",
            "The Steam account could not be determined.",
        ),
        LaunchOutcome::SkippedNoFile => tr(
            en,
            "未找到 localconfig.vdf。",
            "localconfig.vdf was not found.",
        ),
        LaunchOutcome::Failed(message) => {
            return if en {
                format!("{cfg} Launch options could not be updated: {message}")
            } else {
                format!("{cfg}修改启动项失败：{message}")
            };
        }
    };
    let lead = if install {
        tr(en, "安装没有完成。", "Setup was not fully installed. ")
    } else {
        tr(en, "卸载没有完成。", "Removal did not finish. ")
    };
    format!("{lead}{cfg} {launch}")
}
