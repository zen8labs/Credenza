//! Metadata and artwork from online services (ADR-0018).
//!
//! Hub asks per *subject* (a game, album, show, movie or series), not per file,
//! and only about what the user's own files leave blank. A service's answer is
//! used only if it is recognizably about the same thing: a missing cover is
//! better than a wrong one. Results, including "nothing found", are kept.
//!
//! Nothing here runs unless the user turned it on.

#![forbid(unsafe_code)]

mod cache;
mod client;
mod matching;
mod rdb;
mod sources;
mod subject;
#[cfg(test)]
mod testing;

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use hub_core::{Candidate, ItemDetails, ItemId, Library, Matches, Metadata, Service};
use hub_traits::{Answers, FileSystem};

use cache::{Answer, Cache};
use client::Client;
pub use client::{LookupError, Network, Pace};
use sources::Source;
use subject::{Lookup, lookups};

/// What the user has enabled.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Settings {
    /// Whether to go online at all.
    pub online: bool,
    /// A TMDB (v3) API key. Movies are looked up only with one.
    pub tmdb_key: Option<String>,
    /// A Comic Vine API key. Comics are looked up only with one.
    pub comicvine_key: Option<String>,
    /// A RAWG API key. Ratings of games are looked up only with one.
    pub rawg_key: Option<String>,
}

/// The outside world, as far as a lookup needs it.
pub struct Env<'a> {
    /// The way to the services.
    pub network: Network<'a>,
    /// The disk.
    pub fs: &'a (dyn FileSystem + Sync),
    /// Where to keep what the services answer.
    pub answers: &'a dyn Answers,
    /// The directory to keep their images in.
    pub artwork: &'a Path,
    /// The current time, in seconds since the Unix epoch.
    pub now: u64,
}

/// What a lookup tells while it runs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Update {
    /// Metadata found for some items.
    Found(Vec<ItemId>, Box<Metadata>),
    /// Everything cached has been sent; what follows comes from the network.
    CacheRead,
}

/// Looks up whatever `library` lacks and sends what it finds to `updates`:
/// first everything cached, then results as they come in. Returns when all is
/// looked up, or when nobody is listening any more. Where the user chose an entry in
/// `matches`, that is what counts.
pub fn enrich(
    library: &Library,
    matches: &Matches,
    settings: &Settings,
    env: &Env<'_>,
    updates: &Sender<Update>,
) {
    if !settings.online {
        return;
    }
    let cache = Cache::new(env.answers, env.fs, env.artwork, env.now);
    let mut pending = lookups(library, matches);
    let mut work = Vec::new();
    for source in sources::enabled(settings) {
        let (mine, rest) = pending
            .into_iter()
            .partition(|lookup| lookup.subject.service() == source.service());
        pending = rest;
        let Some(queue) = send_cached(library, mine, &cache, updates) else {
            return;
        };
        work.push((source, queue));
    }
    if updates.send(Update::CacheRead).is_err() {
        return;
    }
    // One thread per service: each has its own request limit to keep to, and a
    // slow one should not hold up the others.
    std::thread::scope(|scope| {
        for (mut source, queue) in work {
            let (cache, updates) = (&cache, updates.clone());
            let network = &env.network;
            scope.spawn(move || {
                let mut client = Client::new(network);
                look_up_all(
                    library,
                    source.as_mut(),
                    queue,
                    &mut client,
                    cache,
                    &updates,
                    network.cancelled,
                );
            });
        }
    });
}

/// What services have, for the user to choose from. It keeps what it fetched to search in.
pub struct Search(Vec<Box<dyn Source>>);

impl Search {
    /// Searches the services `settings` allow.
    pub fn new(settings: &Settings) -> Self {
        Self(if settings.online {
            sources::enabled(settings)
        } else {
            Vec::new()
        })
    }

    /// What `service` has under `name`, the most likely first. For a game, `system` is its
    /// console.
    pub fn candidates(
        &mut self,
        service: Service,
        name: &str,
        system: Option<&str>,
        network: &Network<'_>,
    ) -> Result<Vec<Candidate>, LookupError> {
        let mut sources = self.0.iter_mut();
        match sources.find(|source| source.service() == service) {
            Some(source) => source.candidates(name, system, &mut Client::new(network)),
            None => Ok(Vec::new()),
        }
    }
}

