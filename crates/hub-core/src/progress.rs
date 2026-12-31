//! How far the user is with everything, and what follows from that: what to go on with, which
//! part of a show or series comes next, and what was heard most (ADR-0071).
//!
//! The one place for it, whatever the type. Who reports it does not matter here, nor does the
//! clock: each report comes with its time.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use crate::conditions::Status;
use crate::library::{ContentKind, ItemId, Library};
use crate::query::Group;

/// Whoever leaves a video earlier than this, in seconds, has only looked what it is.
const BEGUN_AFTER: u32 = 60;
/// The most that a shelf shows.
const MOST: usize = 30;
/// A track is not heard often before this.
const OFTEN: u32 = 2;

/// How far the user came in one item.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Reached {
    /// The second of a video, the page of a comic counted from 1, or how many times a game was
    /// played or a track heard. 0 is as good as never.
    pub place: u32,
    /// How many seconds or pages there are, if there is an end to come to.
    pub length: Option<u32>,
    /// Whether the end was reached, or the user said so.
    pub finished: bool,
}

impl Reached {
    /// Having come to `place` in something of this `length`.
    pub fn at(place: u32, length: u32, finished: bool) -> Self {
        Self {
            place,
            length: Some(length),
            finished,
        }
    }

    /// Having played or heard something so many `times`.
    pub fn times(times: u32) -> Self {
        Self {
            place: times,
            ..Self::default()
        }
    }

    /// The same in percent, of which anything that is begun has at least one.
    pub fn percent(&self) -> u8 {
        // It is from 0 to 100.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let percent = (self.part() * 100.0).ceil() as u8;
        percent
    }

    /// How much of it that is, from 0 to 1; nothing where there is no end.
    pub fn part(&self) -> f32 {
        if self.finished {
            return 1.0;
        }
        let Some(length) = self.length else {
            return 0.0;
        };
        // Precise enough for what is drawn.
        #[allow(clippy::cast_precision_loss)]
        let part = self.place as f32 / length.max(1) as f32;
        part.min(1.0)
    }

    /// What that is called.
    pub fn status(&self) -> Status {
        match self {
            Self { finished: true, .. } => Status::Done,
            Self { place: 0, .. } => Status::New,
            _ => Status::Begun,
        }
    }
}

/// Something with a card of its own.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Found {
    /// An album, by one of its tracks.
    Album(Group),
    Item(ItemId),
}

/// How far the user came in each item, and when that was.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Progress {
    /// Those there are, the latest first.
    latest: Vec<ItemId>,
    /// With the time, in seconds since the Unix epoch.
    reached: HashMap<ItemId, (Reached, i64)>,
}

impl Progress {
    /// That of `items`, each with when it was, in seconds since the Unix epoch.
    pub fn new(items: impl IntoIterator<Item = (ItemId, Reached, i64)>) -> Self {
        let items = items.into_iter();
        let reached: HashMap<_, _> = items
            .map(|(id, reached, time)| (id, (reached, time)))
            .collect();
        let mut latest: Vec<_> = reached.keys().copied().collect();
        latest.sort_by_key(|id| (Reverse(reached[id].1), id.get()));
        Self { latest, reached }
    }

    /// How far `id` is, if that is known.
    pub fn of(&self, id: ItemId) -> Option<Reached> {
        self.reached.get(&id).map(|(reached, _)| *reached)
    }

    /// Whether what is known of `id` is from before a `time`, in seconds since the Unix epoch, or
    /// nothing is.
    pub fn is_older(&self, id: ItemId, time: i64) -> bool {
        self.reached.get(&id).is_none_or(|(_, known)| *known < time)
    }

    /// All there are, the latest first.
    pub fn iter(&self) -> impl Iterator<Item = (ItemId, Reached)> {
        self.latest.iter().map(|id| (*id, self.reached[id].0))
    }

    /// Notes how far `id`, of a `kind`, was gone through at a `time`, and returns whether that
    /// was worth it. Looking into a video is not, unless it was begun before.
    pub fn note(&mut self, id: ItemId, kind: ContentKind, reached: Reached, time: i64) -> bool {
        let begun = self.of(id).map(|before| before.status()) == Some(Status::Begun);
        let is_glance =
            kind == ContentKind::Video && !reached.finished && reached.place < BEGUN_AFTER;
        let is_news = begun || !is_glance;
        if is_news {
            self.set(id, reached, time);
        }
        is_news
    }

    /// Notes that `id` was played or heard once more, at a `time`, and returns how far that is.
    pub fn count(&mut self, id: ItemId, time: i64) -> Reached {
        let before = self.of(id).unwrap_or_default();
        let reached = Reached::times(before.place.saturating_add(1));
        self.set(id, reached, time);
        reached
    }

