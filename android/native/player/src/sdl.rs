//! Thin safe layer over the parts of SDL3 the app needs, see `src/platform/sdl/sdl3_ui.cpp`.

use std::ffi::{CStr, CString, c_int, c_void};
use std::io::{self, Read, Seek, SeekFrom};
use std::marker::PhantomData;
use std::ptr::{self, NonNull};
use std::time::Duration;

use easyrpg::app::devices::Devices;
use easyrpg::app::layout;
use easyrpg::engine::player_settings::{Scaling, VideoSettings};
use easyrpg::files::{Packed, Stream};
use easyrpg::gfx::bitmap::Bitmap;
use easyrpg::gfx::rect::Rect;
use easyrpg::sound::speaker::Speaker;
use sdl3_sys::everything as ffi;

use crate::keys;

/// Size of a new window that is not the whole screen
const WIDTH: c_int = 640;
const HEIGHT: c_int = 480;

/// What the main loop has to know. Everything else is in [`Devices`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Quit,
    FocusLost,
    FocusGained,
    EnterForeground,
    ToggleFullscreen,
    Other,
}

/// Window with a picture. Dropping it shuts SDL down.
pub struct Screen {
    window: *mut ffi::SDL_Window,
    renderer: *mut ffi::SDL_Renderer,
    texture: *mut ffi::SDL_Texture,
    texture_size: (i32, i32),
    /// `viewport`: where the last picture was shown
    place: Rect,
    is_fullscreen: bool,
    /// Android has thrown away everything that belongs to the renderer.
    is_lost: bool,
    /// Showing a picture waits for the display.
    pub is_synchronized: bool,
    /// What the settings wanted when `is_synchronized` was set
    wants_vsync: bool,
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

/// The loudspeaker of the phone, see `src/platform/sdl/sdl3_audio.cpp`. Dropping it ends the sound.
pub struct Loudspeaker {
    stream: NonNull<ffi::SDL_AudioStream>,
    /// SDL gives it to [`play_sound`], which runs in a thread of its own.
    player: NonNull<SoundPlayer>,
}

struct SoundPlayer {
    speaker: Speaker,
    samples: Vec<i16>,
}

impl Loudspeaker {
    /// Frames in a second, as the original asks for them. SDL changes them for the device.
    const RATE: u32 = 44100;

    pub fn new() -> Result<(Self, Speaker), String> {
        // SAFETY: this may be called at any time.
        let started = unsafe { ffi::SDL_InitSubSystem(ffi::SDL_INIT_AUDIO) };
        check(started, "Couldn't init audio")?;
        let speaker = Speaker::new(Self::RATE);
        let player = Box::new(SoundPlayer {
            speaker: speaker.clone(),
            samples: Vec::new(),
        });
        let player = NonNull::from(Box::leak(player));
        let spec = ffi::SDL_AudioSpec {
            format: ffi::SDL_AUDIO_S16,
            channels: 2,
            freq: Self::RATE as c_int,
        };
        // SAFETY: `player` stays valid until the stream is gone, see the drop.
        let stream = unsafe {
            let device = ffi::SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK;
            let player = player.as_ptr().cast();
            ffi::SDL_OpenAudioDeviceStream(device, &spec, Some(play_sound), player)
        };
        let Some(stream) = NonNull::new(stream) else {
            let error = last_error();
            // SAFETY: it comes from `Box::leak`, and nobody has it without a stream.
            drop(unsafe { Box::from_raw(player.as_ptr()) });
            return Err(format!("Couldn't open audio: {error}"));
        };
        let loudspeaker = Self { stream, player };
        // SAFETY: the stream is open.
        let started = unsafe { ffi::SDL_ResumeAudioStreamDevice(stream.as_ptr()) };
        check(started, "Couldn't start audio")?;
        Ok((loudspeaker, speaker))
    }
}

impl Drop for Loudspeaker {
    fn drop(&mut self) {
        // SAFETY: both were made in `new` and are not used afterwards. SDL waits here until
        // `play_sound` has returned and does not call it again.
        unsafe {
            ffi::SDL_DestroyAudioStream(self.stream.as_ptr());
            drop(Box::from_raw(self.player.as_ptr()));
        }
    }
}

/// `sdl_audio_callback`: SDL needs `size` more bytes.
unsafe extern "C" fn play_sound(
    player: *mut c_void,
    stream: *mut ffi::SDL_AudioStream,
    size: c_int,
    _total: c_int,
) {
    // SAFETY: it is the one of `Loudspeaker::new`, and SDL locks the stream, so only one call
    // runs at a time.
    let player = unsafe { &mut *player.cast::<SoundPlayer>() };
    let frames = usize::try_from(size).unwrap_or(0).div_ceil(4);
    if frames == 0 {
        return;
    }
    player.samples.resize(frames * 2, 0);
    player.speaker.play(&mut player.samples);
    let samples = player.samples.as_slice();
    // SAFETY: SDL copies the samples. If it cannot, some of the sound is missing.
    unsafe {
        let size = size_of_val(samples) as c_int;
        ffi::SDL_PutAudioStreamData(stream, samples.as_ptr().cast(), size);
    }
}

/// Writes a line to the log of the system.
pub fn log(message: &str) {
    let message = c_string(message);
    // SAFETY: the format takes exactly one C string, which outlives the call.
    unsafe { ffi::SDL_Log(c"%s".as_ptr(), message.as_ptr()) };
}

/// An open file of SDL
#[derive(Debug)]
struct Asset(NonNull<ffi::SDL_IOStream>);

// SAFETY: a file may be used in any thread, only not in two at once. Nobody else has the pointer.
unsafe impl Send for Asset {}

/// Opens a file. On Android a path without a slash in front is that of an asset in the APK.
pub fn open_file(path: &str) -> Option<Stream> {
    let path = CString::new(path).ok()?;
    // SAFETY: both are C strings that outlive the call.
    let file = unsafe { ffi::SDL_IOFromFile(path.as_ptr(), c"rb".as_ptr()) };
    Some(Stream::from_app(Asset(NonNull::new(file)?)))
}

impl Packed for Asset {}

impl Read for Asset {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let (file, size) = (self.0.as_ptr(), buffer.len());
        // SAFETY: the file is open until the drop, and SDL writes at most `size` bytes.
        let count = unsafe { ffi::SDL_ReadIO(file, buffer.as_mut_ptr().cast(), size) };
        // SAFETY: as above
        let status = unsafe { ffi::SDL_GetIOStatus(file) };
        if count == 0 && status == ffi::SDL_IO_STATUS_ERROR {
            return Err(io::Error::other(last_error()));
        }
        Ok(count)
    }
}

