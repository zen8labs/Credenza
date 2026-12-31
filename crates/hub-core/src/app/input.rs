//! What an input does, by what has focus.

use hub_traits::{NavInput, Target as Pick, Way};

use crate::asking::{
    About, BiosQuestion, BiosStage, Ending, INSTALL, KEEP, LEAVE, RESTART, RESTART_NOW, SIGN_IN,
    TURN_OFF,
};
use crate::cues::Place;
use crate::display::DisplayRequest;
use crate::drivers::DriverRequest;
use crate::edits::Target;
use crate::layout::ViewType;
use crate::music::MusicAction;
use crate::network::NetworkRequest;
use crate::query::Query;
use crate::settings::{Files, Outcome, SettingsRequest};
use crate::text::initial;
use crate::view::{ViewJump, Zone};

use super::cards::CardRef;
use super::{AppState, Card, Effect, OpenList, Tab, TabPlace};

impl AppState {
    /// Applies one navigation input, updating state and returning any
    /// [`Effect`] the orchestrator must carry out.
    pub fn handle_input(&mut self, input: NavInput) -> Option<Effect> {
        if let Some(playing) = &mut self.playing {
            return playing.handle(input).then_some(Effect::Stop);
        }
        self.jump = None;
        if let NavInput::Pick(target) = input {
            return self.pick(target);
        }
        if let NavInput::Scroll(way) = input {
            return self.scroll(way);
        }
        if self.asking.is_some() {
            return self.handle_asking(input);
        }
        if self.zone == Zone::Typing {
            self.handle_typing(input);
            return None;
        }
        // Text takes most buttons, but the tabs stay in reach.
        let is_tab = matches!(input, NavInput::PrevTab | NavInput::NextTab);
        if self.on_settings() && self.zone == Zone::Grid && self.settings.is_typing() && !is_tab {
            return self.handle_settings(input);
        }
        if self.viewing && !self.in_menu() && input != NavInput::Menu {
            self.handle_viewing(input);
            return None;
        }
        match input {
            NavInput::PrevTab => {
                self.switch_tab((self.tab + self.tabs.len() - 1) % self.tabs.len())
            }
            NavInput::NextTab => self.switch_tab((self.tab + 1) % self.tabs.len()),
            NavInput::Menu => return self.toggle_menu(),
            _ if self.in_menu() => return self.handle_settings(input),
            NavInput::Filter => self.toggle_panel(),
            NavInput::Favorite if self.zone == Zone::Grid => {
                let target = self.focused_target()?;
                return self.toggle_favorite(&target);
            }
            NavInput::Favorite => {}
            NavInput::Search => self.start_search(),
            NavInput::PrevSection => self.jump(false),
            NavInput::NextSection => self.jump(true),
            _ => {
                return match self.zone {
                    Zone::Tabs => self.handle_tabs(input),
                    Zone::Music => self.handle_music(input),
                    Zone::Search => {
                        self.handle_search_button(input);
                        None
                    }
                    Zone::Grid if self.on_settings() => self.handle_settings(input),
                    Zone::Grid if self.on_shelves() => self.handle_shelves(input),
                    Zone::Grid => self.handle_grid(input),
                    Zone::Panel => self.handle_panel(input),
                    // Handled above.
                    Zone::Dialog | Zone::Typing => None,
                };
            }
        }
        None
    }

    /// Where the user is.
    pub(crate) fn place(&self) -> Place {
        let settings = self.on_settings();
        let layers = [
            self.search.is_some(),
            self.zone == Zone::Panel,
            self.asking.is_some(),
            self.playing.is_some(),
            self.in_menu(),
            self.viewing,
            self.zone == Zone::Panel && self.panel_choice.is_some(),
        ];
        let typing = match &self.search {
            _ if settings => self.settings.keyboard(),
            Some(search) if self.zone == Zone::Typing => Some(&search.typing),
            _ => None,
        };
        let row = match self.zone {
            Zone::Panel => self.panel_choice.unwrap_or(self.panel_row),
            Zone::Music => self.music_focus,
            _ if settings => self.settings.focused(),
            _ => 0,
        };
        Place {
            tab: self.tab,
            depth: layers.into_iter().filter(|open| *open).count()
                + self.open.as_ref().map_or(0, OpenList::depth)
                + self.settings.depth(),
            zone: self.zone,
            focus: [
                self.shelf,
                self.focused(),
                row,
                match (&self.playing, &self.asking) {
                    (Some(playing), _) => playing.focused(),
                    (None, Some(asking)) => asking.focused,
                    (None, None) => 0,
                },
            ],
            query: self.open.as_ref().map(|open| open.query.clone()),
            typing: typing.map(|typing| (typing.text().into(), typing.place())),
        }
    }

