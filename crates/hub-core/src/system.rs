//! Consoles: what they are called, how their games are recognized, and the libretro core that
//! plays them.
//!
//! A [`System`] is a console whose games Hub knows. Most map to a core that comes with Hub, by
//! its **base name** — the stable identifier (`snes9x`, `mgba`) that is the same on every OS.

/// A game system.
///
/// This is the single place a new console enters the library and the handoff
/// path. All but a few have a core that comes with Hub
/// ([`default_core`](System::default_core)), which
/// [`GameSettings::core`](crate::GameSettings::core) overrides. The others need an emulator
/// that the user adds (ADR-0041).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum System {
    /// Atari 2600.
    Atari2600,
    /// Atari 5200.
    Atari5200,
    /// Atari 7800.
    Atari7800,
    /// Atari Lynx.
    Lynx,
    /// Atari Jaguar.
    Jaguar,
    /// ColecoVision.
    ColecoVision,
    /// Mattel Intellivision.
    Intellivision,
    /// Vectrex.
    Vectrex,
    /// Nintendo Entertainment System / Famicom.
    Nes,
    /// Nintendo Famicom Disk System, which needs a BIOS.
    FamicomDisk,
    /// Super Nintendo Entertainment System / Super Famicom.
    Snes,
    /// Nintendo 64.
    Nintendo64,
    /// Nintendo GameCube.
    GameCube,
    /// Nintendo Wii.
    Wii,
    /// Nintendo Game Boy and Game Boy Color.
    GameBoy,
    /// Nintendo Game Boy Advance.
    GameBoyAdvance,
    /// Nintendo DS.
    NintendoDs,
    /// Nintendo Virtual Boy.
    VirtualBoy,
    /// Sega SG-1000.
    Sg1000,
    /// Sega Master System / Mark III.
    MasterSystem,
    /// Sega Game Gear.
    GameGear,
    /// Sega Genesis / Mega Drive.
    Genesis,
    /// Sega CD / Mega-CD.
    SegaCd,
    /// Sega 32X.
    Sega32x,
    /// Sega Saturn.
    Saturn,
    /// Sega Dreamcast.
    Dreamcast,
    /// NEC PC Engine / TurboGrafx-16.
    PcEngine,
    /// NEC PC Engine CD / TurboGrafx-CD.
    PcEngineCd,
    /// SNK Neo Geo.
    NeoGeo,
    /// SNK Neo Geo Pocket and Pocket Color.
    NeoGeoPocket,
    /// Bandai WonderSwan and WonderSwan Color.
    WonderSwan,
    /// 3DO Interactive Multiplayer.
    ThreeDo,
    /// Arcade boards, as named by MAME and FinalBurn Neo.
    Arcade,
    /// Sony PlayStation.
    PlayStation,
    /// Sony PlayStation 2.
    PlayStation2,
    /// Sony PlayStation 3.
    PlayStation3,
    /// Sony PlayStation Portable.
    PlayStationPortable,
    /// Microsoft Xbox.
    Xbox,
    /// Microsoft Xbox 360.
    Xbox360,
    /// A PC, whose games are programs that the user adds one by one (ADR-0079).
    Pc,
}

/// Everything known about one system.
struct Profile {
    label: &'static str,
    databases: &'static [&'static str],
    /// Names a ROM folder goes by, normalized, besides the label and databases.
    folders: &'static [&'static str],
    /// File extensions only this system uses.
    own: &'static [&'static str],
    /// Extensions it shares with other systems, or that mean something else
    /// elsewhere: `bin`, `iso`, and `md`, which is Markdown.
    shared: &'static [&'static str],
    /// Whether ROMs are launched from inside an archive. Disc images are not.
    archives: bool,
    /// The core that comes with Hub for it; `vendor/retroarch/build.sh` reads them here.
    core: Option<&'static str>,
}

