//! The RetroArch that comes with Hub (ADR-0041): its cores and shaders, and how it is started.

use std::path::{Path, PathBuf};

use hub_core::{Core, GameSettings, Installed, LibraryItem, Shader, System};
use hub_traits::LaunchPlan;

use super::launch::graphics;
use super::{CoreInfo, CorePlatform, Gamepads, RetroArch};

/// Why a game cannot be started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unplayable {
    /// No core comes with Hub for its console.
    NoEmulator,
    /// RetroArch is not there, or the core that should be.
    Incomplete,
}

/// The RetroArch of this Hub.
pub struct Install {
    retroarch: RetroArch,
}

impl Install {
    /// The one in the folder `program`, which keeps everything about games in the folder `games`
    /// but for pictures of them, which it takes itself and puts in `screenshots`.
    pub fn new(program: &Path, games: &Path, screenshots: &Path) -> Self {
        Self {
            retroarch: RetroArch::new(program, games, screenshots),
        }
    }

    /// Where it has shaders.
    pub fn shaders(&self) -> PathBuf {
        self.retroarch.shaders()
    }

    /// The cores that are installed, by name.
    pub fn cores(&self) -> Vec<Core> {
        let Ok(files) = std::fs::read_dir(self.retroarch.cores()) else {
            return Vec::new();
        };
        let core = |file: std::fs::DirEntry| {
            let name = file.file_name();
            let id = CorePlatform::host().core_base(name.to_str()?)?;
            let info = self.info(id);
            let usual_for = System::ALL.iter();
            let usual_for = usual_for.filter(|system| system.default_core() == Some(id));
            Some(Core {
                id: id.into(),
                name: info.name.unwrap_or_else(|| id.into()),
                systems: labels(info.systems.iter()),
                usual_for: labels(usual_for),
                graphics: graphics(id),
            })
        };
        let mut cores: Vec<_> = files.flatten().filter_map(core).collect();
        cores.sort_by_cached_key(|core| (core.name.to_lowercase(), core.id.clone()));
        cores
    }

    /// What is known about the core with this base name.
    fn info(&self, core: &str) -> CoreInfo {
        let info = format!("{core}_libretro.info");
        let info = std::fs::read(self.retroarch.info().join(info)).unwrap_or_default();
        CoreInfo::parse(&String::from_utf8_lossy(&info))
    }

    /// The folder for BIOS files.
    pub fn bios_folder(&self) -> PathBuf {
        self.retroarch.bios()
    }

    /// Whether this is there to be used.
    pub fn has(&self, chosen: &Installed) -> bool {
        match chosen {
            Installed::Core(id) => self.retroarch.core_path(id).is_file(),
            Installed::Shader(path) => self.shaders().join(path).is_file(),
        }
    }

    /// `settings` with the shader named as it is stored: from the directory of shaders if
    /// it is in there, so that it is found again when that moves.
    pub fn portable(&self, mut settings: GameSettings) -> GameSettings {
        if let Some(Shader::Preset(path)) = &mut settings.shader
            && let Ok(inside) = path.strip_prefix(self.shaders())
        {
            *path = inside.to_path_buf();
        }
        settings
    }

    /// Puts the files that come with `core` where it looks for BIOS files, unless they are
    /// there. It takes no other place, and the user's are in the same folders.
    fn supply(&self, core: &str) -> std::io::Result<()> {
        let supplies = self.retroarch.supplies(core);
        let Ok(version) = std::fs::read(supplies.with_extension("version")) else {
            return Ok(());
        };
        let bios = self.retroarch.bios();
        let mark = bios.join(format!(".{core}.version"));
        if std::fs::read(&mark).is_ok_and(|there| there == version) {
            return Ok(());
        }
        copy(&supplies, &bios)?;
        std::fs::write(mark, version)
    }

    /// How `game`, which is for `system`, is started as `settings` say, for a display that waits for each frame if
    /// it `is_variable`.
    pub fn launch_plan(
        &self,
        system: System,
        game: &LibraryItem,
        settings: (&GameSettings, bool),
        gamepads: &Gamepads,
        is_variable: bool,
    ) -> Result<LaunchPlan, Unplayable> {
        let core = settings.0.core.as_deref().or(system.default_core());
        let core = core.ok_or(Unplayable::NoEmulator)?;
        let needed: [&Path; 2] = [
            &self.retroarch.executable(),
            &self.retroarch.core_path(core),
        ];
        if let Some(missing) = needed.iter().find(|file| !file.is_file()) {
            tracing::error!(path = %missing.display(), "a part of Credenza is missing");
            return Err(Unplayable::Incomplete);
        }
        if let Err(error) = self.supply(core) {
            // Those of an earlier version may do.
            tracing::error!(core, %error, "cannot copy the files a core needs");
        }
        let plan =
            self.retroarch
                .launch_plan(system, &game.source, settings, gamepads, is_variable);
        plan.ok_or(Unplayable::NoEmulator)
    }
}