    /// Goes to `target`, from wherever focus is, and activates it.
    fn pick(&mut self, target: Pick) -> Option<Effect> {
        let texts = self.texts();
        if let Some(asking) = &mut self.asking {
            // Nothing below the question can be reached.
            let Pick::Answer(answer) = target else {
                return None;
            };
            if answer >= asking.options(texts).len() {
                return None;
            }
            asking.focused = answer;
            return self.handle_asking(NavInput::Confirm);
        }
        match target {
            Pick::Tab(tab) if tab < self.tabs.len() => self.switch_tab(tab),
            Pick::Card { shelf, index } if !self.on_settings() => {
                return self.pick_card(shelf, index);
            }
            Pick::Music(button) if self.music.is_some() => {
                return MusicAction::ALL.get(button).copied().map(Effect::Music);
            }
            Pick::Search => {
                // The menu would stay over it.
                if self.in_menu() {
                    self.settings.reset();
                }
                self.start_search();
            }
            Pick::Section(section) if self.on_settings() => {
                self.zone = Zone::Grid;
                let outcome = self.settings.pick_section(section);
                return self.after_settings(outcome);
            }
            Pick::Row(row) if self.on_settings() => {
                self.zone = Zone::Grid;
                let outcome = self.settings.pick_row(row);
                return self.after_settings(outcome);
            }
            Pick::Cell { row, column } if self.on_settings() => {
                self.zone = Zone::Grid;
                let outcome = self.settings.pick_cell(row, column);
                return self.after_settings(outcome);
            }
            Pick::Choice(choice) if self.on_settings() => {
                let outcome = self.settings.pick_choice(choice);
                return self.after_settings(outcome);
            }
            Pick::PanelRow(row) if self.zone == Zone::Panel && row <= self.last_panel_row() => {
                match &mut self.panel_choice {
                    Some(choice) => *choice = row,
                    None => self.panel_row = row,
                }
                return self.handle_panel(NavInput::Confirm);
            }
            _ => {}
        }
        None
    }

    /// Moves focus along what is showing. A list goes on at its end neither to the tabs nor
    /// anywhere else.
    fn scroll(&mut self, way: Way) -> Option<Effect> {
        let (input, sideways) = match way {
            Way::Up => (NavInput::Up, false),
            Way::Down => (NavInput::Down, false),
            Way::Left => (NavInput::Left, true),
            Way::Right => (NavInput::Right, true),
        };
        if self.viewing && !self.in_menu() && self.zone == Zone::Grid {
            self.handle_viewing(match input {
                NavInput::Up => NavInput::Left,
                NavInput::Down => NavInput::Right,
                input => input,
            });
            return None;
        }
        match self.zone {
            // On to the results of a search.
            Zone::Typing if way == Way::Down && !self.is_blank_search() => self.finish_typing(),
            Zone::Tabs | Zone::Music | Zone::Search if way == Way::Down => self.zone = Zone::Grid,
            Zone::Dialog | Zone::Typing | Zone::Tabs | Zone::Music | Zone::Search => {}
            Zone::Panel if !sideways => return self.handle_panel(input),
            Zone::Grid => {
                let effect = if self.on_settings() {
                    if sideways || self.settings.is_typing() {
                        return None;
                    }
                    self.handle_settings(input)
                } else if self.on_shelves() {
                    self.handle_shelves(input)
                } else {
                    let along = matches!(self.view_type(), ViewType::Shelf | ViewType::Carousel);
                    self.handle_grid(match input {
                        NavInput::Up if along => NavInput::Left,
                        NavInput::Down if along => NavInput::Right,
                        _ if sideways && !along => return None,
                        input => input,
                    })
                };
                if self.zone == Zone::Tabs {
                    self.zone = Zone::Grid;
                }
                return effect;
            }
            Zone::Panel => {}
        }
        None
    }

