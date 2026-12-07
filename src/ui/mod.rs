mod attention;
mod chime;
mod edit_mode;
mod paint;
mod settings;
mod theme;
mod tray;
mod widgets;

use crate::config::{self, Config};
use crate::model::Live;
use crate::{ReadBodyError, read_bounded_body};
use edit_mode::{EditAction, EditModeState, EditNotices};
use eframe::egui::{self, Color32};
use settings::{SettingsAction, SettingsPanel};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tray::{TrayAction, TrayController};

#[derive(Clone, Copy, PartialEq, Eq)]
enum UiMode {
    Locked,
    EditHud,
    Settings { return_to_edit: bool },
}

pub fn run(bind: String, token: String) -> Result<(), String> {
    let path = config::beside_exe();
    let (config, repaired_or_created) = config::repair(&path)?;
    let live = Arc::new(Mutex::new(Live::default()));
    let listen_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    // 首次创建或版本迁移时默认打开 HUD 编辑模式，方便玩家直接确认排版与托盘入口
    let start_in_edit = repaired_or_created;

    let viewport = egui::ViewportBuilder::default()
        .with_title("dota2-tips")
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false)
        .with_mouse_passthrough(!start_in_edit)
        .with_position(egui::pos2(0.0, 0.0))
        .with_inner_size([1920.0, 1079.0]);

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "dota2-tips",
        options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx);
            let initial_theme = theme::UiTheme::from_config(&config.theme);
            theme::apply_style(&cc.egui_ctx, initial_theme);

            let server_live = Arc::clone(&live);
            let server_err = Arc::clone(&listen_error);
            let server_ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                if let Err(error) = listen(&bind, &token, server_live, server_ctx.clone()) {
                    eprintln!("{error}");
                    *server_err.lock().unwrap_or_else(|e| e.into_inner()) = Some(error);
                    server_ctx.request_repaint();
                }
            });

            let en = config.language_is_en();
            let scheme_keys = config.hud.ordered_layout_keys();
            let active_layout = config.hud.active_layout.clone();
            let (tray, tray_error) =
                match TrayController::new(cc.egui_ctx.clone(), en, &scheme_keys, &active_layout) {
                    Ok(t) => (Some(t), None),
                    Err(err) => {
                        eprintln!("{err}");
                        (None, Some(err))
                    }
                };
            Ok(Box::new(TipsApp::new(
                config,
                path,
                live,
                listen_error,
                tray,
                tray_error,
                start_in_edit,
            )))
        }),
    )
    .map_err(|error| format!("窗口启动失败：{error}"))
}

fn listen(
    bind: &str,
    token: &str,
    live: Arc<Mutex<Live>>,
    ctx: egui::Context,
) -> Result<(), String> {
    let server =
        tiny_http::Server::http(bind).map_err(|error| format!("无法监听 {bind}：{error}"))?;
    println!("dota2-tips 监听 http://{bind}");
    let mut announced = false;
    for mut request in server.incoming_requests() {
        if request.method() != &tiny_http::Method::Post {
            let _ = request.respond(tiny_http::Response::from_string("ok"));
            continue;
        }
        let bytes = match read_bounded_body(request.as_reader()) {
            Ok(bytes) => bytes,
            Err(ReadBodyError::TooLarge) => {
                let _ = request.respond(tiny_http::Response::empty(413));
                continue;
            }
            Err(ReadBodyError::Io(_)) => {
                let _ = request.respond(tiny_http::Response::empty(400));
                continue;
            }
        };
        let value: serde_json::Value = match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(_) => {
                let _ = request.respond(tiny_http::Response::empty(400));
                continue;
            }
        };
        if !crate::catalog::auth_matches(&value, token) {
            let _ = request.respond(tiny_http::Response::empty(401));
            continue;
        }
        let _ = request.respond(tiny_http::Response::empty(200));
        live.lock().unwrap_or_else(|e| e.into_inner()).apply(&value);
        ctx.request_repaint();
        if !announced {
            announced = true;
            println!("已收到 GSI。右键系统托盘图标可打开 HUD 编辑模式或设置。");
        }
    }
    Ok(())
}

