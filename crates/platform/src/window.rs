use std::ffi::CStr;
use std::path::PathBuf;
use std::time::Duration;

use ash::vk;
use sdl3::event::{Event as SdlEvent, WindowEvent};
use sdl3::keyboard::{Keycode, Mod};
use sdl3::mouse::{MouseButton, MouseWheelDirection};
use sdl3::video::WindowFlags;
use sdl3::{EventPump, Sdl};

use crate::buttons::Button;
use crate::pads::{PadKind, Pads};
use crate::sound::SoundOutput;

/// What the user did since the last call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Input {
    /// The window was closed.
    pub quit: bool,
    /// Everything else with its time, see [`Window::now`].
    pub events: Vec<(Duration, Event)>,
    /// The user has switched full screen on or off with a key. It takes the system a moment.
    pub fullscreen: Option<bool>,
    /// A file or folder that was dropped on the window.
    pub dropped: Option<PathBuf>,
    /// What the user asked for and did not get.
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Press(Button),
    Release(Button),
    /// The window lost the focus, or the user the gamepad: nothing counts as held any more.
    Leave,
    /// The mouse moved: how far to the right and down, and where in the picture it is now, in pixels.
    /// It stays where it is while the window holds it.
    Move {
        by: [f32; 2],
        to: [f32; 2],
    },
    /// A letter was typed, see [`Window::set_typing`].
    Letter(char),
    /// A stick of a gamepad is there now: to the right and down, no farther than 1 from its middle.
    Stick {
        is_left: bool,
        to: [f32; 2],
    },
}

fn mouse_button(button: MouseButton) -> Option<Button> {
    let number = match button {
        MouseButton::Left => 1,
        MouseButton::Right => 2,
        MouseButton::Middle => 3,
        MouseButton::X1 => 4,
        MouseButton::X2 => 5,
        MouseButton::Unknown => return None,
    };
    Some(Button::Mouse(number))
}

/// Year, month, day, hour and minute where the user is, for seconds since 1970.
pub fn local_time(seconds: u64) -> Option<[i32; 5]> {
    let nanoseconds = i64::try_from(seconds).ok()?.checked_mul(1_000_000_000)?;
    let mut date = sdl3::sys::time::SDL_DateTime::default();
    // SAFETY: only writes the date.
    let is_known = unsafe { sdl3::sys::time::SDL_TimeToDateTime(nanoseconds, &mut date, true) };
    is_known.then_some([date.year, date.month, date.day, date.hour, date.minute])
}

/// The first language that the system prefers.
pub fn system_language() -> Option<String> {
    let mut count = 0;
    // SAFETY: the list is read before it is freed, and its texts belong to it.
    unsafe {
        let list = sdl3::sys::locale::SDL_GetPreferredLocales(&mut count);
        if list.is_null() {
            return None;
        }
        let text = |text: *const std::ffi::c_char| {
            (!text.is_null()).then(|| CStr::from_ptr(text).to_string_lossy().into_owned())
        };
        let first = (count > 0).then(|| {
            let country = text((**list).country).unwrap_or_default();
            Some(format!("{}_{country}", text((**list).language)?))
        });
        sdl3::sys::stdinc::SDL_free(list.cast());
        first?
    }
}

/// The window of the engine with everything that is typed and clicked in it.
///
/// While the window has the focus it can hold the mouse, so that the view can turn without an end.
pub struct Window {
    window: sdl3::video::Window,
    events: EventPump,
    sdl: Sdl,
    has_focus: bool,
    wants_mouse: bool,
    is_typing: bool,
    pads: Pads,
    /// Told with the next input.
    warnings: Vec<String>,
}

impl Window {
    /// The size is in units, see [`Self::units`], and counts once the window leaves full screen.
    pub fn open(
        title: &str,
        [width, height]: [u32; 2],
        is_fullscreen: bool,
    ) -> Result<Self, String> {
        let sdl = sdl3::init().map_err(|error| format!("SDL does not start: {error}"))?;
        let video = sdl.video().map_err(|error| {
            format!(
                "there is no display to open a window on: {error}. A picture can be saved to a \
                 file without one, see --help"
            )
        })?;
        // Otherwise a missing driver would look like a problem with the window.
        video.vulkan_load_library_default().map_err(|error| {
            format!(
                "Vulkan cannot be used: {error}. Install the driver of your graphics card and \
                 the Vulkan loader"
            )
        })?;
        let mut window = video.window(title, width, height);
        let window = window.position_centered().resizable();
        let window = window.high_pixel_density().vulkan();
        if is_fullscreen {
            window.fullscreen();
        }
        let window = window
            .build()
            .map_err(|error| format!("the window does not open: {error}"))?;
        let events = sdl
            .event_pump()
            .map_err(|error| format!("the window gets no input: {error}"))?;
        let (pads, reason) = Pads::new(&sdl);
        Ok(Self {
            window,
            events,
            sdl,
            has_focus: false,
            wants_mouse: false,
            is_typing: false,
            pads,
            warnings: reason.into_iter().collect(),
        })
    }

