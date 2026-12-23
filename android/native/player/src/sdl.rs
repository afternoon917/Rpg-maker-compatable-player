//! Thin safe layer over the parts of SDL3 the app needs.

use std::ffi::{CStr, CString, c_int, c_void};
use std::marker::PhantomData;
use std::ptr;

use sdl3_sys::everything as ffi;

/// Size of the picture the engine draws.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
pub const SAMPLE_RATE: i32 = 44_100;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Quit,
    KeyDown(String),
    KeyUp(String),
    /// Position in pixels of the 320x240 picture.
    Touch {
        finger: u64,
        x: f32,
        y: f32,
        down: bool,
    },
    TouchEnd {
        finger: u64,
    },
    EnterBackground,
    EnterForeground,
    Resized,
    Other,
}

/// Where the picture sits in the window, in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Placement {
    x: f32,
    y: f32,
    scale: f32,
}

impl Placement {
    /// As large as possible without distortion. Like the original app it is
    /// centered in landscape and at the top in portrait, above the buttons.
    fn new(width: i32, height: i32) -> Self {
        let (width, height) = (width.max(1) as f32, height.max(1) as f32);
        let scale = (width / WIDTH as f32).min(height / HEIGHT as f32);
        Placement {
            x: ((width - WIDTH as f32 * scale) / 2.0).floor(),
            y: 0.0,
            scale,
        }
    }

    fn to_picture(self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.x) / self.scale, (y - self.y) / self.scale)
    }
}

/// Window, picture and sound output. Dropping it shuts SDL down.
pub struct App {
    window: *mut ffi::SDL_Window,
    renderer: *mut ffi::SDL_Renderer,
    texture: *mut ffi::SDL_Texture,
    audio: *mut ffi::SDL_AudioStream,
    pub audio_error: Option<String>,
    // SDL video functions must stay on the thread that created the window.
    _not_send: PhantomData<*mut ()>,
}

fn last_error() -> String {
    // SAFETY: SDL_GetError never returns null; the text is copied at once.
    unsafe { CStr::from_ptr(ffi::SDL_GetError()) }
        .to_string_lossy()
        .into_owned()
}

fn check(ok: bool, what: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("{what}: {}", last_error()))
    }
}

fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', " ")).unwrap_or_default()
}

/// Writes a line to the Android log.
pub fn log(message: &str) {
    let message = c_string(message);
    // SAFETY: the format takes exactly one C string, which outlives the call.
    unsafe { ffi::SDL_Log(c"%s".as_ptr(), message.as_ptr()) };
}

impl App {
    pub fn new(title: &str) -> Result<Self, String> {
        // SAFETY: called on the SDL main thread, before any other SDL function.
        let started = unsafe { ffi::SDL_Init(ffi::SDL_INIT_VIDEO) };
        check(started, "video start-up")?;
        let mut app = App {
            window: ptr::null_mut(),
            renderer: ptr::null_mut(),
            texture: ptr::null_mut(),
            audio: ptr::null_mut(),
            audio_error: None,
            _not_send: PhantomData,
        };
        let title = c_string(title);
        // SAFETY: SDL is running and each pointer is checked before it is used
        // again. `app` releases on every early return whatever exists by then.
        unsafe {
            app.window = ffi::SDL_CreateWindow(
                title.as_ptr(),
                WIDTH as c_int,
                HEIGHT as c_int,
                ffi::SDL_WINDOW_RESIZABLE,
            );
            check(!app.window.is_null(), "window")?;
            app.renderer = ffi::SDL_CreateRenderer(app.window, ptr::null());
            check(!app.renderer.is_null(), "renderer")?;
            ffi::SDL_SetRenderVSync(app.renderer, 1);
            app.texture = ffi::SDL_CreateTexture(
                app.renderer,
                ffi::SDL_PIXELFORMAT_XRGB8888,
                ffi::SDL_TEXTUREACCESS_STREAMING,
                WIDTH as c_int,
                HEIGHT as c_int,
            );
            check(!app.texture.is_null(), "texture")?;
            ffi::SDL_SetTextureScaleMode(app.texture, ffi::SDL_SCALEMODE_NEAREST);
        }
        // A phone without sound output must still be able to play.
        app.audio_error = app.open_audio().err();
        Ok(app)
    }

    fn open_audio(&mut self) -> Result<(), String> {
        let spec = ffi::SDL_AudioSpec {
            format: ffi::SDL_AUDIO_S16,
            channels: 2,
            freq: SAMPLE_RATE,
        };
        // SAFETY: `spec` is only read during the call. Without a callback SDL
        // keeps no pointers from here.
        unsafe {
            check(ffi::SDL_InitSubSystem(ffi::SDL_INIT_AUDIO), "sound")?;
            self.audio = ffi::SDL_OpenAudioDeviceStream(
                ffi::SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK,
                &spec,
                None,
                ptr::null_mut(),
            );
            check(!self.audio.is_null(), "sound device")?;
            check(ffi::SDL_ResumeAudioStreamDevice(self.audio), "sound output")
        }
    }

    /// Queues interleaved stereo samples.
    pub fn play(&mut self, samples: &[i16]) {
        if self.audio.is_null() {
            return;
        }
        let bytes = c_int::try_from(size_of_val(samples)).unwrap_or(0);
        // SAFETY: the stream exists and SDL copies `bytes` bytes of the slice.
        unsafe {
            ffi::SDL_PutAudioStreamData(self.audio, samples.as_ptr().cast::<c_void>(), bytes);
        }
    }

