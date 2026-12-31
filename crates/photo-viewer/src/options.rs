//! The command line.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail, ensure};

pub const USAGE: &str = "\
Usage: photo-viewer [options] <file or folder>...
       photo-viewer thumbnails
       photo-viewer formats

A folder stands for all photos in it. A single file is shown with those beside it.

  --list <file>                        the photos that are listed in this file instead
  --slideshow                          begins one
  --idle                               begins one in a random order, which ends as soon as
                                       anything is pressed or moved
  --decorated                          smaller, in a frame on a wall
  --windowed                           in a window rather than the whole screen
  --stdio                              speak to Hub over the standard input and output
  --gamepad-mapping <mapping>          where the buttons of a gamepad are, as SDL writes it;
                                       can be given several times

With thumbnails, it makes small pictures of the photos that are asked for over the standard
input. crates/hub-pipe/README.md says how, and what is in a list. With
formats, it says what the names of the photos end in that it can show on this machine";

/// What the viewer was started with.
#[derive(PartialEq, Debug)]
pub struct Options {
    /// At least one, unless there is a list.
    pub paths: Vec<PathBuf>,
    pub list: Option<PathBuf>,
    pub slideshow: bool,
    pub idle: bool,
    pub decorated: bool,
    pub windowed: bool,
    pub stdio: bool,
    pub gamepad_mappings: Vec<String>,
}

impl Options {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let mut options = Self {
            paths: Vec::new(),
            list: None,
            slideshow: false,
            idle: false,
            decorated: false,
            windowed: false,
            stdio: false,
            gamepad_mappings: Vec::new(),
        };
        while let Some(argument) = arguments.next() {
            let mut value = |name: &str| {
                let value = arguments.next();
                value.with_context(|| format!("{name} needs a value\n\n{USAGE}"))
            };
            match argument.to_str() {
                Some("--slideshow") => options.slideshow = true,
                Some("--idle") => options.idle = true,
                Some("--decorated") => options.decorated = true,
                Some("--windowed") => options.windowed = true,
                Some("--stdio") => options.stdio = true,
                Some(name @ "--list") => options.list = Some(value(name)?.into()),
                Some(name @ "--gamepad-mapping") => {
                    let mapping = value(name)?.into_string();
                    let mapping = mapping.map_err(|text| anyhow!("{text:?} is not text"))?;
                    options.gamepad_mappings.push(mapping);
                }
                Some(name) if name.starts_with("--") => {
                    bail!("unknown option {name}\n\n{USAGE}")
                }
                _ => options.paths.push(argument.into()),
            }
        }
        ensure!(
            options.paths.is_empty() == options.list.is_some(),
            "{USAGE}"
        );
        Ok(options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Options> {
        Options::parse(arguments.iter().map(OsString::from))
    }

    #[test]
    fn every_option_is_read() {
        let options = parse(&[
            "--slideshow",
            "--idle",
            "--decorated",
            "--windowed",
            "a b",
            "--gamepad-mapping",
            "0300,Pad,a:b0",
            "c.jpg",
        ]);
        let expected = Options {
            paths: vec!["a b".into(), "c.jpg".into()],
            list: None,
            slideshow: true,
            idle: true,
            decorated: true,
            windowed: true,
            stdio: false,
            gamepad_mappings: vec!["0300,Pad,a:b0".into()],
        };
        assert_eq!(options.unwrap(), expected);
        let options = parse(&["--stdio", "--list", "photos.json"]).unwrap();
        assert!(options.stdio && options.paths.is_empty());
        assert_eq!(options.list.unwrap(), PathBuf::from("photos.json"));
    }

    #[test]
    fn mistakes_are_explained() {
        for (arguments, says) in [
            (&[][..], "Usage"),
            (&["a", "--gamepad-mapping"], "needs a value"),
            (&["a", "--list", "b"], "Usage"),
            (&["a", "--loud"], "unknown option --loud"),
        ] {
            let error = parse(arguments).unwrap_err().to_string();
            assert!(error.contains(says), "{error}");
        }
    }
}