    pub fn set_title(&mut self, title: &str) -> Result<(), String> {
        self.window
            .set_title(title)
            .map_err(|error| format!("cannot change the title of the window: {error}"))
    }

    /// Vulkan extensions needed to draw into the window.
    pub fn vulkan_extensions(&self) -> Result<Vec<String>, String> {
        self.window
            .vulkan_instance_extensions()
            .map_err(|error| format!("Vulkan cannot draw into this window: {error}"))
    }

    /// The caller destroys the surface before the instance and the window.
    pub fn create_surface(&self, instance: vk::Instance) -> Result<vk::SurfaceKHR, String> {
        // SAFETY: the caller passes a living instance.
        unsafe { self.window.vulkan_create_surface(instance) }
            .map_err(|error| format!("Vulkan cannot draw into this window: {error}"))
    }

    /// In pixels, which can be smaller than the units of the window system.
    pub fn size(&self) -> [u32; 2] {
        self.window.size_in_pixels().into()
    }

    /// In units of the window system. With a scaled desktop there are several pixels in one, so only
    /// this stays the same when the window goes to another screen or is opened again.
    pub fn units(&self) -> [u32; 2] {
        self.window.size().into()
    }

    /// Whether drawing would be in vain.
    pub fn is_hidden(&self) -> bool {
        // Wayland does not tell that a window is minimized, only that nobody sees it.
        let flags = WindowFlags::from(self.window.window_flags());
        flags.intersects(WindowFlags::MINIMIZED | WindowFlags::OCCLUDED) || self.size().contains(&0)
    }

