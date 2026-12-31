//! Where things live on this machine: what Hub keeps, and content.

use std::collections::HashSet;
use std::ffi::OsString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use directories::{BaseDirs, ProjectDirs, UserDirs};
use hub_core::Library;
use hub_library::Roots;

use crate::APP_ID;
use crate::captures::{self, Folders};
use crate::programs::{consoles_folder, own_folder};

/// Names the data folder. Without it, that is the platform's usual place.
pub const DATA_VARIABLE: &str = "CREDENZA_DATA_DIR";

/// The directories this process uses.
pub struct Dirs {
    /// What Hub is called on the bus: always the same for the same data folder.
    pub bus_name: String,
    /// The database with everything Hub keeps, in the data folder.
    pub database: PathBuf,
    /// The user's home, where choosing a folder begins.
    pub home: PathBuf,
    /// Where the user's pictures are, if there is such a place.
    pub pictures: Option<PathBuf>,
    /// Where pictures and videos of the screen go, which need not exist; `None` for nowhere.
    pub captures: Option<Folders>,
    /// Where images from online services are kept; it need not exist.
    pub artwork: PathBuf,
    /// Where images the user chose are kept; the same.
    pub own_images: PathBuf,
    /// Where covers of comics are kept that were made from them; the same.
    pub comic_covers: PathBuf,
    /// Where small pictures of photos are kept, made by the photo-viewer.
    pub thumbnails: PathBuf,
    /// Where the user puts themes.
    pub themes: PathBuf,
    /// Where packed themes are unpacked to.
    pub unpacked: PathBuf,
    /// The folder with the RetroArch that comes with Hub.
    pub retroarch: PathBuf,
    /// Where everything about games is kept: what they save, and BIOS files.
    pub games: PathBuf,
    /// Where the emulators are that Hub installs, each with what it keeps; it need not exist.
    pub emulators: PathBuf,
    /// Where the browser is that Hub installs, with what it keeps; the same.
    pub browser: PathBuf,
    /// Where that is what mpv lacks to play some videos.
    pub codecs: PathBuf,
    /// The file with what Hub adds to mpv.
    pub mpv_script: PathBuf,
    /// The file with what that is told about the videos.
    pub mpv_about: PathBuf,
    /// The file with the photos that the photo-viewer is to show.
    pub photo_list: PathBuf,
    /// Where mpv listens, unless there is no place for it.
    pub mpv_socket: Option<PathBuf>,
    /// The usual places for content that exist here.
    pub default_roots: Roots,
    /// What to show instead of anything on this disk.
    pub sample: Option<Library>,
}

impl Dirs {
    /// Finds the data folder, which is `named` if it is on the command line, and the platform's
    /// conventional locations.
    pub fn resolve(named: Option<PathBuf>) -> Result<Self> {
        let base = BaseDirs::new().context("this user has no home directory")?;
        let project =
            ProjectDirs::from("", "", "credenza").context("this user has no home directory")?;
        let named = named.map(PathBuf::into_os_string);
        let named = named.or_else(|| std::env::var_os(DATA_VARIABLE));
        let data = data_folder(named, project.data_dir())?;
        let user = UserDirs::new();
        let home = base.home_dir();
        // What the user has in a RetroArch of their own says something about games.
        let retroarch = base.config_dir().join("retroarch");
        // The Flatpak build keeps its configuration in its sandbox.
        let flatpak = home.join(".var/app/org.libretro.RetroArch/config/retroarch");
        let captures = |known: Option<&Path>, fallback: &str| {
            let parent = known.map_or_else(|| home.join(fallback), Path::to_path_buf);
            parent.join(captures::FOLDER)
        };
        let captures = Folders {
            pictures: captures(user.as_ref().and_then(UserDirs::picture_dir), "Pictures"),
            covers: data.join("artwork/captures"),
            videos: captures(user.as_ref().and_then(UserDirs::video_dir), "Videos"),
        };
        let media = |known: Option<&Path>, fallback: &str| {
            existing([known.map_or_else(|| home.join(fallback), Path::to_path_buf)])
        };
        Ok(Self {
            bus_name: bus_name(&data, project.data_dir()),
            database: data.join("hub.db"),
            pictures: user
                .as_ref()
                .and_then(UserDirs::picture_dir)
                .filter(|dir| dir.is_dir())
                .map(Path::to_path_buf),
            artwork: data.join("artwork"),
            own_images: data.join("artwork/own"),
            comic_covers: data.join("artwork/comics"),
            thumbnails: data.join("artwork/photos"),
            themes: data.join("themes"),
            unpacked: data.join("unpacked"),
            retroarch: own_folder("retroarch"),
            games: data.join("games"),
            emulators: data.join("emulators"),
            browser: data.join("browser"),
            codecs: data.join("codecs"),
            mpv_script: data.join("hub.lua"),
            mpv_about: data.join("hub-videos.json"),
            photo_list: data.join("hub-photos.json"),
            mpv_socket: socket(base.runtime_dir(), &data),
            default_roots: Roots {
                pc_games: Vec::new(),
                games: existing(
                    ["ROMs", "roms", "Emulation/roms", "RetroPie/roms"].map(|dir| home.join(dir)),
                ),
                video: media(user.as_ref().and_then(UserDirs::video_dir), "Videos"),
                music: media(user.as_ref().and_then(UserDirs::audio_dir), "Music"),
                comics: existing(["Comics", "Documents/Comics"].map(|dir| home.join(dir))),
                photos: media(user.as_ref().and_then(UserDirs::picture_dir), "Pictures"),
                playlists: existing([retroarch.join("playlists"), flatpak.join("playlists")]),
                thumbnails: existing([retroarch.join("thumbnails"), flatpak.join("thumbnails")]),
                consoles: consoles_folder(),
                not_video: vec![captures.videos.clone()],
                not_photos: vec![captures.pictures.clone()],
            },
            captures: Some(captures),
            home: home.into(),
            sample: None,
        })
    }

