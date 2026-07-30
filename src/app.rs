use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Context;
use tracing::{error, info, warn};
use tray_icon::{TrayIconEvent, menu::MenuEvent};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Window, WindowAttributes, WindowId, WindowLevel},
};

use crate::{
    assets,
    config::{AppSettingsV1, ConfigStore},
    display::{DisplayInfo, WorkRect, collect_displays, select_display},
    menu::{MenuAction, MenuSystem},
    pet::{PET_WINDOW_HEIGHT, PET_WINDOW_WIDTH, PetWorld},
    render::{GpuContext, RenderWindow, SettingsAction, WindowKind, font_definitions},
    voice::Voice,
};

#[derive(Debug)]
pub enum UserEvent {
    Menu(MenuEvent),
    Tray(TrayIconEvent),
}

pub fn run() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "corner_pet=info,wgpu=warn".into()),
        )
        .with_target(false)
        .compact()
        .init();

    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .context("无法创建应用事件循环")?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let mut app = CornerPetApp::new(proxy);
    event_loop.run_app(&mut app).context("角落宠物运行失败")
}

struct CornerPetApp {
    proxy: EventLoopProxy<UserEvent>,
    config: ConfigStore,
    settings: AppSettingsV1,
    settings_draft: Option<AppSettingsV1>,
    settings_error: Option<String>,
    startup_warning: Option<String>,
    displays: Vec<DisplayInfo>,
    gpu: Option<GpuContext>,
    fonts: egui::FontDefinitions,
    windows: HashMap<WindowId, RenderWindow>,
    settings_window: Option<WindowId>,
    world: Option<PetWorld>,
    menu: Option<MenuSystem>,
    voice: Voice,
    pet_visible: bool,
    last_pet_positions: HashMap<usize, (i32, i32)>,
    next_tick: Instant,
    last_display_refresh: Instant,
}

