//! The `photo-viewer` — what to start to show photos and to make small pictures of them (ADR-0114).

use std::path::{Path, PathBuf};

use hub_pipe::photo::{Asked, List, Said};
use hub_traits::LaunchPlan;

/// The file name of the viewer, without what the platform adds to it.
pub const PROGRAM: &str = "photo-viewer";

/// What shows photos.
pub struct PhotoViewer {
    program: PathBuf,
}

impl PhotoViewer {
    /// The one that is `program`.
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    /// How to show `photos`, in this order and from the one at the place `start` on. They are
    /// listed in the file `list`. `gamepad_mappings` say where the buttons of gamepads are, as SDL
    /// writes it.
    pub fn launch_plan(
        &self,
        (photos, start): (Vec<PathBuf>, usize),
        list: &Path,
        gamepad_mappings: &[String],
    ) -> LaunchPlan {
        // What is not text cannot be listed.
        let is_text = |photo: &PathBuf| photo.to_str().is_some();
        let start = photos.iter().take(start).filter(|it| is_text(it)).count();
        let photos = photos.into_iter().filter(is_text).collect();
        let listed = serde_json::to_string(&List { photos, start }).unwrap_or_default();
        let plan = LaunchPlan::new(&self.program)
            .arg("--stdio")
            .arg("--list")
            .arg(list)
            .file(list, listed)
            .piped(hub_pipe::quit());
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

/// The photo that shows after what the `lines` of the viewer say, if they say that.
pub fn showing<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<PathBuf> {
    let said = lines.into_iter().filter_map(hub_pipe::read);
    said.last().map(|Said::Showing { path }| path)
}

/// The line that tells the viewer that something of Hub is over its window, or not any more.
pub fn aside(on: bool) -> Option<String> {
    hub_pipe::line(&Asked::Aside { on })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_viewer_gets_a_list() {
        let viewer = PhotoViewer::new("pv".into());
        let photos = vec!["/p/a.jpg".into(), "/p/\"b\"\n.jpg".into()];
        let list = Path::new("/data/list.json");
        let plan = viewer.launch_plan((photos, 1), list, &["0300,Pad,a:b0".into()]);
        let expected = [
            "--stdio",
            "--list",
            "/data/list.json",
            "--gamepad-mapping",
            "0300,Pad,a:b0",
        ];
        assert_eq!(plan.args_slice(), expected);
        let (path, listed) = &plan.files()[0];
        assert_eq!(path, list);
        let expected = r#"{"photos":["/p/a.jpg","/p/\"b\"\n.jpg"],"start":1}"#;
        assert_eq!(listed, expected);
    }

    #[cfg(unix)]
    #[test]
    fn a_name_that_is_no_text_is_left_out() {
        use std::os::unix::ffi::OsStringExt;
        let odd = std::ffi::OsString::from_vec(b"/p/\xff.jpg".to_vec());
        let photos = vec!["/p/a.jpg".into(), odd.into(), "/p/b.jpg".into()];
        let plan = PhotoViewer::new("pv".into()).launch_plan((photos, 2), Path::new("/l"), &[]);
        let expected = r#"{"photos":["/p/a.jpg","/p/b.jpg"],"start":1}"#;
        assert_eq!(plan.files()[0].1, expected);
    }

    #[test]
    fn the_last_photo_counts() {
        let line = |path: &str| hub_pipe::line(&Said::Showing { path: path.into() }).unwrap();
        let lines = [line("/a"), line("/b"), "nonsense".into()];
        let lines = lines.iter().map(String::as_str);
        assert_eq!(showing(lines), Some("/b".into()));
        assert_eq!(showing([]), None);
    }
}