impl System {
    /// Every system.
    pub const ALL: [System; 40] = [
        System::Atari2600,
        System::Atari5200,
        System::Atari7800,
        System::Lynx,
        System::Jaguar,
        System::ColecoVision,
        System::Intellivision,
        System::Vectrex,
        System::Nes,
        System::FamicomDisk,
        System::Snes,
        System::Nintendo64,
        System::GameCube,
        System::Wii,
        System::GameBoy,
        System::GameBoyAdvance,
        System::NintendoDs,
        System::VirtualBoy,
        System::Sg1000,
        System::MasterSystem,
        System::GameGear,
        System::Genesis,
        System::SegaCd,
        System::Sega32x,
        System::Saturn,
        System::Dreamcast,
        System::PcEngine,
        System::PcEngineCd,
        System::NeoGeo,
        System::NeoGeoPocket,
        System::WonderSwan,
        System::ThreeDo,
        System::Arcade,
        System::PlayStation,
        System::PlayStation2,
        System::PlayStation3,
        System::PlayStationPortable,
        System::Xbox,
        System::Xbox360,
        System::Pc,
    ];

    /// The one table the methods below read. The cores are RetroArch's usual
    /// choices, by the names its build server publishes them under.
    const fn profile(self) -> Profile {
        match self {
            System::Atari2600 => Profile {
                label: "Atari 2600",
                databases: &["Atari - 2600"],
                folders: &["vcs"],
                own: &["a26"],
                shared: &["bin"],
                archives: true,
                core: Some("stella"),
            },
            System::Atari5200 => Profile {
                label: "Atari 5200",
                databases: &["Atari - 5200"],
                folders: &[],
                own: &["a52"],
                shared: &["bin"],
                archives: true,
                core: Some("a5200"),
            },
            System::Atari7800 => Profile {
                label: "Atari 7800",
                databases: &["Atari - 7800"],
                folders: &[],
                own: &["a78"],
                shared: &["bin"],
                archives: true,
                core: Some("prosystem"),
            },
            System::Lynx => Profile {
                label: "Atari Lynx",
                databases: &["Atari - Lynx"],
                folders: &["lynx"],
                own: &["lnx"],
                shared: &[],
                archives: true,
                core: Some("handy"),
            },
            System::Jaguar => Profile {
                label: "Atari Jaguar",
                databases: &["Atari - Jaguar"],
                folders: &["jaguar"],
                own: &["j64"],
                shared: &["jag", "rom"],
                archives: true,
                core: Some("virtualjaguar"),
            },
            System::ColecoVision => Profile {
                label: "ColecoVision",
                databases: &["Coleco - ColecoVision"],
                folders: &["coleco"],
                own: &[],
                shared: &["col", "rom", "bin"],
                archives: true,
                core: Some("gearcoleco"),
            },
            System::Intellivision => Profile {
                label: "Intellivision",
                databases: &["Mattel - Intellivision"],
                folders: &["intv"],
                own: &[],
                shared: &["int", "rom", "bin"],
                archives: true,
                core: Some("freeintv"),
            },
            System::Vectrex => Profile {
                label: "Vectrex",
                databases: &["GCE - Vectrex"],
                folders: &[],
                own: &[],
                shared: &["vec", "bin"],
                archives: true,
                core: Some("vecx"),
            },
            System::Nes => Profile {
                label: "NES",
                databases: &["Nintendo - Nintendo Entertainment System"],
                folders: &["famicom", "fc"],
                own: &["nes", "unf", "unif"],
                shared: &[],
                archives: true,
                core: Some("fceumm"),
            },
            System::FamicomDisk => Profile {
                label: "Famicom Disk System",
                databases: &["Nintendo - Family Computer Disk System"],
                folders: &["fds"],
                own: &["fds"],
                shared: &[],
                archives: true,
                core: Some("fceumm"),
            },
            System::Snes => Profile {
                label: "Super Nintendo",
                databases: &["Nintendo - Super Nintendo Entertainment System"],
                folders: &["snes", "sfc", "superfamicom", "snesna"],
                own: &["sfc", "smc"],
                shared: &[],
                archives: true,
                core: Some("snes9x"),
            },
            System::Nintendo64 => Profile {
                label: "Nintendo 64",
                databases: &["Nintendo - Nintendo 64"],
                folders: &["n64"],
                own: &["n64", "z64", "v64"],
                shared: &[],
                archives: true,
                core: Some("mupen64plus_next"),
            },
            System::GameCube => Profile {
                label: "GameCube",
                databases: &["Nintendo - GameCube"],
                folders: &["gc", "ngc"],
                own: &["gcm"],
                shared: &["iso", "rvz", "gcz", "ciso", "wia", "dol"],
                archives: false,
                core: Some("dolphin"),
            },
            System::Wii => Profile {
                label: "Wii",
                databases: &["Nintendo - Wii"],
                folders: &[],
                own: &["wbfs"],
                shared: &["iso", "rvz", "gcz", "ciso", "wia", "wad", "dol"],
                archives: false,
                core: Some("dolphin"),
            },
            System::GameBoy => Profile {
                label: "Game Boy",
                databases: &["Nintendo - Game Boy", "Nintendo - Game Boy Color"],
                folders: &["gb", "gbc", "gameboycolor"],
                own: &["gb", "gbc"],
                shared: &[],
                archives: true,
                core: Some("gambatte"),
            },
            System::GameBoyAdvance => Profile {
                label: "Game Boy Advance",
                databases: &["Nintendo - Game Boy Advance"],
                folders: &["gba"],
                own: &["gba"],
                shared: &[],
                archives: true,
                core: Some("mgba"),
            },
            System::NintendoDs => Profile {
                label: "Nintendo DS",
                databases: &["Nintendo - Nintendo DS"],
                folders: &["nds", "ds"],
                own: &["nds"],
                shared: &[],
                archives: true,
                core: Some("melondsds"),
            },
            System::VirtualBoy => Profile {
                label: "Virtual Boy",
                databases: &["Nintendo - Virtual Boy"],
                folders: &["vb"],
                own: &[],
                shared: &["vb", "vboy", "bin"],
                archives: true,
                core: Some("mednafen_vb"),
            },
            System::Sg1000 => Profile {
                label: "SG-1000",
                databases: &["Sega - SG-1000"],
                folders: &[],
                own: &[],
                shared: &["sg", "bin"],
                archives: true,
                core: Some("genesis_plus_gx"),
            },
            System::MasterSystem => Profile {
                label: "Master System",
                databases: &["Sega - Master System - Mark III"],
                folders: &["sms", "segamastersystem", "markiii"],
                own: &["sms"],
                shared: &["bin"],
                archives: true,
                core: Some("genesis_plus_gx"),
            },
            System::GameGear => Profile {
                label: "Game Gear",
                databases: &["Sega - Game Gear"],
                folders: &["gg"],
                own: &["gg"],
                shared: &["bin"],
                archives: true,
                core: Some("genesis_plus_gx"),
            },
            System::Genesis => Profile {
                label: "Genesis / Mega Drive",
                databases: &["Sega - Mega Drive - Genesis"],
                folders: &["genesis", "megadrive", "md", "segagenesis", "segamegadrive"],
                own: &["gen", "smd"],
                shared: &["md", "bin"],
                archives: true,
                core: Some("genesis_plus_gx"),
            },
            System::SegaCd => Profile {
                label: "Sega CD",
                databases: &["Sega - Mega-CD - Sega CD"],
                folders: &["megacd", "scd"],
                own: &[],
                shared: &["cue", "chd", "m3u", "iso"],
                archives: false,
                core: Some("genesis_plus_gx"),
            },
            System::Sega32x => Profile {
                label: "Sega 32X",
                databases: &["Sega - 32X"],
                folders: &["32x"],
                own: &["32x"],
                shared: &["bin"],
                archives: true,
                core: Some("picodrive"),
            },
            System::Saturn => Profile {
                label: "Saturn",
                databases: &["Sega - Saturn"],
                folders: &[],
                own: &[],
                shared: &["cue", "chd", "m3u", "ccd", "iso"],
                archives: false,
                core: Some("mednafen_saturn"),
            },
            System::Dreamcast => Profile {
                label: "Dreamcast",
                databases: &["Sega - Dreamcast"],
                folders: &["dc"],
                own: &["gdi", "cdi"],
                shared: &["chd", "cue", "m3u"],
                archives: false,
                core: Some("flycast"),
            },
            System::PcEngine => Profile {
                label: "PC Engine / TurboGrafx-16",
                databases: &["NEC - PC Engine - TurboGrafx 16"],
                folders: &["pcengine", "pce", "tg16", "turbografx16"],
                own: &["pce"],
                shared: &[],
                archives: true,
                core: Some("mednafen_pce"),
            },
            System::PcEngineCd => Profile {
                label: "PC Engine CD / TurboGrafx-CD",
                databases: &["NEC - PC Engine CD - TurboGrafx-CD"],
                folders: &["pcenginecd", "pcecd", "tgcd", "tg16cd", "turbografxcd"],
                own: &[],
                shared: &["cue", "chd", "m3u", "ccd"],
                archives: false,
                core: Some("mednafen_pce"),
            },
            System::NeoGeo => Profile {
                label: "Neo Geo",
                databases: &["SNK - Neo Geo"],
                folders: &[],
                own: &["neo"],
                shared: &[],
                archives: true,
                core: Some("fbneo"),
            },
            System::NeoGeoPocket => Profile {
                label: "Neo Geo Pocket",
                databases: &["SNK - Neo Geo Pocket", "SNK - Neo Geo Pocket Color"],
                folders: &["ngp", "ngpc", "neogeopocketcolor"],
                own: &["ngp", "ngc"],
                shared: &[],
                archives: true,
                core: Some("mednafen_ngp"),
            },
            System::WonderSwan => Profile {
                label: "WonderSwan",
                databases: &["Bandai - WonderSwan", "Bandai - WonderSwan Color"],
                folders: &["ws", "wsc", "wonderswancolor"],
                own: &["ws", "wsc"],
                shared: &[],
                archives: true,
                core: Some("mednafen_wswan"),
            },
            System::ThreeDo => Profile {
                label: "3DO",
                databases: &["The 3DO Company - 3DO"],
                folders: &[],
                own: &[],
                shared: &["cue", "chd", "iso"],
                archives: false,
                core: Some("opera"),
            },
            System::Arcade => Profile {
                label: "Arcade",
                databases: &["FBNeo - Arcade Games"],
                folders: &["mame", "fbneo", "fba"],
                own: &[],
                shared: &[],
                archives: true,
                core: Some("fbneo"),
            },
            System::PlayStation => Profile {
                label: "PlayStation",
                databases: &["Sony - PlayStation"],
                folders: &["psx", "ps1", "playstation1"],
                own: &[],
                shared: &["cue", "chd", "m3u", "pbp", "iso", "img", "bin", "ccd"],
                archives: false,
                core: Some("pcsx_rearmed"),
            },
            System::PlayStation2 => Profile {
                label: "PlayStation 2",
                databases: &["Sony - PlayStation 2"],
                folders: &["ps2"],
                own: &[],
                shared: &["iso", "chd", "cso", "zso", "cue", "m3u", "gz"],
                archives: false,
                core: Some("pcsx2"),
            },
            System::PlayStation3 => Profile {
                label: "PlayStation 3",
                databases: &["Sony - PlayStation 3"],
                folders: &["ps3"],
                own: &[],
                shared: &["iso", "pkg"],
                archives: false,
                core: None,
            },
            System::PlayStationPortable => Profile {
                label: "PSP",
                databases: &["Sony - PlayStation Portable"],
                folders: &[],
                own: &[],
                shared: &["iso", "cso", "chd", "pbp"],
                archives: false,
                core: Some("ppsspp"),
            },
            System::Xbox => Profile {
                label: "Xbox",
                databases: &["Microsoft - Xbox"],
                folders: &[],
                own: &[],
                shared: &["iso", "xiso"],
                archives: false,
                core: None,
            },
            System::Xbox360 => Profile {
                label: "Xbox 360",
                databases: &["Microsoft - Xbox 360"],
                folders: &["x360"],
                own: &[],
                shared: &["iso", "zar"],
                archives: false,
                core: None,
            },
            // No file is known to be a game by its name: most programs are none.
            System::Pc => Profile {
                label: "PC",
                databases: &["PC"],
                folders: &[],
                own: &[],
                shared: &[],
                archives: false,
                core: None,
            },
        }
    }

