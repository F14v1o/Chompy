//! The small player of ChompyMusic that floats above other windows.
//!
//! It is a window of its own and only exists while it is turned on and a song
//! is loaded, so it costs nothing otherwise.

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

const LABEL: &str = "overlay";
const RESTING: LogicalSize<f64> = LogicalSize::new(248.0, 56.0);
const EXPANDED: LogicalSize<f64> = LogicalSize::new(284.0, 104.0);
/// Distance to the edges of the screen when it appears for the first time.
const MARGIN: f64 = 24.0;
/// Leaves room for a taskbar.
const MARGIN_BELOW: f64 = 72.0;

/// Upper left corner of the resting player in physical pixels.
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

/// Moves a corner so that the window grows towards the middle of the screen and
/// always covers its smaller self. Otherwise it could leave the pointer behind.
/// Going from the larger to the smaller size with the same screen reverses it.
fn grown(place: Place, small: (i32, i32), large: (i32, i32), screen: Area) -> Place {
    let right = place.x + small.0 / 2 > screen.x + screen.width / 2;
    let below = place.y + small.1 / 2 > screen.y + screen.height / 2;
    Place {
        x: place.x - if right { large.0 - small.0 } else { 0 },
        y: place.y - if below { large.1 - small.1 } else { 0 },
    }
}

fn physical(size: LogicalSize<f64>, scale: f64) -> (i32, i32) {
    let PhysicalSize { width, height } = size.to_physical::<i32>(scale);
    (width, height)
}

/// Where the player rests while it is expanded.
#[derive(Default)]
pub struct Resting(std::sync::Mutex<Option<Place>>);

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

pub fn close(app: &AppHandle) {
    *app.state::<Resting>().0.lock().unwrap() = None;
    if let Some(window) = window(app) {
        let _ = window.destroy();
    }
}

/// Shows the player where it was last, or in the lower right corner.
#[tauri::command]
pub async fn show_overlay(app: AppHandle, place: Option<Place>) -> Result<(), String> {
    show(&app, place).map_err(|error| error.to_string())
}

fn show(app: &AppHandle, place: Option<Place>) -> tauri::Result<()> {
    if let Some(window) = window(app) {
        return window.show();
    }
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("overlay.html".into()))
        .title("ChompyMusic")
        .inner_size(RESTING.width, RESTING.height)
        .decorations(false)
        .transparent(true)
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

    set_size(&window, RESTING)?;

    // A screen may have been removed since the last time.
    let monitors = window.available_monitors()?;
    let known = place.and_then(|place| {
        let on = |monitor: &&Monitor| {
            let (width, height) = physical(RESTING, monitor.scale_factor());
            Area::of(monitor).contains(place.x + width / 2, place.y + height / 2)
        };
        monitors.iter().find(on).map(|_| place)
    });
    let main = app.get_webview_window("main");
    let monitor = main.and_then(|main| main.current_monitor().ok().flatten());
    let corner = monitor.or(monitors.into_iter().next()).map(|monitor| {
        let (scale, area) = (monitor.scale_factor(), Area::of(&monitor));
        let (width, height) = physical(RESTING, scale);
        Place {
            x: area.x + area.width - width - (MARGIN * scale) as i32,
            y: area.y + area.height - height - (MARGIN_BELOW * scale) as i32,
        }
    });
    if let Some(place) = known.or(corner) {
        window.set_position(PhysicalPosition::new(place.x, place.y))?;
    }
    window.show()
}

#[tauri::command]
pub async fn hide_overlay(app: AppHandle) {
    if let Some(window) = window(&app) {
        let _ = window.hide();
    }
}

#[tauri::command]
pub async fn close_overlay(app: AppHandle) {
    close(&app);
}

/// Makes the player larger while the pointer is on it. Returns where it rests.
/// `moved` tells whether it was dragged since the last call.
#[tauri::command]
pub async fn resize_overlay(
    app: AppHandle,
    expanded: bool,
    moved: bool,
) -> Result<Option<Place>, String> {
    resize(&app, expanded, moved).map_err(|error| error.to_string())
}

fn set_size(window: &WebviewWindow, size: LogicalSize<f64>) -> tauri::Result<()> {
    if cfg!(target_os = "linux") {
        window.set_min_size(Some(size))?;
        window.set_max_size(Some(size))?;
    }
    window.set_size(size)
}

fn resize(app: &AppHandle, expanded: bool, moved: bool) -> tauri::Result<Option<Place>> {
    let Some(window) = window(app) else {
        return Ok(None);
    };
    let Some(monitor) = window.current_monitor()? else {
        return Ok(None);
    };
    let scale = window.scale_factor()?;
    let (small, large) = (physical(RESTING, scale), physical(EXPANDED, scale));
    let PhysicalPosition { x, y } = window.outer_position()?;
    let here = Place { x, y };
    let state = app.state::<Resting>();
    let mut resting = state.0.lock().unwrap();
    let (place, size) = if expanded {
        if resting.is_some() {
            return Ok(*resting);
        }
        *resting = Some(here);
        (grown(here, small, large, Area::of(&monitor)), EXPANDED)
    } else {
        let Some(before) = resting.take() else {
            return Ok(Some(here));
        };
        // The position can be wrong for a moment, so it only counts after a drag.
        let place = if moved {
            let expected = grown(before, small, large, Area::of(&monitor));
            Place {
                x: before.x + here.x - expected.x,
                y: before.y + here.y - expected.y,
            }
        } else {
            before
        };
        (place, RESTING)
    };
    set_size(&window, size)?;
    window.set_position(PhysicalPosition::new(place.x, place.y))?;
    Ok(Some(if expanded { here } else { place }))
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
    fn grows_towards_the_middle() {
        let grow = |x, y| grown(Place { x, y }, (248, 56), (284, 104), SCREEN);
        assert_eq!(grow(20, 20), Place { x: 20, y: 20 });
        assert_eq!(grow(1648, 1000), Place { x: 1612, y: 952 });
        assert_eq!(grow(20, 1000), Place { x: 20, y: 952 });
    }

    #[test]
    fn knows_its_screen() {
        assert!(SCREEN.contains(0, 0) && !SCREEN.contains(1920, 0));
        assert!(!SCREEN.contains(-10, 50));
    }
}
