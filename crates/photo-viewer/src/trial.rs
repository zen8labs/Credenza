//! Trying the viewer without a person at it, as with Hub: `PHOTO_VIEWER_NAV` has what to
//! press, `PHOTO_VIEWER_SNAPSHOT` a file to write the screen to at the end, and
//! `PHOTO_VIEWER_SIZE` the size of the window with `--windowed`.

use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, SharedString, Timer, TimerMode};

use crate::app::App;
use crate::press;

const SCRIPT: &str = "PHOTO_VIEWER_NAV";
const SNAPSHOT: &str = "PHOTO_VIEWER_SNAPSHOT";
const SIZE: &str = "PHOTO_VIEWER_SIZE";

/// How fast it is played.
const STEP_EVERY: Duration = Duration::from_millis(50);
/// How a key is repeated that is held, as systems do it.
const REPEAT_AFTER: Duration = Duration::from_millis(500);
const REPEAT_EVERY: Duration = Duration::from_millis(33);
/// How long a photo may take.
const PATIENCE: Duration = Duration::from_secs(10);

/// Whether there is anything to try. Gamepads are not read then.
pub fn is_on() -> bool {
    [SCRIPT, SNAPSHOT]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
}

/// The size of the window that is asked for, such as `1920x1080`.
pub fn size() -> Option<(u32, u32)> {
    let size = std::env::var(SIZE).ok()?;
    let (width, height) = size.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

/// Presses one thing after the other, each once the photo before is there. `wait:500` waits
/// for so many milliseconds. `key:Left` or `key:m` presses that key, `click:X:Y` clicks there,
/// `wheel:N` turns the wheel up, and `hold:Down:500` holds that key for so many milliseconds.
pub fn play(app: Rc<App>) {
    let script = std::env::var(SCRIPT).unwrap_or_default();
    let steps = script.split(',').map(str::trim);
    let steps = steps.filter(|step| !step.is_empty()).map(String::from);
    let mut steps = steps.collect::<Vec<_>>().into_iter();
    let timer = Rc::new(Timer::default());
    let this = timer.clone();
    let mut since = Instant::now();
    let mut wait = Duration::from_millis(300);
    timer.start(TimerMode::Repeated, STEP_EVERY, move || {
        let waited = since.elapsed();
        if waited < wait || (!app.is_settled() && waited < PATIENCE) {
            return;
        }
        if !app.is_settled() {
            tracing::error!("a photo is missing");
        }
        since = Instant::now();
        wait = Duration::ZERO;
        let Some(step) = steps.next() else {
            this.stop();
            finish(&app);
            return;
        };
        tracing::debug!(step, waited = ?waited, "trying");
        if let Some(time) = step.strip_prefix("wait:") {
            wait = Duration::from_millis(time.parse().unwrap_or(0));
        } else if let Some(press) = press::named(&step) {
            app.press(press);
        } else if use_device(&app, &step).is_none() {
            tracing::warn!(step, "unknown step in {SCRIPT}");
        }
    });
}

/// Has the window believe that a key or the mouse was used.
fn use_device(app: &App, step: &str) -> Option<()> {
    let window = app.window.window();
    let mut parts = step.split(':');
    let what = parts.next()?;
    if what == "hold" {
        let text = key(parts.next()?)?;
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        let window = app.window.as_weak();
        let until = Instant::now() + Duration::from_millis(parts.next()?.parse().ok()?);
        let again = Instant::now() + REPEAT_AFTER;
        let timer = Rc::new(Timer::default());
        let this = timer.clone();
        timer.start(TimerMode::Repeated, REPEAT_EVERY, move || {
            let (Some(window), text) = (window.upgrade(), text.clone()) else {
                return;
            };
            let now = Instant::now();
            if now >= until {
                this.stop();
                window
                    .window()
                    .dispatch_event(WindowEvent::KeyReleased { text });
            } else if now >= again {
                let window = window.window();
                window.dispatch_event(WindowEvent::KeyPressRepeated { text });
            }
        });
        return Some(());
    }
    if what == "key" {
        let text = key(parts.next()?)?;
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(WindowEvent::KeyReleased { text });
        return Some(());
    }
    let mut number = || parts.next()?.parse::<f32>().ok();
    match what {
        "click" => {
            let position = LogicalPosition::new(number()?, number()?);
            let button = PointerEventButton::Left;
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button });
            window.dispatch_event(WindowEvent::PointerReleased { position, button });
        }
        "wheel" => window.dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(100.0, 100.0),
            delta_x: 0.0,
            delta_y: number()? * 60.0,
        }),
        _ => return None,
    }
    Some(())
}

/// What Slint calls a key.
fn key(name: &str) -> Option<SharedString> {
    Some(match name {
        "Left" => Key::LeftArrow.into(),
        "Right" => Key::RightArrow.into(),
        "Up" => Key::UpArrow.into(),
        "Down" => Key::DownArrow.into(),
        "Return" => Key::Return.into(),
        "Escape" => Key::Escape.into(),
        "Home" => Key::Home.into(),
        "End" => Key::End.into(),
        "PageUp" => Key::PageUp.into(),
        "PageDown" => Key::PageDown.into(),
        _ if name.chars().count() == 1 => name.into(),
        _ => return None,
    })
}

/// Writes the screen as Hub does: raw RGBA, and its size in a file beside it. Then, or if
/// that is not asked for, goes on until the user leaves or, with a snapshot, ends.
fn finish(app: &App) {
    let Ok(path) = std::env::var(SNAPSHOT) else {
        return;
    };
    let written = app.window.window().take_snapshot().map(|buffer| {
        let size = format!("{}x{}", buffer.width(), buffer.height());
        std::fs::write(&path, buffer.as_bytes())
            .and_then(|()| std::fs::write(format!("{path}.dims"), size))
    });
    match written {
        Ok(Ok(())) => tracing::info!(path, "snapshot written"),
        Ok(Err(error)) => tracing::error!(%error, "cannot write the snapshot"),
        Err(error) => tracing::error!(%error, "cannot take a snapshot"),
    }
    app.quit();
}
