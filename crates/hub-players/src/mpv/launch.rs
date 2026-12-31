//! The command line of mpv.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use hub_core::{VideoSettings, VideoShape};
use hub_traits::LaunchPlan;
use serde::Serialize;

use super::WATCHED_PERCENT;

/// The name of the player.
pub const PROGRAM: &str = "mpv";

/// What Hub adds to mpv: controls that a gamepad works with, keeping the position while a video
/// plays, and ending if it cannot be shown.
pub const SCRIPT: &str = concat!(
    include_str!("script/borders.lua"),
    "\n",
    include_str!("script/colors.lua"),
    "\n",
    include_str!("script/position.lua"),
    "\n",
    include_str!("script/picture.lua"),
    "\n",
    include_str!("script/controls.lua")
);

/// What mpv ends with if there is nothing here to decode the video. Its own codes are smaller.
pub const NO_PICTURE: i32 = 40;

/// What the settings over a video change, which is only for as long as it plays. mpv would
/// remember it for the file.
const FOR_NOW: [&str; 5] = ["vid", "aid", "sid", "sub-scale", "sub-delay"];

/// Codecs that a receiver decodes instead of mpv.
const PASSTHROUGH: &str = "ac3,eac3,dts,dts-hd,truehd";

/// What is set for all videos, or for one. What only goes for all is left out.
fn arguments(settings: &VideoSettings) -> Vec<String> {
    let yes = |yes| if yes { "yes" } else { "no" }.to_string();
    let aspect = |shape| {
        let aspect = match shape {
            VideoShape::File => "no",
            VideoShape::Standard => "4:3",
            VideoShape::Wide => "16:9",
            VideoShape::Cinema => "2.35:1",
        };
        aspect.to_string()
    };
    let seconds = |delay: i32| format!("{:.3}", f64::from(delay) / 1000.0);
    // A track is what is meant more precisely.
    let subtitles = match (settings.subtitle_track, settings.subtitles) {
        (Some(track), _) => Some(track.to_string()),
        (None, Some(on)) => Some(if on { "auto" } else { "no" }.into()),
        (None, None) => None,
    };
    // Else there are only those that a file marks as the ones to show.
    let any = settings.subtitles == Some(true) && settings.subtitle_track.is_none();
    let options = [
        ("alang", settings.audio_language.clone()),
        ("slang", settings.subtitle_language.clone()),
        ("sid", subtitles),
        ("subs-fallback", any.then(|| yes(true))),
        (
            "sub-scale",
            settings
                .subtitle_size
                .map(|size| format!("{:.2}", f64::from(size) / 100.0)),
        ),
        ("video-aspect-override", settings.shape.map(aspect)),
        (
            "panscan",
            settings
                .fill
                .map(|crop| if crop { "1" } else { "0" }.into()),
        ),
        ("deinterlace", settings.deinterlace.map(yes)),
        ("save-position-on-quit", settings.resume.map(yes)),
        ("resume-playback", settings.resume.map(yes)),
        ("vid", settings.video_track.map(|track| track.to_string())),
        ("aid", settings.audio_track.map(|track| track.to_string())),
        ("audio-delay", settings.audio_delay.map(seconds)),
        ("sub-delay", settings.subtitle_delay.map(seconds)),
    ];
    let options = options.into_iter();
    let options = options.filter_map(|(name, value)| Some(format!("--{name}={}", value?)));
    options.collect()
}

/// A video to play.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Video {
    pub path: PathBuf,
    /// What to call it, instead of what the file does.
    pub title: String,
    /// Where it belongs, in a line: its show and which episode it is.
    pub line: String,
    /// Which episode it is.
    pub number: Option<u32>,
    /// What to call its season.
    pub season: Option<String>,
    /// How much of it was watched, from 0 to 1.
    pub seen: f32,
    /// Where it begins, in milliseconds, whatever mpv remembers.
    pub from: Option<u32>,
    /// What is other for it than for the rest.
    pub settings: VideoSettings,
}