/// Copies everything in the folder `from` into the folder `to`, over what is there.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

fn labels<'a>(systems: impl Iterator<Item = &'a System>) -> Vec<String> {
    systems.map(|system| system.label().into()).collect()
}

#[cfg(test)]
mod tests {
    use hub_core::ItemDetails;

    use super::*;

    #[test]
    fn cores_and_shaders_are_those_that_come_with_hub() {
        let root = std::env::temp_dir().join(format!("hub-retroarch-{}", std::process::id()));
        let (hub, games) = (root.join("retroarch"), root.join("games"));
        let install = Install::new(&hub, &games, &games);
        let game = |system: System| {
            let details = ItemDetails::Game {
                system: system.label().into(),
                region: None,
            };
            LibraryItem::new("A", "/a.sfc", None, details)
        };
        let start = |system, settings| {
            install.launch_plan(
                system,
                &game(system),
                (&settings, false),
                &Gamepads::default(),
                false,
            )
        };
        let plain = GameSettings::default;
        assert_eq!(
            start(System::Snes, plain()),
            Err(Unplayable::Incomplete),
            "nothing is there yet"
        );

        let core = |name: &str| format!("cores/{}", CorePlatform::host().core_filename(name));
        let program = install.retroarch.executable();
        for (path, contents) in [
            (program.file_name().unwrap().to_str().unwrap(), ""),
            (&core("snes9x"), ""),
            (&core("abc"), ""),
            (
                "info/snes9x_libretro.info",
                "corename = \"Snes9x\"\n\
                 database = \"Nintendo - Super Nintendo Entertainment System\"\n",
            ),
            ("cores/readme.txt", ""),
            ("shaders/crt/a.slangp", ""),
        ] {
            let path = hub.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, contents).unwrap();
        }
        let cores = install.cores();
        let names: Vec<_> = cores.iter().map(|core| core.name.as_str()).collect();
        assert_eq!(names, ["abc", "Snes9x"]);
        assert_eq!(cores[1].systems, [System::Snes.label()]);
        assert_eq!(cores[1].usual_for, [System::Snes.label()]);
        assert!(cores[0].systems.is_empty());

        let preset = hub.join("shaders/crt/a.slangp");
        let settings = install.portable(GameSettings {
            shader: Some(Shader::Preset(preset.clone())),
            ..GameSettings::default()
        });
        let shader = Some(Shader::Preset("crt/a.slangp".into()));
        assert_eq!(settings.shader, shader);
        for (chosen, there) in [
            (Installed::Core("abc".into()), true),
            (Installed::Core("xyz".into()), false),
            (Installed::Shader("crt/a.slangp".into()), true),
            (Installed::Shader("crt".into()), false),
        ] {
            assert_eq!(install.has(&chosen), there, "{chosen:?}");
        }
        let plan = start(System::Snes, settings).unwrap();
        assert!(plan.args_slice().contains(&preset.into()));
        assert_eq!(start(System::Nes, plain()), Err(Unplayable::Incomplete));
        assert_eq!(start(System::Xbox, plain()), Err(Unplayable::NoEmulator));

        // What a core needs is copied once for each version, beside what the user has there.
        let supplies = hub.join("system");
        let own = games.join("bios/dc/own.bin");
        let there = games.join("bios/dc/data.bin");
        std::fs::create_dir_all(supplies.join("snes9x/dc")).unwrap();
        std::fs::create_dir_all(own.parent().unwrap()).unwrap();
        std::fs::write(&own, "own").unwrap();
        for (version, contents, expected) in [("1", "a", "a"), ("1", "b", "a"), ("2", "c", "c")] {
            std::fs::write(supplies.join("snes9x.version"), version).unwrap();
            std::fs::write(supplies.join("snes9x/dc/data.bin"), contents).unwrap();
            start(System::Snes, plain()).unwrap();
            assert_eq!(std::fs::read_to_string(&there).unwrap(), expected);
        }
        assert_eq!(std::fs::read_to_string(&own).unwrap(), "own");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