impl Seek for Asset {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let (offset, start) = match position {
            SeekFrom::Start(offset) => {
                let offset = i64::try_from(offset).map_err(io::Error::other)?;
                (offset, ffi::SDL_IO_SEEK_SET)
            }
            SeekFrom::Current(offset) => (offset, ffi::SDL_IO_SEEK_CUR),
            SeekFrom::End(offset) => (offset, ffi::SDL_IO_SEEK_END),
        };
        // SAFETY: the file is open until the drop.
        let position = unsafe { ffi::SDL_SeekIO(self.0.as_ptr(), offset, start) };
        u64::try_from(position).map_err(|_| io::Error::other(last_error()))
    }
}

impl Drop for Asset {
    fn drop(&mut self) {
        // SAFETY: it was open until now.
        unsafe { ffi::SDL_CloseIO(self.0.as_ptr()) };
    }
}

impl Screen {
    pub fn new(title: &str, config: &VideoSettings) -> Result<Self, String> {
        // SAFETY: called on the SDL main thread, before any other SDL function.
        let started = unsafe { ffi::SDL_Init(ffi::SDL_INIT_VIDEO) };
        check(started, "video start-up")?;
        let mut screen = Self {
            window: ptr::null_mut(),
            renderer: ptr::null_mut(),
            texture: ptr::null_mut(),
            texture_size: (0, 0),
            place: Rect::new(0, 0, 0, 0),
            is_fullscreen: false,
            is_lost: false,
            is_synchronized: false,
            wants_vsync: false,
            _not_send: PhantomData,
        };
        let title = c_string(title);
        let flags = ffi::SDL_WINDOW_RESIZABLE | ffi::SDL_WINDOW_HIGH_PIXEL_DENSITY;
        // SAFETY: SDL is running, and `screen` releases the window if something fails.
        unsafe {
            // Playing with a game pad is not possible then, everything else is
            if !ffi::SDL_InitSubSystem(ffi::SDL_INIT_GAMEPAD) {
                log(&format!("no game pads: {}", last_error()));
            }
            screen.window = ffi::SDL_CreateWindow(title.as_ptr(), WIDTH, HEIGHT, flags);
        }
        check(!screen.window.is_null(), "window")?;
        screen.create_renderer(config)?;
        Ok(screen)
    }