    /// Takes the user's word for it that `id` is `finished`, or was not begun, and returns how
    /// far that is.
    pub fn mark(&mut self, id: ItemId, finished: bool, time: i64) -> Reached {
        let before = self.of(id).unwrap_or_default();
        let reached = Reached {
            place: if finished { before.place } else { 0 },
            finished,
            ..before
        };
        self.set(id, reached, time);
        reached
    }

    fn set(&mut self, id: ItemId, reached: Reached, time: i64) {
        self.latest.retain(|other| *other != id);
        // What is reported late goes where it belongs.
        let is_earlier = |other: &ItemId| self.reached[other].1 <= time;
        let place = self.latest.iter().position(is_earlier);
        self.latest.insert(place.unwrap_or(self.latest.len()), id);
        self.reached.insert(id, (reached, time));
    }

    fn status(&self, id: ItemId) -> Status {
        self.of(id).map_or(Status::New, |reached| reached.status())
    }

    /// What to go on with in `library`, the latest first: movies and single comics that were
    /// begun, one part of each show and series, and the game and the album or track that was
    /// last. Those two have no end, so more of them would only be in the way.
    pub(crate) fn to_go_on_with(&self, library: &Library) -> Vec<Found> {
        let mut works = HashSet::new();
        let (mut had_game, mut had_music) = (false, false);
        let found = self.latest.iter().filter_map(|id| {
            let place = library.place_of(*id)?;
            let status = self.status(*id);
            if status == Status::New {
                return None;
            }
            let work = library.work_at(place);
            match library.items()[place].kind() {
                ContentKind::Game => {
                    let is_first = !std::mem::replace(&mut had_game, true);
                    is_first.then_some(Found::Item(*id))
                }
                ContentKind::Music => {
                    let is_first = !std::mem::replace(&mut had_music, true);
                    let album = work.map(|(_, album, _)| Found::Album(album.clone()));
                    is_first.then(|| album.unwrap_or(Found::Item(*id)))
                }
                ContentKind::Video | ContentKind::Comic => match work {
                    Some((work, _, parts)) => {
                        let next = works
                            .insert(work)
                            .then(|| self.next_after(library, parts, *id));
                        next.flatten().map(Found::Item)
                    }
                    None => (status == Status::Begun).then_some(Found::Item(*id)),
                },
                ContentKind::Photo => None,
            }
        });
        found.take(MOST).collect()
    }

    /// What to go on with in the show or series `group` of `library`; nothing if it was not begun,
    /// or is over.
    pub(crate) fn next_in(&self, library: &Library, group: &Group) -> Option<ItemId> {
        if !matches!(group, Group::Show(_) | Group::Series(_)) {
            return None;
        }
        let (work, parts) = library.work(group)?;
        let latest = self.latest.iter().find(|id| {
            let place = library.place_of(**id);
            let of = place.and_then(|place| library.work_at(place));
            of.is_some_and(|(of, ..)| of == work) && self.status(**id) != Status::New
        });
        self.next_after(library, parts, *latest?)
    }

    /// Which part of a show or series comes next after the one gone through last, `latest`:
    /// that one, or once it is finished, the next that is not. `parts` has the places of all in
    /// `library`, in order.
    fn next_after(&self, library: &Library, parts: &[usize], latest: ItemId) -> Option<ItemId> {
        if self.status(latest) == Status::Begun {
            return Some(latest);
        }
        let parts = parts.iter().map(|place| library.items()[*place].id);
        let mut after = parts.skip_while(|id| *id != latest).skip(1);
        after.find(|id| self.status(*id) != Status::Done)
    }

    /// The albums in `library` that were heard, and tracks that are on none, the latest first.
    pub(crate) fn recent_albums(&self, library: &Library) -> Vec<Found> {
        let mut albums = HashSet::new();
        let found = self.latest.iter().filter_map(|id| {
            let place = library.place_of(*id)?;
            if library.items()[place].kind() != ContentKind::Music {
                return None;
            }
            match library.work_at(place) {
                Some((work, album, _)) => {
                    let is_first = albums.insert(work);
                    is_first.then(|| Found::Album(album.clone()))
                }
                None => Some(Found::Item(*id)),
            }
        });
        found.take(MOST).collect()
    }

