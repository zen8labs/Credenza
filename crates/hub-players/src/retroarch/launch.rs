//! Build a [`LaunchPlan`] for the RetroArch that comes with Hub (ADR-0041).
//!
//! RetroArch keeps no settings of its own here. Each launch gets a whole configuration, so
//! what a game does follows from what Hub knows and nothing else. This module puts that
//! together: it reads no files, consults no environment, and spawns nothing.
//!
//! - `-c <file>` — the configuration, which the plan has written before the start.
//! - `-L <core>` — the libretro core library to load.
//! - `--set-shader <preset>` — use this shader; an empty one for none.
//! - the content path, as the trailing positional argument.

use std::path::{Path, PathBuf};

use hub_core::{Aspect, Filter, GameSettings, Graphics, Picture, Shader, System, Vibration};
use hub_traits::LaunchPlan;

use super::controls;
use super::platform::CorePlatform;

/// What RetroArch, as patched for Hub, takes for its own folder. It would create a dozen empty
/// ones in that of the user's RetroArch otherwise.
const FOLDER_VARIABLE: &str = "HUB_RETROARCH_DIR";
/// Where SDL takes from what the buttons of gamepads are.
const GAMEPADS_VARIABLE: &str = "SDL_GAMECONTROLLERCONFIG";
/// Whether SDL2 goes by what is written on the buttons of a Nintendo gamepad, not by their
/// place, as Hub does.
const LABELS_VARIABLE: &str = "SDL_GAMECONTROLLER_USE_BUTTON_LABELS";

/// What is the same for every game.
///
/// What is pressed for something is in [`controls`](super::controls).
const ALWAYS: &[(&str, &str)] = &[
    // Nothing is kept, and nothing counts but this.
    ("config_save_on_exit", "false"),
    ("auto_overrides_enable", "false"),
    ("auto_remaps_enable", "false"),
    ("auto_shaders_enable", "false"),
    // It is off by itself, and then the one that is chosen (`--set-shader`) does nothing.
    ("video_shader_enable", "true"),
    ("history_list_enable", "false"),
    ("content_runtime_log", "false"),
    // It would ask a service of the system for the rights of root.
    ("gamemode_enable", "false"),
    ("video_fullscreen", "true"),
    // Gamepads.
    ("input_joypad_driver", "sdl2"),
    // Buttons that are assigned to nothing would be what it finds by itself.
    ("input_autodetect_enable", "false"),
    // One second press for both ending and restarting.
    ("quit_press_twice", "true"),
    // The options of cores are in one file, which Hub writes too.
    ("global_core_options", "true"),
    // There is no menu.
    ("input_menu_toggle_gamepad_combo", "0"),
    ("menu_show_load_content_animation", "false"),
    // Saves within the game are written while it runs, every so many seconds, or they would be
    // lost when it is killed.
    ("autosave_interval", "10"),
    ("savestate_thumbnail_enable", "false"),
    // They are sorted by Hub, which names a folder for each.
    ("sort_savefiles_enable", "false"),
    ("sort_savefiles_by_content_enable", "false"),
    ("sort_savestates_enable", "false"),
    ("sort_savestates_by_content_enable", "false"),
    ("sort_screenshots_by_content_enable", "false"),
    ("savefiles_in_content_dir", "false"),
    ("savestates_in_content_dir", "false"),
    ("systemfiles_in_content_dir", "false"),
    ("screenshots_in_content_dir", "false"),
    // Only what answers a button is told.
    ("notification_show_autoconfig", "false"),
    ("notification_show_autoconfig_fails", "false"),
    ("notification_show_patch_applied", "false"),
    ("notification_show_set_initial_disk", "false"),
    ("notification_show_refresh_rate", "false"),
];

/// How games are drawn. With "vulkan" and waiting for the screen, a game that is covered would
/// stand still, and then neither end nor save when told to.
const DRAWING: &[(&str, &str)] = &[("video_driver", "glcore"), ("video_vsync", "true")];

