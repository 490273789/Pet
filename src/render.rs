use std::sync::Arc;

use anyhow::{Context, anyhow};
use egui::{
    Color32, ColorImage, ComboBox, FontData, FontDefinitions, FontFamily, Frame, ImageData, Rect,
    RichText, Slider, TextureHandle, TextureOptions, Vec2, pos2, vec2,
};
use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use wgpu::{
    CompositeAlphaMode, CurrentSurfaceTexture, PresentMode, Surface, SurfaceConfiguration,
    TextureFormat, TextureUsages,
};
use winit::{event::WindowEvent, event_loop::ActiveEventLoop, window::Window};

use crate::{
    config::{AppSettingsV1, Corner, PetPack},
    display::{DisplayInfo, select_display},
    pet::{Pet, SPRITE_SIZE},
};

pub struct GpuContext {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl GpuContext {
    pub fn new() -> anyhow::Result<Self> {
        pollster::block_on(async {
            let instance =
                wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: None,
                    force_fallback_adapter: false,
                })
                .await
                .context("找不到可用的图形适配器")?;
            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    label: Some("corner-pet-device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    experimental_features: wgpu::ExperimentalFeatures::disabled(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                    trace: wgpu::Trace::Off,
                })
                .await
                .context("无法创建设备")?;
            Ok(Self {
                instance,
                adapter,
                device,
                queue,
            })
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Pet(usize),
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    Save,
    Cancel,
}

pub struct RenderWindow {
    pub window: Arc<Window>,
    pub kind: WindowKind,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    context: egui::Context,
    state: egui_winit::State,
    renderer: Renderer,
    sprite: Option<TextureHandle>,
    cjk_font_loaded: bool,
}

impl RenderWindow {
    pub fn new(
        event_loop: &ActiveEventLoop,
        gpu: &GpuContext,
        window: Arc<Window>,
        kind: WindowKind,
        transparent: bool,
        fonts: &FontDefinitions,
        load_cjk_font: bool,
    ) -> anyhow::Result<Self> {
        let surface = gpu
            .instance
            .create_surface(window.clone())
            .context("无法创建窗口渲染表面")?;
        let capabilities = surface.get_capabilities(&gpu.adapter);
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(|format| {
                matches!(
                    format,
                    TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm
                )
            })
            .or_else(|| capabilities.formats.first().copied())
            .ok_or_else(|| anyhow!("窗口没有可用的像素格式"))?;
        let alpha_mode = if transparent {
            [
                CompositeAlphaMode::PostMultiplied,
                CompositeAlphaMode::PreMultiplied,
                CompositeAlphaMode::Inherit,
            ]
            .into_iter()
            .find(|mode| capabilities.alpha_modes.contains(mode))
            .unwrap_or(CompositeAlphaMode::Auto)
        } else {
            CompositeAlphaMode::Opaque
        };
        let size = window.inner_size();
        let config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: if capabilities.present_modes.contains(&PresentMode::AutoVsync) {
                PresentMode::AutoVsync
            } else {
                PresentMode::Fifo
            },
            desired_maximum_frame_latency: 1,
            alpha_mode,
            view_formats: vec![],
        };
        surface.configure(&gpu.device, &config);

        let context = egui::Context::default();
        if load_cjk_font {
            context.set_fonts(fonts.clone());
        }
        let mut visuals = egui::Visuals::light();
        if transparent {
            visuals.panel_fill = Color32::TRANSPARENT;
            visuals.window_fill = Color32::TRANSPARENT;
            visuals.extreme_bg_color = Color32::TRANSPARENT;
        }
        context.set_visuals(visuals);
        let state = egui_winit::State::new(
            context.clone(),
            egui::ViewportId::ROOT,
            event_loop,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(gpu.device.limits().max_texture_dimension_2d as usize),
        );
        let renderer = Renderer::new(
            &gpu.device,
            format,
            RendererOptions {
                dithering: false,
                ..RendererOptions::default()
            },
        );

        Ok(Self {
            window,
            kind,
            surface,
            config,
            context,
            state,
            renderer,
            sprite: None,
            cjk_font_loaded: load_cjk_font,
        })
    }

    pub fn on_window_event(&mut self, event: &WindowEvent) -> bool {
        self.state.on_window_event(&self.window, event).repaint
    }