    /// The tracks in `library` that were heard more than once, the most heard first. Of those
    /// that were heard as often, the one heard last comes first.
    pub(crate) fn most_heard(&self, library: &Library) -> Vec<ItemId> {
        let is_track = |id| {
            let item = library.get(id);
            item.is_some_and(|item| item.kind() == ContentKind::Music)
        };
        let often = self.iter().filter(|(_, reached)| reached.place >= OFTEN);
        let mut tracks: Vec<_> = often.filter(|(id, _)| is_track(*id)).collect();
        tracks.sort_by_key(|(_, reached)| Reverse(reached.place));
        tracks.into_iter().map(|(id, _)| id).take(MOST).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{ItemDetails, LibraryItem};

    const VIDEO: ContentKind = ContentKind::Video;

    fn video(show: Option<&str>, episode: u32) -> LibraryItem {
        let details = ItemDetails::Video {
            show: show.map(Into::into),
            season: show.map(|_| 1),
            episode: show.map(|_| episode),
        };
        let title = format!("{} {episode}", show.unwrap_or("movie"));
        LibraryItem::new(&title, format!("/{title}"), None, details)
    }

    fn comic(series: Option<&str>, number: u32) -> LibraryItem {
        let details = ItemDetails::Comic {
            series: series.map(Into::into),
            number: series.map(|_| number.to_string()),
        };
        let title = format!("{} {number}", series.unwrap_or("comic"));
        LibraryItem::new(&title, format!("/{title}"), None, details)
    }

    fn track(title: &str, album: Option<&str>) -> LibraryItem {
        let details = ItemDetails::Music {
            artist: Some("X".into()),
            album_artist: None,
            album: album.map(Into::into),
            disc: None,
            track: None,
        };
        LibraryItem::new(title, format!("/{title}"), None, details)
    }

    fn id(library: &Library, title: &str) -> ItemId {
        let mut items = library.items().iter();
        let found = items.find(|item| item.title == title);
        found.map_or(ItemId::new(9), |item| item.id)
    }

    fn at(place: u32) -> Reached {
        Reached::at(place, 1000, place >= 900)
    }

    fn titles(library: &Library, found: Vec<Found>) -> Vec<String> {
        let titles = found.into_iter().map(|found| match found {
            Found::Album(album) => album.name().unwrap_or_default().to_string(),
            Found::Item(id) => library.get(id).unwrap().title.clone(),
        });
        titles.collect()
    }

    #[test]
    fn the_latest_comes_first_whenever_it_is_reported() {
        let [a, b, c, d] = [1, 2, 3, 4].map(ItemId::new);
        let comic = ContentKind::Comic;
        let mut progress = Progress::new([(a, at(2), 10), (b, at(3), 20)]);
        assert!(progress.note(c, comic, at(950), 30));
        assert!(progress.note(b, comic, at(4), 30), "in the same second");
        assert!(progress.note(d, comic, at(1), 15), "it was read before");
        let ids: Vec<_> = progress.iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [b, c, d, a]);
        assert_eq!(progress.of(b), Some(at(4)));
        assert_eq!(progress.of(ItemId::new(7)), None);
    }

    #[test]
    fn a_glance_is_not_noted() {
        let ids = [1, 2, 3].map(ItemId::new);
        let [new, begun, seen] = ids;
        let progress = Progress::new([(begun, at(500), 2), (seen, at(1000), 1)]);
        let is_news = |id, reached| progress.clone().note(id, VIDEO, reached, 3);
        assert!(!is_news(new, at(59)));
        assert!(is_news(new, at(60)));
        // It was begun anew from its start.
        assert!(is_news(begun, at(5)));
        // It stays watched, until it is watched again.
        assert!(!is_news(seen, at(5)));
        assert!(is_news(seen, at(100)));
        assert!(is_news(new, Reached::at(20, 21, true)));
        // The first page of a comic is where one begins.
        let first = Reached::at(1, 30, false);
        assert!(progress.clone().note(new, ContentKind::Comic, first, 3));
    }

