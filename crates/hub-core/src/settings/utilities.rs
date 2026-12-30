//! Programs that are of use beside the content: the browser and the file explorer.

use crate::asking::Ending;
use crate::browser::Browser;
use crate::drivers::DriverRequest;
use crate::hardware::PartState;
use crate::system_update::{UpdateRequest, UpdateState};

use super::{Action, Page, Row, SettingsPages, SettingsRequest};

impl SettingsPages {
    /// What there is to open.
    pub(super) fn utilities(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let browser = self.preferences.browser.map(|browser| {
            let (request, value) = match browser {
                Browser::Ready => (SettingsRequest::OpenBrowser, String::new()),
                Browser::NotInstalled => {
                    let value = self.texts().player.not_there;
                    (SettingsRequest::InstallBrowser, value.into())
                }
                Browser::Installing(percent) => {
                    let value = (self.texts().player.installing)(percent);
                    (SettingsRequest::Refresh, value)
                }
            };
            Row::new(texts.browser, Action::Request(request)).value(value)
        });
        let files = Row::new(texts.files, Action::Request(SettingsRequest::OpenFiles));
        let remove = self.has_browser().then(|| {
            let open = Action::Open(Page::RemoveBrowser);
            Row::new(texts.remove_browser, open)
        });
        let drives = self.preferences.drives.iter().map(|drive| {
            let (request, value) = match drive.is_leaving {
                false => (SettingsRequest::TakeOut(drive.id.clone()), ""),
                true => (SettingsRequest::Refresh, texts.drive_leaving),
            };
            let label = (texts.take_out)(&drive.name);
            Row::new(label, Action::Request(request)).value(value)
        });
        let hardware = &self.preferences.hardware;
        let lacking = hardware
            .iter()
            .filter(|part| part.state != PartState::Works);
        let hardware = (!hardware.is_empty()).then(|| {
            let value = match lacking.count() {
                0 => String::new(),
                count => (texts.lacking)(count),
            };
            Row::new(texts.hardware, Action::Open(Page::Hardware)).value(value)
        });
        let rows = browser.into_iter().chain([files]).chain(drives);
        let rows = rows.chain(hardware).chain(self.system_update());
        rows.chain(remove).collect()
    }

    /// The newer system: looked for, then installed, then started. And the one before it.
    fn system_update(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let Some(update) = &self.preferences.system_update else {
            return Vec::new();
        };
        let ask = SettingsRequest::UpdateSystem;
        let request = match &update.state {
            UpdateState::Unknown | UpdateState::Newest | UpdateState::Failed(_) => {
                ask(UpdateRequest::Look)
            }
            UpdateState::Found { .. } => ask(UpdateRequest::Install),
            UpdateState::Looking | UpdateState::Downloading(_) | UpdateState::Installing(_) => {
                SettingsRequest::Refresh
            }
            UpdateState::Ready => SettingsRequest::EndComputer(Ending::Restart),
        };
        let value = (texts.update_state)(&update.state);
        let row = Row::new(texts.update_system, Action::Request(request)).value(value);
        let back = Row::new(texts.go_back, Action::Open(Page::GoBack));
        let back = self.has_earlier_system().then_some(back);
        [row].into_iter().chain(back).collect()
    }

    /// Whether there is a system to go back to. While another one is made or waits, that is the one which runs now.
    pub(super) fn has_earlier_system(&self) -> bool {
        let update = self.preferences.system_update.as_ref();
        update.is_some_and(|update| {
            let is_settled = matches!(
                update.state,
                UpdateState::Unknown
                    | UpdateState::Newest
                    | UpdateState::Failed(_)
                    | UpdateState::Found { .. }
            );
            update.has_earlier && is_settled
        })
    }

    /// Whether to have the system from before the last update.
    pub(super) fn go_back(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let request = SettingsRequest::UpdateSystem(UpdateRequest::GoBack);
        vec![Row::new(texts.go_back_now, Action::Request(request))]
    }

    /// What there is, and what is wrong with it if anything is.
    pub(super) fn hardware(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let rows = self.preferences.hardware.iter().map(|part| {
            let state = (texts.part_state)(part.state);
            let words = [state, &*part.name].into_iter();
            let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
            Row::new((texts.part)(part.kind), Action::Nothing).value(words.join(" · "))
        });
        let records = self.preferences.drivers.records.map(|records| {
            let state = (texts.records)(records);
            Row::new(texts.recording, Action::Nothing).value(state)
        });
        let locked_out = self.preferences.drivers.is_locked_out;
        let locked_out = locked_out
            .then(|| Row::new(texts.drivers, Action::Nothing).value(texts.drivers_locked_out));
        let drivers = self.drivers_row().into_iter().chain(locked_out);
        rows.chain(records).chain(drivers).collect()
    }

    /// The drivers that are missing, or how far installing them is.
    pub(super) fn drivers_row(&self) -> Option<Row> {
        let texts = &self.texts().settings;
        let drivers = &self.preferences.drivers;
        if drivers.missing.is_empty() {
            return None;
        }
        let state = self.preferences.system_update.as_ref();
        let state = state.map_or(&UpdateState::Unknown, |update| &update.state);
        let request = match state {
            UpdateState::Ready => SettingsRequest::EndComputer(Ending::Restart),
            state if state.is_under_way() => SettingsRequest::Refresh,
            _ => SettingsRequest::Drivers(DriverRequest::Ask),
        };
        let has_failed = drivers.is_asked_for && matches!(state, UpdateState::Failed(_));
        let value = match state.is_under_way() || has_failed {
            true => (texts.update_state)(state),
            false => (texts.drivers_missing)(drivers.size()),
        };
        Some(Row::new(texts.drivers, Action::Request(request)).value(value))
    }

    /// Whether there is a browser to open or to remove.
    pub(super) fn has_browser(&self) -> bool {
        self.preferences.browser == Some(Browser::Ready)
    }

    /// The choice there is when removing the browser.
    pub(super) fn remove_browser(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let remove = |label: &str, with_data| {
            let request = SettingsRequest::RemoveBrowser { with_data };
            Row::new(label, Action::Request(request))
        };
        vec![
            remove(texts.keep_browsing, false),
            remove(texts.delete_browsing, true),
        ]
    }
}