    /// What shows the window, for example `wayland` or `x11`.
    pub fn driver(&self) -> &'static str {
        self.window.subsystem().current_video_driver()
    }

    /// Lets the system know that the program is alive while it is busy. What the user does meanwhile
    /// comes with the next input.
    pub fn sign(&mut self) {
        self.events.pump_events();
    }

    pub fn has_focus(&self) -> bool {
        self.has_focus
    }

    pub fn set_fullscreen(&mut self, is_on: bool) -> Result<(), String> {
        self.window
            .set_fullscreen(is_on)
            .map_err(|error| format!("cannot change to or from full screen: {error}"))
    }

    pub fn is_fullscreen(&self) -> bool {
        self.window.fullscreen_state() != sdl3::video::FullscreenType::Off
    }

    /// Asks for another size in pixels. See [`Self::units`] for what it is there.
    pub fn set_size(&mut self, size: [u32; 2]) -> Result<[u32; 2], String> {
        let units = size.map(|side| (side as f32 / self.density()).round() as u32);
        self.window
            .set_size(units[0], units[1])
            .map_err(|error| format!("cannot change the size of the window: {error}"))?;
        Ok(units)
    }

    /// Pixels in a unit of the window system.
    fn density(&self) -> f32 {
        let density = self.window.size_in_pixels().0 as f32 / self.window.size().0 as f32;
        if density.is_finite() && density > 0.0 {
            density
        } else {
            1.0
        }
    }

    /// Whether the mouse only turns the view, as long as the window has the focus. Otherwise it is a
    /// pointer.
    pub fn hold_mouse(&mut self, is_held: bool) {
        if std::mem::replace(&mut self.wants_mouse, is_held) != is_held {
            self.take_mouse();
        }
    }

    /// Whether letters are told, too. A computer without a keyboard may show one on the screen then.
    pub fn set_typing(&mut self, is_typing: bool) {
        if std::mem::replace(&mut self.is_typing, is_typing) != is_typing {
            let input = self.window.subsystem().text_input();
            if is_typing {
                input.start(&self.window);
            } else {
                input.stop(&self.window);
            }
        }
    }

    /// `None` if no gamepad is there.
    pub fn pad(&self) -> Option<PadKind> {
        self.pads.kind()
    }

    pub fn show_pointer(&self, is_shown: bool) {
        self.sdl.mouse().show_cursor(is_shown);
    }

    fn take_mouse(&mut self) {
        let is_held = self.has_focus && self.wants_mouse;
        let mouse = self.sdl.mouse();
        mouse.set_relative_mouse_mode(&self.window, is_held);
        if is_held && !mouse.relative_mouse_mode(&self.window) {
            let reason = sdl3::get_error();
            self.warnings.push(format!(
                "the window cannot hold the mouse, the view stops turning at its edge: {reason}"
            ));
        }
    }

    /// Starts to play what `fill` gives, see [`SoundOutput`]. An error is no reason to stop.
    pub fn play(
        &self,
        rate: u32,
        fill: impl FnMut(&mut [[f32; 2]]) + Send + 'static,
    ) -> Result<SoundOutput, String> {
        SoundOutput::open(&self.sdl, rate, fill)
    }

    /// The time on the clock that actions are marked with.
    pub fn now(&self) -> Duration {
        // SAFETY: only reads a clock.
        Duration::from_nanos(unsafe { sdl3::sys::timer::SDL_GetTicksNS() })
    }

    /// Takes in what has happened. Waits up to `patience` if nothing has.
    pub fn input(&mut self, patience: Duration) -> Input {
        let mut input = Input {
            warnings: std::mem::take(&mut self.warnings),
            ..Input::default()
        };
        let first = if patience.is_zero() {
            None
        } else {
            self.events.wait_event_timeout(patience)
        };
        let events: Vec<_> = first.into_iter().chain(self.events.poll_iter()).collect();
        for event in events {
            self.take_in(event, &mut input);
        }
        input
    }

    fn take_in(&mut self, event: SdlEvent, input: &mut Input) {
        let time = Duration::from_nanos(event.get_timestamp());
        let mut add = |event| input.events.push((time, event));
        match event {
            // Also comes when the only window is closed.
            SdlEvent::Quit { .. } => input.quit = true,
            SdlEvent::Window { win_event, .. } => match win_event {
                WindowEvent::FocusGained => self.focus(true),
                WindowEvent::FocusLost => {
                    self.focus(false);
                    add(Event::Leave);
                }
                _ => {}
            },
            SdlEvent::KeyDown {
                keycode,
                scancode,
                keymod,
                repeat: false,
                ..
            } => {
                let has_alt = keymod.intersects(Mod::LALTMOD | Mod::RALTMOD);
                if keycode == Some(Keycode::F11) || (keycode == Some(Keycode::Return) && has_alt) {
                    let is_on = !self.is_fullscreen();
                    match self.set_fullscreen(is_on) {
                        Ok(()) => input.fullscreen = Some(is_on),
                        Err(reason) => input.warnings.push(reason),
                    }
                } else if self.has_focus
                    && let Some(place) = scancode
                {
                    add(Event::Press(Button::Key(place)));
                }
            }
            SdlEvent::KeyUp {
                scancode: Some(place),
                ..
            } => add(Event::Release(Button::Key(place))),
            SdlEvent::TextInput { text, .. } if self.has_focus => {
                text.chars().map(Event::Letter).for_each(add);
            }
            // SDL moves on to another output by itself, now or when there is one again.
            SdlEvent::AudioDeviceRemoved {
                iscapture: false, ..
            } => input.warnings.push(
                "a sound output is gone, the game goes on with another one or in silence"
                    .to_owned(),
            ),
            SdlEvent::MouseMotion {
                x, y, xrel, yrel, ..
            } if self.has_focus => {
                let to = [x, y].map(|place| place * self.density());
                add(Event::Move {
                    by: [xrel, yrel],
                    to,
                });
            }
            SdlEvent::MouseButtonDown { mouse_btn, .. } if self.has_focus => {
                if let Some(button) = mouse_button(mouse_btn) {
                    add(Event::Press(button));
                }
            }
            SdlEvent::MouseButtonUp { mouse_btn, .. } => {
                if let Some(button) = mouse_button(mouse_btn) {
                    add(Event::Release(button));
                }
            }
            SdlEvent::MouseWheel { y, direction, .. } if self.has_focus && y != 0.0 => {
                let is_flipped = direction == MouseWheelDirection::Flipped;
                turned(if is_flipped { -y } else { y }).for_each(add);
            }
            SdlEvent::GamepadAdded { which, .. } => {
                input.warnings.extend(self.pads.add(which).err());
            }
            SdlEvent::JoyDeviceAdded { which, .. } => {
                input.warnings.extend(self.pads.stranger(which));
            }
            SdlEvent::GamepadRemoved { which, .. } => {
                if self.pads.remove(which) {
                    add(Event::Leave);
                }
            }
            SdlEvent::GamepadButtonDown { which, button, .. } => {
                self.pads
                    .press(which, button, true)
                    .into_iter()
                    .for_each(add);
            }
            SdlEvent::GamepadButtonUp { which, button, .. } => {
                self.pads
                    .press(which, button, false)
                    .into_iter()
                    .for_each(add);
            }
            SdlEvent::GamepadAxisMotion { which, axis, .. } => {
                self.pads.turn(which, axis).into_iter().for_each(add);
            }
            SdlEvent::DropFile { filename, .. } => input.dropped = Some(filename.into()),
            _ => {}
        }
    }

    fn focus(&mut self, has_focus: bool) {
        self.has_focus = has_focus;
        self.take_mouse();
    }
}

/// What the wheel does that has turned so far. Nobody can hold it, so each step is a press and its release.
fn turned(steps: f32) -> impl Iterator<Item = Event> {
    let button = if steps < 0.0 {
        Button::WheelDown
    } else {
        Button::WheelUp
    };
    // A touchpad turns by parts of a step.
    let count = steps.abs().ceil().min(100.0) as usize;
    (0..count).flat_map(move |_| [Event::Press(button), Event::Release(button)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_is_never_held() {
        let up = [Button::WheelUp].map(|own| [Event::Press(own), Event::Release(own)]);
        assert!(turned(0.2).eq(up[0]));
        assert!(turned(2.0).eq([up[0], up[0]].concat()));
        let down = Button::WheelDown;
        assert!(turned(-1.0).eq([Event::Press(down), Event::Release(down)]));
        assert_eq!(turned(f32::INFINITY).count(), 200);
    }
}
