//! The `photo-viewer` — what to start to show photos and to make small pictures of them (ADR-0114).

use std::path::{Path, PathBuf};

use hub_core::Mode;
use hub_pipe::photo::{Asked, List};
use hub_traits::LaunchPlan;

pub use hub_pipe::photo::Said;

/// The file name of the viewer, without what the platform adds to it.
pub const PROGRAM: &str = "photo-viewer";

/// A photo to show.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shown {
    pub path: PathBuf,
    pub favorite: bool,
    /// The small picture of it if it is a video, which may not be there.
    pub clip: Option<PathBuf>,
    /// Whether it is a video that could not be played.
    pub broken: bool,
}

/// How photos are shown.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Way {
    /// Whether they go on by themselves.
    pub slideshow: bool,
    /// Whether that is for a room where nobody is, and ends with the first press.
    pub idle: bool,
    /// Whether the slideshow goes on after the first one, a video that was played, and the order
    /// it has then, as [`Said::Play`] has it.
    pub after: Option<Vec<usize>>,
    pub mode: Mode,
}

/// What shows photos.
pub struct PhotoViewer {
    program: PathBuf,
}

impl PhotoViewer {
    /// The one that is `program`.
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    /// How to show `photos` in this `way`, in this order and from the one at the place `start` on. They are listed in the file `list`. `gamepad_mappings` say where the
    /// buttons of gamepads are, as SDL writes it.
    pub fn launch_plan(
        &self,
        (mut photos, start): (Vec<Shown>, usize),
        way: Way,
        list: &Path,
        gamepad_mappings: &[String],
    ) -> LaunchPlan {
        // What is not text cannot be listed.
        let is_text = |photo: &Shown| photo.path.to_str().is_some();
        let start = photos.iter().take(start).filter(|it| is_text(it)).count();
        let count = photos.len();
        photos.retain(is_text);
        let clips = photos.iter().enumerate();
        let clips = clips.filter_map(|(place, photo)| Some((place, photo.clip.clone()?)));
        let list_of = List {
            start,
            clips: clips.collect(),
            broken: places(&photos, |photo| photo.broken),
            // The places are others without what was left out.
            after: way.after.map(|order| match photos.len() == count {
                true => order,
                false => Vec::new(),
            }),
            favorites: Some(places(&photos, |photo| photo.favorite)),
            photos: photos.into_iter().map(|photo| photo.path).collect(),
        };
        let listed = serde_json::to_string(&list_of).unwrap_or_default();
        let plan = LaunchPlan::new(&self.program)
            .arg("--stdio")
            .arg("--list")
            .arg(list)
            .file(list, listed)
            .piped(hub_pipe::quit());
        let plan = match (way.idle, way.slideshow) {
            (true, _) => plan.arg("--idle"),
            (false, true) => plan.arg("--slideshow"),
            (false, false) => plan,
        };
        let plan = match way.mode {
            Mode::Decorated => plan.arg("--decorated"),
            Mode::Fullscreen => plan,
        };
        gamepad_mappings.iter().fold(plan, |plan, mapping| {
            plan.arg("--gamepad-mapping").arg(mapping)
        })
    }

    /// How to have it make small pictures. Which ones it is told while it runs, with
    /// [`Wanted`](hub_pipe::photo::Wanted).
    pub fn thumbnails_plan(&self) -> LaunchPlan {
        LaunchPlan::new(&self.program)
            .arg("thumbnails")
            .piped(hub_pipe::quit())
    }
}

/// Where the `photos` are that are like this.
fn places(photos: &[Shown], is_it: impl Fn(&Shown) -> bool) -> Vec<usize> {
    let photos = photos.iter().enumerate();
    let photos = photos.filter(|(_, photo)| is_it(photo));
    photos.map(|(place, _)| place).collect()
}

/// How to ask what the names of the photos end in that can be shown on this machine.
pub const FORMATS: &str = "formats";

/// The answer to that, which the viewer wrote.
pub fn formats(answer: &[u8]) -> Option<Vec<String>> {
    serde_json::from_slice(answer).ok()
}

/// What the `lines` of the viewer say.
pub fn said<'a>(lines: impl IntoIterator<Item = &'a str>) -> impl Iterator<Item = Said> {
    lines.into_iter().filter_map(hub_pipe::read)
}

/// The line that has photos in a frame on a wall, or on the whole screen.
pub fn decorated(on: bool) -> Option<String> {
    hub_pipe::line(&Asked::Decorated { on })
}

/// The line that tells the viewer that something of Hub is over its window, or not any more.
pub fn aside(on: bool) -> Option<String> {
    hub_pipe::line(&Asked::Aside { on })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(path: impl Into<PathBuf>, favorite: bool) -> Shown {
        let path = path.into();
        Shown {
            path,
            favorite,
            clip: None,
            broken: false,
        }
    }

    #[test]
    fn the_viewer_gets_a_list() {
        let viewer = PhotoViewer::new("pv".into());
        let clip = Shown {
            clip: Some("/small/c.jpg".into()),
            broken: true,
            ..shown("/p/c.mp4", false)
        };
        let photos = vec![
            shown("/p/a.jpg", false),
            shown("/p/\"b\"\n.jpg", true),
            clip,
        ];
        let list = Path::new("/data/list.json");
        let plan = viewer.launch_plan(
            (photos, 1),
            Way {
                slideshow: true,
                idle: false,
                after: None,
                mode: Mode::Decorated,
            },
            list,
            &["0300,Pad,a:b0".into()],
        );
        let expected = [
            "--stdio",
            "--list",
            "/data/list.json",
            "--slideshow",
            "--decorated",
            "--gamepad-mapping",
            "0300,Pad,a:b0",
        ];
        assert_eq!(plan.args_slice(), expected);
        let (path, listed) = &plan.files()[0];
        assert_eq!(path, list);
        let expected = concat!(
            r#"{"photos":["/p/a.jpg","/p/\"b\"\n.jpg","/p/c.mp4"],"start":1,"#,
            r#""favorites":[1],"clips":[[2,"/small/c.jpg"]],"broken":[2]}"#
        );
        assert_eq!(listed, expected);
    }

    #[cfg(unix)]
    #[test]
    fn a_name_that_is_no_text_is_left_out() {
        use std::os::unix::ffi::OsStringExt;
        let odd = std::ffi::OsString::from_vec(b"/p/\xff.jpg".to_vec());
        let photos = vec![
            shown("/p/a.jpg", false),
            shown(odd, false),
            shown("/p/b.jpg", true),
        ];
        let plan = PhotoViewer::new("pv".into()).launch_plan(
            (photos, 2),
            Way {
                after: Some(vec![2, 1, 0]),
                ..Way::default()
            },
            Path::new("/l"),
            &[],
        );
        // The order was of three.
        let expected = r#"{"photos":["/p/a.jpg","/p/b.jpg"],"start":1,"favorites":[1],"after":[]}"#;
        assert_eq!(plan.files()[0].1, expected);
    }

    #[test]
    fn what_makes_no_sense_is_left_out() {
        let all = [
            Said::Showing { path: "/a".into() },
            Said::Slideshow { on: true },
        ];
        let lines: Vec<_> = all.iter().filter_map(hub_pipe::line).collect();
        let lines = ["nonsense"].into_iter().chain(lines.iter().map(|it| &**it));
        assert_eq!(said(lines).collect::<Vec<_>>(), all);
    }
}