    /// Focuses a card, or opens it if it was in focus already: what the focused one is, is
    /// told beside the cards.
    fn pick_card(&mut self, shelf: usize, index: usize) -> Option<Effect> {
        let moves_shelf = self.on_shelves() && shelf != self.shelf;
        let entries = match self.shelves.get(shelf) {
            Some(shelf) if moves_shelf => shelf.entries.len(),
            None if moves_shelf => 0,
            _ => self.entries.len(),
        };
        if index >= entries {
            return None;
        }
        let was_in_focus = self.zone == Zone::Grid && !moves_shelf && index == self.focused();
        self.zone = Zone::Grid;
        if was_in_focus {
            return self.confirm();
        }
        if moves_shelf {
            self.focus_shelf(shelf);
        }
        self.set_focused(index);
        None
    }

    fn handle_asking(&mut self, input: NavInput) -> Option<Effect> {
        let texts = self.texts();
        let asking = self.asking.as_mut()?;
        match input {
            NavInput::Left => asking.focused = asking.focused.saturating_sub(1),
            NavInput::Right => {
                let last = asking.options(texts).len().saturating_sub(1);
                asking.focused = last.min(asking.focused + 1);
            }
            NavInput::Confirm => match (&asking.about, asking.focused) {
                (About::Leaving { .. }, LEAVE) => return Some(Effect::Quit),
                (About::Leaving { .. }, answer @ (RESTART | TURN_OFF)) => {
                    let ending = match answer {
                        RESTART => Ending::Restart,
                        _ => Ending::TurnOff,
                    };
                    // Hub stays if the system says no.
                    self.stop_asking();
                    return Some(Effect::Settings(SettingsRequest::EndComputer(ending)));
                }
                (About::SigningIn, SIGN_IN) => {
                    self.stop_asking();
                    let open = SettingsRequest::Network(NetworkRequest::SignIn);
                    return Some(Effect::Settings(open));
                }
                (About::KeepingDisplay, answer) => {
                    let request = match answer {
                        KEEP => DisplayRequest::Keep,
                        _ => DisplayRequest::Back,
                    };
                    return self.answer_about_display(request);
                }
                (About::Drivers { .. }, answer) => {
                    let request = match answer {
                        INSTALL => DriverRequest::Install,
                        _ => DriverRequest::Refuse,
                    };
                    return self.answer_about_drivers(request);
                }
                (About::DriversReady, RESTART_NOW) => {
                    self.stop_asking();
                    let restart = SettingsRequest::EndComputer(Ending::Restart);
                    return Some(Effect::Settings(restart));
                }
                (About::Bios(question), 0) if question.stage != BiosStage::Looking => {
                    let question = question.clone();
                    self.stop_asking();
                    return Some(self.choose_bios_folder(question));
                }
                _ => self.stop_asking(),
            },
            NavInput::Back if matches!(asking.about, About::KeepingDisplay) => {
                return self.answer_about_display(DisplayRequest::Back);
            }
            NavInput::Back if matches!(asking.about, About::Drivers { .. }) => {
                return self.answer_about_drivers(DriverRequest::Refuse);
            }
            NavInput::Back => self.stop_asking(),
            _ => {}
        }
        None
    }

    fn answer_about_drivers(&mut self, request: DriverRequest) -> Option<Effect> {
        self.stop_asking();
        Some(Effect::Settings(SettingsRequest::Drivers(request)))
    }

    fn answer_about_display(&mut self, request: DisplayRequest) -> Option<Effect> {
        self.stop_asking();
        Some(Effect::Settings(SettingsRequest::Display(request)))
    }

    /// Shows the file browser for the folder that has BIOS files, over whatever is showing.
    fn choose_bios_folder(&mut self, question: BiosQuestion) -> Effect {
        let is_apart = !self.on_settings();
        self.settings.choose_bios_folder(question, is_apart);
        self.zone = Zone::Grid;
        Effect::Settings(SettingsRequest::Browse(Files::None, None))
    }