    /// Directories for showing `sample` with the themes in `themes`. Everything that is
    /// written goes into `scratch`.
    pub fn for_sample(scratch: &Path, themes: PathBuf, sample: Library) -> Self {
        Self {
            bus_name: String::new(),
            database: scratch.join("hub.db"),
            home: scratch.into(),
            pictures: None,
            captures: None,
            artwork: scratch.join("artwork"),
            own_images: scratch.join("artwork/own"),
            comic_covers: scratch.join("artwork/comics"),
            thumbnails: scratch.join("artwork/photos"),
            themes,
            unpacked: scratch.join("unpacked"),
            retroarch: scratch.join("retroarch"),
            games: scratch.join("games"),
            emulators: scratch.join("emulators"),
            browser: scratch.join("browser"),
            codecs: scratch.join("codecs"),
            mpv_script: scratch.join("hub.lua"),
            mpv_about: scratch.join("hub-videos.json"),
            photo_list: scratch.join("hub-photos.json"),
            mpv_socket: None,
            default_roots: Roots::default(),
            sample: Some(sample),
        }
    }
}

/// The data folder: the one that is `named`, or else `default`, which is created when it is
/// missing. A named one is not: its disk may only not be mounted, and an empty library in its
/// place would look like a loss.
fn data_folder(named: Option<OsString>, default: &Path) -> Result<PathBuf> {
    let Some(named) = named.filter(|named| !named.is_empty()) else {
        std::fs::create_dir_all(default)
            .with_context(|| format!("creating {}", default.display()))?;
        return Ok(default.into());
    };
    let folder = PathBuf::from(named);
    let shown = folder.display();
    ensure!(
        folder.is_absolute(),
        "the data folder is {shown}, which is not an absolute path"
    );
    ensure!(
        folder.is_dir(),
        "the data folder is {shown}, and there is no such folder"
    );
    Ok(folder)
}

/// What the Hub is called on the bus that has its data in the folder `data`. The one with the
/// `usual` folder has the name of the application, for others to know.
fn bus_name(data: &Path, usual: &Path) -> String {
    match data == usual {
        true => APP_ID.into(),
        // No part of a name can begin with a digit.
        false => format!("{APP_ID}.D{}", mark(data)),
    }
}

/// Something short that is always the same for the folder `data`, and another for others.
fn mark(data: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The longest path a socket can have, on the systems Hub is for.
const LONGEST_SOCKET: usize = 103;

/// Where mpv listens for the Hub that has its data in the folder `data`: always the same
/// place, so that Hub finds a player again that has gone on without it. It is in `runtime`,
/// which only the user can look into, or without one in the folder itself.
fn socket(runtime: Option<&Path>, data: &Path) -> Option<PathBuf> {
    if !cfg!(unix) {
        return None;
    }
    let socket = match runtime {
        Some(runtime) => runtime.join(format!("hub-mpv-{}", mark(data))),
        None => data.join("mpv.socket"),
    };
    let fits = socket.as_os_str().len() <= LONGEST_SOCKET;
    if !fits {
        tracing::warn!(path = %socket.display(), "too long to talk to mpv through");
    }
    fits.then_some(socket)
}

/// The directories among `candidates` that exist, each once: `ROMs` and `roms`
/// are the same place on a case-insensitive filesystem, or through a link.
fn existing<const N: usize>(candidates: [PathBuf; N]) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    candidates
        .into_iter()
        .filter(|dir| dir.is_dir())
        .filter(|dir| {
            let real = dir.canonicalize();
            seen.insert(real.unwrap_or_else(|_| dir.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_socket_is_in_the_same_place_every_time_if_it_fits() {
        let run = Path::new("/run/user/1000");
        let of = |data: &str| socket(Some(run), Path::new(data));
        assert_eq!(of("/data"), of("/data"));
        assert_ne!(of("/data"), of("/other"));
        // However long the path of the folder is.
        let long = format!("/{}", "x".repeat(200));
        assert!(of(&long).is_some_and(|socket| socket.starts_with(run)));
        assert_eq!(socket(None, Path::new(&long)), None);
        let own = socket(None, Path::new("/data"));
        assert_eq!(own, Some("/data/mpv.socket".into()));
    }

    #[test]
    fn each_data_folder_has_a_name_on_the_bus() {
        let of = |data: &str| bus_name(Path::new(data), Path::new("/usual"));
        assert_eq!(of("/usual"), APP_ID);
        assert_eq!(of("/other"), of("/other"));
        assert_ne!(of("/other"), of("/another"));
        assert!(of("/other").starts_with(&format!("{APP_ID}.D")));
    }

    #[test]
    fn a_data_folder_is_created_only_where_it_was_not_named() {
        let root = std::env::temp_dir().join(format!("hub-dirs-{}", std::process::id()));
        let (default, other) = (root.join("a/default"), root.join("other"));
        let find = |named: &Path| data_folder(Some(named.into()), &default);

        assert!(find(&other).is_err() && !root.exists());
        assert!(find(Path::new("relative")).is_err() && !root.exists());
        std::fs::create_dir_all(&other).unwrap();
        assert_eq!(find(&other).unwrap(), other);
        assert!(!default.exists());
        for unset in [None, Some(OsString::new())] {
            assert_eq!(data_folder(unset, &default).unwrap(), default);
        }
        assert!(default.is_dir());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn missing_and_repeated_directories_are_dropped() {
        let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let same = here.join("src/..");
        let kept = existing([here.clone(), same, here.join("nope")]);
        assert_eq!(kept, [here]);
    }
}
