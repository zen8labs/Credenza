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

    /// How to show `photos`, in this order and from the one at the place `start` on, by themselves
    /// if it is a `slideshow`. They are listed in the file `list`. `gamepad_mappings` say where the
    /// buttons of gamepads are, as SDL writes it.
    pub fn launch_plan(
        &self,
        (mut photos, start): (Vec<Shown>, usize),
        (slideshow, mode): (bool, Mode),
        list: &Path,
        gamepad_mappings: &[String],
    ) -> LaunchPlan {
        // What is not text cannot be listed.
        let is_text = |photo: &Shown| photo.path.to_str().is_some();
        let start = photos.iter().take(start).filter(|it| is_text(it)).count();
        photos.retain(is_text);
        let favorites = photos
            .iter()
            .enumerate()
            .filter(|(_, photo)| photo.favorite);
        let list_of = List {
            start,
            favorites: Some(favorites.map(|(place, _)| place).collect()),
            photos: photos.into_iter().map(|photo| photo.path).collect(),
        };
        let listed = serde_json::to_string(&list_of).unwrap_or_default();
        let plan = LaunchPlan::new(&self.program)
            .arg("--stdio")
            .arg("--list")
            .arg(list)
            .file(list, listed)
            .piped(hub_pipe::quit());
        let plan = match slideshow {
            true => plan.arg("--slideshow"),
            false => plan,
        };
        let plan = match mode {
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
        Shown { path, favorite }
    }

    #[test]
    fn the_viewer_gets_a_list() {
        let viewer = PhotoViewer::new("pv".into());
        let photos = vec![shown("/p/a.jpg", false), shown("/p/\"b\"\n.jpg", true)];
        let list = Path::new("/data/list.json");
        let plan = viewer.launch_plan(
            (photos, 1),
            (true, Mode::Decorated),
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
        let expected = r#"{"photos":["/p/a.jpg","/p/\"b\"\n.jpg"],"start":1,"favorites":[1]}"#;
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
            (false, Mode::Fullscreen),
            Path::new("/l"),
            &[],
        );
        let expected = r#"{"photos":["/p/a.jpg","/p/b.jpg"],"start":1,"favorites":[1]}"#;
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
