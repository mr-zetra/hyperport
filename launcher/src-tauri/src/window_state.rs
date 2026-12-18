//! Window geometry belongs beside the launcher config, including in portable mode.
//! Keeps placement off-screen-safe across multi-monitor DPI setups and includes visible WebView2 fallback.
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Window, WindowEvent};

use crate::{Launcher, settings};

const FILE: &str = "launcher-window.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Placement {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

#[derive(Clone, Copy)]
struct WorkArea {
    origin: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
}

impl From<&tauri::Monitor> for WorkArea {
    fn from(m: &tauri::Monitor) -> Self {
        Self {
            origin: m.work_area().position,
            size: m.work_area().size,
            scale: m.scale_factor(),
        }
    }
}

impl Placement {
    fn monitor(self, monitors: impl Iterator<Item = WorkArea>) -> Option<WorkArea> {
        let overlap = |p: i32, len: u32, start: i32, size: u32| {
            let end = i64::from(p) + i64::from(len);
            let limit = i64::from(start) + i64::from(size);
            (end.min(limit) - i64::from(p.max(start))).max(0)
        };
        let (area, monitor) = monitors
            .map(|m| {
                let x = overlap(self.x, self.width, m.origin.x, m.size.width);
                let y = overlap(self.y, self.height, m.origin.y, m.size.height);
                (x * y, m)
            })
            .max_by_key(|(area, _)| *area)?;
        (area > 0).then_some(monitor)
    }

    fn fit(self, monitors: impl Iterator<Item = WorkArea>, minimum: (f64, f64)) -> Option<Self> {
        if self.width < minimum.0 as u32
            || self.height < minimum.1 as u32
            || self.width > u16::MAX.into()
            || self.height > u16::MAX.into()
        {
            return None;
        }
        Some(self.clamp_to(self.monitor(monitors)?, minimum))
    }

    fn clamp_to(self, monitor: WorkArea, minimum: (f64, f64)) -> Self {
        let fit_axis = |pos: i32, size: u32, start: i32, available: u32, min: f64| {
            let size = size
                .max((min * monitor.scale).round() as u32)
                .min(available);
            let end = start.saturating_add_unsigned(available - size);
            (pos.clamp(start, end), size)
        };
        let (x, width) = fit_axis(
            self.x,
            self.width,
            monitor.origin.x,
            monitor.size.width,
            minimum.0,
        );
        let (y, height) = fit_axis(
            self.y,
            self.height,
            monitor.origin.y,
            monitor.size.height,
            minimum.1,
        );
        Self {
            x,
            y,
            width,
            height,
            ..self
        }
    }

    fn maximized_on(mut self, source: Option<WorkArea>, dest: WorkArea) -> Self {
        self.maximized = true;
        if let Some(source) = source {
            if source.origin == dest.origin && source.scale == dest.scale {
                return self;
            }
            let scale = dest.scale / source.scale;
            let translate = |pos: i32, old: i32, new: i32| {
                (f64::from(new) + (f64::from(pos) - f64::from(old)) * scale).round() as i32
            };
            self.x = translate(self.x, source.origin.x, dest.origin.x);
            self.y = translate(self.y, source.origin.y, dest.origin.y);
            self.width = (f64::from(self.width) * scale).round() as u32;
            self.height = (f64::from(self.height) * scale).round() as u32;
        }
        self.clamp_to(dest, (0., 0.))
    }

    fn capture(
        window: &Window,
        previous: Option<Self>,
        moving: bool,
    ) -> tauri::Result<Option<Self>> {
        if window.is_minimized()? {
            return Ok(previous);
        }
        if window.is_maximized()? {
            return Ok(previous.map(|mut p| {
                p.maximized = true;
                if let Ok(Some(current)) = window.current_monitor() {
                    let source = window
                        .available_monitors()
                        .ok()
                        .and_then(|all| p.monitor(all.iter().map(WorkArea::from)));
                    p = p.maximized_on(source, WorkArea::from(&current));
                }
                p
            }));
        }
        let PhysicalPosition { x, y } = window.outer_position()?;
        let PhysicalSize { width, height } = window.inner_size()?;
        if width == 0
            || height == 0
            || (moving && previous.is_some_and(|p| (p.width, p.height) != (width, height)))
        {
            return Ok(previous);
        }
        Ok(Some(Self {
            x,
            y,
            width,
            height,
            maximized: false,
        }))
    }
}

#[derive(Default)]
struct Cache {
    last: Option<Placement>,
    saved: Option<Placement>,
}

impl Cache {
    fn flush(&mut self, base: &Path) -> anyhow::Result<()> {
        if self.last != self.saved
            && let Some(state) = self.last
        {
            settings::atomic_write(&base.join(FILE), &serde_json::to_vec(&state)?)?;
            self.saved = self.last;
        }
        Ok(())
    }
}