    #[test]
    fn a_show_goes_on_with_one_episode_and_a_series_with_one_volume() {
        let show = |name: &'static str| (1..=3).map(move |episode| video(Some(name), episode));
        let series = (1..=11).map(|number| comic(Some("C"), number));
        let single = [video(None, 1), video(None, 2), comic(None, 1)];
        let items = show("S").chain(show("T")).chain(series).chain(single);
        let library = Library::from_items(items.collect());
        let goes_on = |gone: &[(&str, u32)]| {
            let gone = gone.iter().zip((0..100).rev());
            let gone = gone.map(|((title, place), time)| (id(&library, title), at(*place), time));
            titles(&library, Progress::new(gone).to_go_on_with(&library))
        };
        // Whatever came before in a show does not matter.
        assert_eq!(
            goes_on(&[("S 2", 300), ("S 1", 100), ("T 1", 70)]),
            ["S 2", "T 1"]
        );
        assert_eq!(goes_on(&[("S 1", 950), ("S 2", 1000)]), ["S 3"]);
        // One that was left in the middle comes next all the same.
        assert_eq!(
            goes_on(&[("T 1", 950), ("S 1", 950), ("S 2", 300)]),
            ["T 2", "S 2"]
        );
        assert_eq!(
            goes_on(&[("S 3", 950), ("S 1", 300)]),
            [""; 0],
            "it is over"
        );
        assert_eq!(
            goes_on(&[("movie 1", 950), ("movie 2", 500), ("gone", 500)]),
            ["movie 2"]
        );
        // Volumes are counted, not spelled.
        assert_eq!(
            goes_on(&[("C 9", 950), ("comic 1", 3), ("C 2", 4)]),
            ["C 10", "comic 1"]
        );
    }

    #[test]
    fn albums_were_heard_with_their_last_track_and_tracks_by_themselves() {
        let tracks = [
            track("a1", Some("A")),
            track("a2", Some("A")),
            track("b1", Some("B")),
            track("alone", None),
        ];
        let [a1, a2, b1, alone] = tracks.each_ref().map(|track| track.id);
        let gone = ItemId::new(9);
        let library = Library::from_items(tracks.to_vec());
        let mut progress = Progress::default();
        for (time, id) in (0..).zip([a1, b1, alone, gone, gone, a2, b1, a1]) {
            progress.count(id, time);
        }
        assert_eq!(progress.of(gone), Some(Reached::times(2)));
        assert_eq!(
            titles(&library, progress.recent_albums(&library)),
            ["A", "B", "alone"]
        );
        assert_eq!(progress.most_heard(&library), [a1, b1]);
        for id in [b1, a1, a2] {
            progress.count(id, 9);
        }
        assert_eq!(progress.most_heard(&library), [a1, b1, a2]);
    }

    #[test]
    fn everything_there_is_to_go_on_with_is_in_one_order() {
        let game = |title: &str| {
            let details = ItemDetails::Game {
                system: "SNES".into(),
                region: None,
            };
            LibraryItem::new(title, format!("/{title}"), None, details)
        };
        let library = Library::from_items(vec![
            game("old game"),
            game("game"),
            track("t", Some("Album")),
            track("u", Some("Old album")),
            track("loose", None),
            video(Some("S"), 1),
            video(Some("S"), 2),
            comic(Some("C"), 1),
            video(None, 1),
        ]);
        let once = Reached::times(1);
        let all = [
            ("t", once),
            ("S 1", at(950)),
            ("u", once),
            ("game", once),
            ("C 1", at(3)),
            ("old game", Reached::times(9)),
            ("movie 1", at(500)),
        ];
        let gone = all.iter().zip((0..100).rev());
        let gone = gone.map(|((title, reached), time)| (id(&library, title), *reached, time));
        let mut progress = Progress::new(gone);
        let goes_on = |progress: &Progress| titles(&library, progress.to_go_on_with(&library));
        let expected = ["Album", "S 2", "game", "C 1", "movie 1"];
        assert_eq!(goes_on(&progress), expected);
        // Another game takes the place of the last one.
        progress.count(id(&library, "loose"), 200);
        progress.count(id(&library, "old game"), 201);
        let expected = ["old game", "loose", "S 2", "C 1", "movie 1"];
        assert_eq!(goes_on(&progress), expected);
    }

    #[test]
    fn how_much_was_gone_through_is_never_more_than_all() {
        let is_about = |reached: Reached, part: f32| (reached.part() - part).abs() < 0.001;
        assert!(is_about(at(250), 0.25));
        assert!(is_about(Reached::at(2000, 1000, false), 1.0));
        assert!(is_about(Reached::at(0, 0, false), 0.0));
        assert!(is_about(at(950), 1.0));
        assert!(is_about(Reached::times(5), 0.0), "a game has no end");
        let statuses = [at(0), at(1), at(950), Reached::times(1)].map(|at| at.status());
        assert_eq!(
            statuses,
            [Status::New, Status::Begun, Status::Done, Status::Begun]
        );
    }

    #[test]
    fn what_the_user_said_since_is_newer() {
        let id = ItemId::new(1);
        let mut progress = Progress::default();
        assert!(progress.is_older(id, 1));
        progress.note(id, ContentKind::Comic, Reached::at(3, 9, false), 5);
        progress.mark(id, false, 7);
        assert!(!progress.is_older(id, 5) && !progress.is_older(id, 7));
        assert!(progress.is_older(id, 8));
    }
}
