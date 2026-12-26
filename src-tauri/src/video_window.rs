//! The area inside the app window that mpv draws into.
//!
//! It consists of two nested native windows. mpv fills the inner one. The outer
//! one clips it, so controls can cover the lower edge without rescaling the video.

use serde::Deserialize;
use tauri::{AppHandle, Manager};

/// Position in physical pixels, relative to the app window.
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Height at the lower edge that is left free for the controls.
    pub clip_bottom: u32,
}

impl Bounds {
    fn visible_height(&self) -> u32 {
        self.height.saturating_sub(self.clip_bottom)
    }

    fn is_empty(&self) -> bool {
        self.width == 0 || self.visible_height() == 0
    }
}

pub use platform::VideoWindow;

#[cfg(target_os = "linux")]
mod platform {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::{
        connection::Connection,
        protocol::xproto::{
            ColormapAlloc, ConfigureWindowAux, ConnectionExt, CreateWindowAux, StackMode,
            WindowClass,
        },
        rust_connection::RustConnection,
        wrapper::ConnectionExt as _,
    };

    use super::*;

    pub struct VideoWindow {
        connection: RustConnection,
        outer: u32,
        inner: u32,
    }

    impl VideoWindow {
        pub fn create(app: &AppHandle) -> Result<Self, String> {
            let window = app.get_webview_window("main").ok_or("no app window")?;
            let parent = match window.window_handle().map_err(|e| e.to_string())?.as_raw() {
                RawWindowHandle::Xlib(handle) => handle.window as u32,
                RawWindowHandle::Xcb(handle) => handle.window.get(),
                _ => return Err("embedding needs X11 or XWayland".into()),
            };
            Self::create_in(parent).map_err(|error| error.to_string())
        }

        fn create_in(parent: u32) -> Result<Self, Box<dyn std::error::Error>> {
            let (connection, screen) = x11rb::connect(None)?;
            let screen = &connection.setup().roots[screen];
            let (depth, visual, black) =
                (screen.root_depth, screen.root_visual, screen.black_pixel);
            let colormap = connection.generate_id()?;
            connection.create_colormap(ColormapAlloc::NONE, colormap, screen.root, visual)?;

            // The app window may have an alpha channel. An opaque visual keeps
            // the desktop from shining through the video.
            let style = CreateWindowAux::new()
                .background_pixel(black)
                .border_pixel(black)
                .colormap(colormap);
            let outer = connection.generate_id()?;
            let inner = connection.generate_id()?;
            for (id, parent) in [(outer, parent), (inner, outer)] {
                connection
                    .create_window(
                        depth,
                        id,
                        parent,
                        0,
                        0,
                        1,
                        1,
                        0,
                        WindowClass::INPUT_OUTPUT,
                        visual,
                        &style,
                    )?
                    .check()?;
            }
            connection.map_window(inner)?;
            connection.sync()?;
            Ok(Self {
                connection,
                outer,
                inner,
            })
        }

        /// The id mpv expects for `--wid`.
        pub fn id(&self) -> i64 {
            self.inner.into()
        }

        pub fn set_bounds(&self, bounds: Bounds) {
            if bounds.is_empty() {
                return self.hide();
            }
            let outer = ConfigureWindowAux::new()
                .x(bounds.x)
                .y(bounds.y)
                .width(bounds.width)
                .height(bounds.visible_height())
                .stack_mode(StackMode::ABOVE);
            let inner = ConfigureWindowAux::new()
                .width(bounds.width)
                .height(bounds.height);
            let _ = self.connection.configure_window(self.inner, &inner);
            let _ = self.connection.configure_window(self.outer, &outer);
            let _ = self.connection.map_window(self.outer);
            let _ = self.connection.flush();
        }

        pub fn hide(&self) {
            let _ = self.connection.unmap_window(self.outer);
            let _ = self.connection.flush();
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::{ptr, sync::mpsc};

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::{
        w,
        Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{
                CreateWindowExW, SetWindowPos, ShowWindow, HWND_TOP, SWP_NOACTIVATE,
                SWP_SHOWWINDOW, SW_HIDE, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_VISIBLE,
            },
        },
    };

    use super::*;

    /// Draws a plain black rectangle. Not exported by windows-sys without extra features.
    const SS_BLACKRECT: u32 = 4;

    /// Window handles are stored as integers because raw pointers are not `Send`.
    pub struct VideoWindow {
        outer: isize,
        inner: isize,
    }

    impl VideoWindow {
        pub fn create(app: &AppHandle) -> Result<Self, String> {
            // Windows delivers messages to the creating thread, so this has to be
            // the main thread with its event loop.
            let (sender, receiver) = mpsc::channel();
            let handle = app.clone();
            app.run_on_main_thread(move || {
                let _ = sender.send(Self::create_here(&handle));
            })
            .map_err(|error| error.to_string())?;
            receiver.recv().map_err(|error| error.to_string())?
        }

        fn create_here(app: &AppHandle) -> Result<Self, String> {
            let window = app.get_webview_window("main").ok_or("no app window")?;
            let parent = match window.window_handle().map_err(|e| e.to_string())?.as_raw() {
                RawWindowHandle::Win32(handle) => handle.hwnd.get(),
                _ => return Err("unexpected window type".into()),
            };
            let outer = Self::child(parent, 0)?;
            let inner = Self::child(outer, WS_VISIBLE)?;
            Ok(Self { outer, inner })
        }

        fn child(parent: isize, extra_style: u32) -> Result<isize, String> {
            let style = WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | SS_BLACKRECT | extra_style;
            // SAFETY: `parent` is a live window and all other pointers may be null.
            let window = unsafe {
                CreateWindowExW(
                    0,
                    w!("STATIC"),
                    ptr::null(),
                    style,
                    0,
                    0,
                    1,
                    1,
                    parent as HWND,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null(),
                )
            };
            if window.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(window as isize)
        }

        /// The id mpv expects for `--wid`.
        pub fn id(&self) -> i64 {
            self.inner as i64
        }

        pub fn set_bounds(&self, bounds: Bounds) {
            if bounds.is_empty() {
                return self.hide();
            }
            let (width, height) = (bounds.width as i32, bounds.height as i32);
            let visible = bounds.visible_height() as i32;
            // SAFETY: both windows live as long as the app window.
            unsafe {
                SetWindowPos(
                    self.inner as HWND,
                    HWND_TOP,
                    0,
                    0,
                    width,
                    height,
                    SWP_NOACTIVATE,
                );
                SetWindowPos(
                    self.outer as HWND,
                    HWND_TOP,
                    bounds.x,
                    bounds.y,
                    width,
                    visible,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }

        pub fn hide(&self) {
            // SAFETY: the window lives as long as the app window.
            unsafe { ShowWindow(self.outer as HWND, SW_HIDE) };
        }
    }
}
