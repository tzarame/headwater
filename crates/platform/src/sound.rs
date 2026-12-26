use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Arc, Mutex, PoisonError};

use sdl3::Sdl;
use sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};

/// Frames handed over at once.
const PIECE: usize = 512;

/// Asks a function for sound for as long as it exists. The function runs on a thread of its own and
/// must never wait there.
pub struct SoundOutput {
    /// Closed when it is dropped.
    stream: Box<dyn Pause>,
    driver: &'static str,
    crash: Crash,
}

/// Why the function has panicked. It cannot leave its thread, which belongs to C.
type Crash = Arc<Mutex<Option<Box<dyn Any + Send>>>>;

trait Pause {
    fn hold(&self, is_on: bool) -> Result<(), sdl3::Error>;
}

impl<F: AudioCallback<f32>> Pause for AudioStreamWithCallback<F> {
    fn hold(&self, is_on: bool) -> Result<(), sdl3::Error> {
        if is_on { self.pause() } else { self.resume() }
    }
}

struct Filler<F> {
    /// `None` after a crash.
    fill: Option<F>,
    crash: Crash,
    frames: [[f32; 2]; PIECE],
}

impl<F: FnMut(&mut [[f32; 2]]) + Send + 'static> AudioCallback<f32> for Filler<F> {
    fn callback(&mut self, stream: &mut AudioStream, wanted: i32) {
        let mut left = usize::try_from(wanted).unwrap_or_default().div_ceil(2);
        while left > 0 {
            let frames = &mut self.frames[..left.min(PIECE)];
            if let Some(fill) = &mut self.fill
                && let Err(reason) = catch_unwind(AssertUnwindSafe(|| fill(frames)))
            {
                self.fill = None;
                *self.crash.lock().unwrap_or_else(PoisonError::into_inner) = Some(reason);
            }
            if self.fill.is_none() {
                frames.fill([0.0; 2]);
            }
            // It can only fail if there is no memory. Nobody could be told about it here.
            let _ = stream.put_data_f32(frames.as_flattened());
            left -= frames.len();
        }
    }
}

impl SoundOutput {
    /// Plays through whatever the system uses, also when that changes later. `fill` gives the next
    /// frames, left and right from -1 to 1, `rate` of them in a second.
    pub(crate) fn open(
        sdl: &Sdl,
        rate: u32,
        fill: impl FnMut(&mut [[f32; 2]]) + Send + 'static,
    ) -> Result<Self, String> {
        let fail = |error: sdl3::Error| format!("there is no sound output: {error}");
        let audio = sdl.audio().map_err(fail)?;
        let spec = AudioSpec {
            freq: Some(rate as i32),
            channels: Some(2),
            format: Some(AudioFormat::f32_sys()),
        };
        let crash = Crash::default();
        let filler = Filler {
            fill: Some(fill),
            crash: crash.clone(),
            frames: [[0.0; 2]; PIECE],
        };
        let device = audio.default_playback_device();
        let stream: AudioStreamWithCallback<_> = device
            .open_playback_stream_with_callback(&spec, filler)
            .map_err(fail)?;
        stream.resume().map_err(fail)?;
        Ok(Self {
            stream: Box::new(stream),
            driver: audio.current_audio_driver(),
            crash,
        })
    }

    /// While it is paused nobody asks for sound: all of it goes on later from the same place.
    pub fn pause(&self, is_on: bool) -> Result<(), String> {
        let fail = |error: sdl3::Error| format!("the sound output does not obey: {error}");
        self.stream.hold(is_on).map_err(fail)
    }

    /// Goes on with the crash of the function if it has panicked: silence alone would explain nothing.
    pub fn check(&self) {
        let mut crash = self.crash.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(reason) = crash.take() {
            drop(crash);
            resume_unwind(reason);
        }
    }

    /// How the system gets the sound, for example `pipewire`.
    pub fn driver(&self) -> &str {
        self.driver
    }
}

impl Drop for SoundOutput {
    /// `sdl3` lets go of the function before it closes the stream, and the thread of SDL would still call
    /// it in between. That thread holds the lock that a pause has to get, so it is done with it then.
    fn drop(&mut self) {
        let _ = self.stream.hold(true);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread::sleep;
    use std::time::Duration;

    use super::SoundOutput;

    /// It takes a while until it is gone, and tells when that begins.
    struct Slow(Arc<AtomicBool>);

    impl Drop for Slow {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
            sleep(Duration::from_millis(200));
        }
    }

    #[test]
    fn nobody_asks_for_sound_when_the_function_is_gone() {
        assert!(sdl3::hint::set("SDL_AUDIO_DRIVER", "dummy"));
        let sdl = sdl3::init().unwrap();
        let is_gone = Arc::new(AtomicBool::new(false));
        let calls = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
        // The first one goes first, and the others are still there then.
        let own = (Slow(is_gone.clone()), is_gone, calls.clone());
        let output = SoundOutput::open(&sdl, 44_100, move |_| {
            let (_, is_gone, calls) = &own;
            calls[usize::from(is_gone.load(Ordering::SeqCst))].fetch_add(1, Ordering::SeqCst);
        });
        let output = output.unwrap();
        while calls[0].load(Ordering::SeqCst) < 3 {
            sleep(Duration::from_millis(5));
        }
        drop(output);
        assert_eq!(calls[1].load(Ordering::SeqCst), 0);
    }
}