    fn handle_tabs(&mut self, input: NavInput) -> Option<Effect> {
        match input {
            // The bar clamps like the grid does; the shoulder buttons wrap.
            NavInput::Left if self.tab == self.settings_tab() => self.zone = Zone::Search,
            NavInput::Left if self.tab > 0 => self.select_tab(self.tab - 1),
            NavInput::Right if self.tab + 1 < self.settings_tab() => self.select_tab(self.tab + 1),
            NavInput::Right if self.tab == self.settings_tab() => {}
            NavInput::Right if self.music.is_some() => self.focus_music(0),
            NavInput::Right => self.zone = Zone::Search,
            // Without going through the tabs, which would leave the one that is showing.
            NavInput::Up if self.music.is_some() => self.focus_music(MusicAction::TOGGLE),
            NavInput::Down | NavInput::Confirm => self.zone = Zone::Grid,
            NavInput::Back => return self.go_back(),
            _ => {}
        }
        None
    }

    fn focus_music(&mut self, button: usize) {
        self.zone = Zone::Music;
        self.music_focus = button;
    }

    /// The tab of the settings is the last one, apart from the others: the music and the search
    /// are between them.
    fn settings_tab(&self) -> usize {
        self.tabs.len() - 1
    }

    /// Goes back to the tabs before the music and the search. From the settings that is the last
    /// one of those, and else the one that is showing.
    fn focus_tabs(&mut self) {
        self.zone = Zone::Tabs;
        if self.tab == self.settings_tab() {
            self.select_tab(self.settings_tab().saturating_sub(1));
        }
    }

    /// What the button for the search does.
    fn handle_search_button(&mut self, input: NavInput) {
        match input {
            NavInput::Left if self.music.is_some() => self.focus_music(MusicAction::ALL.len() - 1),
            NavInput::Left => self.focus_tabs(),
            NavInput::Right => {
                self.zone = Zone::Tabs;
                if self.tab != self.settings_tab() {
                    self.select_tab(self.settings_tab());
                }
            }
            NavInput::Up if self.music.is_some() => self.focus_music(MusicAction::TOGGLE),
            NavInput::Back => self.zone = Zone::Tabs,
            NavInput::Down => self.zone = Zone::Grid,
            NavInput::Confirm => self.start_search(),
            _ => {}
        }
    }

    fn handle_music(&mut self, input: NavInput) -> Option<Effect> {
        match input {
            NavInput::Left if self.music_focus > 0 => self.music_focus -= 1,
            NavInput::Left => self.focus_tabs(),
            NavInput::Back => self.zone = Zone::Tabs,
            NavInput::Right if self.music_focus + 1 < MusicAction::ALL.len() => {
                self.music_focus += 1;
            }
            NavInput::Right => self.zone = Zone::Search,
            NavInput::Down => self.zone = Zone::Grid,
            NavInput::Confirm => {
                let action = MusicAction::ALL.get(self.music_focus);
                return action.copied().map(Effect::Music);
            }
            _ => {}
        }
        None
    }

    fn handle_grid(&mut self, input: NavInput) -> Option<Effect> {
        let focused = self.focused();
        let len = self.entries.len();
        let columns = self.row_length();
        let column = focused % columns;
        let target = match input {
            NavInput::Left if column > 0 => focused - 1,
            NavInput::Right if column + 1 < columns && focused + 1 < len => focused + 1,
            NavInput::Up if focused >= columns => focused - columns,
            NavInput::Up => {
                self.zone = Zone::Tabs;
                focused
            }
            NavInput::Down if focused + columns < len => focused + columns,
            // A shorter last row is still reachable from any column above it.
            NavInput::Down if focused / columns < len.saturating_sub(1) / columns => len - 1,
            NavInput::Confirm => return self.confirm(),
            NavInput::Back => return self.go_back(),
            _ => focused,
        };
        self.set_focused(target);
        None
    }

