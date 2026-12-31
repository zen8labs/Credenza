//! The boot screen: what the user sees while Hub gets ready (ADR-0023).
//!
//! It is a small window of its own, `boot.slint`, that opens in a few milliseconds.
//! Behind it the themes are compiled, the library is scanned, and what earlier lookups
//! found and the first covers are read, so that the main window opens complete.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use hub_core::language::BootTexts;
use hub_core::{ContentKind, Language};
use hub_traits::NavInput;
use slint_interpreter::{Compiler, ComponentHandle, ComponentInstance, Value};

use crate::window::render::shared;
use crate::window::zoom::{self, Display};

/// The longest to wait for a scan. It goes on after that, behind the main window, as a
/// disk that does not answer must not lock the user out.
const LONGEST_SCAN: Duration = Duration::from_secs(20);
/// The longest to wait, once scanned, for cached metadata and covers. Without them the
/// main window only looks unfinished for a moment.
const LONGEST_FINISH: Duration = Duration::from_secs(2);

/// What Hub is doing, in this order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// Compiling the themes.
    Themes,
    /// Scanning the library: the content type whose turn it is.
    Scan(Option<ContentKind>),
    /// Reading what earlier online lookups found.
    Details,
    /// Loading the first covers.
    Artwork,
}

impl Stage {
    fn label(self, texts: &BootTexts) -> &'static str {
        match self {
            Stage::Themes => texts.themes,
            Stage::Scan(kind) => (texts.scan)(kind),
            Stage::Details => texts.details,
            Stage::Artwork => texts.artwork,
        }
    }

    /// How far along Hub is when this begins, from 0 to 1.
    fn progress(self) -> f64 {
        match self {
            Stage::Themes => 0.1,
            Stage::Scan(kind) => 0.4 + 0.08 * kind.map_or(0.0, |kind| f64::from(kind as u8)),
            Stage::Details => 0.8,
            Stage::Artwork => 0.9,
        }
    }
}

/// The boot screen.
pub struct Boot {
    window: ComponentInstance,
    language: Language,
    opened: Instant,
    /// When the scan was seen to be done.
    scanned: Cell<Option<Instant>>,
    skipped: Rc<Cell<bool>>,
}

impl Boot {
    /// Opens the boot screen from the `ui` directory, in `language`. `take_keys` is to have the
    /// keys that are pressed in a window mean something, and to pass that on.
    pub fn open(
        ui: &Path,
        language: Language,
        display: Display,
        take_keys: impl FnOnce(&ComponentInstance, Box<dyn Fn(NavInput)>) -> Result<()>,
    ) -> Result<Self> {
        let window = compile(ui, "boot.slint", "BootWindow")?;
        let skipped = Rc::new(Cell::new(false));
        let skip = skipped.clone();
        take_keys(&window, Box::new(move |nav| press(nav, &skip)))?;
        zoom::on_resized(&window, move |window| {
            zoom::fit(window, display.size);
        })?;
        window.window().set_fullscreen(display.fullscreen);
        let boot = Self {
            window,
            language,
            opened: Instant::now(),
            scanned: Cell::new(None),
            skipped,
        };
        boot.show(Stage::Themes);
        boot.window.show().context("showing the boot screen")?;
        zoom::when_open(&boot.window, move |window| {
            zoom::fit(window, display.size);
        });
        Ok(boot)
    }

    pub fn window(&self) -> &ComponentInstance {
        &self.window
    }

    /// Takes input from a gamepad, which does not go through the window.
    pub fn press(&self, nav: NavInput) {
        press(nav, &self.skipped);
    }

    /// Shows what is being done, and returns whether to go on waiting for it.
    pub fn wait_for(&self, stage: Stage) -> bool {
        self.show(stage);
        if !matches!(stage, Stage::Themes | Stage::Scan(_)) && self.scanned.get().is_none() {
            self.scanned.set(Some(Instant::now()));
        }
        let since_scan = self.scanned.get().map(|scanned| scanned.elapsed());
        !self.skipped.get() && is_worth_waiting(self.opened.elapsed(), since_scan)
    }

    fn show(&self, stage: Stage) {
        self.set("step", shared(stage.label(&self.language.texts().boot)));
        self.set("progress", Value::Number(stage.progress()));
    }

    fn set(&self, name: &str, value: Value) {
        if let Err(error) = self.window.set_property(name, value) {
            tracing::warn!(?error, property = name, "failed to update the boot screen");
        }
    }
}

/// Confirming goes on without waiting, and going back leaves, as on the main window.
fn press(nav: NavInput, skipped: &Cell<bool>) {
    match nav {
        NavInput::Confirm => skipped.set(true),
        NavInput::Back => {
            let _ = slint::quit_event_loop();
        }
        _ => {}
    }
}

/// Whether to go on waiting, `opened` ago and, if the scan is done, `since_scan` later.
fn is_worth_waiting(opened: Duration, since_scan: Option<Duration>) -> bool {
    match since_scan {
        Some(since_scan) => since_scan < LONGEST_FINISH,
        None => opened < LONGEST_SCAN,
    }
}

/// Makes the window called `name` from `file` in the `ui` directory.
pub fn compile(ui: &Path, file: &str, name: &str) -> Result<ComponentInstance> {
    let mut compiler = Compiler::default();
    compiler.set_edition((1, 19));
    let compiled = spin_on::spin_on(compiler.build_from_path(ui.join(file)));
    if compiled.has_errors() {
        let errors: Vec<_> = compiled.diagnostics().map(|e| e.to_string()).collect();
        bail!("{}", errors.join("\n"));
    }
    let window = compiled.component(name);
    let window = window.with_context(|| format!("{file} does not export {name}"))?;
    window.create().with_context(|| format!("creating {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_that_does_not_answer_is_not_waited_for_forever() {
        let seconds = Duration::from_secs;
        assert!(is_worth_waiting(seconds(5), None));
        assert!(!is_worth_waiting(seconds(20), None));
        // However long the scan took, there is time for the rest.
        assert!(is_worth_waiting(seconds(19), Some(seconds(1))));
        assert!(is_worth_waiting(seconds(21), Some(seconds(1))));
        assert!(!is_worth_waiting(seconds(5), Some(seconds(2))));
    }

    #[test]
    fn confirming_skips_and_other_input_does_not() {
        let skipped = Cell::new(false);
        press(NavInput::Down, &skipped);
        assert!(!skipped.get());
        press(NavInput::Confirm, &skipped);
        assert!(skipped.get());
    }

    #[test]
    fn progress_never_goes_back() {
        let scans = ContentKind::ALL.map(|kind| Stage::Scan(Some(kind)));
        let stages = [Stage::Themes, Stage::Scan(None)].into_iter();
        let stages = stages.chain(scans).chain([Stage::Details, Stage::Artwork]);
        let progress: Vec<_> = stages.map(Stage::progress).collect();
        assert!(progress.is_sorted(), "{progress:?}");
        assert!(
            progress
                .iter()
                .all(|progress| (0.0..1.0).contains(progress))
        );
    }
}