/// The same for [`VULKAN_CORES`]. The game keeps its pace by the sound.
const DRAWING_WITH_VULKAN: &[(&str, &str)] =
    &[("video_driver", "vulkan"), ("video_vsync", "false")];

/// The cores that need it: PPSSPP crashes with OpenGL on Wayland, because its GLEW asks for an X
/// server, and what draws Nintendo 64 as it should is made for Vulkan alone.
const VULKAN_CORES: &[&str] = &["mupen64plus_next", "ppsspp"];

/// How the core with this base name can draw 3D.
pub(super) fn graphics(core: &str) -> Graphics {
    let (most_scale, antialiasing, widescreen) = match core {
        "dolphin" => (6, true, true),
        "flycast" | "pcsx2" => (8, false, true),
        // PPSSPP has an option for smooth edges too, but crashes with it: it calls something of
        // Vulkan that RetroArch does not turn on.
        "melondsds" | "mupen64plus_next" | "ppsspp" => (8, false, false),
        "pcsx_rearmed" => (2, false, false),
        _ => (1, false, false),
    };
    Graphics {
        most_scale,
        antialiasing,
        widescreen,
    }
}

/// The options that have the core with this base name draw 3D like this. Each has names and values
/// of its own.
fn options(core: &str, picture: Picture) -> Vec<(&'static str, String)> {
    let Picture {
        scale,
        samples,
        wide,
        ..
    } = picture;
    let size = |width: u32, height: u32| {
        let scale = u32::from(scale);
        format!("{}x{}", width * scale, height * scale)
    };
    let on = |on: bool| if on { "enabled" } else { "disabled" }.to_string();
    match core {
        "dolphin" => vec![
            ("dolphin_efb_scale", scale.to_string()),
            // 1 stands for two samples, and 2 for four.
            ("dolphin_anti_aliasing", (samples / 2).to_string()),
            ("dolphin_widescreen_hack", on(wide)),
        ],
        "flycast" => vec![
            ("reicast_internal_resolution", size(640, 480)),
            // It has cheats for some games too, but with both the picture is too wide.
            ("reicast_widescreen_hack", on(wide)),
        ],
        // Only OpenGL does it, and what draws otherwise is truer to the console.
        "melondsds" => {
            let mode = if scale > 1 { "opengl" } else { "software" };
            vec![
                ("melonds_render_mode", mode.into()),
                ("melonds_opengl_resolution", scale.to_string()),
            ]
        }
        // GLideN64, which it takes by itself, draws nothing or noise in some games. This one is
        // true to the console, and only knows these sizes.
        "mupen64plus_next" => {
            let about = match scale {
                1 => "1x",
                2 | 3 => "2x",
                4..=7 => "4x",
                _ => "8x",
            };
            vec![
                ("mupen64plus-rdp-plugin", "parallel".into()),
                ("mupen64plus-rsp-plugin", "parallel".into()),
                ("mupen64plus-parallel-rdp-upscaling", about.into()),
            ]
        }
        "pcsx2" => {
            let about = match scale {
                2 => "2x Native (~720p)",
                3 => "3x Native (~1080p)",
                4 => "4x Native (~1440p/2K)",
                5 => "5x Native (~1800p/3K)",
                6 => "6x Native (~2160p/4K)",
                7 => "7x Native (~2520p)",
                8 => "8x Native (~2880p/5K)",
                _ => "1x Native (PS2)",
            };
            let shape = if wide { "enabled (16:9)" } else { "disabled" };
            vec![
                ("pcsx2_upscale_multiplier", about.into()),
                ("pcsx2_widescreen_hint", shape.into()),
            ]
        }
        "pcsx_rearmed" => vec![("pcsx_rearmed_neon_enhancement_enable", on(scale > 1))],
        "ppsspp" => vec![("ppsspp_internal_resolution", size(480, 272))],
        _ => Vec::new(),
    }
}

/// How much memory going back takes, in megabytes.
const REWIND_BUFFER: u8 = 64;