    pub fn poll(&mut self) -> Option<Event> {
        let mut event = ffi::SDL_Event::default();
        // SAFETY: SDL fills `event`. Each union field is read only for the event
        // types it belongs to.
        unsafe {
            if !ffi::SDL_PollEvent(&mut event) {
                return None;
            }
            let kind = event.event_type();
            Some(match kind {
                ffi::SDL_EVENT_QUIT | ffi::SDL_EVENT_TERMINATING => Event::Quit,
                ffi::SDL_EVENT_KEY_DOWN if !event.key.repeat => {
                    Event::KeyDown(key_name(event.key.key))
                }
                ffi::SDL_EVENT_KEY_UP => Event::KeyUp(key_name(event.key.key)),
                ffi::SDL_EVENT_FINGER_DOWN | ffi::SDL_EVENT_FINGER_MOTION => {
                    let (w, h) = self.window_size();
                    let (x, y) = Placement::new(w, h)
                        .to_picture(event.tfinger.x * w as f32, event.tfinger.y * h as f32);
                    Event::Touch {
                        finger: event.tfinger.fingerID.0,
                        x,
                        y,
                        down: kind == ffi::SDL_EVENT_FINGER_DOWN,
                    }
                }
                ffi::SDL_EVENT_FINGER_UP | ffi::SDL_EVENT_FINGER_CANCELED => Event::TouchEnd {
                    finger: event.tfinger.fingerID.0,
                },
                ffi::SDL_EVENT_DID_ENTER_BACKGROUND => Event::EnterBackground,
                ffi::SDL_EVENT_DID_ENTER_FOREGROUND => Event::EnterForeground,
                ffi::SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED => Event::Resized,
                _ => Event::Other,
            })
        }
    }

    /// Size of the window in screen pixels.
    pub fn window_size(&self) -> (i32, i32) {
        let (mut w, mut h) = (0, 0);
        // SAFETY: the window exists and both pointers are valid for writes.
        unsafe { ffi::SDL_GetWindowSizeInPixels(self.window, &mut w, &mut h) };
        (w, h)
    }

    /// Shows a finished picture with lines of text (8x8 letters, ASCII) on top.
    /// Waits for the display.
    pub fn present(
        &mut self,
        pixels: &[u32; WIDTH * HEIGHT],
        text: &[(f32, f32, String)],
    ) -> Result<(), String> {
        let (w, h) = self.window_size();
        let place = Placement::new(w, h);
        let target = ffi::SDL_FRect {
            x: place.x,
            y: place.y,
            w: WIDTH as f32 * place.scale,
            h: HEIGHT as f32 * place.scale,
        };
        // SAFETY: renderer and texture exist, and `pixels` holds exactly
        // HEIGHT rows of WIDTH four-byte pixels.
        unsafe {
            check(
                ffi::SDL_UpdateTexture(
                    self.texture,
                    ptr::null(),
                    pixels.as_ptr().cast::<c_void>(),
                    (WIDTH * size_of::<u32>()) as c_int,
                ),
                "picture upload",
            )?;
            ffi::SDL_SetRenderDrawColor(self.renderer, 0, 0, 0, 255);
            ffi::SDL_RenderClear(self.renderer);
            ffi::SDL_RenderTexture(self.renderer, self.texture, ptr::null(), &target);
            ffi::SDL_SetRenderScale(self.renderer, place.scale, place.scale);
            ffi::SDL_SetRenderDrawColor(self.renderer, 255, 255, 255, 255);
            for (x, y, line) in text {
                let line = c_string(line);
                let (x, y) = (x + place.x / place.scale, y + place.y / place.scale);
                ffi::SDL_RenderDebugText(self.renderer, x, y, line.as_ptr());
            }
            ffi::SDL_SetRenderScale(self.renderer, 1.0, 1.0);
            ffi::SDL_RenderPresent(self.renderer);
        }
        Ok(())
    }
}

/// # Safety
/// SDL must be initialized.
unsafe fn key_name(key: ffi::SDL_Keycode) -> String {
    // SAFETY: SDL_GetKeyName never returns null; the text is copied at once.
    unsafe { CStr::from_ptr(ffi::SDL_GetKeyName(key)) }
        .to_string_lossy()
        .into_owned()
}

impl Drop for App {
    fn drop(&mut self) {
        // SAFETY: every pointer is either null, which SDL ignores, or was created
        // by this object and is not used afterwards.
        unsafe {
            ffi::SDL_DestroyAudioStream(self.audio);
            ffi::SDL_DestroyTexture(self.texture);
            ffi::SDL_DestroyRenderer(self.renderer);
            ffi::SDL_DestroyWindow(self.window);
            ffi::SDL_Quit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_is_centered_in_landscape_and_on_top_in_portrait() {
        let wide = Placement::new(2400, 1080);
        assert_eq!((wide.x, wide.y, wide.scale), (480.0, 0.0, 4.5));
        assert_eq!(wide.to_picture(480.0, 0.0), (0.0, 0.0));
        assert_eq!(wide.to_picture(1920.0, 1080.0), (320.0, 240.0));

        let tall = Placement::new(1080, 2400);
        assert_eq!((tall.x, tall.y, tall.scale), (0.0, 0.0, 3.375));
        assert_eq!(tall.to_picture(1080.0, 810.0), (320.0, 240.0));
    }

    #[test]
    fn a_window_without_size_is_harmless() {
        assert!(Placement::new(0, 0).scale > 0.0);
    }
}
