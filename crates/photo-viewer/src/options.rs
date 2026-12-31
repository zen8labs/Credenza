//! The command line.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail, ensure};

pub const USAGE: &str = "\
Usage: photo-viewer [options] <file or folder>...
       photo-viewer thumbnails

A folder stands for all photos in it. A single file is shown with those beside it.

  --windowed                           in a window rather than the whole screen
  --gamepad-mapping <mapping>          where the buttons of a gamepad are, as SDL writes it;
                                       can be given several times

With thumbnails, it makes small pictures of the photos that are asked for over the standard
input, as crates/hub-pipe/README.md says";

/// What the viewer was started with.
#[derive(PartialEq, Debug)]
pub struct Options {
    /// At least one.
    pub paths: Vec<PathBuf>,
    pub windowed: bool,
    pub gamepad_mappings: Vec<String>,
}

impl Options {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let mut options = Self {
            paths: Vec::new(),
            windowed: false,
            gamepad_mappings: Vec::new(),
        };
        while let Some(argument) = arguments.next() {
            match argument.to_str() {
                Some("--windowed") => options.windowed = true,
                Some("--gamepad-mapping") => {
                    let value = arguments.next();
                    let value = value
                        .with_context(|| format!("--gamepad-mapping needs a value\n\n{USAGE}"))?;
                    let mapping = value.into_string();
                    let mapping = mapping.map_err(|text| anyhow!("{text:?} is not text"))?;
                    options.gamepad_mappings.push(mapping);
                }
                Some(name) if name.starts_with("--") => {
                    bail!("unknown option {name}\n\n{USAGE}")
                }
                _ => options.paths.push(argument.into()),
            }
        }
        ensure!(!options.paths.is_empty(), "{USAGE}");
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
            "--windowed",
            "a b",
            "--gamepad-mapping",
            "0300,Pad,a:b0",
            "c.jpg",
        ]);
        let expected = Options {
            paths: vec!["a b".into(), "c.jpg".into()],
            windowed: true,
            gamepad_mappings: vec!["0300,Pad,a:b0".into()],
        };
        assert_eq!(options.unwrap(), expected);
    }

    #[test]
    fn mistakes_are_explained() {
        for (arguments, says) in [
            (&[][..], "Usage"),
            (&["a", "--gamepad-mapping"], "needs a value"),
            (&["a", "--loud"], "unknown option --loud"),
        ] {
            let error = parse(arguments).unwrap_err().to_string();
            assert!(error.contains(says), "{error}");
        }
    }
}