    /// Moves between shelves and along the focused one. Each keeps its place.
    fn handle_shelves(&mut self, input: NavInput) -> Option<Effect> {
        let focused = self.focused();
        match input {
            NavInput::Left => self.set_focused(focused.saturating_sub(1)),
            NavInput::Right if focused + 1 < self.entries.len() => self.set_focused(focused + 1),
            NavInput::Up if self.shelf == 0 => self.zone = Zone::Tabs,
            NavInput::Up => self.focus_shelf(self.shelf - 1),
            NavInput::Down if self.shelf + 1 < self.shelves.len() => {
                self.focus_shelf(self.shelf + 1);
            }
            NavInput::Confirm => return self.confirm(),
            NavInput::Back => return self.go_back(),
            _ => {}
        }
        None
    }

    fn handle_settings(&mut self, input: NavInput) -> Option<Effect> {
        let outcome = self.settings.handle_input(input);
        self.after_settings(outcome)
    }

    /// Closes the settings if they were there for one thing, and that is done.
    pub(super) fn end_settings(&mut self) {
        if self.settings.is_over() {
            self.settings.reset();
        }
    }

    pub(super) fn after_settings(&mut self, outcome: Outcome) -> Option<Effect> {
        self.end_settings();
        match outcome {
            Outcome::Handled => {}
            // The tabs are not the menu's.
            Outcome::Above if self.in_menu() => {}
            Outcome::Above => self.zone = Zone::Tabs,
            Outcome::Leave if self.in_menu() => self.settings.reset(),
            Outcome::Leave => return self.go_back(),
            Outcome::Start { anew } => {
                let target = self.settings.menu_target()?.clone();
                // The player is about to have the screen.
                self.settings.reset();
                return self.start(&target, anew);
            }
            Outcome::Slideshow => {
                let slides = self.menu_slides()?;
                // The viewer is about to have the screen.
                self.settings.reset();
                return Some(Effect::Slideshow(slides));
            }
            Outcome::Favorite => {
                let target = self.settings.menu_target()?.clone();
                return self.toggle_favorite(&target);
            }
            Outcome::Add(place) => {
                let target = self.settings.menu_target()?.clone();
                // The player is about to have the screen.
                if self.music.is_none() {
                    self.settings.reset();
                }
                return Some(Effect::Add(target, place));
            }
            Outcome::Request(request) => return Some(Effect::Settings(request)),
        }
        None
    }

    fn focus_shelf(&mut self, shelf: usize) {
        self.shelf = shelf;
        self.entries = self.shelves[shelf].entries.clone();
    }

    /// Opens the focused collection, or activates the focused item. A show or series is opened at
    /// what comes next in it.
    fn confirm(&mut self) -> Option<Effect> {
        let query = match self.card(self.focused())? {
            CardRef::Item(id) => return Some(Effect::Activate(id)),
            CardRef::Collection(collection) => collection.query.clone(),
            CardRef::Capture(video) if video.is_video => {
                return Some(Effect::Watch(video.clone()));
            }
            CardRef::Capture(_) => {
                self.viewing = true;
                return None;
            }
        };
        let group = query.group_filter();
        let next = group.and_then(|group| self.progress.next_in(&self.library, group));
        let below = self.open.take().map(Box::new);
        self.open = Some(OpenList::new(query, below));
        self.refresh_list();
        if let (Some(next), Some(open)) = (next, &mut self.open) {
            let next = Card::Item(next);
            let place = open.cards.iter().position(|card| card.is_same(&next));
            open.focused = place.unwrap_or(0);
        }
        None
    }

    /// Leaves the open list for what it was opened from, and the collections of a tab for the
    /// first tab. There it asks whether to leave Hub: too easily done by going back once too
    /// often to do without asking.
    pub(super) fn go_back(&mut self) -> Option<Effect> {
        // After a search, to where the user was before it.
        if let Some(search) = self.search.take() {
            self.open = search.before;
        } else if let Some(open) = self.open.take() {
            self.open = open.below.map(|below| *below);
        } else if self.tab > 0 {
            self.select_tab(0);
            return None;
        } else {
            self.ask(About::Leaving {
                with_computer: self.preferences().ends_computer,
            });
            return None;
        }
        self.zone = Zone::Grid;
        self.refresh();
        None
    }

