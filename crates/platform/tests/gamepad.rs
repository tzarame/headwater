//! A gamepad that exists only inside of SDL, on a display that exists only in memory (Xvfb). It goes
//! the whole way through SDL that a real one goes.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use headwater_platform::{Button, Event, Labels, Pad, PadKind, Window};
use sdl3::sys::gamepad::*;
use sdl3::sys::joystick::*;

struct Display(Child);

impl Display {
    /// SDL finds it by the variables of this process.
    fn new() -> Self {
        let mut server = Command::new("Xvfb")
            .args([
                "-displayfd",
                "1",
                "-nolisten",
                "tcp",
                "-screen",
                "0",
                "640x480x24",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("Xvfb is installed, see docs/build.md");
        let mut number = String::new();
        let output = server.stdout.take().unwrap();
        BufReader::new(output).read_line(&mut number).unwrap();
        // SAFETY: the only test of this program has not started any thread.
        unsafe {
            std::env::set_var("DISPLAY", format!(":{}", number.trim()));
            std::env::set_var("SDL_VIDEO_DRIVER", "x11");
            std::env::remove_var("WAYLAND_DISPLAY");
        }
        Self(server)
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Virtual {
    id: SDL_JoystickID,
    pad: *mut SDL_Joystick,
}

impl Virtual {
    fn plug_in((vendor, product): (u16, u16), has_sticks: bool) -> Self {
        let axes = if has_sticks {
            0b11_1111
        } else {
            // Only the triggers.
            0b11_0000
        };
        let description = SDL_VirtualJoystickDesc {
            r#type: SDL_JOYSTICK_TYPE_GAMEPAD.0 as u16,
            vendor_id: vendor,
            product_id: product,
            naxes: 6,
            nbuttons: 15,
            button_mask: 0x7fff,
            axis_mask: axes,
            name: c"Test pad".as_ptr(),
            ..SDL_VirtualJoystickDesc::new()
        };
        // SAFETY: the description lives as long as the call, and the pad until it is unplugged.
        let (id, pad) = unsafe {
            let id = SDL_AttachVirtualJoystick(&description);
            assert!(id.0 != 0, "{}", sdl3::get_error());
            (id, SDL_OpenJoystick(id))
        };
        assert!(!pad.is_null(), "{}", sdl3::get_error());
        let virtual_pad = Self { id, pad };
        // Triggers rest at their end.
        for axis in [
            SDL_GAMEPAD_AXIS_LEFT_TRIGGER,
            SDL_GAMEPAD_AXIS_RIGHT_TRIGGER,
        ] {
            virtual_pad.turn(axis, -1.0);
        }
        virtual_pad
    }

    fn button(&self, button: SDL_GamepadButton, is_down: bool) {
        // SAFETY: the pad is open.
        assert!(unsafe { SDL_SetJoystickVirtualButton(self.pad, button.0, is_down) });
    }

    fn turn(&self, axis: SDL_GamepadAxis, to: f32) {
        let value = (to * f32::from(i16::MAX)) as i16;
        // SAFETY: the pad is open.
        assert!(unsafe { SDL_SetJoystickVirtualAxis(self.pad, axis.0, value) });
    }

    fn unplug(self) {
        // SAFETY: nobody uses it after this.
        assert!(unsafe {
            SDL_CloseJoystick(self.pad);
            SDL_DetachVirtualJoystick(self.id)
        });
    }
}

fn events(window: &mut Window) -> Vec<Event> {
    let mut events = Vec::new();
    // SDL looks at the pad when it is asked for events.
    for _ in 0..3 {
        let input = window.input(Duration::from_millis(5));
        assert_eq!(input.warnings, [""; 0]);
        events.extend(input.events.into_iter().map(|(_, event)| event));
    }
    events.retain(|event| !matches!(event, Event::Move { .. }));
    events
}

#[test]
fn a_gamepad_tells_its_buttons_its_sticks_and_what_is_written_on_it() {
    let _display = Display::new();
    let mut window = Window::open("pad", [320, 240], false).unwrap();
    events(&mut window);
    assert_eq!(window.pad(), None);
    let [press, release] =
        [Event::Press, Event::Release].map(|event| move |pad: Pad| event(Button::Pad(pad)));

    // One like that of an Xbox.
    let pad = Virtual::plug_in((0x045e, 0x028e), true);
    events(&mut window);
    let kind = |labels, has_sticks| Some(PadKind { labels, has_sticks });
    assert_eq!(window.pad(), kind(Labels::Letters, true));
    for (button, expected) in [
        (SDL_GAMEPAD_BUTTON_SOUTH, Pad::South),
        (SDL_GAMEPAD_BUTTON_NORTH, Pad::North),
        (SDL_GAMEPAD_BUTTON_DPAD_LEFT, Pad::Left),
        (SDL_GAMEPAD_BUTTON_LEFT_SHOULDER, Pad::L1),
        (SDL_GAMEPAD_BUTTON_START, Pad::Start),
        (SDL_GAMEPAD_BUTTON_BACK, Pad::Select),
    ] {
        pad.button(button, true);
        assert_eq!(events(&mut window), [press(expected)]);
        pad.button(button, false);
        assert_eq!(events(&mut window), [release(expected)]);
    }
    pad.turn(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 1.0);
    assert_eq!(events(&mut window), [press(Pad::R2)]);
    pad.turn(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, -1.0);
    assert_eq!(events(&mut window), [release(Pad::R2)]);

    let stick = |is_left, to| Event::Stick { is_left, to };
    pad.turn(SDL_GAMEPAD_AXIS_LEFTX, 0.1);
    assert_eq!(events(&mut window), [], "it only trembles");
    pad.turn(SDL_GAMEPAD_AXIS_LEFTY, 1.0);
    let seen = events(&mut window);
    assert_eq!(seen[0], press(Pad::StickDown));
    assert!(matches!(seen[1], Event::Stick { is_left: true, to: [x, y] } if x < 0.2 && y > 0.98));
    pad.turn(SDL_GAMEPAD_AXIS_LEFTY, 0.0);
    let back = [release(Pad::StickDown), stick(true, [0.0; 2])];
    assert_eq!(events(&mut window), back);
    pad.turn(SDL_GAMEPAD_AXIS_RIGHTX, -1.0);
    assert_eq!(events(&mut window), [stick(false, [-1.0, 0.0])]);
    // Whoever loses it does not run on: SDL itself brings the stick back.
    pad.unplug();
    assert_eq!(events(&mut window), [stick(false, [0.0; 2]), Event::Leave]);
    assert_eq!(window.pad(), None);

    // Of Nintendo and Sony, and one without sticks, that is unplugged before anybody uses it.
    for (id, labels) in [
        ((0x057e, 0x2009), Labels::Swapped),
        ((0x054c, 0x0ce6), Labels::Shapes),
    ] {
        let pad = Virtual::plug_in(id, false);
        events(&mut window);
        assert_eq!(window.pad(), kind(labels, false));
        pad.unplug();
        assert_eq!(events(&mut window), []);
    }
}