struct TipsApp {
    config: Config,
    path: PathBuf,
    live: Arc<Mutex<Live>>,
    listen_error: Arc<Mutex<Option<String>>>,
    listen_error_prompted: bool,
    tray: Option<TrayController>,
    tray_error: Option<String>,
    mode: UiMode,
    hud_hidden: bool,
    edit_state: Option<EditModeState>,
    settings_panel: SettingsPanel,
    first_run_tip: bool,
    applied_canvas_size: Option<egui::Vec2>,
    applied_passthrough: Option<bool>,
    applied_theme: Option<theme::UiTheme>,
    save_error: Option<String>,
    started_at: Instant,
    attention: attention::AttentionWatch,
    chime: chime::ChimePlayer,
}

impl TipsApp {
    fn new(
        config: Config,
        path: PathBuf,
        live: Arc<Mutex<Live>>,
        listen_error: Arc<Mutex<Option<String>>>,
        tray: Option<TrayController>,
        tray_error: Option<String>,
        start_in_edit: bool,
    ) -> Self {
        let initial_mode = if start_in_edit || tray.is_none() {
            UiMode::EditHud
        } else {
            UiMode::Locked
        };
        let edit_state = if initial_mode == UiMode::EditHud {
            Some(EditModeState::new(&config.hud))
        } else {
            None
        };
        let applied_theme = Some(theme::UiTheme::from_config(&config.theme));
        Self {
            config,
            path,
            live,
            listen_error,
            listen_error_prompted: false,
            tray,
            tray_error,
            mode: initial_mode,
            hud_hidden: false,
            edit_state,
            settings_panel: SettingsPanel::new(),
            first_run_tip: start_in_edit,
            applied_canvas_size: None,
            applied_passthrough: None,
            applied_theme,
            save_error: None,
            started_at: Instant::now(),
            attention: attention::AttentionWatch::default(),
            chime: chime::ChimePlayer::new(),
        }
    }

    fn sync_attention(&mut self, editing: bool, live: &Live, data: &widgets::HudFrameData) {
        if editing || !data.in_match {
            self.attention.reset();
            return;
        }
        let sample = attention::AttentionSample {
            in_match: true,
            paused: live.clock.as_ref().is_some_and(|clock| clock.paused),
            power_urgent: data
                .timers
                .get(&widgets::TimerKind::Power)
                .is_some_and(|entry| entry.urgent),
            stack_inside: data.stack_inside,
            items: data
                .items
                .iter()
                .map(|(slot, entry)| (*slot, widgets::item_is_ready(entry.remaining)))
                .collect(),
        };
        for cue in attention::poll_cues(&mut self.attention, &sample, &self.config.attention) {
            self.chime.play(cue, self.config.attention.sound_volume);
        }
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        let target = theme::UiTheme::from_config(&self.config.theme);
        if self.applied_theme != Some(target) {
            self.applied_theme = Some(target);
            theme::apply_style(ctx, target);
        }
    }

    fn persist(&mut self) -> bool {
        config::normalize(&mut self.config);
        self.save_error = config::save(&self.path, &self.config).err();
        self.save_error.is_none()
    }