impl CornerPetApp {
    fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let config = ConfigStore::for_app();
        let loaded = config.load();
        if let Some(warning) = loaded.warning.as_deref() {
            warn!("{warning}");
        }
        Self {
            proxy,
            config,
            settings: loaded.settings,
            settings_draft: None,
            settings_error: None,
            startup_warning: loaded.warning,
            displays: Vec::new(),
            gpu: None,
            fonts: font_definitions(),
            windows: HashMap::new(),
            settings_window: None,
            world: None,
            menu: None,
            voice: Voice::new(),
            pet_visible: true,
            last_pet_positions: HashMap::new(),
            next_tick: Instant::now(),
            last_display_refresh: Instant::now(),
        }
    }

    fn initialize(&mut self, event_loop: &ActiveEventLoop) -> anyhow::Result<()> {
        configure_platform_application();
        self.displays = collect_displays(event_loop);
        anyhow::ensure!(!self.displays.is_empty(), "没有检测到显示器");
        self.gpu = Some(GpuContext::new()?);
        self.menu = Some(MenuSystem::new(self.proxy.clone())?);
        self.create_pet_windows(event_loop)?;
        info!("角落宠物已启动，配置：{}", self.config.path().display());
        Ok(())
    }

    fn selected_display(&self) -> Option<&DisplayInfo> {
        select_display(&self.displays, &self.settings.activity_area.monitor_id)
    }

    fn selected_activity_rect(&self) -> Option<(WorkRect, f64)> {
        let display = self.selected_display()?;
        Some((
            display.activity_rect(&self.settings.activity_area),
            display.scale_factor,
        ))
    }

    fn create_pet_windows(&mut self, event_loop: &ActiveEventLoop) -> anyhow::Result<()> {
        let Some((activity, scale_factor)) = self.selected_activity_rect() else {
            anyhow::bail!("无法确定宠物活动区域");
        };
        let logical_area = WorkRect {
            x: 0,
            y: 0,
            width: (activity.width as f64 / scale_factor).round() as u32,
            height: (activity.height as f64 / scale_factor).round() as u32,
        };

        self.windows
            .retain(|_, window| window.kind == WindowKind::Settings);
        let mut world = PetWorld::new(self.settings.pet_pack, logical_area);
        world.pack = self.settings.pet_pack;
        self.world = Some(world);
        self.last_pet_positions.clear();

        for index in 0..self.settings.pet_pack.count() {
            let attributes = pet_window_attributes(index);
            let window = Arc::new(
                event_loop
                    .create_window(attributes)
                    .with_context(|| format!("无法创建第 {} 个宠物窗口", index + 1))?,
            );
            configure_pet_window(&window);
            window.set_visible(self.pet_visible);
            let renderer = RenderWindow::new(
                event_loop,
                self.gpu.as_ref().expect("gpu initialized"),
                window,
                WindowKind::Pet(index),
                true,
                &self.fonts,
                false,
            )?;
            self.windows.insert(renderer.window.id(), renderer);
        }
        self.position_pet_windows(true);
        Ok(())
    }

    fn position_pet_windows(&mut self, request_redraw: bool) {
        let Some((activity, scale_factor)) = self.selected_activity_rect() else {
            return;
        };
        let Some(world) = &self.world else {
            return;
        };

        for render_window in self.windows.values() {
            let WindowKind::Pet(index) = render_window.kind else {
                continue;
            };
            let Some(pet) = world.pets.get(index) else {
                continue;
            };
            let position = (
                activity
                    .x
                    .saturating_add((pet.x as f64 * scale_factor).round() as i32),
                activity
                    .y
                    .saturating_add((pet.y as f64 * scale_factor).round() as i32),
            );
            if self.last_pet_positions.get(&index) != Some(&position) {
                render_window
                    .window
                    .set_outer_position(winit::dpi::PhysicalPosition::new(position.0, position.1));
                self.last_pet_positions.insert(index, position);
            }
            if request_redraw && self.pet_visible {
                render_window.window.request_redraw();
            }
        }
    }

    fn set_pet_visible(&mut self, visible: bool) {
        self.pet_visible = visible;
        for render_window in self.windows.values() {
            if matches!(render_window.kind, WindowKind::Pet(_)) {
                render_window.window.set_visible(visible);
                if visible {
                    render_window.window.request_redraw();
                }
            }
        }
        if let Some(menu) = &self.menu {
            menu.set_visible(visible);
        }
    }

    fn call_pets(&mut self) {
        if !self.pet_visible {
            return;
        }
        let now = Instant::now();
        let called_count = self
            .world
            .as_mut()
            .map(|world| world.call_all(now))
            .unwrap_or_default();
        if called_count == 0 {
            return;
        }
        if self.settings.voice_enabled {
            self.voice.speak(&self.settings.call_text);
        }

        // Some platform TTS backends do synchronous setup. Restart the visual
        // deadline afterwards so the bubble is visible for the full 2.5 seconds.
        if let Some(world) = &mut self.world {
            world.call_all(Instant::now());
        }
        info!(
            "全部 {called_count} 个宠物呼叫：{}",
            self.settings.call_text
        );
        for render_window in self.windows.values() {
            if matches!(render_window.kind, WindowKind::Pet(_)) {
                render_window.window.request_redraw();
            }
        }
    }

    fn open_settings(&mut self, event_loop: &ActiveEventLoop) -> anyhow::Result<()> {
        self.refresh_displays(event_loop);
        if let Some(id) = self.settings_window
            && let Some(window) = self.windows.get(&id)
        {
            window.window.set_visible(true);
            window.window.focus_window();
            window.window.request_redraw();
            return Ok(());
        }

        self.settings_draft = Some(self.settings.clone());
        self.settings_error = self.startup_warning.take();
        let attributes = Window::default_attributes()
            .with_title("角落宠物设置")
            .with_inner_size(LogicalSize::new(540.0, 440.0))
            .with_min_inner_size(LogicalSize::new(500.0, 410.0))
            .with_resizable(true)
            .with_transparent(false)
            .with_window_level(WindowLevel::Normal);
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .context("无法创建设置窗口")?,
        );
        let renderer = RenderWindow::new(
            event_loop,
            self.gpu.as_ref().expect("gpu initialized"),
            window,
            WindowKind::Settings,
            false,
            &self.fonts,
            true,
        )?;
        let id = renderer.window.id();
        renderer.window.request_redraw();
        renderer.window.focus_window();
        self.windows.insert(id, renderer);
        self.settings_window = Some(id);
        Ok(())
    }

    fn close_settings(&mut self) {
        if let Some(id) = self.settings_window.take() {
            self.windows.remove(&id);
        }
        self.settings_draft = None;
        self.settings_error = None;
    }

    fn save_settings(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let mut draft = self
            .settings_draft
            .clone()
            .ok_or_else(|| "设置草稿不存在".to_owned())?;
        draft
            .validate_and_normalize()
            .map_err(|error| error.to_string())?;

        let display = select_display(&self.displays, &draft.activity_area.monitor_id)
            .ok_or_else(|| "没有可用显示器".to_owned())?;
        let maximum_width = (display.work_area.width as f64 / display.scale_factor).floor() as u32;
        let maximum_height =
            (display.work_area.height as f64 / display.scale_factor).floor() as u32;
        draft.activity_area.width = draft.activity_area.width.min(maximum_width.max(360));
        draft.activity_area.height = draft.activity_area.height.min(maximum_height.max(180));

        self.config
            .save(&draft)
            .map_err(|error| error.to_string())?;
        self.settings = draft;
        self.close_settings();
        self.create_pet_windows(event_loop)
            .map_err(|error| error.to_string())?;
        self.set_pet_visible(self.pet_visible);
        Ok(())
    }

    fn refresh_displays(&mut self, event_loop: &ActiveEventLoop) {
        let new_displays = collect_displays(event_loop);
        if !new_displays.is_empty() {
            let before: Vec<&str> = self
                .displays
                .iter()
                .map(|display| display.id.as_str())
                .collect();
            let after: Vec<&str> = new_displays
                .iter()
                .map(|display| display.id.as_str())
                .collect();
            let changed = before != after;
            self.displays = new_displays;
            if changed {
                self.position_pet_windows(true);
            }
        }
        self.last_display_refresh = Instant::now();
    }

    fn handle_menu_action(&mut self, event_loop: &ActiveEventLoop, action: MenuAction) {
        match action {
            MenuAction::Call => self.call_pets(),
            MenuAction::Toggle => self.set_pet_visible(!self.pet_visible),
            MenuAction::Settings => {
                if let Err(error) = self.open_settings(event_loop) {
                    error!("打开设置失败：{error:#}");
                }
            }
            MenuAction::Quit => {
                self.voice.stop();
                event_loop.exit();
            }
        }
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop, window_id: WindowId) {
        let Some(mut render_window) = self.windows.remove(&window_id) else {
            return;
        };
        let kind = render_window.kind;
        let gpu = self.gpu.as_ref().expect("gpu initialized");
        let mut settings_action = None;
        let result = match kind {
            WindowKind::Pet(index) => {
                let now = Instant::now();
                let pet = self.world.as_ref().and_then(|world| world.pets.get(index));
                if let Some(pet) = pet {
                    render_window.render_pet(
                        gpu,
                        assets::sprite(self.settings.pet_pack, pet.variant),
                        pet,
                        &self.settings.call_text,
                        now,
                        &self.fonts,
                    )
                } else {
                    Ok(())
                }
            }
            WindowKind::Settings => {
                let voice_warning = self.voice.warning().map(str::to_owned);
                if let Some(draft) = self.settings_draft.as_mut() {
                    match render_window.render_settings(
                        gpu,
                        draft,
                        &self.displays,
                        self.settings_error.as_deref(),
                        voice_warning.as_deref(),
                    ) {
                        Ok(action) => {
                            settings_action = action;
                            Ok(())
                        }
                        Err(error) => Err(error),
                    }
                } else {
                    Ok(())
                }
            }
        };
        if let Err(error) = result {
            error!("窗口渲染失败：{error:#}");
        }
        self.windows.insert(window_id, render_window);

        match settings_action {
            Some(SettingsAction::Cancel) => self.close_settings(),
            Some(SettingsAction::Save) => {
                if let Err(message) = self.save_settings(event_loop) {
                    self.settings_error = Some(message);
                    if let Some(id) = self.settings_window
                        && let Some(window) = self.windows.get(&id)
                    {
                        window.window.request_redraw();
                    }
                }
            }
            None => {}
        }
    }
}