/// Sends what is cached about `lookups` and returns those to ask a service about, or
/// `None` when nobody is listening any more.
fn send_cached(
    library: &Library,
    lookups: Vec<Lookup>,
    cache: &Cache<'_>,
    updates: &Sender<Update>,
) -> Option<Vec<Lookup>> {
    let mut queue = Vec::new();
    let keys = lookups.iter().map(Lookup::key).collect();
    for (lookup, cached) in lookups.into_iter().zip(cache.get(keys)) {
        let fresh = cached.as_ref().is_some_and(|entry| entry.fresh);
        if let Some(answer) = cached.and_then(|entry| entry.answer)
            && !send(library, &lookup.items, answer, updates)
        {
            return None;
        }
        if !fresh {
            queue.push(lookup);
        }
    }
    Some(queue)
}

/// Works through `queue` with one service.
fn look_up_all(
    library: &Library,
    source: &mut dyn Source,
    queue: Vec<Lookup>,
    client: &mut Client<'_>,
    cache: &Cache<'_>,
    updates: &Sender<Update>,
    cancelled: &dyn Fn() -> bool,
) {
    if queue.is_empty() {
        return;
    }

    let service = source.service().name();
    let (total, mut found, mut skipped) = (queue.len(), 0, 0);
    tracing::info!(service, lookups = total, "looking up metadata");
    for lookup in queue {
        let Lookup { subject, items, .. } = &lookup;
        if cancelled() {
            return;
        }
        let lacks = |image: fn(&Metadata) -> &Option<PathBuf>| {
            let mut items = items.iter().filter_map(|&id| library.get(id));
            items.any(|item| image(&item.metadata).is_none())
        };
        let wanted = Images {
            cover: lacks(|metadata| &metadata.cover),
            background: lacks(|metadata| &metadata.background),
        };
        match look_up(source, &lookup, wanted, client, cache) {
            Ok(Some(answer)) => {
                found += 1;
                if !send(library, items, answer, updates) {
                    return;
                }
            }
            Ok(None) => tracing::debug!(service, ?subject, "no match"),
            Err(LookupError::Skip(reason)) => {
                skipped += 1;
                tracing::warn!(service, ?subject, reason, "lookup failed");
            }
            Err(LookupError::Stop(_)) if cancelled() => return,
            Err(LookupError::Stop(reason)) => {
                tracing::warn!(service, reason, "giving up until next start");
                break;
            }
        }
    }
    tracing::info!(service, total, found, skipped, "metadata lookup done");
}

/// `name` without the question marks libretro's databases have for a division
/// nobody knows: `Nintendo ???`, `Nintendo R&D?`.
fn known_developer(name: &str) -> Option<String> {
    let mut words: Vec<&str> = name.split_whitespace().collect();
    while words.last().is_some_and(|word| word.ends_with('?')) {
        words.pop();
    }
    (!words.is_empty()).then(|| words.join(" "))
}

/// Sends each of `items` what `answer` says about it, and returns whether anyone
/// is still listening.
fn send(library: &Library, items: &[ItemId], answer: Answer, updates: &Sender<Update>) -> bool {
    let Answer {
        mut metadata,
        episodes,
    } = answer;
    // Here rather than where it is found, to include what is cached.
    metadata.developer = metadata.developer.as_deref().and_then(known_developer);
    if episodes.is_empty() {
        return updates
            .send(Update::Found(items.to_vec(), Box::new(metadata)))
            .is_ok();
    }
    items.iter().all(|&id| {
        let place = library.get(id).and_then(|item| match item.details {
            ItemDetails::Video {
                season, episode, ..
            } => Some((season?, episode?)),
            _ => None,
        });
        let episode = episodes
            .iter()
            .find(|episode| Some((episode.season, episode.number)) == place);
        let mut own = Metadata {
            year: episode.and_then(|episode| episode.year),
            description: episode.and_then(|episode| episode.description.clone()),
            rating: episode.and_then(|episode| episode.rating.as_ref()?.rating()),
            credit: metadata.credit.clone(),
            ..Metadata::default()
        };
        own.fill(&metadata);
        updates.send(Update::Found(vec![id], Box::new(own))).is_ok()
    })
}

/// Which images are missing. Those the user has are not fetched.
struct Images {
    cover: bool,
    background: bool,
}

