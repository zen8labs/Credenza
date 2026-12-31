//! What files say about a collection by itself (ADR-0086).
//!
//! A folder that stands for a collection, such as `snes/` or `Artist/Album/`, can have an
//! `info.xml` and images for it. Which collection that is, each scanner knows; what the files
//! say is read here, the same way for all.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use hub_core::{Group, ItemDetails, LibraryItem, Metadata, System};
use hub_traits::FileSystem;

use crate::art::{files_in, named};
use crate::names::parse_year;
use crate::walk::{extension, file_name, stem};
use crate::xml::records;

const COVERS: [&str; 4] = ["poster", "cover", "folder", "thumb"];
const BACKGROUNDS: [&str; 3] = ["fanart", "backdrop", "background"];

/// What comes with Hub about consoles, in the source, for a Hub that Cargo has built: a folder for
/// each, called [`System::folder`], with the files that the user's can have too.
pub fn source() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("consoles")
}

/// What is said about collections, by the names their items give them.
#[derive(Default)]
pub struct About(BTreeMap<Group, Metadata>);

impl About {
    /// Notes what a file says about `group`. What was said before counts first.
    pub(crate) fn add(&mut self, group: Group, said: &Metadata) {
        self.0.entry(group).or_default().fill(said);
    }

    /// Notes what comes with Hub, in the folder `consoles`, about those that `items` are for.
    /// Like the rest it only adds what is not said yet, so it has to be the last.
    pub(crate) fn add_consoles(
        &mut self,
        fs: &dyn FileSystem,
        consoles: &Path,
        items: &[LibraryItem],
    ) {
        let labels: BTreeSet<_> = items
            .iter()
            .filter_map(|item| match &item.details {
                ItemDetails::Game { system, .. } => Some(system.as_str()),
                _ => None,
            })
            .collect();
        for system in labels.into_iter().filter_map(System::from_label) {
            let dir = consoles.join(system.folder());
            if let Some(folder) = Folder::read(fs, &dir, &files_in(fs, &dir)) {
                self.add(Group::System(system.label().into()), &folder.said);
            }
        }
    }

    /// All of it.
    pub fn into_groups(self) -> BTreeMap<Group, Metadata> {
        self.0
    }
}

/// A folder with something to say about a collection.
pub(crate) struct Folder {
    pub(crate) dir: PathBuf,
    pub(crate) said: Metadata,
    /// Whether that is not only images.
    pub(crate) has_info: bool,
}

impl Folder {
    /// Reads what `files`, which are those in `dir`, say about it; `None` if that is nothing.
    pub(crate) fn read(fs: &dyn FileSystem, dir: &Path, files: &[PathBuf]) -> Option<Self> {
        let is_info = |file: &&PathBuf| file_name(file).eq_ignore_ascii_case("info.xml");
        let info = files.iter().find(is_info);
        let info = info.and_then(|file| read_info(fs, file));
        let has_info = info.is_some();
        let said = Metadata {
            cover: named(files, &COVERS),
            background: named(files, &BACKGROUNDS),
            ..info.unwrap_or_default()
        };
        (said != Metadata::default()).then(|| Self {
            dir: dir.into(),
            said,
            has_info,
        })
    }
}

/// What the files beside `file` say about it: `Name.xml`, `Name.jpg` and `Name-fanart.jpg`, for
/// `Name.m3u`.
pub(crate) fn beside(fs: &dyn FileSystem, file: &Path, files: &[PathBuf]) -> Metadata {
    let name = stem(file);
    let is_info = |other: &&PathBuf| extension(other) == "xml" && stem(other) == name;
    let info = files.iter().find(is_info);
    let suffixed = |names: &[&str]| {
        let names: Vec<_> = names.iter().map(|kind| format!("{name}-{kind}")).collect();
        named(files, &names.iter().map(String::as_str).collect::<Vec<_>>())
    };
    Metadata {
        cover: named(files, &[&name]).or_else(|| suffixed(&COVERS)),
        background: suffixed(&BACKGROUNDS),
        ..info
            .and_then(|file| read_info(fs, file))
            .unwrap_or_default()
    }
}

fn read_info(fs: &dyn FileSystem, file: &Path) -> Option<Metadata> {
    let xml = fs
        .read(file)
        .inspect_err(|error| tracing::warn!(path = %file.display(), %error, "cannot read info"))
        .ok()?;
    let Some((_, mut info)) = records(&xml, &["info"]).into_iter().next() else {
        tracing::warn!(path = %file.display(), "this has no readable <info>");
        return None;
    };
    Some(Metadata {
        title: info.remove("title"),
        year: info.get("year").and_then(|year| parse_year(year)),
        publisher: info.remove("publisher"),
        description: info.remove("description"),
        ..Metadata::default()
    })
}