    /// Moves to `tab` from wherever focus is, landing in its grid.
    pub(super) fn switch_tab(&mut self, tab: usize) {
        self.viewing = false;
        self.asking = None;
        self.zone = Zone::Grid;
        self.select_tab(tab);
    }

    /// Shows `tab` where the user left it, or from its top if it is showing already.
    fn select_tab(&mut self, tab: usize) {
        let place = self.leave_tab();
        let from = self.tabs[self.tab];
        // The settings begin at their first page.
        if tab != self.tab && from != Tab::Settings {
            self.left.push((from, place));
        }
        self.enter_tab(tab);
    }

    /// Takes away where the user is on the tab that is showing. If that is in a search, it is
    /// where they were before.
    pub(super) fn leave_tab(&mut self) -> TabPlace {
        let open = self.open.take();
        TabPlace {
            collections: std::mem::take(&mut self.collections),
            collection_focus: std::mem::take(&mut self.collection_focus),
            open: match self.search.take() {
                Some(search) => search.before,
                None => open,
            },
            shelves: std::mem::take(&mut self.shelves),
            shelf: std::mem::take(&mut self.shelf),
        }
    }

    /// Shows `tab` where the user left it, or else from its top.
    pub(super) fn enter_tab(&mut self, tab: usize) {
        self.tab = tab;
        self.settings.reset();
        let place = self.forget_place(self.tabs[tab]);
        self.come_to(place.unwrap_or_default());
        self.refresh();
        // What was open can be gone by now.
        while let Some(open) = self.open.take_if(|open| open.cards.is_empty()) {
            self.open = open.below.map(|below| *below);
            self.refresh_list();
        }
    }

    pub(super) fn come_to(&mut self, place: TabPlace) {
        self.collections = place.collections;
        self.collection_focus = place.collection_focus;
        self.open = place.open;
        self.shelves = place.shelves;
        self.shelf = place.shelf;
    }

    /// Where the user left `tab`, if they did. It begins at its top the next time.
    pub(super) fn forget_place(&mut self, tab: Tab) -> Option<TabPlace> {
        let at = self.left.iter().position(|(left, _)| *left == tab)?;
        Some(self.left.swap_remove(at).1)
    }

    /// Moves focus to the next section of the list, or its last card if there is none;
    /// or else to the start of this section, or if already there of the one before.
    pub(super) fn jump(&mut self, forward: bool) {
        if self.zone != Zone::Grid || self.entries.is_empty() {
            return;
        }
        let sections: Vec<String> = match &self.open {
            Some(open) => open.sections.clone(),
            None if self.on_captures() => {
                let days = self.captures.iter();
                days.map(|capture| capture.day.clone()).collect()
            }
            None => self
                .entries
                .iter()
                .map(|card| initial(&card.title))
                .collect(),
        };
        let focused = self.focused();
        let start_of = |index: usize| {
            let before = sections[..index]
                .iter()
                .rposition(|s| *s != sections[index]);
            before.map_or(0, |before| before + 1)
        };
        let target = if forward {
            let after = &sections[focused..];
            let next = after.iter().position(|s| *s != sections[focused]);
            next.map_or(sections.len() - 1, |next| focused + next)
        } else {
            match start_of(focused) {
                start if start == focused => start_of(focused.saturating_sub(1)),
                start => start,
            }
        };
        self.set_focused(target);
        self.jumps += 1;
        self.jump = Some(ViewJump {
            label: sections[target].clone(),
            count: self.jumps,
        });
    }

    /// Marks `target` as a favorite, or no longer.
    fn toggle_favorite(&mut self, target: &Target) -> Option<Effect> {
        match target {
            Target::Item(id) => self.favorites.toggle(self.library.get(*id)?),
            Target::Groups(groups) => self.favorites.toggle_groups(groups),
        }
        self.follow_marks();
        Some(Effect::SaveFavorites)
    }

    /// Lists `query` from the top, in place of the list that is open.
    pub(super) fn open_query(&mut self, query: Query) {
        let (below, editing) = match self.open.take() {
            Some(open) => (open.below, open.editing),
            None => (None, None),
        };
        self.open = Some(OpenList {
            editing,
            ..OpenList::new(query, below)
        });
        self.refresh_list();
    }
}
