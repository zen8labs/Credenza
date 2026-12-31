//! Where all of this is shown, and how (ADR-0096).

use crate::display::{Display, DisplayMode, Displays};

use super::{Action, Row, SettingsPages, SettingsRequest, ViewControl};

impl SettingsPages {
    /// What there is to choose about displays. Nothing if all of it is up to the desktop.
    pub(super) fn display(&self) -> Vec<Row> {
        let Some(displays) = &self.preferences.displays else {
            return Vec::new();
        };
        let texts = &self.texts().settings;
        // In a window it is where the user has it.
        let is_ours = displays.shown.is_some() || self.preferences.fullscreen;
        let display = (is_ours && displays.all.len() > 1).then(|| self.display_row(displays));
        let modes = displays.shown().into_iter().flat_map(|(display, now)| {
            let sizes = Displays::sizes(display);
            let choose = |size| displays.as_size(display, size);
            let size = choices(
                texts.resolution,
                sizes.into_iter().map(|size| (size, choose(size))),
                now.size(),
                |(width, height)| format!("{width} × {height}"),
            );
            let modes = Displays::modes_of(display, now.size());
            let choose = |mode| displays.as_mode(display, mode);
            let refresh = choices(
                texts.refresh_rate,
                modes.into_iter().map(|mode| (mode, choose(mode))),
                now,
                |mode: DisplayMode| (texts.hertz)(mode.refresh),
            );
            let variable = display.is_variable.then(|| {
                let is_on = displays.is_variable();
                let request = SettingsRequest::Display(displays.as_variable(display, !is_on));
                let row = Row::new(texts.variable_refresh_rate, Action::Request(request));
                row.control(ViewControl::Switch(is_on))
            });
            let hdr = display.has_hdr.then(|| {
                let is_on = displays.has_hdr();
                let request = SettingsRequest::Display(displays.as_hdr(display, !is_on));
                let row = Row::new(texts.hdr, Action::Request(request));
                row.control(ViewControl::Switch(is_on))
            });
            [size, refresh].into_iter().chain(variable).chain(hdr)
        });
        display.into_iter().chain(modes).collect()
    }

    fn display_row(&self, displays: &Displays) -> Row {
        let texts = &self.texts().settings;
        let chosen = displays.choice.display.as_ref();
        let row = |label: &str, display: Option<&Display>| {
            let request = SettingsRequest::Display(displays.on(display));
            let is_used = chosen == display.map(|display| &display.id);
            Row::new(label, Action::Finish(request)).chosen(is_used)
        };
        let label = |display: &Display| self.display_name(displays, display);
        let all = displays.all.iter();
        let rows = all.map(|display| row(&label(display), Some(display)));
        let rows = std::iter::once(row(texts.best_display, None)).chain(rows);
        let used = displays.all.iter().find(|it| Some(&it.id) == chosen);
        let used = match (used, chosen) {
            (Some(used), _) => label(used),
            // It is not connected now.
            (None, Some(id)) => id.clone(),
            (None, None) => texts.best_display.into(),
        };
        Row::new(texts.display, Action::Choose(rows.collect())).value(used)
    }

    /// What `display` is called here, so that it can be told from the others.
    fn display_name(&self, displays: &Displays, display: &Display) -> String {
        let name = |display: &Display| match display.is_built_in {
            true => self.texts().settings.built_in_display.to_owned(),
            false => display.name.clone(),
        };
        let own = name(display);
        let same = displays.all.iter().filter(|other| name(other) == own);
        match same.count() {
            0 | 1 => own,
            _ => format!("{own} ({})", display.port),
        }
    }
}

/// A row that opens a list of all these to choose from. It shows the one that is `used`.
fn choices<T: Copy + PartialEq>(
    label: &str,
    all: impl Iterator<Item = (T, crate::display::DisplayRequest)>,
    used: T,
    name: impl Fn(T) -> String,
) -> Row {
    let rows = all.map(|(one, request)| {
        let choose = Action::Finish(SettingsRequest::Display(request));
        Row::new(name(one), choose).chosen(one == used)
    });
    Row::new(label, Action::Choose(rows.collect())).value(name(used))
}