/// The RetroArch that comes with Hub, and where Hub has it keep things.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RetroArch {
    /// The folder it is in, with its cores and shaders.
    program: PathBuf,
    /// The folder for everything that is kept for games.
    kept: PathBuf,
    /// The folder for the screenshots it takes itself.
    screenshots: PathBuf,
}

impl RetroArch {
    /// The one in the folder `program`, which keeps everything in the folder `kept` but
    /// for its `screenshots`.
    pub fn new(
        program: impl Into<PathBuf>,
        kept: impl Into<PathBuf>,
        screenshots: impl Into<PathBuf>,
    ) -> Self {
        Self {
            program: program.into(),
            kept: kept.into(),
            screenshots: screenshots.into(),
        }
    }

    /// The folder its cores are in.
    pub fn cores(&self) -> PathBuf {
        self.program.join("cores")
    }

    /// The folder with what is known about them.
    pub fn info(&self) -> PathBuf {
        self.program.join("info")
    }

    /// The folder with its shaders.
    pub fn shaders(&self) -> PathBuf {
        self.program.join("shaders")
    }

    /// The program itself.
    pub fn executable(&self) -> PathBuf {
        let name = format!("retroarch{}", std::env::consts::EXE_SUFFIX);
        self.program.join(name)
    }

    /// The file of the core with this base name.
    pub fn core_path(&self, core: &str) -> PathBuf {
        let name = CorePlatform::host().core_filename(core);
        self.cores().join(name)
    }

    /// The folder with files that this core does not work without, laid out as in
    /// [`bios`](Self::bios), and beside it one that says their version. Few cores have any.
    pub fn supplies(&self, core: &str) -> PathBuf {
        self.program.join("system").join(core)
    }

    /// Where the BIOS files of consoles belong.
    pub fn bios(&self) -> PathBuf {
        self.kept.join("bios")
    }

    /// Where what games for `system` save is. It does not depend on the core, so that it is
    /// still there with another one.
    fn saves(&self, system: System) -> PathBuf {
        self.kept.join("saves").join(system.folder())
    }

    /// Where states are. No core can read those of another.
    fn states(&self, system: System, core: &str) -> PathBuf {
        self.kept.join("states").join(system.folder()).join(core)
    }

    /// Builds the launch plan that runs `content` for `system` as `settings` say. There is none
    /// for a console without a core, unless `settings` name one. If `is_variable`, the display waits for
    /// each frame.
    pub fn launch_plan(
        &self,
        system: System,
        content: &Path,
        (settings, anew): (&GameSettings, bool),
        gamepads: &Gamepads,
        is_variable: bool,
    ) -> Option<LaunchPlan> {
        let core = settings.core.as_deref().or(system.default_core())?;
        let own = self.kept.join("retroarch");
        let folders = [
            ("system_directory", self.bios()),
            ("savefile_directory", self.saves(system)),
            ("savestate_directory", self.states(system, core)),
            ("screenshot_directory", self.screenshots.clone()),
            // Where it puts the settings of cores, and unpacks archives.
            ("rgui_config_directory", own.join("config")),
            ("cache_directory", own.join("cache")),
        ];
        let core_options = self.kept.join("retroarch-core-options.cfg");
        let given = [
            ("libretro_directory", self.cores()),
            ("libretro_info_path", self.info()),
            ("video_shader_dir", self.shaders()),
            ("core_options_path", core_options.clone()),
        ];
        let paths = given.iter().chain(&folders);
        let paths = paths.map(|(key, path)| (*key, path.display().to_string()));
        let drawing = match VULKAN_CORES.contains(&core) {
            true => DRAWING_WITH_VULKAN,
            false => DRAWING,
        };
        let picture = graphics(core).on(system).picture(settings);
        let always = ALWAYS.iter().chain(drawing);
        let always = always.map(|(key, value)| (*key, value.to_string()));
        // The game has the pace of its console then. Else it would run as fast as the display can, held back
        // only by its sound, and that comes in pieces.
        let pace = [("vrr_runloop_enable", is_variable.to_string())];
        let configuration = always
            .chain(pace)
            .chain(paths)
            .chain(lines((settings, anew), system, picture))
            .chain(gamepads.lines())
            .map(|(key, value)| (key.to_string(), value))
            .chain(controls::lines(settings, system))
            .map(|(key, value)| format!("{key} = \"{value}\"\n"))
            .collect::<String>();

        let file = self.kept.join("retroarch.cfg");
        let mut plan = LaunchPlan::new(self.executable())
            .env(FOLDER_VARIABLE, own.display().to_string())
            .env(LABELS_VARIABLE, "0")
            .arg("-c")
            .arg(file.clone())
            .arg("-L")
            .arg(self.core_path(core));
        if !gamepads.mappings.is_empty() {
            plan = plan.env(GAMEPADS_VARIABLE, gamepads.mappings.join("\n"));
        }
        for (_, folder) in folders {
            plan = plan.folder(folder);
        }
        let drawn = options(core, picture).into_iter();
        let drawn = drawn.map(|(key, value)| format!("{key} = \"{value}\"\n"));
        plan = plan
            .file(file, configuration)
            .file(core_options, drawn.collect::<String>());
        if let Some(Shader::Preset(path)) = &settings.shader {
            // RetroArch would look for a relative path somewhere else.
            plan = plan.arg("--set-shader").arg(self.shaders().join(path));
        }
        Some(plan.arg(content))
    }
}

