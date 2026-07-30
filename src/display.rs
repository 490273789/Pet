use std::collections::HashMap;

use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event_loop::ActiveEventLoop,
    monitor::MonitorHandle,
};

use crate::config::{ActivityArea, Corner};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct DisplayInfo {
    pub id: String,
    pub label: String,
    pub work_area: WorkRect,
    pub scale_factor: f64,
    pub primary: bool,
}

impl DisplayInfo {
    pub fn activity_rect(&self, area: &ActivityArea) -> WorkRect {
        activity_rect(self.work_area, self.scale_factor, area)
    }
}

pub fn activity_rect(work: WorkRect, scale: f64, area: &ActivityArea) -> WorkRect {
    let requested_width = ((area.width as f64) * scale).round().max(1.0) as u32;
    let requested_height = ((area.height as f64) * scale).round().max(1.0) as u32;
    let width = requested_width.min(work.width);
    let height = requested_height.min(work.height);

    let right = work
        .x
        .saturating_add(work.width.saturating_sub(width) as i32);
    let bottom = work
        .y
        .saturating_add(work.height.saturating_sub(height) as i32);

    let (x, y) = match area.corner {
        Corner::TopLeft => (work.x, work.y),
        Corner::TopRight => (right, work.y),
        Corner::BottomLeft => (work.x, bottom),
        Corner::BottomRight => (right, bottom),
    };

    WorkRect {
        x,
        y,
        width,
        height,
    }
}

pub fn collect_displays(event_loop: &ActiveEventLoop) -> Vec<DisplayInfo> {
    let monitors: Vec<MonitorHandle> = event_loop.available_monitors().collect();
    let primary = event_loop.primary_monitor();
    let insets = platform_insets(&monitors);

    monitors
        .into_iter()
        .enumerate()
        .map(|(index, monitor)| {
            let position = monitor.position();
            let size = monitor.size();
            let scale = monitor.scale_factor();
            let name = monitor
                .name()
                .unwrap_or_else(|| format!("显示器 {}", index + 1));
            let inset = insets.get(&name).copied().unwrap_or_default();
            let work_area = inset.apply(position, size, scale);
            let is_primary = primary.as_ref().is_some_and(|candidate| {
                candidate.position() == position && candidate.size() == size
            });
            let id = format!(
                "{}|{},{}|{}x{}",
                name, position.x, position.y, size.width, size.height
            );
            DisplayInfo {
                id,
                label: if is_primary {
                    format!("{name}（主显示器）")
                } else {
                    name
                },
                work_area,
                scale_factor: scale,
                primary: is_primary,
            }
        })
        .collect()
}

pub fn select_display<'a>(displays: &'a [DisplayInfo], saved_id: &str) -> Option<&'a DisplayInfo> {
    displays
        .iter()
        .find(|display| display.id == saved_id)
        .or_else(|| displays.iter().find(|display| display.primary))
        .or_else(|| displays.first())
}

#[derive(Debug, Clone, Copy, Default)]
struct Insets {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Insets {
    fn apply(
        self,
        position: PhysicalPosition<i32>,
        size: PhysicalSize<u32>,
        scale: f64,
    ) -> WorkRect {
        let left = (self.left * scale).round().max(0.0) as u32;
        let top = (self.top * scale).round().max(0.0) as u32;
        let right = (self.right * scale).round().max(0.0) as u32;
        let bottom = (self.bottom * scale).round().max(0.0) as u32;
        WorkRect {
            x: position.x.saturating_add(left as i32),
            y: position.y.saturating_add(top as i32),
            width: size.width.saturating_sub(left.saturating_add(right)),
            height: size.height.saturating_sub(top.saturating_add(bottom)),
        }
    }
}

#[cfg(target_os = "macos")]
fn platform_insets(_monitors: &[MonitorHandle]) -> HashMap<String, Insets> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSScreen;

    let mut result = HashMap::new();
    let Some(mtm) = MainThreadMarker::new() else {
        return result;
    };
    for screen in NSScreen::screens(mtm).iter() {
        let frame = screen.frame();
        let visible = screen.visibleFrame();
        let left = visible.origin.x - frame.origin.x;
        let bottom = visible.origin.y - frame.origin.y;
        let right = frame.size.width - left - visible.size.width;
        let top = frame.size.height - bottom - visible.size.height;
        result.insert(
            screen.localizedName().to_string(),
            Insets {
                left,
                top,
                right,
                bottom,
            },
        );
    }
    result
}