    /// The display name, which also identifies the system in the library.
    pub const fn label(self) -> &'static str {
        self.profile().label
    }

    /// The system with this [`label`](System::label).
    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|system| system.label() == label)
    }

    /// A name to type for it: that for people, without spaces and what it is called elsewhere.
    pub fn short_name(self) -> String {
        let label = self.label();
        let name = label.split_once(" / ").map_or(label, |(name, _)| name);
        name.to_lowercase().replace(' ', "-")
    }

    /// Whether files are named by a standard code, such as `sf2`, rather than
    /// by the title of the game.
    pub fn files_are_codes(self) -> bool {
        matches!(self, System::Arcade | System::NeoGeo)
    }

    /// The names of the databases RetroArch files this system's games under.
    /// Its thumbnail directories and repositories are named after them.
    pub const fn databases(self) -> &'static [&'static str] {
        self.profile().databases
    }

    /// The system a ROM folder or RetroArch playlist is named after.
    ///
    /// Recognizes the EmulationStation/RetroPie short names and the full
    /// No-Intro/Redump names RetroArch uses, ignoring case and punctuation.
    pub fn from_name(name: &str) -> Option<Self> {
        let name = normalize(name);
        Self::ALL.into_iter().find(|system| {
            let Profile {
                label,
                databases,
                folders,
                ..
            } = system.profile();
            folders.contains(&name.as_str())
                || normalize(label) == name
                || databases.iter().any(|database| normalize(database) == name)
        })
    }

    /// The system a ROM's file extension identifies by itself.
    ///
    /// Extensions several systems share (`bin`, `zip`), or that mean something
    /// else entirely (`md` is Markdown), identify nothing; such a file needs a
    /// folder that names its system.
    pub fn from_extension(extension: &str) -> Option<Self> {
        let extension = extension.to_ascii_lowercase();
        let owns = |system: &System| system.profile().own.contains(&extension.as_str());
        Self::ALL.into_iter().find(owns)
    }

    /// Whether a file with this extension, found in this system's folder, is
    /// something its core can load.
    pub fn accepts(self, extension: &str) -> bool {
        let extension = extension.to_ascii_lowercase();
        let extension = extension.as_str();
        let profile = self.profile();
        profile.own.contains(&extension)
            || profile.shared.contains(&extension)
            || (profile.archives && matches!(extension, "zip" | "7z"))
    }

    /// What a folder for things of this system is called: its name in libretro's databases, as
    /// labels can have a slash, and may change.
    pub const fn folder(self) -> &'static str {
        self.profile().databases[0]
    }

    /// Whether going back in a game works without asking for it: the states of these are small,
    /// and quick to make, as that is done for every frame.
    pub const fn rewinds(self) -> bool {
        !matches!(
            self,
            System::Jaguar
                | System::Nintendo64
                | System::GameCube
                | System::Wii
                | System::NintendoDs
                | System::Saturn
                | System::Dreamcast
                | System::ThreeDo
                | System::Arcade
                | System::PlayStation
                | System::PlayStation2
                | System::PlayStation3
                | System::PlayStationPortable
                | System::Xbox
                | System::Xbox360
                | System::Pc
        )
    }

    /// Whether its games are made for a wide screen.
    pub const fn is_wide(self) -> bool {
        matches!(
            self,
            System::Wii
                | System::PlayStation3
                | System::PlayStationPortable
                | System::Xbox360
                | System::Pc
        )
    }

    /// The usual shape of its picture as it was seen: how wide for how high.
    pub(crate) const fn shape(self) -> (u16, u16) {
        match self {
            System::Vectrex => (4, 5),
            System::VirtualBoy => (12, 7),
            System::GameBoy => (10, 9),
            System::NeoGeoPocket => (20, 19),
            System::PlayStationPortable => (30, 17),
            System::GameBoyAdvance => (3, 2),
            System::GameGear => (4, 3),
            System::Lynx => (80, 51),
            System::WonderSwan => (14, 9),
            // One screen below the other.
            System::NintendoDs => (2, 3),
            _ if self.is_wide() => (16, 9),
            _ => (4, 3),
        }
    }

    /// Whether Hub can say what is pressed for its buttons. Each game for a PC has that for itself.
    pub const fn has_buttons(self) -> bool {
        !matches!(self, System::Pc)
    }

    /// The base name of the libretro core that comes with Hub for this system, if one does.
    ///
    /// This is the stable, platform-independent part of the core's library
    /// name — e.g. `snes9x`, which becomes `snes9x_libretro.so` on Linux.
    pub const fn default_core(self) -> Option<&'static str> {
        self.profile().core
    }
}