/// What it is told about gamepads, which it reads by itself.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Gamepads {
    /// Where the buttons of these and others are, as SDL writes it.
    pub mappings: Vec<String>,
    /// For how many percent of the way their sticks do nothing. It has one for all.
    pub dead_zone: u32,
    pub vibration: Vibration,
}

impl Gamepads {
    fn lines(&self) -> [(&'static str, String); 2] {
        let dead_zone = f64::from(self.dead_zone.min(100)) / 100.0;
        // It gives SDL numbers up to 65535, but the strongest that SDL knows is half of that: with
        // 100 here, all that is stronger than half would be the same.
        let vibration = self.vibration.percent() / 2;
        [
            ("input_analog_deadzone", format!("{dead_zone:.2}")),
            ("input_rumble_gain", vibration.to_string()),
        ]
    }
}

/// The number of this shape in `aspect_ratio_index`.
fn aspect_index(aspect: Aspect) -> u8 {
    match aspect {
        Aspect::Standard => 0,
        Aspect::Wide => 1,
        Aspect::SquarePixels => 21,
        Aspect::Core => 22,
        Aspect::Stretched => 24,
    }
}

/// What `settings` say as lines of a configuration, for a game for `system`. What is not set is
/// as Hub has it by default. If it begins `anew`, it is still saved where it is left.
fn lines(
    (settings, anew): (&GameSettings, bool),
    system: System,
    picture: Picture,
) -> Vec<(&'static str, String)> {
    // What is drawn for a wide screen is squeezed in any other shape.
    let wide = picture.wide.then_some(Aspect::Wide);
    let aspect = aspect_index(wide.unwrap_or_else(|| settings.aspect_on(system)));
    // It enlarges the picture itself, from pixels with straight edges.
    let is_filtered = settings.filter() != Filter::Off;
    let enlarges = |on: Option<bool>| (on.unwrap_or(false) && !is_filtered).to_string();
    let resume = settings.resume.unwrap_or(true);
    let rewind = settings.rewind.unwrap_or(system.rewinds());
    let fast = settings.fast_forward.unwrap_or(4);
    let frames = settings.run_ahead.unwrap_or(0);
    vec![
        ("aspect_ratio_index", aspect.to_string()),
        ("video_scale_integer", enlarges(settings.integer_scale)),
        ("video_smooth", enlarges(settings.smooth)),
        ("savestate_auto_save", resume.to_string()),
        ("savestate_auto_load", (resume && !anew).to_string()),
        ("rewind_enable", rewind.to_string()),
        ("fastforward_ratio", format!("{fast}.0")),
        ("rewind_buffer_size", REWIND_BUFFER.to_string()),
        ("run_ahead_enabled", (frames > 0).to_string()),
        ("run_ahead_frames", frames.max(1).to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;
    use crate::retroarch::config;

    const SNES: &str = "Nintendo - Super Nintendo Entertainment System";

    fn plan(system: System, content: &str, settings: &GameSettings) -> Option<LaunchPlan> {
        plan_with(system, content, settings, &Gamepads::default())
    }

    fn plan_with(
        system: System,
        content: &str,
        settings: &GameSettings,
        gamepads: &Gamepads,
    ) -> Option<LaunchPlan> {
        RetroArch::new("/hub/retroarch", "/data/games", "/pictures").launch_plan(
            system,
            Path::new(content),
            (settings, false),
            gamepads,
            false,
        )
    }

    /// The configuration of `plan`.
    fn settings(plan: &LaunchPlan) -> &str {
        let [(path, contents), _] = plan.files() else {
            panic!("expected two files");
        };
        assert_eq!(path, Path::new("/data/games/retroarch.cfg"));
        contents
    }

    fn core(name: &str) -> OsString {
        let file = CorePlatform::host().core_filename(name);
        Path::new("/hub/retroarch/cores").join(file).into()
    }

    #[test]
    fn a_launch_has_a_whole_configuration_and_the_content_last() {
        let game = "/roms/snes/Chrono Trigger.sfc";
        let plan = plan(System::Snes, game, &GameSettings::default()).unwrap();
        let args: [OsString; 5] = [
            "-c".into(),
            "/data/games/retroarch.cfg".into(),
            "-L".into(),
            core("snes9x"),
            game.into(),
        ];
        assert_eq!(plan.args_slice(), args);
        assert!(plan.program().starts_with("/hub/retroarch"));
        let folder = ("HUB_RETROARCH_DIR", "/data/games/retroarch");
        let env = plan.env_slice().iter();
        let mut env = env.map(|(name, value)| (name.as_str(), value.as_str()));
        assert_eq!(env.next(), Some(folder));

        let settings = settings(&plan);
        for (key, value) in [
            ("config_save_on_exit", "false"),
            ("input_joypad_driver", "sdl2"),
            ("libretro_directory", "/hub/retroarch/cores"),
            ("system_directory", "/data/games/bios"),
            (
                "savefile_directory",
                format!("/data/games/saves/{SNES}").as_str(),
            ),
            (
                "savestate_directory",
                format!("/data/games/states/{SNES}/snes9x").as_str(),
            ),
            // One goes on where a game was left, unless something else is set.
            ("savestate_auto_save", "true"),
            ("savestate_auto_load", "true"),
            ("rewind_enable", "true"),
            ("run_ahead_enabled", "false"),
            ("aspect_ratio_index", "22"),
            ("input_player8_analog_dpad_mode", "1"),
        ] {
            assert_eq!(config::value(settings, key), Some(value), "{key}");
        }
        // RetroArch uses other folders in place of those that are not there.
        for key in [
            "system_directory",
            "savefile_directory",
            "savestate_directory",
            "screenshot_directory",
            "rgui_config_directory",
            "cache_directory",
        ] {
            let folder = config::value(settings, key).map(PathBuf::from);
            assert!(plan.folders().contains(&folder.unwrap()), "{key}");
        }
    }

    #[test]
    fn nothing_is_set_twice() {
        let plan = plan(System::Snes, "/a.sfc", &GameSettings::default()).unwrap();
        let keys = settings(&plan).lines().map(|line| line.split(' ').next());
        let mut keys: Vec<_> = keys.collect();
        let all = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), all);
    }

    #[test]
    fn gamepads_are_as_the_user_has_them() {
        let options = GameSettings::default();
        let gamepads = Gamepads {
            dead_zone: 15,
            vibration: Vibration::Light,
            ..Gamepads::default()
        };
        let plan = plan_with(System::Snes, "/a.sfc", &options, &gamepads).unwrap();
        let value = |key| config::value(settings(&plan), key);
        assert_eq!(value("input_analog_deadzone"), Some("0.15"));
        assert_eq!(value("input_rumble_gain"), Some("17"));
    }

    #[test]
    fn a_game_that_begins_anew_is_still_saved() {
        let retroarch = RetroArch::new("/hub/retroarch", "/data/games", "/pictures");
        let options = GameSettings::default();
        let content = Path::new("/a.sfc");
        let plan = retroarch.launch_plan(
            System::Snes,
            content,
            (&options, true),
            &Gamepads::default(),
            false,
        );
        let plan = plan.unwrap();
        let value = |key| config::value(settings(&plan), key);
        assert_eq!(value("savestate_auto_load"), Some("false"));
        assert_eq!(value("savestate_auto_save"), Some("true"));
    }

    #[test]
    fn what_is_set_counts() {
        let options = GameSettings {
            core: Some("bsnes".into()),
            shader: Some(Shader::Preset("/shaders/crt.slangp".into())),
            aspect: Some(Aspect::SquarePixels),
            resume: Some(false),
            rewind: Some(false),
            fast_forward: Some(8),
            run_ahead: Some(2),
            ..GameSettings::default()
        };
        let gamepads = Gamepads {
            mappings: vec!["03,A,a:b0".into(), "04,B,a:b1".into()],
            ..Gamepads::default()
        };
        let plan = plan_with(System::Snes, "/a.sfc", &options, &gamepads).unwrap();
        let args = plan.args_slice();
        assert_eq!(args[3], core("bsnes"));
        assert_eq!(args[4..6], ["--set-shader", "/shaders/crt.slangp"]);
        let mappings = ("SDL_GAMECONTROLLERCONFIG", "03,A,a:b0\n04,B,a:b1");
        let mappings = (mappings.0.to_string(), mappings.1.to_string());
        assert!(plan.env_slice().contains(&mappings));
        for (key, value) in [
            (
                "savestate_directory",
                format!("/data/games/states/{SNES}/bsnes").as_str(),
            ),
            ("video_shader_enable", "true"),
            ("aspect_ratio_index", "21"),
            ("savestate_auto_load", "false"),
            ("rewind_enable", "false"),
            ("fastforward_ratio", "8.0"),
            ("run_ahead_enabled", "true"),
            ("run_ahead_frames", "2"),
        ] {
            assert_eq!(config::value(settings(&plan), key), Some(value), "{key}");
        }
    }

    #[test]
    fn a_filter_of_hub_gets_a_picture_it_can_count_the_pixels_of() {
        let filtered = |filter| {
            let options = GameSettings {
                shader: Some(Shader::Filter(filter)),
                integer_scale: Some(true),
                smooth: Some(true),
                ..GameSettings::default()
            };
            let plan = plan_with(System::Nes, "/a.nes", &options, &Gamepads::default()).unwrap();
            assert!(!plan.args_slice().contains(&"--set-shader".into()));
            let value = |key| config::value(settings(&plan), key).unwrap().to_string();
            ["aspect_ratio_index", "video_scale_integer", "video_smooth"].map(value)
        };
        assert_eq!(filtered(Filter::Off), ["22", "true", "true"]);
        assert_eq!(filtered(Filter::Crt), ["0", "false", "false"]);
    }

    #[test]
    fn cores_draw_larger_as_far_as_they_can() {
        let options = |system, scale| {
            let settings = GameSettings {
                scale,
                ..GameSettings::default()
            };
            let plan = plan(system, "/a", &settings).unwrap();
            let (path, options) = &plan.files()[1];
            let configuration = super::tests::settings(&plan);
            let named = config::value(configuration, "core_options_path");
            assert_eq!(named, path.to_str());
            options.clone()
        };
        assert_eq!(
            options(System::PlayStationPortable, Some(3)),
            "ppsspp_internal_resolution = \"1440x816\"\n"
        );
        assert_eq!(
            options(System::PlayStation, Some(8)),
            "pcsx_rearmed_neon_enhancement_enable = \"enabled\"\n"
        );
        let usual = options(System::PlayStationPortable, None);
        assert!(usual.starts_with("ppsspp_internal_resolution = \"480x272\"\n"));
        assert_eq!(options(System::Snes, Some(3)), "");
        for (scale, expected) in [
            (None, "1x"),
            (Some(2), "2x"),
            (Some(6), "4x"),
            (Some(8), "8x"),
        ] {
            let options = options(System::Nintendo64, scale);
            let value = |key| config::value(&options, key);
            assert_eq!(value("mupen64plus-parallel-rdp-upscaling"), Some(expected));
            assert_eq!(value("mupen64plus-rdp-plugin"), Some("parallel"));
        }
    }

    #[test]
    fn a_wide_picture_has_a_wide_shape() {
        let wide = GameSettings {
            aspect: Some(Aspect::Standard),
            antialiasing: Some(4),
            scale: Some(8),
            widescreen: Some(true),
            ..GameSettings::default()
        };
        let drawn = |system| {
            let plan = plan(system, "/a", &wide).unwrap();
            let shape = config::value(settings(&plan), "aspect_ratio_index");
            (shape.unwrap().to_string(), plan.files()[1].1.clone())
        };
        let has = |options: &str, key, expected| {
            assert_eq!(config::value(options, key), Some(expected), "{key}");
        };
        let (shape, options) = drawn(System::GameCube);
        assert_eq!(shape, "1");
        has(&options, "dolphin_efb_scale", "6");
        has(&options, "dolphin_anti_aliasing", "2");
        has(&options, "dolphin_widescreen_hack", "enabled");
        // It is wide by itself.
        let (shape, options) = drawn(System::Wii);
        assert_eq!(shape, "0");
        has(&options, "dolphin_widescreen_hack", "disabled");
        // They cannot.
        let (shape, options) = drawn(System::Nintendo64);
        assert_eq!(shape, "0");
        has(&options, "mupen64plus-parallel-rdp-upscaling", "8x");
        assert_eq!(drawn(System::Snes), ("0".into(), String::new()));
    }

    #[test]
    fn a_game_has_a_pace_of_its_own_if_the_display_waits_for_it() {
        let retroarch = RetroArch::new("/hub/retroarch", "/data/games", "/pictures");
        let game = GameSettings::default();
        for (is_variable, paced) in [(true, "true"), (false, "false")] {
            let gamepads = Gamepads::default();
            let content = Path::new("a.sfc");
            let plan = retroarch.launch_plan(
                System::Snes,
                content,
                (&game, false),
                &gamepads,
                is_variable,
            );
            let plan = plan.unwrap();
            let value = config::value(settings(&plan), "vrr_runloop_enable");
            assert_eq!(value, Some(paced));
        }
    }

    #[test]
    fn a_core_that_cannot_do_with_opengl_gets_vulkan() {
        let options = GameSettings::default();
        for (system, driver, waits) in [
            (System::Snes, "glcore", "true"),
            (System::PlayStationPortable, "vulkan", "false"),
            (System::Nintendo64, "vulkan", "false"),
        ] {
            let plan = plan(system, "/a", &options).unwrap();
            let value = |key| config::value(settings(&plan), key);
            assert_eq!(value("video_driver"), Some(driver));
            assert_eq!(value("video_vsync"), Some(waits));
        }
    }

    #[test]
    fn a_console_without_a_core_needs_one_to_be_named() {
        let mut options = GameSettings::default();
        assert_eq!(plan(System::Xbox, "/a.iso", &options), None);
        options.core = Some("xemu".into());
        let plan = plan(System::Xbox, "/a.iso", &options).unwrap();
        assert_eq!(plan.args_slice()[3], core("xemu"));
    }
}
