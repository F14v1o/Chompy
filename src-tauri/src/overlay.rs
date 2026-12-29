//! The small player of ChompyMusic that floats above other windows.
//!
//! It is a window of its own and only exists while it is shown, so it costs
//! nothing otherwise. The window never changes its size or place by itself. Only
//! its outline grows under the pointer.
//!
//! It is cut to shape instead of being transparent. With some graphics drivers,
//! WebKitGTK clears transparent windows and then only draws what has changed.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

const LABEL: &str = "overlay";
/// The size under the pointer, which is also the size of the window.
const SIZE: LogicalSize<f64> = LogicalSize::new(284.0, 104.0);
/// The size otherwise, in the middle of the window. The styles have the same.
const RESTING: LogicalSize<f64> = LogicalSize::new(248.0, 56.0);
const RADIUS: f64 = 16.0;
/// Distance to the edges of the screen when it appears for the first time.
const MARGIN: f64 = 6.0;
/// Leaves room for a taskbar.
const MARGIN_BELOW: f64 = 48.0;
/// Some window managers place a window themselves shortly after it appears.
const SETTLE: Duration = Duration::from_millis(150);

/// Upper left corner of the window in physical pixels.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Place {
    x: i32,
    y: i32,
}

/// A part of the desktop in physical pixels.
#[derive(Clone, Copy)]
struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Area {
    fn of(monitor: &Monitor) -> Self {
        let (position, size) = (monitor.position(), monitor.size());
        Self {
            x: position.x,
            y: position.y,
            width: size.width as i32,
            height: size.height as i32,
        }
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

fn physical(size: LogicalSize<f64>, scale: f64) -> (i32, i32) {
    let PhysicalSize { width, height } = size.to_physical::<i32>(scale);
    (width, height)
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

pub fn close(app: &AppHandle) {
    if let Some(window) = window(app) {
        let _ = window.destroy();
    }
}

/// Shows the player where it was last, or in the lower right corner.
#[tauri::command]
pub async fn show_overlay(app: AppHandle, place: Option<Place>) -> Result<(), String> {
    let (window, place) = show(&app, place).map_err(|error| error.to_string())?;
    tokio::time::sleep(SETTLE).await;
    if let Some(place) = place {
        // It may be gone again by now, which is fine.
        let _ = window.set_position(PhysicalPosition::new(place.x, place.y));
    }
    Ok(())
}

fn show(app: &AppHandle, place: Option<Place>) -> tauri::Result<(WebviewWindow, Option<Place>)> {
    let window = match window(app) {
        Some(window) => window,
        None => create(app)?,
    };
    let place = find_place(app, &window, place)?;
    if let Some(place) = place {
        window.set_position(PhysicalPosition::new(place.x, place.y))?;
    }
    window.show()?;
    Ok((window, place))
}

fn create(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("overlay.html".into()));
    // Windows only opens a second view with the same arguments as the first.
    let main = app.config().app.windows.first();
    if let Some(arguments) = main.and_then(|main| main.additional_browser_args.as_ref()) {
        builder = builder.additional_browser_args(arguments);
    }
    let window = builder
        .title("ChompyMusic")
        .inner_size(SIZE.width, SIZE.height)
        .decorations(false)
        .shadow(false)
        // GTK ignores the size of windows that cannot be resized. There, equal
        // limits keep the size instead.
        .resizable(cfg!(target_os = "linux"))
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        // Clicks on it leave the keyboard with the window below.
        .focusable(false)
        .focused(false)
        .visible(false)
        .build()?;

    if cfg!(target_os = "linux") {
        window.set_min_size(Some(SIZE))?;
        window.set_max_size(Some(SIZE))?;
    }
    window.set_size(SIZE)?;
    cut(&window, false)?;
    Ok(window)
}

/// Makes the player larger while the pointer is on it.
#[tauri::command]
pub async fn expand_overlay(app: AppHandle, expanded: bool) -> Result<(), String> {
    window(&app)
        .map_or(Ok(()), |window| cut(&window, expanded))
        .map_err(|error| error.to_string())
}

/// Cuts the window to the outline of the player. Clicks beside it reach what is
/// below.
fn cut(window: &WebviewWindow, expanded: bool) -> tauri::Result<()> {
    let size = if expanded { SIZE } else { RESTING };
    let handle = window.clone();
    window.run_on_main_thread(move || {
        if let Err(error) = set_outline(&handle, size) {
            eprintln!("The floating player could not be cut to shape: {error}");
        }
    })
}

#[cfg(target_os = "linux")]
fn set_outline(window: &WebviewWindow, size: LogicalSize<f64>) -> tauri::Result<()> {
    use gtk::{
        cairo::{RectangleInt, Region},
        prelude::WidgetExt,
    };

    let left = (SIZE.width - size.width) / 2.0;
    let top = (SIZE.height - size.height) / 2.0;
    let rows: Vec<RectangleInt> = (0..size.height as i32)
        .map(|row| {
            let inset = inset(f64::from(row), size.height);
            let width = size.width as i32 - 2 * inset;
            RectangleInt::new(left as i32 + inset, top as i32 + row, width, 1)
        })
        .collect();
    let region = Region::create_rectangles(&rows);
    let window = window.gtk_window()?;
    window.shape_combine_region(Some(&region));
    // The outline only reaches the screen the next time something is drawn.
    window.queue_draw();
    Ok(())
}

/// How far a row of pixels stays away from the sides, for round corners.
#[cfg(any(target_os = "linux", test))]
fn inset(row: f64, height: f64) -> i32 {
    let middle = row + 0.5;
    let from_corner = RADIUS - middle.min(height - middle);
    if from_corner <= 0.0 {
        return 0;
    }
    (RADIUS - (RADIUS * RADIUS - from_corner * from_corner).sqrt()).round() as i32
}

#[cfg(windows)]
fn set_outline(window: &WebviewWindow, size: LogicalSize<f64>) -> tauri::Result<()> {
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};

    let scale = window.scale_factor()?;
    let pixels = |length: f64| (length * scale).round() as i32;
    let left = pixels((SIZE.width - size.width) / 2.0);
    let top = pixels((SIZE.height - size.height) / 2.0);
    let round = pixels(2.0 * RADIUS);
    let handle = window.hwnd()?;
    // SAFETY: The window exists, and it takes over the region.
    unsafe {
        let region = CreateRoundRectRgn(
            left,
            top,
            left + pixels(size.width) + 1,
            top + pixels(size.height) + 1,
            round,
            round,
        );
        SetWindowRgn(handle.0 as _, region, 1);
    }
    Ok(())
}

/// Where it was last, or the lower right corner of the screen with the app.
fn find_place(
    app: &AppHandle,
    window: &WebviewWindow,
    place: Option<Place>,
) -> tauri::Result<Option<Place>> {
    // A screen may have been removed since the last time.
    let monitors = window.available_monitors()?;
    let known = place.and_then(|place| {
        let on = |monitor: &&Monitor| {
            let (width, height) = physical(SIZE, monitor.scale_factor());
            Area::of(monitor).contains(place.x + width / 2, place.y + height / 2)
        };
        monitors.iter().find(on).map(|_| place)
    });
    let main = app.get_webview_window("main");
    let monitor = main.and_then(|main| main.current_monitor().ok().flatten());
    let corner = monitor.or(monitors.into_iter().next()).map(|monitor| {
        let (scale, area) = (monitor.scale_factor(), Area::of(&monitor));
        let (width, height) = physical(SIZE, scale);
        Place {
            x: area.x + area.width - width - (MARGIN * scale) as i32,
            y: area.y + area.height - height - (MARGIN_BELOW * scale) as i32,
        }
    });
    Ok(known.or(corner))
}

#[tauri::command]
pub async fn close_overlay(app: AppHandle) {
    close(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };

    #[test]
    fn rounds_corners() {
        let height = RESTING.height;
        assert!(inset(0.0, height) > 8);
        assert_eq!(inset(0.0, height), inset(height - 1.0, height));
        assert_eq!(inset(RADIUS, height), 0);
    }

    #[test]
    fn knows_its_screen() {
        assert!(SCREEN.contains(0, 0) && !SCREEN.contains(1920, 0));
        assert!(!SCREEN.contains(-10, 50));
    }
}