    pub fn resize(&mut self, gpu: &GpuContext) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&gpu.device, &self.config);
    }

    pub fn render_pet(
        &mut self,
        gpu: &GpuContext,
        sprite_bytes: &'static [u8],
        pet: &Pet,
        call_text: &str,
        now: std::time::Instant,
        fonts: &FontDefinitions,
    ) -> anyhow::Result<()> {
        if self.sprite.is_none() {
            let decoded = image::load_from_memory(sprite_bytes)
                .context("无法读取角色精灵")?
                .into_rgba8();
            let size = [decoded.width() as usize, decoded.height() as usize];
            let color = ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
            self.sprite = Some(self.context.load_texture(
                format!("pet-sprite-{}", pet.variant),
                ImageData::Color(Arc::new(color)),
                TextureOptions::LINEAR,
            ));
        }
        let calling = pet.is_calling(now);
        if calling && !self.cjk_font_loaded {
            self.context.set_fonts(fonts.clone());
            self.cjk_font_loaded = true;
        }
        let texture = self.sprite.as_ref().expect("sprite initialized").clone();
        let frame_index = pet.frame.min(11);
        let column = frame_index % 4;
        let row = frame_index / 4;
        let mut uv_min = pos2(column as f32 / 4.0, row as f32 / 3.0);
        let mut uv_max = pos2((column + 1) as f32 / 4.0, (row + 1) as f32 / 3.0);
        if pet.facing_left {
            std::mem::swap(&mut uv_min.x, &mut uv_max.x);
        }
        self.render(gpu, true, move |root_ui| {
            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(Color32::TRANSPARENT))
                .show(root_ui, |ui| {
                    let available = ui.max_rect();
                    let sprite_rect = Rect::from_min_size(
                        pos2(
                            (available.width() - SPRITE_SIZE) * 0.5,
                            available.bottom() - SPRITE_SIZE - 2.0,
                        ),
                        Vec2::splat(SPRITE_SIZE),
                    );
                    ui.painter().image(
                        texture.id(),
                        sprite_rect,
                        Rect::from_min_max(uv_min, uv_max),
                        Color32::WHITE,
                    );

                    if calling {
                        let font_id = egui::FontId::proportional(17.0);
                        let galley = ui.painter().layout_no_wrap(
                            call_text.to_owned(),
                            font_id,
                            Color32::from_rgb(38, 43, 54),
                        );
                        let bubble_size = galley.size() + vec2(22.0, 14.0);
                        let bubble =
                            Rect::from_center_size(pos2(available.center().x, 22.0), bubble_size);
                        ui.painter().rect_filled(
                            bubble,
                            egui::CornerRadius::same(10),
                            Color32::from_rgba_premultiplied(255, 255, 255, 244),
                        );
                        ui.painter().rect_stroke(
                            bubble,
                            egui::CornerRadius::same(10),
                            egui::Stroke::new(1.0, Color32::from_gray(170)),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            bubble.center(),
                            egui::Align2::CENTER_CENTER,
                            call_text,
                            egui::FontId::proportional(17.0),
                            Color32::from_rgb(38, 43, 54),
                        );
                    }
                });
        })
    }

    pub fn render_settings(
        &mut self,
        gpu: &GpuContext,
        draft: &mut AppSettingsV1,
        displays: &[DisplayInfo],
        validation_error: Option<&str>,
        voice_warning: Option<&str>,
    ) -> anyhow::Result<Option<SettingsAction>> {
        let mut action = None;
        self.render(gpu, false, |root_ui| {
            egui::CentralPanel::default().show(root_ui, |ui| {
                ui.add_space(8.0);
                ui.heading("角落宠物设置");
                ui.add_space(10.0);

                egui::Grid::new("settings-grid")
                    .num_columns(2)
                    .spacing([18.0, 12.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label("叫声内容");
                        ui.text_edit_singleline(&mut draft.call_text);
                        ui.end_row();

                        ui.label("系统语音");
                        ui.checkbox(&mut draft.voice_enabled, "启用朗读");
                        ui.end_row();

                        ui.label("宠物类型");
                        ComboBox::from_id_salt("pet-pack")
                            .selected_text(draft.pet_pack.label())
                            .show_ui(ui, |ui| {
                                for pack in PetPack::ALL {
                                    ui.selectable_value(&mut draft.pet_pack, pack, pack.label());
                                }
                            });
                        ui.end_row();

                        ui.label("目标显示器");
                        let selected_label =
                            select_display(displays, &draft.activity_area.monitor_id)
                                .map(|display| display.label.as_str())
                                .unwrap_or("主显示器");
                        ComboBox::from_id_salt("monitor")
                            .selected_text(selected_label)
                            .show_ui(ui, |ui| {
                                for display in displays {
                                    ui.selectable_value(
                                        &mut draft.activity_area.monitor_id,
                                        display.id.clone(),
                                        &display.label,
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label("活动位置");
                        ComboBox::from_id_salt("corner")
                            .selected_text(draft.activity_area.corner.label())
                            .show_ui(ui, |ui| {
                                for corner in Corner::ALL {
                                    ui.selectable_value(
                                        &mut draft.activity_area.corner,
                                        corner,
                                        corner.label(),
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label("区域宽度");
                        ui.add(
                            Slider::new(&mut draft.activity_area.width, 360..=1200).suffix(" px"),
                        );
                        ui.end_row();

                        ui.label("区域高度");
                        ui.add(
                            Slider::new(&mut draft.activity_area.height, 180..=600).suffix(" px"),
                        );
                        ui.end_row();
                    });

                ui.add_space(12.0);
                ui.label(
                    RichText::new("右键任意宠物或系统托盘图标，可执行叫、隐藏、设置和退出。")
                        .small()
                        .color(Color32::from_gray(95)),
                );
                if let Some(warning) = voice_warning {
                    ui.colored_label(Color32::from_rgb(180, 105, 0), warning);
                }
                if let Some(error) = validation_error {
                    ui.colored_label(Color32::from_rgb(190, 35, 45), error);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("保存").clicked() {
                        action = Some(SettingsAction::Save);
                    }
                    if ui.button("取消").clicked() {
                        action = Some(SettingsAction::Cancel);
                    }
                });
            });
        })?;
        Ok(action)
    }

    fn render(
        &mut self,
        gpu: &GpuContext,
        transparent: bool,
        run_ui: impl FnMut(&mut egui::Ui),
    ) -> anyhow::Result<()> {
        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) => frame,
            CurrentSurfaceTexture::Suboptimal(frame) => {
                self.surface.configure(&gpu.device, &self.config);
                frame
            }
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                self.surface.configure(&gpu.device, &self.config);
                return Ok(());
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(()),
            CurrentSurfaceTexture::Validation => {
                return Err(anyhow!("窗口表面验证失败"));
            }
        };

        let raw_input = self.state.take_egui_input(&self.window);
        let full_output = self.context.run_ui(raw_input, run_ui);
        self.state
            .handle_platform_output(&self.window, full_output.platform_output);
        let paint_jobs = self
            .context
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        for (id, delta) in &full_output.textures_delta.set {
            self.renderer
                .update_texture(&gpu.device, &gpu.queue, *id, delta);
        }

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("corner-pet-egui-encoder"),
            });
        let screen = ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point: full_output.pixels_per_point,
        };
        let user_buffers = self.renderer.update_buffers(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &paint_jobs,
            &screen,
        );
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("corner-pet-egui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(if transparent {
                            wgpu::Color::TRANSPARENT
                        } else {
                            wgpu::Color {
                                r: 0.965,
                                g: 0.965,
                                b: 0.975,
                                a: 1.0,
                            }
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.renderer
                .render(&mut pass.forget_lifetime(), &paint_jobs, &screen);
        }
        gpu.queue
            .submit(user_buffers.into_iter().chain([encoder.finish()]));
        frame.present();

        for id in &full_output.textures_delta.free {
            self.renderer.free_texture(id);
        }
        Ok(())
    }
}

pub fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
        ]
    } else if cfg!(target_os = "windows") {
        &[
            r"C:\Windows\Fonts\simhei.ttf",
            r"C:\Windows\Fonts\msyh.ttc",
            r"C:\Windows\Fonts\simsun.ttc",
        ]
    } else {
        &[
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
    };

    if let Some(bytes) = candidates.iter().find_map(|path| std::fs::read(path).ok()) {
        let name = "system-cjk".to_owned();
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, name.clone());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, name);
    }
    fonts
}