    fn create_renderer(&mut self, config: &VideoSettings) -> Result<(), String> {
        // SAFETY: the window exists. The old pointers are null, which SDL ignores, or were
        // created here, and are replaced at once.
        unsafe {
            ffi::SDL_DestroyTexture(self.texture);
            self.texture = ptr::null_mut();
            self.texture_size = (0, 0);
            ffi::SDL_DestroyRenderer(self.renderer);
            self.renderer = ffi::SDL_CreateRenderer(self.window, ptr::null());
            check(!self.renderer.is_null(), "renderer")?;
            self.is_lost = false;
            self.set_vsync(config.vsync);
            // Black until the first picture is there
            ffi::SDL_RenderClear(self.renderer);
            ffi::SDL_RenderPresent(self.renderer);
        }
        Ok(())
    }

    fn set_vsync(&mut self, vsync: bool) {
        self.wants_vsync = vsync;
        // SAFETY: the renderer exists.
        let done = unsafe { ffi::SDL_SetRenderVSync(self.renderer, c_int::from(vsync)) };
        self.is_synchronized = vsync && done;
    }

    fn create_texture(&mut self, width: i32, height: i32) -> Result<(), String> {
        // SAFETY: the renderer exists, and the old texture is null or was created here.
        unsafe {
            ffi::SDL_DestroyTexture(self.texture);
            self.texture = ffi::SDL_CreateTexture(
                self.renderer,
                // 0xXXRRGGBB in a u32, the format of the engine
                ffi::SDL_PIXELFORMAT_XRGB8888,
                ffi::SDL_TEXTUREACCESS_STREAMING,
                width,
                height,
            );
        }
        self.texture_size = (width, height);
        check(!self.texture.is_null(), "texture")
    }

    /// `UpdateDisplay`: shows a finished picture. With `is_synchronized` it waits for the
    /// display.
    pub fn show(&mut self, picture: &Bitmap, config: &VideoSettings) -> Result<(), String> {
        if self.is_lost {
            self.create_renderer(config)?;
        }
        if self.wants_vsync != config.vsync {
            self.set_vsync(config.vsync);
        }
        let size = (picture.width(), picture.height());
        if self.texture_size != size {
            self.create_texture(size.0, size.1)?;
        }
        let at_top = cfg!(target_os = "android");
        let place = layout::place_picture(self.size(), size, config, at_top);
        self.place = place;
        let viewport = ffi::SDL_Rect {
            x: place.x,
            y: place.y,
            w: place.width,
            h: place.height,
        };
        let mode = match config.scaling {
            Scaling::Bilinear => ffi::SDL_SCALEMODE_PIXELART,
            Scaling::Nearest | Scaling::Integer => ffi::SDL_SCALEMODE_NEAREST,
        };
        let pitch = size.0 * size_of::<u32>() as c_int;
        // SAFETY: window, renderer and texture exist, and the picture has `size.1` rows of
        // `pitch` bytes. An error means that nothing is shown, for example because the window
        // is gone for the moment.
        unsafe {
            if self.is_fullscreen != config.fullscreen {
                self.is_fullscreen = config.fullscreen;
                ffi::SDL_SetWindowFullscreen(self.window, config.fullscreen);
            }
            let pixels = picture.pixels().as_ptr().cast::<c_void>();
            ffi::SDL_SetTextureScaleMode(self.texture, mode);
            ffi::SDL_UpdateTexture(self.texture, ptr::null(), pixels, pitch);
            ffi::SDL_SetRenderViewport(self.renderer, &viewport);
            ffi::SDL_RenderClear(self.renderer);
            ffi::SDL_RenderTexture(self.renderer, self.texture, ptr::null(), ptr::null());
            ffi::SDL_RenderPresent(self.renderer);
        }
        Ok(())
    }

    /// Size of the window in pixels of the screen
    fn size(&self) -> (i32, i32) {
        let (mut width, mut height) = (0, 0);
        // SAFETY: the window exists and both pointers are valid for writes.
        unsafe { ffi::SDL_GetWindowSizeInPixels(self.window, &mut width, &mut height) };
        (width, height)
    }

    /// The next event if there is one
    pub fn poll(&mut self, devices: &mut Devices, now: Duration) -> Option<Event> {
        let mut event = ffi::SDL_Event::default();
        // SAFETY: SDL fills `event`.
        let is_new = unsafe { ffi::SDL_PollEvent(&mut event) };
        is_new.then(|| self.translate(&event, devices, now))
    }

    /// Sleeps until something happens. The devices do not matter meanwhile.
    pub fn wait(&mut self) -> Event {
        let mut event = ffi::SDL_Event::default();
        // SAFETY: SDL fills `event`.
        if !unsafe { ffi::SDL_WaitEvent(&mut event) } {
            // It cannot tell when to go on
            return Event::FocusGained;
        }
        self.translate(&event, &mut Devices::default(), Duration::ZERO)
    }