pub struct Memory {
    cache: Arc<Mutex<Cache>>,
    changed: mpsc::SyncSender<()>,
}

fn flush(launcher: &Launcher, cache: &Mutex<Cache>) {
    if let Ok(_guard) = launcher.settings_io.lock()
        && let Err(error) = cache.lock().unwrap().flush(&launcher.base)
    {
        eprintln!("Saving launcher window state: {error:#}");
    }
}

fn read_saved(base: &Path) -> Option<Placement> {
    let bytes = fs::read(base.join(FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn build_windows_webview<T, E: std::fmt::Display>(
    mut build: impl FnMut(bool) -> Result<T, E>,
    main_exists: impl FnOnce() -> bool,
) -> Result<T, E> {
    match build(false) {
        Err(error) if !main_exists() => {
            eprintln!("Creating the hidden launcher window failed, retrying visible: {error}");
            build(true)
        }
        result => result,
    }
}

pub fn open(app: &AppHandle, webview_data: PathBuf) -> anyhow::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        return Ok(());
    }
    let launcher = app.state::<Launcher>().inner().clone();
    let base = &launcher.base;
    let config = &app.config().app.windows[0];
    let saved = read_saved(base);
    let restore = saved.and_then(|p| {
        let monitors = app.available_monitors().ok()?;
        p.fit(
            monitors.iter().map(WorkArea::from),
            (
                config.min_width.unwrap_or_default(),
                config.min_height.unwrap_or_default(),
            ),
        )
    });

    let build = |visible| {
        tauri::WebviewWindowBuilder::from_config(app, config)?
            .maximizable(true)
            .fullscreen(false)
            .data_directory(webview_data.clone())
            .visible(visible)
            .build()
    };
    let webview = build_windows_webview(build, || app.get_webview_window("main").is_some())?;
    let window = webview.as_ref().window();
    if let Some(p) = restore {
        let _ = window.set_position(PhysicalPosition::new(p.x, p.y));
        let _ = window.set_size(PhysicalSize::new(p.width, p.height));
        if p.maximized {
            let _ = window.maximize();
        }
    }
    let cache = Arc::new(Mutex::new(Cache {
        last: Placement::capture(&window, restore, false).unwrap_or(restore),
        saved,
    }));
    let (changed, pending) = mpsc::sync_channel(1);
    app.manage(Memory {
        cache: cache.clone(),
        changed,
    });
    std::thread::spawn(move || {
        while pending.recv().is_ok() {
            while pending.recv_timeout(Duration::from_millis(500)).is_ok() {}
            flush(&launcher, &cache);
        }
    });
    window.show()?;
    Ok(())
}

pub fn event(window: &Window, event: &WindowEvent) {
    if window.label() != "main"
        || !matches!(
            event,
            WindowEvent::Moved(_) | WindowEvent::Resized(_) | WindowEvent::CloseRequested { .. }
        )
    {
        return;
    }
    let Some(memory) = window.try_state::<Memory>() else {
        return;
    };
    let previous = memory.cache.lock().unwrap().last;
    if let Ok(current) =
        Placement::capture(window, previous, matches!(event, WindowEvent::Moved(_)))
        && current != previous
    {
        memory.cache.lock().unwrap().last = current;
        let _ = memory.changed.try_send(());
    }
    if matches!(event, WindowEvent::CloseRequested { .. }) {
        flush(&window.state::<Launcher>(), &memory.cache);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(x: i32, width: u32) -> WorkArea {
        WorkArea {
            origin: PhysicalPosition::new(x, 40),
            size: PhysicalSize::new(width, 1000),
            scale: 1.,
        }
    }

    #[test]
    fn hidden_failure_retries_visible_without_duplicate_window() {
        let mut attempts = Vec::new();
        let res = build_windows_webview(
            |visible| {
                attempts.push(visible);
                if visible { Ok(1) } else { Err("hidden failed") }
            },
            || false,
        );
        assert_eq!(res, Ok(1));
        assert_eq!(attempts, vec![false, true]);
    }

    #[test]
    fn offscreen_window_clamps_to_work_area() {
        let saved = Placement {
            x: 9000,
            y: 9000,
            width: 1120,
            height: 740,
            maximized: false,
        };
        assert!(saved.fit([monitor(0, 1920)].into_iter(), (920.0, 620.0)).is_none());
        let overlap = Placement {
            x: 1500,
            y: 40,
            width: 1120,
            height: 740,
            maximized: false,
        };
        let fitted = overlap.fit([monitor(0, 1920)].into_iter(), (920.0, 620.0)).unwrap();
        assert_eq!(fitted.x, 800);
        assert_eq!(fitted.width, 1120);
    }
}