/// What Hub says about how to play. The rest is up to mpv.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct LaunchOptions {
    /// What goes for every video that does not say otherwise.
    pub all: VideoSettings,
    /// What the controls say.
    pub texts: ControlTexts,
    /// What can be chosen for the subtitles in them.
    pub steps: Steps,
    /// The names of languages, each after what files call it.
    pub languages: Vec<(&'static str, &'static str)>,
    /// Where the buttons of gamepads are, as SDL writes it.
    pub gamepad_mappings: Vec<String>,
}

/// What the controls over a video say.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize)]
pub struct ControlTexts {
    pub video: &'static str,
    pub subtitles: &'static str,
    pub audio: &'static str,
    pub episodes: &'static str,
    pub subtitle_size: &'static str,
    pub subtitle_delay: &'static str,
    /// Having no subtitles.
    pub off: &'static str,
}

/// What is chosen by going up and down: each as mpv has it, and what to call it.
#[derive(Clone, PartialEq, Default, Debug, Serialize)]
pub struct Steps {
    pub subtitle_size: Vec<(f64, String)>,
    pub subtitle_delay: Vec<(f64, String)>,
}

/// What the script is told in a file.
#[derive(Serialize)]
struct About<'a> {
    videos: Vec<AboutVideo<'a>>,
    languages: BTreeMap<&'a str, &'a str>,
    texts: ControlTexts,
    steps: &'a Steps,
}

#[derive(Serialize)]
struct AboutVideo<'a> {
    title: &'a str,
    line: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    season: Option<&'a str>,
    seen: f32,
}

/// What there is to say about the `videos`, for the script.
fn about(videos: &[Video], options: &LaunchOptions) -> String {
    let videos = videos.iter().map(|video| AboutVideo {
        title: &video.title,
        line: &video.line,
        number: video.number,
        season: video.season.as_deref(),
        seen: video.seen,
    });
    let about = About {
        videos: videos.collect(),
        languages: options.languages.iter().copied().collect(),
        texts: options.texts,
        steps: &options.steps,
    };
    // Nothing in there can fail. Without it the script would still know the files.
    serde_json::to_string(&about).unwrap_or_default()
}

/// Where the files are that go with a launch.
#[derive(Clone, Copy, Debug)]
pub struct Files<'a> {
    /// The [`SCRIPT`]. Written before every start, so that it is that of this Hub.
    pub script: &'a Path,
    /// What the script is told about the videos.
    pub about: &'a Path,
    /// The socket to listen on, if there can be one.
    pub socket: Option<&'a Path>,
}

/// Has mpv draw by the processor if nothing else can, which it does not do by itself. Where a graphics card
/// draws, it could leave that for the processor. As it draws usually, that would only be in time for half of
/// the pictures of a film.
pub fn may_draw_by_processor(plan: LaunchPlan) -> LaunchPlan {
    plan.arg("--gpu-sw=yes").arg("--profile=fast")
}

/// The file that plays H.264, by the name that ffmpeg looks for.
pub const CODEC: &str = "libopenh264.so.8";

/// Has mpv take the codec that is in this `folder`, if it is, before that of the system.
pub fn with_codec(plan: LaunchPlan, folder: &Path) -> LaunchPlan {
    match (folder.join(CODEC).is_file(), folder.to_str()) {
        (true, Some(folder)) => plan.env("LD_LIBRARY_PATH", folder),
        _ => plan,
    }
}