impl ApplicationHandler<UserEvent> for CornerPetApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        if let Err(error) = self.initialize(event_loop) {
            error!("初始化失败：{error:#}");
            event_loop.exit();
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Menu(event) => {
                if let Some(action) = MenuAction::from_event(&event) {
                    self.handle_menu_action(event_loop, action);
                }
            }
            UserEvent::Tray(_event) => {}
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let kind = self.windows.get(&window_id).map(|window| window.kind);
        // Pet windows have no egui controls. Forwarding their native move/redraw
        // events to egui creates a repaint feedback loop on macOS.
        let repaint = if kind == Some(WindowKind::Settings) {
            self.windows
                .get_mut(&window_id)
                .map(|window| window.on_window_event(&event))
                .unwrap_or(false)
        } else {
            false
        };
        if repaint && let Some(window) = self.windows.get(&window_id) {
            window.window.request_redraw();
        }

        match event {
            WindowEvent::RedrawRequested => self.redraw(event_loop, window_id),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let (Some(window), Some(gpu)) =
                    (self.windows.get_mut(&window_id), self.gpu.as_ref())
                {
                    window.resize(gpu);
                    window.window.request_redraw();
                }
                if matches!(kind, Some(WindowKind::Pet(_))) {
                    self.refresh_displays(event_loop);
                    self.position_pet_windows(true);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                if let Some(WindowKind::Pet(_)) = kind
                    && let (Some(menu), Some(window)) =
                        (self.menu.as_ref(), self.windows.get(&window_id))
                    && let Err(error) = menu.show_for_window(&window.window)
                {
                    warn!("无法显示宠物右键菜单：{error:#}");
                }
            }
            WindowEvent::CloseRequested if kind == Some(WindowKind::Settings) => {
                self.close_settings();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if now.duration_since(self.last_display_refresh) >= Duration::from_secs(5) {
            self.refresh_displays(event_loop);
        }

        if self.pet_visible && now >= self.next_tick {
            if let Some((activity, scale_factor)) = self.selected_activity_rect()
                && let Some(world) = &mut self.world
                && let Some(animate) = world.update(now, activity, scale_factor)
                && animate
            {
                self.position_pet_windows(true);
            }
            self.next_tick = now + Duration::from_millis(33);
        } else if !self.pet_visible {
            self.next_tick = now + Duration::from_millis(250);
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_tick));
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.voice.stop();
    }
}

fn pet_window_attributes(index: usize) -> WindowAttributes {
    let attributes = Window::default_attributes()
        .with_title(format!("角落宠物 {}", index + 1))
        .with_inner_size(LogicalSize::new(
            PET_WINDOW_WIDTH as f64,
            PET_WINDOW_HEIGHT as f64,
        ))
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_visible(false);

    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::WindowAttributesExtMacOS;
        attributes
            .with_has_shadow(false)
            .with_accepts_first_mouse(true)
    }

    #[cfg(not(target_os = "macos"))]
    {
        attributes
    }
}

fn configure_pet_window(_window: &Window) {
    #[cfg(target_os = "windows")]
    {
        use winit::platform::windows::WindowExtWindows;
        _window.set_skip_taskbar(true);
        _window.set_undecorated_shadow(false);
    }
}

#[cfg(target_os = "macos")]
fn configure_platform_application() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

    if let Some(mtm) = MainThreadMarker::new() {
        let application = NSApplication::sharedApplication(mtm);
        application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    }
}

#[cfg(not(target_os = "macos"))]
fn configure_platform_application() {}