    fn current_listen_error(&self) -> Option<String> {
        self.listen_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn enter_edit_mode(&mut self, ctx: &egui::Context) {
        self.hud_hidden = false;
        self.settings_panel.on_close();
        if self.edit_state.is_none() {
            self.edit_state = Some(EditModeState::new(&self.config.hud));
        }
        self.mode = UiMode::EditHud;
        self.sync_passthrough(ctx, false);
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn enter_settings(&mut self, ctx: &egui::Context, return_to_edit: bool) {
        self.hud_hidden = false;
        self.mode = UiMode::Settings { return_to_edit };
        self.settings_panel.on_open(ctx);
        self.sync_passthrough(ctx, false);
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn lock_hud(&mut self, ctx: &egui::Context) {
        self.mode = UiMode::Locked;
        self.edit_state = None;
        self.first_run_tip = false;
        self.settings_panel.on_close();
        self.sync_passthrough(ctx, true);
    }

    fn sync_passthrough(&mut self, ctx: &egui::Context, passthrough: bool) {
        if self.applied_passthrough != Some(passthrough) {
            self.applied_passthrough = Some(passthrough);
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(passthrough));
        }
    }

    fn sync_fullscreen_canvas(&mut self, ctx: &egui::Context) {
        let monitor = ctx.input(|input| input.viewport().monitor_size);
        let Some(monitor) = monitor else {
            return;
        };
        if monitor.x < 100.0 || monitor.y < 100.0 {
            return;
        }
        // 高度减 1px，避免 Windows DWM 对全屏透明 OpenGL 窗口触发独占全屏优化导致黑屏
        let target = egui::vec2(monitor.x.floor(), (monitor.y.floor() - 1.0).max(400.0));
        if self
            .applied_canvas_size
            .is_none_or(|prev| (prev - target).length() > 1.5)
        {
            self.applied_canvas_size = Some(target);
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(0.0, 0.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target));
        }
    }

    fn handle_tray_actions(&mut self, ctx: &egui::Context) {
        let actions = match &self.tray {
            Some(tray) => tray.poll(),
            None => Vec::new(),
        };
        for action in actions {
            match action {
                TrayAction::ToggleEditHud => {
                    if self.mode == UiMode::EditHud {
                        if let Some(edit) = &mut self.edit_state {
                            match edit.handle_escape() {
                                EditAction::DiscardAndLock => self.lock_hud(ctx),
                                _ => ctx.send_viewport_cmd(egui::ViewportCommand::Focus),
                            }
                        } else {
                            self.lock_hud(ctx);
                        }
                    } else {
                        self.enter_edit_mode(ctx);
                    }
                }
                TrayAction::OpenSettings => {
                    self.enter_settings(ctx, self.mode == UiMode::EditHud);
                }
                TrayAction::ToggleVisible => {
                    self.hud_hidden = !self.hud_hidden;
                }
                TrayAction::SelectScheme(key) => {
                    if let Some(tray) = &mut self.tray {
                        tray.invalidate_scheme();
                    }
                    self.switch_layout(key);
                }
                TrayAction::Quit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn switch_layout(&mut self, key: String) {
        let saved = self.config.hud.layouts.contains_key(&key);
        let drafted = self
            .edit_state
            .as_ref()
            .is_some_and(|edit| edit.draft.layouts.contains_key(&key));
        if !saved && !drafted {
            return;
        }
        if let Some(edit) = &mut self.edit_state
            && drafted
        {
            edit.draft.active_layout = key.clone();
        }
        if saved && self.config.hud.active_layout != key {
            self.config.hud.active_layout = key.clone();
            if self.persist()
                && let Some(edit) = &mut self.edit_state
            {
                edit.accept_saved_scheme(&key);
            }
        }
    }
}

impl eframe::App for TipsApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_theme(ctx);
        self.sync_fullscreen_canvas(ctx);
        self.settings_panel.poll_setup(self.config.setup_account_id);
        self.handle_tray_actions(ctx);

        // 端口监听失败时自动展开编辑面板，避免无控制台模式下静默失败
        if !self.listen_error_prompted && self.current_listen_error().is_some() {
            self.listen_error_prompted = true;
            if self.mode == UiMode::Locked {
                self.enter_edit_mode(ctx);
            }
        }

        let should_passthrough = self.mode == UiMode::Locked;
        self.sync_passthrough(ctx, should_passthrough);

        // Esc 键退出编辑或设置
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            match self.mode {
                UiMode::EditHud => {
                    if let Some(edit) = &mut self.edit_state
                        && matches!(edit.handle_escape(), EditAction::DiscardAndLock)
                    {
                        self.lock_hud(ctx);
                    }
                }
                UiMode::Settings { return_to_edit } => {
                    if return_to_edit {
                        self.enter_edit_mode(ctx);
                    } else {
                        self.lock_hud(ctx);
                    }
                }
                UiMode::Locked => {}
            }
        }

        let live_showing = self
            .live
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .showing_match();
        let interval = if live_showing || self.mode != UiMode::Locked {
            Duration::from_millis(33)
        } else {
            // 待机态由 GSI 收包与托盘回调主动唤醒，降低空转重绘消耗
            Duration::from_secs(1)
        };
        ctx.request_repaint_after(interval);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let listen_err = self.current_listen_error();
        let editing = self.mode == UiMode::EditHud;
        let en = self.config.language_is_en();
        let screen = ui.max_rect();
        let time_sec = self.started_at.elapsed().as_secs_f64();

        let show_tenths = if editing {
            self.edit_state
                .as_ref()
                .map(|e| e.draft.show_tenths)
                .unwrap_or(self.config.hud.show_tenths)
        } else {
            self.config.hud.show_tenths
        };
        let data = widgets::collect_frame_data(
            &self.config,
            &live,
            editing,
            show_tenths,
            listen_err.as_deref(),
        );
        self.sync_attention(editing, &live, &data);

        let (scheme_keys, active_scheme) = if editing {
            if let Some(edit) = &self.edit_state {
                (
                    edit.draft.ordered_layout_keys(),
                    edit.draft.active_layout.clone(),
                )
            } else {
                (
                    self.config.hud.ordered_layout_keys(),
                    self.config.hud.active_layout.clone(),
                )
            }
        } else {
            (
                self.config.hud.ordered_layout_keys(),
                self.config.hud.active_layout.clone(),
            )
        };
        if let Some(tray) = &mut self.tray {
            tray.sync_state(
                en,
                editing,
                self.hud_hidden,
                &data.status_text,
                &scheme_keys,
                &active_scheme,
            );
        }

        // 编辑模式下先画网格与极浅蒙版
        if let Some(edit) = &self.edit_state
            && editing
        {
            edit.draw_backdrop(ui.painter(), screen);
        }

        // 渲染所有魔兽风格 HUD 框体（编辑模式读取实时草稿布局）
        let active_layout = if let Some(edit) = &self.edit_state
            && editing
        {
            edit.draft.current_layout().clone()
        } else {
            self.config.hud.current_layout().clone()
        };

        let widget_rects = if !self.hud_hidden || editing {
            widgets::render_hud_widgets(
                ui.painter(),
                screen,
                &active_layout,
                &data,
                en,
                editing,
                self.config.attention.timer_presence,
                show_tenths,
                time_sec,
            )
        } else {
            std::collections::HashMap::new()
        };

        // 覆盖交互层：HUD 编辑模式或独立设置窗口
        let current_theme = theme::UiTheme::from_config(&self.config.theme);
        match self.mode {
            UiMode::Locked => {}
            UiMode::EditHud => {
                let save_err = self.save_error.clone();
                let tray_err = self.tray_error.clone();
                let notices = EditNotices {
                    first_run_tip: self.first_run_tip,
                    save_error: save_err.as_deref(),
                    listen_error: listen_err.as_deref(),
                    tray_error: tray_err.as_deref(),
                };
                let action = if let Some(edit) = &mut self.edit_state {
                    edit.show(
                        ui,
                        screen,
                        &widget_rects,
                        &self.config.bars,
                        current_theme,
                        en,
                        &notices,
                    )
                } else {
                    EditAction::None
                };
                match action {
                    EditAction::None => {}
                    EditAction::SaveAndLock(mut new_hud) => {
                        new_hud.normalize();
                        self.config.hud = new_hud;
                        if self.persist() {
                            self.lock_hud(ui.ctx());
                        }
                    }
                    EditAction::DiscardAndLock => {
                        self.lock_hud(ui.ctx());
                    }
                    EditAction::OpenSettings => {
                        self.enter_settings(ui.ctx(), true);
                    }
                    EditAction::SetTheme(new_theme) => {
                        self.config.theme = match new_theme {
                            theme::UiTheme::Light => "light".to_string(),
                            theme::UiTheme::Dark => "dark".to_string(),
                        };
                        self.sync_theme(ui.ctx());
                        let _ = self.persist();
                    }
                    EditAction::Quit => {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
            UiMode::Settings { return_to_edit } => {
                let save_err = self.save_error.clone();
                let action = self.settings_panel.show(
                    ui.ctx(),
                    screen,
                    &mut self.config,
                    live.seen_payload,
                    listen_err.as_deref(),
                    save_err.as_deref(),
                );
                match action {
                    SettingsAction::None => {}
                    SettingsAction::ConfigChanged => {
                        self.sync_theme(ui.ctx());
                        let _ = self.persist();
                    }
                    SettingsAction::PreviewChime => {
                        let _ = self.persist();
                        self.chime
                            .play(attention::Cue::Power, self.config.attention.sound_volume);
                    }
                    SettingsAction::OpenEditHud => {
                        self.enter_edit_mode(ui.ctx());
                    }
                    SettingsAction::Close => {
                        if return_to_edit {
                            self.enter_edit_mode(ui.ctx());
                        } else {
                            self.lock_hud(ui.ctx());
                        }
                    }
                }
            }
        }
    }
}