/// Looks up one thing and caches the outcome, with the images `wanted`.
fn look_up(
    source: &mut dyn Source,
    lookup: &Lookup,
    wanted: Images,
    client: &mut Client<'_>,
    cache: &Cache<'_>,
) -> Result<Option<Answer>, LookupError> {
    let key = lookup.key();
    let entry = lookup.entry.as_deref();
    let Some(found) = source.look_up(&lookup.subject, entry, client)? else {
        cache.put(&key, None)?;
        return Ok(None);
    };
    let mut image = |url: Option<String>| -> Result<_, LookupError> {
        let Some(url) = url else { return Ok(None) };
        if let Some(path) = cache.image(&url) {
            return Ok(Some(path));
        }
        match source.image(&url, client)? {
            Some(bytes) => cache.put_image(&url, &bytes).map(Some),
            None => Ok(None),
        }
    };
    let metadata = Metadata {
        cover: image(found.cover.filter(|_| wanted.cover))?,
        background: image(found.background.filter(|_| wanted.background))?,
        credit: Some(source.credit().into()),
        ..found.metadata
    };
    let answer = Answer {
        metadata,
        episodes: found.episodes,
    };
    cache.put(&key, Some(&answer))?;
    Ok(Some(answer))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use hub_core::{Entry, Group, LibraryItem, Match, Rating, Target};

    use super::*;
    use crate::testing::{FakeHttp, MemoryFs, PNG, network};

    const SEARCH: &str = "https://api.tvmaze.com/search/shows?q=Firefly";
    const EPISODES: &str = "https://api.tvmaze.com/shows/180/episodes?specials=1";
    const FOUND: &str = r#"[{"show":{"id":180,"name":"Firefly","network":{"name":"FOX"},"rating":{"average":9},"genres":["Drama","Western"],
        "summary":"<p>Space &amp; <b>cowboys</b>.</p>","image":{"original":"https://img/ff.png"}}}]"#;

    fn episode(title: &str, number: u32) -> LibraryItem {
        let details = ItemDetails::Video {
            show: Some("Firefly".into()),
            season: Some(1),
            episode: Some(number),
        };
        LibraryItem::new(title, format!("/v/{title}"), None, details)
    }

    fn online() -> Settings {
        Settings {
            online: true,
            ..Settings::default()
        }
    }

    fn run(
        library: &Library,
        settings: &Settings,
        http: &FakeHttp,
        fs: &MemoryFs,
        now: u64,
    ) -> Vec<(Vec<ItemId>, Metadata)> {
        let (sender, receiver) = channel();
        let env = Env {
            network: network(http),
            fs,
            answers: fs,
            artwork: Path::new("/artwork"),
            now,
        };
        enrich(library, &Matches::default(), settings, &env, &sender);
        drop(sender);
        let found = receiver.into_iter().filter_map(|update| match update {
            Update::Found(items, metadata) => Some((items, *metadata)),
            Update::CacheRead => None,
        });
        found.collect()
    }

    #[test]
    fn unknown_divisions_are_left_out_of_developers() {
        let known = |name| known_developer(name);
        assert_eq!(known("Nintendo ???").as_deref(), Some("Nintendo"));
        assert_eq!(known("Nintendo R&D?").as_deref(), Some("Nintendo"));
        assert_eq!(known("Nintendo R&D1").as_deref(), Some("Nintendo R&D1"));
        assert_eq!(known("???"), None);

        let library = Library::from_items(vec![episode("a", 1)]);
        let metadata = Metadata {
            developer: Some("Sega ???".into()),
            ..Metadata::default()
        };
        let answer = Answer {
            metadata,
            episodes: Vec::new(),
        };
        let (sender, receiver) = channel();
        assert!(send(&library, &[library.items()[0].id], answer, &sender));
        let Update::Found(_, sent) = receiver.recv().unwrap() else {
            panic!("nothing was found");
        };
        assert_eq!(sent.developer.as_deref(), Some("Sega"));
    }

    #[test]
    fn a_show_is_asked_about_once_and_cached() {
        let library = Library::from_items(vec![episode("a", 1), episode("b", 9)]);
        let episodes =
            br#"[{"season":1,"number":1,"airdate":"2002-09-20","summary":"<p>First.</p>","rating":{"average":7.6}},
            {"season":1,"number":null,"airdate":"","summary":null}]"#;
        let http = FakeHttp::new(&[
            (SEARCH, FOUND.as_bytes()),
            (EPISODES, episodes),
            ("https://img/ff.png", PNG),
        ]);
        let fs = MemoryFs::default();

        let updates = run(&library, &online(), &http, &fs, 1_000);
        let [(_, metadata), (_, unknown)] = &updates[..] else {
            panic!("expected an update per episode, got {updates:?}");
        };
        assert_eq!(metadata.genre.as_deref(), Some("Drama, Western"));
        assert_eq!(
            metadata.series_description.as_deref(),
            Some("Space & cowboys.")
        );
        assert_eq!(metadata.publisher.as_deref(), Some("FOX"));
        assert_eq!(metadata.description.as_deref(), Some("First."));
        assert_eq!(metadata.year, Some(2002));
        let rated = |value| Rating::new(value, 10.0, None, Some("TVmaze"));
        assert_eq!(metadata.rating, rated(7.6));
        assert_eq!(
            (&unknown.rating, &unknown.series_rating),
            (&None, &rated(9.0))
        );
        assert_eq!((unknown.year, &unknown.description), (None, &None));
        assert_eq!(unknown.cover, metadata.cover);
        assert_eq!(metadata.credit.as_deref(), Some("TVmaze (tvmaze.com)"));
        assert_eq!(fs.read(metadata.cover.as_ref().unwrap()).unwrap(), PNG);
        assert_eq!(http.requests().len(), 3);

        // The next start needs no network.
        let offline = FakeHttp::new(&[]);
        assert_eq!(run(&library, &online(), &offline, &fs, 2_000), updates);
        assert_eq!(offline.requests(), Vec::<String>::new());

        // Once stale it is still used, and refreshed.
        let year = 365 * 24 * 60 * 60;
        let http = FakeHttp::new(&[(SEARCH, b"[]")]);
        assert_eq!(run(&library, &online(), &http, &fs, year), updates);
        assert_eq!(http.requests(), [SEARCH]);
        assert_eq!(run(&library, &online(), &offline, &fs, year), []);
    }

    #[test]
    fn a_cancelled_lookup_requests_nothing_more() {
        let library = Library::from_items(vec![episode("a", 1)]);
        let http = FakeHttp::new(&[(SEARCH, FOUND.as_bytes())]);
        let env = Env {
            network: Network {
                cancelled: &|| true,
                ..network(&http)
            },
            fs: &MemoryFs::default(),
            answers: &MemoryFs::default(),
            artwork: Path::new("/artwork"),
            now: 0,
        };
        enrich(&library, &Matches::default(), &online(), &env, &channel().0);
        assert_eq!(http.requests(), Vec::<String>::new());
    }

    #[test]
    fn what_the_user_chose_is_followed() {
        let library = Library::from_items(vec![episode("a", 1)]);
        let show = br#"{"id":9,"name":"Other","genres":["Comedy"]}"#;
        let http = FakeHttp::new(&[
            (SEARCH, FOUND.as_bytes()),
            ("https://api.tvmaze.com/shows/9", show),
        ]);
        let fs = MemoryFs::default();
        let genres = |to: Option<Match>| {
            let mut matches = Matches::default();
            let show = Target::Groups(vec![Group::Show("Firefly".into())]);
            matches.set(&show, Service::TvMaze, to);
            let env = Env {
                network: network(&http),
                fs: &fs,
                answers: &fs,
                artwork: Path::new("/artwork"),
                now: 0,
            };
            let (sender, receiver) = channel();
            enrich(&library, &matches, &online(), &env, &sender);
            drop(sender);
            let found = receiver.into_iter().filter_map(|update| match update {
                Update::Found(_, metadata) => metadata.genre,
                Update::CacheRead => None,
            });
            found.collect::<Vec<_>>()
        };
        assert_eq!(genres(None), ["Drama, Western"]);
        let other = Entry {
            id: "9".into(),
            title: "Other".into(),
        };
        assert_eq!(genres(Some(Match::Entry(other))), ["Comedy"]);
        let asked = http.requests().len();
        assert_eq!(genres(Some(Match::Nothing)), Vec::<String>::new());
        // Back to what is still known.
        assert_eq!(genres(None), ["Drama, Western"]);
        assert_eq!(http.requests().len(), asked);
    }

    #[test]
    fn nothing_is_searched_while_offline() {
        let http = FakeHttp::new(&[]);
        let mut search = Search::new(&Settings::default());
        let found = search.candidates(Service::TvMaze, "Firefly", None, &network(&http));
        assert_eq!(found.unwrap(), []);
        assert_eq!(http.requests(), Vec::<String>::new());
    }

    #[test]
    fn nothing_is_requested_unless_enabled_or_needed() {
        let library = Library::from_items(vec![episode("a", 1)]);
        let http = FakeHttp::new(&[]);
        let fs = MemoryFs::default();
        assert_eq!(run(&library, &Settings::default(), &http, &fs, 0), []);

        let complete = Metadata {
            year: Some(2002),
            genre: Some("g".into()),
            description: Some("d".into()),
            series_description: Some("s".into()),
            cover: Some(PathBuf::from("/c.png")),
            background: Some(PathBuf::from("/b.png")),
            series_rating: Rating::new(9.0, 10.0, None, None),
            ..Metadata::default()
        };
        let library = Library::from_items(vec![episode("a", 1).with(&complete)]);
        assert_eq!(run(&library, &online(), &http, &fs, 0), []);

        // Without a key, movies and comics are not looked up.
        let movie = ItemDetails::Video {
            show: None,
            season: None,
            episode: None,
        };
        let library = Library::from_items(vec![LibraryItem::new("Heat", "/h", None, movie)]);
        assert_eq!(run(&library, &online(), &http, &fs, 0), []);
        assert_eq!(http.requests(), Vec::<String>::new());
    }

    #[test]
    fn nobody_is_told_of_photos() {
        let photo = ItemDetails::Photo {
            album: Some("Firefly".into()),
            taken: None,
            is_clip: false,
        };
        let photo = LibraryItem::new("Firefly", "/p/Firefly/1.jpg", Some(2002), photo);
        let library = Library::from_items(vec![photo]);
        let settings = Settings {
            tmdb_key: Some("key".into()),
            comicvine_key: Some("key".into()),
            rawg_key: Some("key".into()),
            ..online()
        };
        let http = FakeHttp::new(&[]);
        assert_eq!(run(&library, &settings, &http, &MemoryFs::default(), 0), []);
        assert_eq!(http.requests(), Vec::<String>::new());
    }

    #[test]
    fn only_missing_images_are_fetched() {
        let own = Metadata {
            cover: Some(PathBuf::from("/c.png")),
            ..Metadata::default()
        };
        let library = Library::from_items(vec![episode("a", 1).with(&own)]);
        let http = FakeHttp::new(&[(SEARCH, FOUND.as_bytes())]);
        let updates = run(&library, &online(), &http, &MemoryFs::default(), 0);
        assert!(updates[0].1.series_rating.is_some());
        assert_eq!(http.requests(), [SEARCH, EPISODES]);
    }

    #[test]
    fn what_is_cached_comes_before_the_network() {
        let library = Library::from_items(vec![episode("a", 1)]);
        let fs = MemoryFs::default();
        let http = FakeHttp::new(&[(SEARCH, FOUND.as_bytes())]);
        run(&library, &online(), &http, &fs, 0);
        let (sender, receiver) = channel();
        let env = Env {
            network: network(&http),
            fs: &fs,
            answers: &fs,
            artwork: Path::new("/artwork"),
            now: 365 * 24 * 60 * 60, // stale
        };
        enrich(&library, &Matches::default(), &online(), &env, &sender);
        let found = |update: &Update| matches!(update, Update::Found(..));
        let updates: Vec<_> = receiver.try_iter().collect();
        let order: Vec<_> = updates.iter().map(found).collect();
        assert_eq!(order, [true, false, true]);
    }

    #[test]
    fn failures_are_not_cached() {
        let library = Library::from_items(vec![episode("a", 1)]);
        let fs = MemoryFs::default();
        let bad = FakeHttp::new(&[(SEARCH, b"<html>not json")]);
        assert_eq!(run(&library, &online(), &bad, &fs, 0), []);

        let http = FakeHttp::new(&[(SEARCH, FOUND.as_bytes())]);
        let updates = run(&library, &online(), &http, &fs, 0);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].1.cover, None, "the image is gone: 404");
    }
}