/// Reduces a name to its lowercase letters and digits.
fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The file name of the thumbnail for a game called `name`: characters that
/// some filesystem forbids are replaced, as RetroArch does when it looks one up. Its
/// `libretro-thumbnails` repositories have the same names.
pub fn thumbnail_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c })
        .collect();
    format!("{safe}.png")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_maps_to_its_default_core() {
        assert_eq!(System::Snes.default_core(), Some("snes9x"));
        assert_eq!(System::GameBoyAdvance.default_core(), Some("mgba"));
        assert_eq!(System::Nes.default_core(), Some("fceumm"));
        assert_eq!(System::PlayStation.default_core(), Some("pcsx_rearmed"));
        let without = System::ALL.into_iter();
        let without = without.filter(|system| system.default_core().is_none());
        let expected = [
            System::PlayStation3,
            System::Xbox,
            System::Xbox360,
            System::Pc,
        ];
        assert_eq!(without.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn each_has_a_folder_of_its_own() {
        let mut folders = System::ALL.map(System::folder);
        folders.sort_unstable();
        assert!(folders.windows(2).all(|pair| pair[0] != pair[1]));
        for folder in folders {
            assert!(
                !folder.contains(['/', '\\', ':', '"', '?', '*']),
                "{folder}"
            );
        }
    }

    #[test]
    fn labels_round_trip() {
        for system in System::ALL {
            assert_eq!(System::from_label(system.label()), Some(system));
            for database in system.databases() {
                assert_eq!(System::from_name(database), Some(system));
            }
        }
        assert_eq!(System::from_label("Zeebo"), None);
        let short: std::collections::HashSet<_> = System::ALL.map(System::short_name).into();
        assert_eq!(short.len(), System::ALL.len());
        assert_eq!(System::Genesis.short_name(), "genesis");
        assert_eq!(System::PlayStation2.short_name(), "playstation-2");
    }

    #[test]
    fn folder_and_playlist_names_identify_a_system() {
        for (name, system) in [
            ("snes", System::Snes),
            ("Super Nintendo", System::Snes),
            ("GBC", System::GameBoy),
            (
                "Nintendo - Super Nintendo Entertainment System",
                System::Snes,
            ),
            ("Sega - Mega Drive - Genesis", System::Genesis),
            ("Sony - PlayStation", System::PlayStation),
        ] {
            assert_eq!(System::from_name(name), Some(system), "{name}");
        }
        for (name, system) in [
            ("ps3", System::PlayStation3),
            ("PSP", System::PlayStationPortable),
            ("sega32x", System::Sega32x),
            ("sg-1000", System::Sg1000),
            ("xbox360", System::Xbox360),
            ("fds", System::FamicomDisk),
        ] {
            assert_eq!(System::from_name(name), Some(system), "{name}");
        }
        assert_eq!(System::from_name("Downloads"), None);
        assert_eq!(System::from_name(""), None);
    }

    #[test]
    fn no_two_systems_claim_the_same_name_or_extension() {
        let mut names = std::collections::HashSet::new();
        let mut extensions = std::collections::HashSet::new();
        for system in System::ALL {
            let profile = system.profile();
            // A label or database may repeat within one system.
            let own: std::collections::HashSet<_> = [normalize(profile.label)]
                .into_iter()
                .chain(profile.databases.iter().map(|name| normalize(name)))
                .chain(profile.folders.iter().map(|name| (*name).to_string()))
                .collect();
            for name in own {
                assert!(names.insert(name.clone()), "{name} is claimed twice");
            }
            for extension in profile.own {
                assert!(
                    extensions.insert(*extension),
                    "{extension} is claimed twice"
                );
            }
        }
        for system in System::ALL {
            for extension in system.profile().shared {
                assert!(!extensions.contains(extension), "{extension} is not shared");
            }
        }
    }

    #[test]
    fn ambiguous_extensions_need_a_folder() {
        assert_eq!(System::from_extension("SFC"), Some(System::Snes));
        assert_eq!(System::from_extension("fds"), Some(System::FamicomDisk));
        assert!(!System::Nes.accepts("fds"));
        for shared in ["zip", "bin", "md", "iso", "chd", "rvz", "txt", "dol"] {
            assert_eq!(System::from_extension(shared), None, "{shared}");
        }
        assert!(System::GameCube.accepts("dol"));
        assert!(System::Wii.accepts("dol"));
        assert!(System::Genesis.accepts("md"));
        assert!(System::Snes.accepts("ZIP"));
        assert!(!System::Snes.accepts("md"));
        assert!(System::PlayStation.accepts("cue"));
        assert!(!System::PlayStation.accepts("txt"));
    }

    /// The row of a system in the wiki.
    fn row(system: System) -> String {
        let profile = system.profile();
        let label = profile.label;
        let code = |name: &str| format!("`{name}`");
        // Nobody calls a folder by two names at once.
        let named = (!label.contains('/')).then(|| code(&normalize(label)));
        let folders = profile.folders.iter().map(|name| code(name));
        let folders: Vec<_> = named.into_iter().chain(folders).collect();
        let archives: &[&str] = if profile.archives {
            &["zip", "7z"]
        } else {
            &[]
        };
        let own = profile.own.iter().map(|it| format!("**{}**", code(it)));
        let shared = profile.shared.iter().chain(archives).map(|it| code(it));
        // The arcade has archives among those it shares.
        let mut extensions: Vec<_> = own.chain(shared).collect();
        extensions.dedup();
        let core = profile.core.map_or("None".into(), code);
        let (folders, extensions) = (folders.join(", "), extensions.join(", "));
        format!("| {label} | {folders} | {extensions} | {core} |\n")
    }

    #[test]
    fn the_wiki_has_every_system_as_it_is_here() {
        let page = include_str!("../../../wiki/Supported-Systems.md");
        let (_, rest) = page.split_once("<!-- systems: ").unwrap();
        let (_, rest) = rest.split_once("-->\n").unwrap();
        let (table, _) = rest.split_once("<!-- /systems -->").unwrap();
        let systems = System::ALL.into_iter().filter(|it| *it != System::Pc);
        let rows: String = systems.map(row).collect();
        let expected =
            format!("| System | Folder | Extensions | Core |\n|---|---|---|---|\n{rows}");
        assert!(table == expected, "the table has to be:\n{expected}");
    }

    #[test]
    fn forbidden_characters_are_replaced() {
        assert_eq!(thumbnail_name("Q*bert's Qubes"), "Q_bert's Qubes.png");
        assert_eq!(
            thumbnail_name("Mario Golf: Toadstool"),
            "Mario Golf_ Toadstool.png"
        );
        assert_eq!(thumbnail_name("A (USA)"), "A (USA).png");
    }
}