/// Notes that something in `dir` is of `one`. A folder with things of several, or of none, is
/// of none.
pub(crate) fn agree<T: PartialEq>(
    all: &mut HashMap<PathBuf, Option<T>>,
    dir: &Path,
    one: Option<T>,
) {
    match all.get_mut(dir) {
        Some(common) if *common != one => *common = None,
        Some(_) => {}
        None => {
            all.insert(dir.into(), one);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Roots;
    use crate::testing::MemoryFs;

    fn info(title: &str) -> String {
        format!("<info><title>{title}</title></info>")
    }

    /// What is said about each collection: its title, and its cover.
    fn said(files: &[(&str, &str)]) -> Vec<(Group, Option<String>, Option<String>)> {
        let fs = MemoryFs::new(files.iter().copied());
        let roots = Roots {
            games: vec!["/games".into()],
            video: vec!["/video".into()],
            music: vec!["/music".into()],
            comics: vec!["/comics".into()],
            ..Roots::default()
        };
        let library = crate::testing::scan(&fs, &roots);
        let about = library.about().iter();
        about
            .map(|(group, said)| {
                let cover = said.cover.as_ref().map(|path| path.display().to_string());
                (group.clone(), said.title.clone(), cover)
            })
            .collect()
    }

    fn one(group: Group, title: Option<&str>, cover: Option<&str>) -> Vec<Said> {
        vec![(group, title.map(String::from), cover.map(String::from))]
    }

    type Said = (Group, Option<String>, Option<String>);

    #[test]
    fn reads_all_of_an_info() {
        let xml = "<?xml version=\"1.0\"?><info><title>SNES</title><year>1990</year>
            <publisher>Nintendo</publisher><description>Sixteen &amp; more</description></info>";
        let fs = MemoryFs::new([
            ("/s/Info.xml", xml),
            ("/s/Thumb.PNG", ""),
            ("/s/fanart.jpg", ""),
        ]);
        let files = crate::art::files_in(&fs, Path::new("/s"));
        let folder = Folder::read(&fs, Path::new("/s"), &files).unwrap();
        assert!(folder.has_info);
        let expected = Metadata {
            title: Some("SNES".into()),
            year: Some(1990),
            publisher: Some("Nintendo".into()),
            description: Some("Sixteen & more".into()),
            cover: Some("/s/Thumb.PNG".into()),
            background: Some("/s/fanart.jpg".into()),
            ..Metadata::default()
        };
        assert_eq!(folder.said, expected);

        // A broken one leaves the images.
        let fs = MemoryFs::new([("/s/info.xml", "<inf"), ("/s/cover.png", "")]);
        let files = crate::art::files_in(&fs, Path::new("/s"));
        let folder = Folder::read(&fs, Path::new("/s"), &files).unwrap();
        assert!(!folder.has_info && folder.said.cover.is_some());
        assert!(Folder::read(&fs, Path::new("/s"), &[]).is_none());
    }

    #[test]
    fn a_folder_named_after_a_console_is_about_it() {
        let console = |name: &str| Group::System(name.into());
        let snes = hub_core::System::Snes.label();
        let files = [
            ("/games/snes/info.xml", &*info("Super")),
            ("/games/snes/hacks/info.xml", &*info("Hacks")),
            ("/games/snes/hacks/a.sfc", ""),
            ("/games/Super Nintendo/cover.png", ""),
            ("/games/other/info.xml", &*info("Other")),
        ];
        // Two folders for one console add up.
        assert_eq!(
            said(&files),
            one(
                console(snes),
                Some("Super"),
                Some("/games/Super Nintendo/cover.png")
            )
        );
    }

    #[test]
    fn what_comes_with_hub_is_below_the_files_of_the_user() {
        let own = "<info><year>1990</year><description>Ours</description></info>";
        let fs = MemoryFs::new([
            (
                "/hub/Nintendo - Super Nintendo Entertainment System/info.xml",
                own,
            ),
            (
                "/hub/Nintendo - Super Nintendo Entertainment System/cover.jpg",
                "",
            ),
            ("/hub/Sega - Saturn/info.xml", own),
            (
                "/games/snes/info.xml",
                "<info><description>Mine</description></info>",
            ),
            ("/games/snes/a.sfc", ""),
        ]);
        let roots = Roots {
            games: vec!["/games".into()],
            consoles: "/hub".into(),
            ..Roots::default()
        };
        let library = crate::testing::scan(&fs, &roots);
        let snes = Metadata {
            year: Some(1990),
            description: Some("Mine".into()),
            cover: Some("/hub/Nintendo - Super Nintendo Entertainment System/cover.jpg".into()),
            ..Metadata::default()
        };
        // Nothing about a console without games.
        let console = Group::System(System::Snes.label().into());
        assert_eq!(library.about(), &[(console, snes)].into());
    }

    #[test]
    fn something_comes_with_hub_about_each_console() {
        let folders = std::fs::read_dir(source()).unwrap();
        assert_eq!(folders.count(), System::ALL.len(), "and about nothing else");
        for system in System::ALL {
            let dir = source().join(system.folder());
            let info = std::fs::read_to_string(dir.join("info.xml")).unwrap();
            let fs = MemoryFs::new([("/s/info.xml", &*info)]);
            let said = read_info(&fs, Path::new("/s/info.xml")).unwrap();
            assert!(said.description.is_some(), "{system:?}");
            // Its name is that in the code.
            assert_eq!(said.title, None, "{system:?}");
            // These were made by many, over many years.
            let is_one = !matches!(system, System::Arcade | System::Pc);
            let (year, publisher) = (said.year.is_some(), said.publisher.is_some());
            assert_eq!((year, publisher), (is_one, is_one), "{system:?}");
            // `cargo run -p hub-desktop --example console-images` draws them.
            for image in ["cover.jpg", "fanart.jpg"] {
                assert!(dir.join(image).is_file(), "{system:?}");
            }
        }
    }

    #[test]
    fn a_folder_is_about_its_show_or_all_movies() {
        let show = [
            ("/video/Shows/info.xml", &*info("Shows")),
            ("/video/Shows/Firefly/info.xml", &*info("Serenity")),
            ("/video/Shows/Firefly/Season 01/poster.jpg", ""),
            ("/video/Shows/Firefly/Season 01/S01E01.mkv", ""),
        ];
        let firefly = Group::Show("Firefly".into());
        assert_eq!(said(&show), one(firefly, Some("Serenity"), None));

        // By its name an image is enough, but not one of a movie.
        let movies = [
            ("/video/Movies/cover.jpg", ""),
            ("/video/Movies/Akira (1988)/poster.jpg", ""),
            ("/video/Movies/Akira (1988)/Akira.mkv", ""),
        ];
        let cover = Some("/video/Movies/cover.jpg");
        assert_eq!(said(&movies), one(Group::Movies, None, cover));

        // With any other name it needs an `info.xml`.
        let mut phim = [
            ("/video/Phim/info.xml", &*info("Phim")),
            ("/video/Phim/thumb.jpg", ""),
            ("/video/Phim/Akira (1988)/Akira.mkv", ""),
        ];
        let cover = Some("/video/Phim/thumb.jpg");
        assert_eq!(said(&phim), one(Group::Movies, Some("Phim"), cover));
        phim[0].0 = "/video/Phim/other.xml";
        assert_eq!(said(&phim), []);
    }

    #[test]
    fn a_folder_is_about_its_album_or_artist() {
        let artist = |name: &str| Group::Artist(name.into());
        let album = |artist: &str, album: &str| Group::Album {
            artist: Some(artist.into()),
            album: album.into(),
        };
        let files = [
            ("/music/info.xml", &*info("Music")),
            ("/music/Queen/info.xml", &*info("ignored later")),
            ("/music/Queen/folder.jpg", ""),
            ("/music/Queen/Jazz/info.xml", &*info("JAZZ")),
            ("/music/Queen/Jazz/01 A.mp3", ""),
        ];
        let expected = [
            one(
                artist("Queen"),
                Some("ignored later"),
                Some("/music/Queen/folder.jpg"),
            ),
            one(album("Queen", "Jazz"), Some("JAZZ"), None),
        ];
        assert_eq!(said(&files), expected.concat());
        assert!(is_none_of_music(
            "/music/Mixed",
            &["Queen/A/1.mp3", "Björk/B/1.mp3"]
        ));
    }

    /// Whether nothing is said by `dir`, which has these tracks and an `info.xml`.
    fn is_none_of_music(dir: &str, tracks: &[&str]) -> bool {
        let info = info("Mixed");
        let mut files = vec![(format!("{dir}/info.xml"), info.as_str())];
        files.extend(tracks.iter().map(|track| (format!("{dir}/{track}"), "")));
        let files: Vec<_> = files.iter().map(|(path, text)| (&**path, *text)).collect();
        said(&files).is_empty()
    }

    #[test]
    fn files_beside_a_playlist_are_about_it() {
        let list = "#EXTM3U\nQueen/Jazz/01 A.mp3\nQueen/Miracle/01 B.mp3";
        let files = [
            ("/music/Evening.m3u", list),
            ("/music/Evening.xml", &*info("Late")),
            ("/music/Evening.jpg", ""),
            ("/music/Queen/Jazz/01 A.mp3", ""),
            ("/music/Queen/Miracle/01 B.mp3", ""),
        ];
        let playlist = Group::Playlist {
            name: "Evening".into(),
            file: "/music/Evening.m3u".into(),
        };
        let cover = Some("/music/Evening.jpg");
        assert_eq!(said(&files), one(playlist, Some("Late"), cover));
    }

    #[test]
    fn a_folder_is_about_the_series_of_its_comics() {
        let files = [
            ("/comics/Bone/info.xml", &*info("BONE")),
            ("/comics/Bone/cover.jpg", ""),
            ("/comics/Bone/001.cbz", ""),
            ("/comics/Mixed/info.xml", &*info("Mixed")),
            ("/comics/Mixed/Akira #1.cbz", ""),
            ("/comics/Mixed/Saga #1.cbz", ""),
        ];
        let bone = Group::Series("Bone".into());
        let cover = Some("/comics/Bone/cover.jpg");
        assert_eq!(said(&files), one(bone, Some("BONE"), cover));
    }
}