/// Has mpv play the `videos` from the one at the place `start` on.
pub fn launch_plan(
    videos: &[Video],
    start: usize,
    options: &LaunchOptions,
    files: Files<'_>,
) -> LaunchPlan {
    let option = |name: &str, value: &Path| {
        let mut option = OsString::from(format!("--{name}="));
        option.push(value);
        option
    };
    let mut plan = LaunchPlan::new(PROGRAM)
        .args([
            "--fullscreen",
            // Hub is back once it ends, whatever the user's own configuration says.
            "--idle=no",
            "--keep-open=no",
            // Without this it would choose which one to go on with.
            &format!("--playlist-start={start}"),
            // A line that changes every moment is nothing for a log.
            "--term-status-msg=",
            "--input-gamepad=yes",
            // The script has its own.
            "--osc=no",
            "--osd-bar=no",
            &format!("--script-opts-append=hub-watched={WATCHED_PERCENT}"),
            &format!("--script-opts-append=hub-no-picture={NO_PICTURE}"),
        ])
        .args(FOR_NOW.map(|name| format!("--watch-later-options-remove={name}")))
        .arg(option("script-opts-append=hub-about", files.about))
        .arg(option("script", files.script))
        .file(files.script, SCRIPT)
        .file(files.about, about(videos, options));
    if let Some(socket) = files.socket {
        plan = plan.arg(option("input-ipc-server", socket));
    }

    // The one thing Hub wants without being told: mpv would begin anew every time.
    let all = VideoSettings {
        resume: Some(options.all.resume.unwrap_or(true)),
        ..options.all.clone()
    };
    plan = plan.args(arguments(&all));
    if let Some(on) = all.hardware_decoding {
        plan = plan.arg(format!("--hwdec={}", if on { "auto" } else { "no" }));
    }
    if let Some(on) = all.passthrough {
        plan = plan.arg(format!(
            "--audio-spdif={}",
            if on { PASSTHROUGH } else { "" }
        ));
    }
    for video in videos {
        // What is between these is for one file only.
        plan = plan.arg("--{");
        if !video.title.is_empty() {
            plan = plan.arg(format!("--force-media-title={}", video.title));
        }
        plan = plan.args(arguments(&video.settings));
        if let Some(from) = video.from {
            plan = plan.arg(format!("--start={}", f64::from(from) / 1000.0));
        }
        plan = plan.arg(&video.path).arg("--}");
    }
    if !options.gamepad_mappings.is_empty() {
        let mappings = options.gamepad_mappings.join("\n");
        plan = plan.env("SDL_GAMECONTROLLERCONFIG", mappings);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Files<'static> {
        Files {
            script: Path::new("/data/hub.lua"),
            about: Path::new("/data/hub.json"),
            socket: Some(Path::new("/run/mpv")),
        }
    }

    fn arguments(plan: &LaunchPlan) -> Vec<&str> {
        let arguments = plan.args_slice().iter();
        arguments
            .map(|argument| argument.to_str().unwrap())
            .collect()
    }

    fn video(path: &str, title: &str) -> Video {
        Video {
            path: path.into(),
            title: title.into(),
            ..Video::default()
        }
    }

    #[test]
    fn what_is_not_set_is_left_to_mpv() {
        let videos = [video("/v/Phim 1.mkv", "Phim, 1"), video("/v/2.mkv", "")];
        let plan = launch_plan(&videos, 1, &LaunchOptions::default(), files());
        assert_eq!(plan.program(), Path::new("mpv"));
        let expected = [
            "--fullscreen",
            "--idle=no",
            "--keep-open=no",
            "--playlist-start=1",
            "--term-status-msg=",
            "--input-gamepad=yes",
            "--osc=no",
            "--osd-bar=no",
            "--script-opts-append=hub-watched=90",
            "--script-opts-append=hub-no-picture=40",
            "--watch-later-options-remove=vid",
            "--watch-later-options-remove=aid",
            "--watch-later-options-remove=sid",
            "--watch-later-options-remove=sub-scale",
            "--watch-later-options-remove=sub-delay",
            "--script-opts-append=hub-about=/data/hub.json",
            "--script=/data/hub.lua",
            "--input-ipc-server=/run/mpv",
            "--save-position-on-quit=yes",
            "--resume-playback=yes",
            "--{",
            "--force-media-title=Phim, 1",
            "/v/Phim 1.mkv",
            "--}",
            "--{",
            "/v/2.mkv",
            "--}",
        ];
        assert_eq!(arguments(&plan), expected);
        assert_eq!(plan.files()[0], ("/data/hub.lua".into(), SCRIPT.into()));
        assert_eq!(plan.env_slice(), []);
    }

    #[test]
    fn everything_that_is_set_is_passed_on() {
        let all = VideoSettings {
            audio_language: Some("ja".into()),
            subtitle_language: Some("vi".into()),
            subtitles: Some(true),
            subtitle_size: Some(125),
            shape: Some(VideoShape::Wide),
            fill: Some(true),
            deinterlace: Some(false),
            resume: Some(false),
            hardware_decoding: Some(true),
            passthrough: Some(false),
            ..VideoSettings::default()
        };
        let own = VideoSettings {
            subtitles: Some(true),
            video_track: Some(4),
            audio_track: Some(2),
            subtitle_track: Some(3),
            audio_delay: Some(-150),
            subtitle_delay: Some(2000),
            ..VideoSettings::default()
        };
        let options = LaunchOptions {
            all,
            gamepad_mappings: vec!["03,Pad,a:b0".into(), "04,Pad,a:b1".into()],
            ..LaunchOptions::default()
        };
        let videos = [Video {
            settings: own,
            ..video("/v/1.mkv", "")
        }];
        let files = Files {
            socket: None,
            ..files()
        };
        let plan = launch_plan(&videos, 0, &options, files);
        let arguments = arguments(&plan).join(" ");
        let (_, arguments) = arguments.split_once("--script=/data/hub.lua ").unwrap();
        let expected = "--alang=ja --slang=vi --sid=auto \
            --subs-fallback=yes --sub-scale=1.25 --video-aspect-override=16:9 --panscan=1 \
            --deinterlace=no --save-position-on-quit=no --resume-playback=no --hwdec=auto \
            --audio-spdif= --{ --sid=3 --vid=4 --aid=2 --audio-delay=-0.150 --sub-delay=2.000 \
            /v/1.mkv --}";
        assert_eq!(arguments, expected);
        let mappings = "03,Pad,a:b0\n04,Pad,a:b1".to_string();
        assert_eq!(
            plan.env_slice(),
            [("SDL_GAMECONTROLLERCONFIG".into(), mappings)]
        );
    }

    #[test]
    fn one_can_begin_anew_while_the_others_go_on() {
        let anew = Video {
            from: Some(0),
            ..video("/v/1.mkv", "")
        };
        let videos = [anew, video("/v/2.mkv", "")];
        let plan = launch_plan(&videos, 0, &LaunchOptions::default(), files());
        let arguments = arguments(&plan);
        let files = arguments.iter().position(|argument| *argument == "--{");
        let expected = [
            "--{",
            "--start=0",
            "/v/1.mkv",
            "--}",
            "--{",
            "/v/2.mkv",
            "--}",
        ];
        assert_eq!(arguments[files.unwrap()..], expected);
    }

    #[test]
    fn the_script_is_told_what_plays() {
        let videos = [
            Video {
                line: "Firefly · S01E02".into(),
                number: Some(2),
                season: Some("Season 1".into()),
                seen: 0.5,
                ..video("/v/1.mkv", "The \"Train\" Job")
            },
            video("/v/2.mkv", ""),
        ];
        let options = LaunchOptions {
            texts: ControlTexts {
                off: "Off",
                ..ControlTexts::default()
            },
            steps: Steps {
                subtitle_size: vec![(1.0, "100%".into()), (1.1, "110%".into())],
                ..Steps::default()
            },
            languages: vec![("vi", "Vietnamese"), ("vie", "Vietnamese")],
            ..LaunchOptions::default()
        };
        let plan = launch_plan(&videos, 0, &options, files());
        let (path, about) = &plan.files()[1];
        assert_eq!(path, Path::new("/data/hub.json"));
        let about: serde_json::Value = serde_json::from_str(about).unwrap();
        assert_eq!(about["videos"][0]["title"], "The \"Train\" Job");
        assert_eq!(about["videos"][0]["number"], 2);
        assert_eq!(about["videos"][0]["seen"], 0.5);
        assert!(about["videos"][1].get("season").is_none());
        assert_eq!(about["languages"]["vie"], "Vietnamese");
        assert_eq!(about["texts"]["off"], "Off");
        let sizes = serde_json::json!([[1.0, "100%"], [1.1, "110%"]]);
        assert_eq!(about["steps"]["subtitle_size"], sizes);
    }
}