#[cfg(target_os = "windows")]
fn platform_insets(monitors: &[MonitorHandle]) -> HashMap<String, Insets> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows::{
        Win32::{
            Foundation::{LPARAM, RECT},
            Graphics::Gdi::{
                EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
            },
        },
        core::BOOL,
    };

    unsafe extern "system" fn callback(
        monitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        // SAFETY: `data` is the non-null pointer to `native` supplied below and
        // remains alive for the synchronous duration of EnumDisplayMonitors.
        let output = unsafe { &mut *(data.0 as *mut Vec<(String, RECT, RECT)>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: Windows supplied `monitor`; `info` has the required size and
        // is valid for writes during this call.
        if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo as *mut MONITORINFO) }.as_bool()
        {
            let length = info
                .szDevice
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(info.szDevice.len());
            let name = OsString::from_wide(&info.szDevice[..length])
                .to_string_lossy()
                .into_owned();
            output.push((name, info.monitorInfo.rcMonitor, info.monitorInfo.rcWork));
        }
        BOOL(1)
    }

    let mut native = Vec::<(String, RECT, RECT)>::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            LPARAM((&mut native as *mut Vec<(String, RECT, RECT)>) as isize),
        );
    }

    let known_names: Vec<String> = monitors.iter().filter_map(MonitorHandle::name).collect();
    native
        .into_iter()
        .filter_map(|(name, full, work)| {
            let key = known_names
                .iter()
                .find(|candidate| candidate.as_str() == name)
                .cloned()
                .unwrap_or(name);
            let monitor = monitors.iter().find(|monitor| {
                monitor
                    .name()
                    .as_ref()
                    .is_some_and(|candidate| candidate == &key)
            })?;
            let scale = monitor.scale_factor();
            Some((
                key,
                Insets {
                    left: (work.left - full.left) as f64 / scale,
                    top: (work.top - full.top) as f64 / scale,
                    right: (full.right - work.right) as f64 / scale,
                    bottom: (full.bottom - work.bottom) as f64 / scale,
                },
            ))
        })
        .collect()
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn platform_insets(_monitors: &[MonitorHandle]) -> HashMap<String, Insets> {
    HashMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(corner: Corner) -> ActivityArea {
        ActivityArea {
            monitor_id: "test".into(),
            corner,
            width: 400,
            height: 200,
        }
    }

    #[test]
    fn anchors_all_four_corners() {
        let work = WorkRect {
            x: -1920,
            y: 40,
            width: 1920,
            height: 1040,
        };
        assert_eq!(
            activity_rect(work, 1.0, &area(Corner::TopLeft)),
            WorkRect {
                x: -1920,
                y: 40,
                width: 400,
                height: 200
            }
        );
        assert_eq!(activity_rect(work, 1.0, &area(Corner::TopRight)).x, -400);
        assert_eq!(activity_rect(work, 1.0, &area(Corner::BottomLeft)).y, 880);
        assert_eq!(
            activity_rect(work, 1.0, &area(Corner::BottomRight)),
            WorkRect {
                x: -400,
                y: 880,
                width: 400,
                height: 200
            }
        );
    }

    #[test]
    fn applies_scale_and_clamps_to_work_area() {
        let work = WorkRect {
            x: 0,
            y: 0,
            width: 800,
            height: 500,
        };
        let mut requested = area(Corner::BottomRight);
        requested.width = 600;
        requested.height = 400;
        assert_eq!(
            activity_rect(work, 2.0, &requested),
            WorkRect {
                x: 0,
                y: 0,
                width: 800,
                height: 500
            }
        );
    }

    #[test]
    fn missing_display_falls_back_to_primary() {
        let displays = vec![
            DisplayInfo {
                id: "secondary".into(),
                label: "Secondary".into(),
                work_area: WorkRect {
                    x: -100,
                    y: 0,
                    width: 100,
                    height: 100,
                },
                scale_factor: 1.0,
                primary: false,
            },
            DisplayInfo {
                id: "primary".into(),
                label: "Primary".into(),
                work_area: WorkRect {
                    x: 0,
                    y: 0,
                    width: 100,
                    height: 100,
                },
                scale_factor: 1.0,
                primary: true,
            },
        ];
        assert_eq!(select_display(&displays, "missing").unwrap().id, "primary");
    }
}