    fn translate(&mut self, event: &ffi::SDL_Event, devices: &mut Devices, now: Duration) -> Event {
        if event.event_type() == ffi::SDL_EVENT_RENDER_DEVICE_RESET {
            self.is_lost = true;
        }
        if event.event_type() == ffi::SDL_EVENT_MOUSE_MOTION {
            // SAFETY: SDL has filled this field for the type of the event.
            let motion = unsafe { event.motion };
            self.move_mouse((motion.x, motion.y), devices);
        }
        translate(event, devices, now)
    }

    /// `ProcessMouseMotionEvent`. SDL also makes these events when the first finger touches
    /// the screen and while it moves.
    fn move_mouse(&self, (x, y): (f32, f32), devices: &mut Devices) {
        // SAFETY: the window exists.
        let density = unsafe { ffi::SDL_GetWindowPixelDensity(self.window) };
        let position = (x * density, y * density);
        if let Some(mouse) = layout::position_in_picture(position, self.place, self.texture_size) {
            devices.mouse = mouse;
        }
    }
}

/// `ProcessEvent`
fn translate(event: &ffi::SDL_Event, devices: &mut Devices, now: Duration) -> Event {
    // SAFETY: SDL has filled the field of the union that belongs to the type of the event, and
    // only that one is read. The game pad functions get ids that SDL has just told.
    unsafe {
        match event.event_type() {
            ffi::SDL_EVENT_QUIT | ffi::SDL_EVENT_TERMINATING => return Event::Quit,
            ffi::SDL_EVENT_WINDOW_FOCUS_LOST => return Event::FocusLost,
            ffi::SDL_EVENT_WINDOW_FOCUS_GAINED => return Event::FocusGained,
            ffi::SDL_EVENT_DID_ENTER_FOREGROUND => return Event::EnterForeground,
            ffi::SDL_EVENT_KEY_DOWN if event.key.repeat => {}
            ffi::SDL_EVENT_KEY_DOWN | ffi::SDL_EVENT_KEY_UP => {
                let key = event.key;
                if key.down && key.r#mod & ffi::SDL_KMOD_ALT != 0 {
                    match key.scancode {
                        ffi::SDL_SCANCODE_F4 => return Event::Quit,
                        ffi::SDL_SCANCODE_RETURN | ffi::SDL_SCANCODE_KP_ENTER => {
                            return Event::ToggleFullscreen;
                        }
                        _ => {}
                    }
                }
                if let Some(name) = keys::of_keyboard(key.scancode) {
                    devices.keys.set(name, key.down);
                }
            }
            ffi::SDL_EVENT_FINGER_DOWN => devices.finger_down(event.tfinger.fingerID.0, now),
            ffi::SDL_EVENT_FINGER_UP | ffi::SDL_EVENT_FINGER_CANCELED => {
                devices.finger_up(event.tfinger.fingerID.0, now);
            }
            ffi::SDL_EVENT_GAMEPAD_ADDED => {
                ffi::SDL_OpenGamepad(event.gdevice.which);
            }
            ffi::SDL_EVENT_GAMEPAD_REMOVED => {
                ffi::SDL_CloseGamepad(ffi::SDL_GetGamepadFromID(event.gdevice.which));
            }
            ffi::SDL_EVENT_GAMEPAD_BUTTON_DOWN | ffi::SDL_EVENT_GAMEPAD_BUTTON_UP => {
                let button = ffi::SDL_GamepadButton(event.gbutton.button.into());
                if let Some(name) = keys::of_gamepad(button) {
                    devices.keys.set(name, event.gbutton.down);
                }
            }
            ffi::SDL_EVENT_GAMEPAD_AXIS_MOTION => {
                let value = f32::from(event.gaxis.value) / 32768.0;
                match ffi::SDL_GamepadAxis(event.gaxis.axis.into()) {
                    ffi::SDL_GAMEPAD_AXIS_LEFTX => devices.left_stick.x = value,
                    ffi::SDL_GAMEPAD_AXIS_LEFTY => devices.left_stick.y = value,
                    ffi::SDL_GAMEPAD_AXIS_RIGHTX => devices.right_stick.x = value,
                    ffi::SDL_GAMEPAD_AXIS_RIGHTY => devices.right_stick.y = value,
                    ffi::SDL_GAMEPAD_AXIS_LEFT_TRIGGER => devices.left_trigger = value,
                    ffi::SDL_GAMEPAD_AXIS_RIGHT_TRIGGER => devices.right_trigger = value,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Event::Other
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: every pointer is either null, which SDL ignores, or was created
        // by this object and is not used afterwards.
        unsafe {
            ffi::SDL_DestroyTexture(self.texture);
            ffi::SDL_DestroyRenderer(self.renderer);
            ffi::SDL_DestroyWindow(self.window);
            ffi::SDL_Quit();
        }
    }
}
