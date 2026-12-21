//! Configuration: which system to browse, how to launch it, and the
//! colour palette.
//!
//! The per-system block follows the `es_systems.xml` split used by the
//! EmulationStation family: per-game metadata in `gamelist.xml`, per-system
//! launch knowledge in a separate systems file. This is that file, in TOML,
//! with MiSTer values (core `.rbf` path, and the `index`/`type`/`delay` an
//! `.mgl` needs) instead of an emulator command line.

use std::collections::BTreeMap;
use std::path::Path;

use serde::de::{self, Deserializer};
use serde::Deserialize;
use serde::Serialize;

use crate::error::{DegaussError, Result};

#[derive(Clone)]
pub struct KioskPin(String);

impl std::fmt::Debug for KioskPin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("KioskPin([redacted])")
    }
}

impl KioskPin {
    pub fn matches(&self, entered: &str) -> bool {
        self.0 == entered
    }
}

impl<'de> Deserialize<'de> for KioskPin {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let value = toml::Value::deserialize(deserializer)?;
        match value.as_str() {
            Some(pin) if pin.len() == 6 && pin.bytes().all(|byte| byte.is_ascii_digit()) => {
                Ok(Self(pin.to_string()))
            }
            _ => Err(de::Error::custom(
                "kiosk_pin must be a string containing exactly six ASCII digits",
            )),
        }
    }
}

/// 24-bit colour parsed from `"#rrggbb"` at load time, so a typo in the
/// palette fails when the file is read rather than painting something wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Color { r, g, b }
    }

    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        let hex = text.strip_prefix('#').unwrap_or(text);
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("expected #rrggbb, got {text:?}"));
        }
        let value = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
        Ok(Color::new(
            ((value >> 16) & 0xff) as u8,
            ((value >> 8) & 0xff) as u8,
            (value & 0xff) as u8,
        ))
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Color::parse(&text).map_err(de::Error::custom)
    }
}

impl Serialize for Color {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b))
    }
}

/// Palette. Names are roles, not hues, so a theme can invert freely.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    pub background: Color,
    pub panel: Color,
    pub text: Color,
    pub text_dim: Color,
    /// Selection bar / focus ring.
    pub accent: Color,
    /// Text drawn on top of `accent`.
    pub accent_text: Color,
    pub favorite: Color,
    /// State and activity: toggles, progress, anything that is "on".
    #[serde(default = "default_state")]
    pub state: Color,
    /// Raised surfaces: cards, the artwork plate, modal panels.
    #[serde(default = "default_surface")]
    pub surface: Color,
    /// The strip along the bottom. Darker than everything else so the small
    /// text on it, and the teal in particular, stays readable.
    #[serde(default = "default_bar")]
    pub bar: Color,
}

fn default_state() -> Color {
    Color::new(0x03, 0xa4, 0x9d)
}

fn default_bar() -> Color {
    Color::new(0x2a, 0x2a, 0x2a)
}

fn default_surface() -> Color {
    Color::new(0x49, 0x49, 0x49)
}

impl Default for Colors {
    /// The Degauss palette, in the values the card already runs: a mid-grey
    /// interface carrying the three colours from the wordmark, each in one
    /// role and no more. Yellow marks what is selected, teal marks state,
    /// red marks favourites.
    ///
    /// Grey rather than black on purpose. This is drawn for a CRT over
    /// analog RGB, where a black interface leaves nothing for the tube to
    /// key off and every panel edge disappears into the background; a lifted
    /// ground keeps the layout readable and stops black text areas blooming.
    fn default() -> Self {
        Colors {
            background: Color::new(0x6c, 0x6c, 0x6c),
            panel: Color::new(0x3a, 0x3a, 0x3a),
            text: Color::new(0xff, 0xff, 0xff),
            text_dim: Color::new(0xc4, 0xc4, 0xc4),
            accent: Color::new(0xff, 0xcd, 0x09),
            accent_text: Color::new(0x11, 0x11, 0x11),
            favorite: Color::new(0xfe, 0x2e, 0x1d),
            state: Color::new(0x03, 0xa4, 0x9d),
            surface: Color::new(0x49, 0x49, 0x49),
            bar: Color::new(0x2a, 0x2a, 0x2a),
        }
    }
}

/// How to build an `.mgl` for a given file extension.
///
/// `type`/`index`/`delay` are MiSTer's own MGL semantics: which slot of the
/// core the file is loaded into, and how long to wait after the core starts.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LaunchRule {
    /// Extensions this rule covers, lowercase and without the dot.
    pub extensions: Vec<String>,
    /// A format-specific core. When absent, the system-level core is used.
    #[serde(default)]
    pub rbf: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub index: u8,
    pub delay: u8,
    /// Some cores need a reset after the file is handed over, or the game
    /// never starts. When set, the MGL carries a `<reset>` action after the
    /// file: wait this many seconds, then pulse reset.
    #[serde(default)]
    pub reset_delay: Option<u8>,
    /// How long to hold that reset. MiSTer defaults to a brief pulse when
    /// this is absent.
    #[serde(default)]
    pub reset_hold: Option<u8>,
    /// Extensions of a second file to mount alongside this one, when one is
    /// sitting in the same folder.
    ///
    /// A DOS game is a hard disk image and, often, a CD image beside it. The
    /// game boots from the disk and then asks for its CD, so mounting only
    /// what was selected starts a game that immediately cannot find itself.
    /// MiSTer's own shortcuts on a card mount both.
    #[serde(default)]
    pub companion_extensions: Vec<String>,
    /// The slot that companion goes into.
    #[serde(default)]
    pub companion_index: Option<u8>,
}

/// An additional core family that is explicitly compatible with a system's
/// existing file extensions, with explicit media-slot rules when needed.
///
/// The system-level `rbf` and `setname` remain the first, preferred family.
/// These profiles are ordered fallbacks; they do not change library identity.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CoreProfile {
    /// Stable identifier used by settings rather than a path that can move.
    pub id: String,
    /// Name shown to the user.
    pub label: String,
    /// Core to load, in MiSTer's extensionless RBF-reference form.
    pub rbf: String,
    /// Optional set name required by this core family.
    #[serde(default)]
    pub setname: Option<String>,
    /// Keep the original core's game/BIOS folder with a separate set name.
    #[serde(default)]
    pub same_dir: bool,
    /// When supplied, this family's media slots replace the system's rules.
    #[serde(default)]
    pub launch: Vec<LaunchRule>,
    /// Require a dated core build carrying this family's supported machine.
    #[serde(default)]
    pub minimum_build: Option<String>,
}

/// Explicit changes to a built-in compatible profile, or a new named profile.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CoreProfileOverride {
    pub label: Option<String>,
    pub rbf: Option<String>,
    /// An explicit empty string removes a set name; omission preserves it.
    pub setname: Option<String>,
    pub same_dir: Option<bool>,
}

/// Launch overrides keyed by the system's stable catalogue ID.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CoreOverride {
    pub rbf: Option<String>,
    pub setname: Option<String>,
    pub same_dir: Option<bool>,
    #[serde(default)]
    pub compatible_cores: BTreeMap<String, CoreProfileOverride>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SystemConfig {
    /// Runtime collection presentation; never part of user configuration.
    #[serde(skip)]
    pub preserve_rbf_stem: bool,
    pub name: String,
    /// Absolute path to the folder holding the games.
    pub path: String,
    /// Extensions that count as launchable, lowercase and without the dot.
    pub extensions: Vec<String>,
    /// Core to load, in MiSTer's own form, e.g. `_Computer/C64`.
    pub rbf: String,
    #[serde(default)]
    pub launch: Vec<LaunchRule>,
    /// Set name for a core that presents itself as several systems.
    #[serde(default)]
    pub setname: Option<String>,
    #[serde(default)]
    pub same_dir: bool,
    /// Ordered compatible core families after the preferred system-level
    /// `rbf` and `setname`.
    #[serde(default)]
    pub compatible_cores: Vec<CoreProfile>,
    /// Optional build requirement of the selected compatible family.
    #[serde(default)]
    pub minimum_build: Option<String>,
    /// Folder names the scan skips for this system.
    #[serde(default)]
    pub skip_folders: Vec<String>,
    /// Further folders holding this system's games, beyond `path`.
    #[serde(default)]
    pub extra_paths: Vec<String>,
}

impl SystemConfig {
    /// One launch configuration per compatible core family, preferred first.
    ///
    /// Paths and extensions keep one library identity. A family can declare
    /// its own media slots while older profiles inherit the system rules.
    pub fn core_family_configs(&self) -> Vec<Self> {
        let mut primary = self.clone();
        primary.compatible_cores.clear();
        let mut families = Vec::with_capacity(1 + self.compatible_cores.len());
        families.push(primary);
        families.extend(self.compatible_cores.iter().map(|profile| {
            let mut family = self.clone();
            family.rbf = profile.rbf.clone();
            family.setname = profile.setname.clone();
            family.same_dir = profile.same_dir;
            family.minimum_build = profile.minimum_build.clone();
            if !profile.launch.is_empty() {
                family.launch = profile.launch.clone();
            }
            family.compatible_cores.clear();
            family
        }));
        families
    }

    /// True when a file is one this system lists.
    pub fn accepts(&self, path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return false;
        };
        let ext = ext.to_ascii_lowercase();
        // N-Gage firmware profiles keep C: and PMM next to playable MMC images.
        if ext == "vhd" && Self::is_ngage_drive(path) && self.is_ngage() {
            return false;
        }
        if self.is_sc3000()
            && path.file_name().is_some_and(|name| {
                ["boot0.rom", "boot1.rom", "blank_tape_15min.bit"]
                    .iter()
                    .any(|reserved| name.eq_ignore_ascii_case(reserved))
            })
        {
            return false;
        }
        if ext == "bin" && self.is_pasopia7() && Self::is_blank_rampac(path) {
            return false;
        }
        if ext == "cas"
            && path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("blank_tape_64k.cas"))
            && self.is_svi328()
        {
            return false;
        }
        if matches!(ext.as_str(), "rom" | "vhd" | "cas")
            && path.file_name().is_some_and(|name| {
                let uses =
                    |core| crate::systems::undated_core_stem(&self.rbf).eq_ignore_ascii_case(core);
                (name.eq_ignore_ascii_case("boot.rom")
                    && (uses("_Computer/EXL100") || uses("_Console/Odyssey2")))
                    || (name.eq_ignore_ascii_case("boot0.vhd") && uses("_Computer/XL1200"))
                    || (name.eq_ignore_ascii_case("Blank tape.cas") && uses("_Computer/P2000T"))
            })
        {
            return false;
        }
        if self.setname.as_deref() == Some("Atari2600") && ext == "bin" {
            let roots = std::iter::once(self.path.as_str())
                .chain(self.extra_paths.iter().map(String::as_str))
                .map(Path::new);
            // The shared 7800 folder belongs to Atari 7800 for .bin files.
            // A dedicated Atari2600 folder also works with older user-edited
            // systems.toml files that do not list bin yet.
            if let Some(root) = roots
                .filter(|root| path.starts_with(root))
                .max_by_key(|root| root.components().count())
            {
                let name = root.file_name().and_then(|name| name.to_str());
                if name.is_some_and(|name| name.eq_ignore_ascii_case("ATARI7800")) {
                    return false;
                }
                if name.is_some_and(|name| name.eq_ignore_ascii_case("Atari2600")) {
                    return true;
                }
            }
        }
        self.extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext))
    }

    pub(crate) fn is_sc3000(&self) -> bool {
        crate::systems::undated_core_stem(&self.rbf).eq_ignore_ascii_case("_Computer/SC3000")
    }

    pub(crate) fn is_svi328(&self) -> bool {
        Self::svi328_core(&self.rbf)
    }
    pub(crate) fn svi328_core(rbf: &str) -> bool {
        // A pinned build in the SV-328 family uses the same hardware geometry.
        crate::systems::undated_core_stem(rbf).eq_ignore_ascii_case("_Computer/Svi328")
    }
    pub(crate) fn is_pasopia7(&self) -> bool {
        Self::pasopia7_core(&self.rbf)
    }
    pub(crate) fn pasopia7_core(rbf: &str) -> bool {
        Path::new(crate::systems::undated_core_stem(rbf))
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("Pasopia7"))
    }
    fn is_blank_rampac(path: &Path) -> bool {
        path.file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("RAMPAC_blank.bin"))
    }
    pub(crate) fn is_ngage(&self) -> bool {
        crate::systems::undated_core_stem(&self.rbf).eq_ignore_ascii_case("_Console/NGage")
    }
    fn is_ngage_drive(path: &Path) -> bool {
        path.file_name().is_some_and(|name| {
            ["boot0.vhd", "boot1.vhd", "c.vhd", "pmm.vhd"]
                .iter()
                .any(|reserved| name.eq_ignore_ascii_case(reserved))
        })
    }
    /// Older indexes can predate the exclusions for these support files.
    pub(crate) fn remove_cached_support_files(&self, rows: &mut Vec<crate::browse::Row>) {
        use crate::browse::{Kind, Launch};
        let reserved: fn(&Path) -> bool = if self.is_pasopia7() {
            Self::is_blank_rampac
        } else if self.is_ngage() {
            Self::is_ngage_drive
        } else {
            return;
        };
        rows.retain(|row| !matches!(&row.kind, Kind::Play(Launch::File(path)) if reserved(path)));
    }

    pub fn is_svi_disk(&self, path: &Path) -> bool {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dsk"))
            && self.is_svi328()
    }

    pub fn accepts_sized(&self, path: &Path, bytes: u64) -> bool {
        self.accepts(path) && (!self.is_svi_disk(path) || Self::svi_disk_size(bytes))
    }

    pub fn svi_disk_size(bytes: u64) -> bool {
        matches!(bytes, 172_032 | 346_112)
    }

    pub fn accepts_fs_file(&self, path: &Path) -> Result<bool> {
        if !self.accepts(path) {
            return Ok(false);
        }
        if self.is_svi_disk(path) {
            let size = match std::fs::metadata(path) {
                Ok(metadata) => metadata.len(),
                // Match the browser's existing handling of dangling links and
                // entries removed between the directory read and this check.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Err(error) => return Err(DegaussError::io("SV-328 disk size", path, error)),
            };
            return Ok(Self::svi_disk_size(size));
        }
        Ok(true)
    }

    /// The launch rule covering a file, if the config declares one.
    pub fn rule_for(&self, path: &Path) -> Option<&LaunchRule> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())?
            .to_ascii_lowercase();
        self.launch
            .iter()
            .find(|rule| rule.extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext)))
    }
}

/// The `[app]` table of `degauss.toml`: artwork size and cache, the scroll
/// speed past which artwork is skipped, the starting view, the performance
/// readout and the overscan margins.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppSettings {
    /// Longest edge a cover is scaled to before caching, in pixels. Raised
    /// automatically to at least half the framebuffer's larger side, since
    /// the preview layout draws artwork that big.
    #[serde(default = "default_cover_size")]
    pub cover_size: u32,
    /// How many decoded pictures to hold in memory.
    ///
    /// Two hundred is about 44 MB, and holds a large folder without
    /// evicting. Nothing is written to the card.
    #[serde(default = "default_art_cache")]
    pub art_cache: usize,
    /// The fastest scroll speed that still loads a picture for every row,
    /// as a step on the speed ladder.
    ///
    /// Above this step artwork is skipped while the list moves, so the
    /// scrolling stays smooth.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    #[serde(default = "default_art_limit")]
    pub art_limit: usize,
    /// Show the performance readout instead of the key hints.
    #[serde(default)]
    pub show_stats: bool,
    /// Which view to open in: "details", "tiled", "list", "carousel",
    /// "multi-list" or "gallery".
    #[serde(default = "default_layout")]
    pub layout: String,
    /// What left and right do while browsing: "speed", "letter", "page" or
    /// "direction".
    ///
    /// The shipped degauss.toml documents this key as a commented line
    /// rather than an active one: `[app]` rejects keys it does not know,
    /// so an active key that older versions never heard of would stop
    /// them from starting after a downgrade. The live value is written to
    /// settings.toml by the Options screen, which tolerates unknown keys.
    #[serde(default = "default_left_right")]
    pub left_right: String,
    /// Which typeface to set the interface in: "smooth" or "pixel".
    #[serde(default = "default_font")]
    pub font: String,
    /// How much of the screen edge to keep clear, as a percentage of each
    /// axis.
    ///
    /// A television crops the edges of the picture. Without this the top
    /// and bottom bars land under the bezel and the only fix is turning on
    /// underscan, which shrinks everything. Five percent is a common safe
    /// margin; set it to zero on a display that shows every pixel.
    #[serde(default = "default_overscan")]
    pub overscan_x: u32,
    #[serde(default = "default_overscan")]
    pub overscan_y: u32,
}

fn default_layout() -> String {
    "details".to_string()
}

fn default_left_right() -> String {
    "speed".to_string()
}

fn default_font() -> String {
    crate::font::Font::default().label().to_string()
}

fn default_overscan() -> u32 {
    5
}

fn default_cover_size() -> u32 {
    160
}

fn default_art_cache() -> usize {
    200
}

/// Three times the baseline rate: step 3 of the ladder in `input.rs`. Fast
/// enough to cover normal browsing with a picture on every row, slow enough
/// that the decoding keeps up.
fn default_art_limit() -> usize {
    // The 6x step: artwork keeps up to there on the measured hardware.
    4
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Manual clear-text override, never part of saved UI settings.
    #[serde(default)]
    pub kiosk_pin: Option<KioskPin>,
    pub app: AppSettings,
    #[serde(default)]
    pub colors: Colors,
    /// Where to look for game folders.
    #[serde(default = "default_roots")]
    pub game_roots: Vec<String>,
    /// Mountpoints that must be ready before interactive startup discovery.
    #[serde(default)]
    pub wait_for_mounts: Vec<String>,
    /// The top of the card, where the `_`-prefixed menu folders live. Read
    /// to find which group each installed core belongs to.
    #[serde(default = "default_menu_root")]
    pub menu_root: String,
    /// Manual launch declarations, separate from saved UI choices.
    #[serde(default)]
    pub core_overrides: BTreeMap<String, CoreOverride>,
    /// Extra folder candidates appended to each system's existing locations.
    #[serde(default)]
    pub library_folders: BTreeMap<String, Vec<String>>,
}

fn default_menu_root() -> String {
    "/media/fat".to_string()
}

fn default_roots() -> Vec<String> {
    // The order MiSTer's own core loader searches (findPrefixDir in
    // Main's file_io.cpp): USB sticks first, then the network share, then
    // the CIFS mount, then the card. A root that is not mounted costs one
    // failed stat and nothing else.
    let mut roots: Vec<String> = (0..6).map(|n| format!("/media/usb{n}/games")).collect();
    roots.push("/media/network/games".to_string());
    roots.push("/media/fat/cifs".to_string());
    roots.push("/media/fat/cifs/games".to_string());
    // Main checks direct card folders, including _Arcade, before games/.
    roots.push("/media/fat".to_string());
    roots.push("/media/fat/games".to_string());
    roots
}

impl Config {
    #[cfg(test)]
    pub fn load(path: &Path) -> Result<Self> {
        Self::load_with_core_table(path, None)
    }

    pub(crate) fn load_for_systems(
        path: &Path,
        table: &[crate::systems::SystemDef],
    ) -> Result<Self> {
        Self::load_with_core_table(path, Some(table))
    }

    fn load_with_core_table(
        path: &Path,
        table: Option<&[crate::systems::SystemDef]>,
    ) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| DegaussError::io("reading config", path, e))?;
        let base = Self::parse(&text, path)?;
        let user_path = path.with_file_name("degauss-user.toml");
        let user_text = match std::fs::read_to_string(&user_path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(base),
            Err(error) => {
                crate::note(&format!(
                    "config       ignoring {}: {error}",
                    user_path.display()
                ));
                return Ok(base);
            }
        };
        let merged = Self::with_overrides(&text, &user_text, &user_path).and_then(|config| {
            if let Some(table) = table {
                config.validate_catalogue_overrides(table, &user_path)?;
            }
            Ok(config)
        });
        match merged {
            Ok(config) => Ok(config),
            Err(error) => {
                crate::note(&format!(
                    "config       ignoring {}: {error}",
                    user_path.display()
                ));
                Ok(base)
            }
        }
    }

    pub(crate) fn validate_catalogue_overrides(
        &self,
        table: &[crate::systems::SystemDef],
        origin: &Path,
    ) -> Result<()> {
        if !self.core_overrides.is_empty() || !self.library_folders.is_empty() {
            let table = crate::systems::with_core_overrides(table, &self.core_overrides, origin)?;
            if !self.library_folders.is_empty() {
                let root = Path::new(&self.menu_root);
                let table = crate::systems::prepare_table(table, root)?;
                crate::systems::with_library_folders(&table, &self.library_folders, root, origin)?;
            }
        }
        Ok(())
    }

    pub(crate) fn with_overrides(base: &str, overrides: &str, origin: &Path) -> Result<Self> {
        fn merge(base: &mut toml::Value, overrides: toml::Value) {
            match (base, overrides) {
                (toml::Value::Table(base), toml::Value::Table(overrides)) => {
                    for (key, value) in overrides {
                        if let Some(existing) = base.get_mut(&key) {
                            merge(existing, value);
                        } else {
                            base.insert(key, value);
                        }
                    }
                }
                (base, value) => *base = value,
            }
        }
        let mut value = toml::from_str::<toml::Value>(base)
            .map_err(|error| DegaussError::malformed("config", origin, error.to_string()))?;
        // A legacy config may omit the whole palette and use its defaults.
        // Partial user overrides must preserve those effective values too.
        if value.get("colors").is_none() {
            let colors = toml::Value::try_from(Colors::default())
                .map_err(|error| DegaussError::malformed("config", origin, error.to_string()))?;
            value
                .as_table_mut()
                .unwrap()
                .insert("colors".into(), colors);
        }
        let overrides = toml::from_str::<toml::Value>(overrides).map_err(|error| {
            DegaussError::malformed(
                "config",
                origin,
                if overrides.contains("kiosk_pin") {
                    "invalid TOML in user configuration containing kiosk_pin; code omitted".into()
                } else {
                    error.to_string()
                },
            )
        })?;
        let mut overrides: toml::Value = overrides;
        // Owned by the prompt editor, not a global setting. A bad prompt
        // should be reported when opened without disabling library overrides.
        if let Some(t) = overrides.as_table_mut() {
            t.remove("ai_prompts");
        }
        merge(&mut value, overrides);
        let config: Self = value
            .try_into()
            .map_err(|error| DegaussError::malformed("config", origin, error.to_string()))?;
        config.validate(origin)
    }

    pub fn parse(text: &str, origin: &Path) -> Result<Self> {
        let config: Config = toml::from_str(text)
            .map_err(|e| DegaussError::malformed("config", origin,
                if text.contains("kiosk_pin") {
                    "invalid configuration containing kiosk_pin; expected a six-digit string and valid TOML (code omitted)".into()
                } else { e.to_string() }))?;
        config.validate(origin)
    }

    fn validate(self, origin: &Path) -> Result<Self> {
        let config = self;
        // Validated like the colours: a value nothing answers to would
        // otherwise silently mean the default, which reads as the
        // setting not working.
        if !LEFT_RIGHT_VALUES.contains(&config.app.left_right.as_str()) {
            return Err(DegaussError::malformed(
                "config",
                origin,
                format!(
                    "left_right {:?}: the choices are speed, letter, page and direction",
                    config.app.left_right
                ),
            ));
        }
        for mount in &config.wait_for_mounts {
            if !Path::new(mount).is_absolute() {
                return Err(DegaussError::malformed(
                    "config",
                    origin,
                    format!("wait_for_mounts entry {mount:?} must be an absolute mountpoint path"),
                ));
            }
        }
        Ok(config)
    }
}

/// The words `left_right` accepts, the config-side twin of the modes the
/// interface steps through; a test in app.rs holds the two together.
pub const LEFT_RIGHT_VALUES: [&str; 4] = ["speed", "letter", "page", "direction"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_library_locations_preserve_base_config_and_reject_invalid_user_files_as_a_unit() {
        let root =
            std::env::temp_dir().join(format!("degauss-library-config-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("custom.toml");
        let user = root.join("degauss-user.toml");
        let base = include_str!("../degauss.toml");
        std::fs::write(&path, base).unwrap();
        let table = crate::systems::load_table(Path::new("assets/systems.toml")).unwrap();
        assert!(Config::load_for_systems(&path, &table)
            .unwrap()
            .library_folders
            .is_empty());
        let valid = "[library_folders]\nArcade = ['/media/fat/_Ongo/_Arcade']\nC64 = ['Extra C64']\n[core_overrides.NeoGeo]\nrbf = '_Console/CustomNeoGeo'\n";
        std::fs::write(&user, valid).unwrap();
        let config = Config::load_for_systems(&path, &table).unwrap();
        assert_eq!(
            config.library_folders["Arcade"],
            ["/media/fat/_Ongo/_Arcade"]
        );
        assert_eq!(
            config.core_overrides["NeoGeo"].rbf.as_deref(),
            Some("_Console/CustomNeoGeo")
        );
        assert_eq!(
            config.game_roots,
            Config::parse(base, &path).unwrap().game_roots
        );
        assert_eq!(std::fs::read_to_string(&user).unwrap(), valid);
        for invalid in [
            "[app]\nart_cache=123\n[library_folders]\nUnknown=['/games']",
            "[app]\nart_cache=123\n[library_folders]\nArcade=['  ']",
            "[app]\nart_cache=123\n[library_folders]\nArcade='/games'",
            "[library_folders\nArcade=['/games']",
        ] {
            std::fs::write(&user, invalid).unwrap();
            let config = Config::load_for_systems(&path, &table).unwrap();
            assert!(config.library_folders.is_empty());
            assert_eq!(
                config.app.art_cache,
                Config::parse(base, &path).unwrap().app.art_cache
            );
            assert_eq!(std::fs::read_to_string(&user).unwrap(), invalid);
        }
        let legacy: Vec<_> = table
            .iter()
            .filter(|system| system.id != "UnstableCores")
            .cloned()
            .collect();
        let user_text = "[app]\nart_cache=123\n[library_folders]\nUnstableCores=['/extra-cores']\n";
        std::fs::write(&user, user_text).unwrap();
        let config = Config::load_for_systems(&path, &legacy).unwrap();
        assert_eq!(config.app.art_cache, 123);
        assert_eq!(config.library_folders["UnstableCores"], ["/extra-cores"]);
        assert_eq!(std::fs::read_to_string(&user).unwrap(), user_text);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), base);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn kiosk_codes_keep_leading_zeroes_and_never_appear_in_diagnostics() {
        let base = "[app]";
        let origin = Path::new("degauss-user.toml");
        let configured = Config::with_overrides(base, "kiosk_pin = '012345'", origin).unwrap();
        assert!(configured.kiosk_pin.as_ref().unwrap().matches("012345"));
        assert!(!configured.kiosk_pin.as_ref().unwrap().matches("12345"));
        assert!(!format!("{configured:?}").contains("012345"));
        assert!(Config::parse(base, origin).unwrap().kiosk_pin.is_none());
        for value in [
            "'01234'",
            "'0123456'",
            "123456",
            "'abcdef'",
            "'１２３４５６'",
            "true",
            "['012345']",
        ] {
            let error = Config::with_overrides(base, &format!("kiosk_pin = {value}"), origin)
                .unwrap_err()
                .to_string();
            assert!(error.contains("kiosk_pin"));
            assert!(!error.contains(value));
            assert!(!error.contains("012345"));
            assert!(!error.contains("123456"));
        }
        let malformed = "kiosk_pin = '012345' invalid";
        assert!(!Config::with_overrides(base, malformed, origin)
            .unwrap_err()
            .to_string()
            .contains("012345"));
        assert!(!Config::parse(malformed, origin)
            .unwrap_err()
            .to_string()
            .contains("012345"));
    }

    #[test]
    fn invalid_core_overrides_ignore_the_whole_user_file_and_keep_it_intact() {
        let root =
            std::env::temp_dir().join(format!("degauss-core-overrides-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("degauss.toml");
        let user_path = root.join("degauss-user.toml");
        let base = include_str!("../degauss.toml");
        std::fs::write(&path, base).unwrap();
        let table = crate::systems::load_table(Path::new("assets/systems.toml")).unwrap();
        for invalid in [
            "[app]\nart_cache = 123\n[core_overrides.Unknown]\nrbf = \"_Console/Unknown\"\n",
            "[app]\nart_cache = 123\n[core_overrides.NeoGeo.compatible_cores.incomplete]\nrbf = \"_Console/Custom\"\n",
            "[app]\nart_cache = 123\n[core_overrides.NeoGeo]\nrbf = \"_Console/NeoGeo.rbf\"\n",
            "[app]\nart_cache = 123\n[core_overrides.NeoGeo.compatible_cores.custom]\nlabel = \"Custom\"\nrbf = \"_Console/Custom.RBF\"\n",
        ] {
            std::fs::write(&user_path, invalid).unwrap();
            let config = Config::load_for_systems(&path, &table).unwrap();
            assert!(config.core_overrides.is_empty());
            assert_eq!(config.app.art_cache, Config::parse(base, &path).unwrap().app.art_cache);
            assert_eq!(std::fs::read_to_string(&user_path).unwrap(), invalid);
        }
        let valid = "[app]\nart_cache = 123\n[core_overrides.NeoGeo.compatible_cores.custom]\nlabel = \"Custom\"\nrbf = \"_Console/Custom\"\n";
        std::fs::write(&user_path, valid).unwrap();
        let config = Config::load_for_systems(&path, &table).unwrap();
        assert_eq!(config.app.art_cache, 123);
        assert!(config.core_overrides.contains_key("NeoGeo"));
        assert_eq!(std::fs::read_to_string(&user_path).unwrap(), valid);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), base);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn user_overrides_merge_tables_replace_arrays_and_preserve_defaults() {
        let config = Config::with_overrides(
            "game_roots = [\"/media/fat/games\"]\nmenu_root = \"/media/fat\"\n[app]\ncover_size = 320\nart_cache = 200\n",
            "game_roots = [\"/media/fat/cifs\", \"/media/usb0/games\"]\nwait_for_mounts = [\"/media/fat/cifs\"]\n[app]\nart_cache = 123\n",
            Path::new("degauss-user.toml"),
        ).unwrap();
        assert_eq!(config.game_roots, ["/media/fat/cifs", "/media/usb0/games"]);
        assert_eq!(config.wait_for_mounts, ["/media/fat/cifs"]);
        assert_eq!(config.menu_root, "/media/fat");
        assert_eq!(config.app.cover_size, 320);
        assert_eq!(config.app.art_cache, 123);
        assert_eq!(config.app.layout, "details");
        let palette = Config::with_overrides(
            "[app]\n",
            "[colors]\naccent = \"#123456\"\n",
            Path::new("degauss-user.toml"),
        )
        .unwrap();
        assert_eq!(palette.colors.accent, Color::new(0x12, 0x34, 0x56));
        assert_eq!(palette.colors.background, Colors::default().background);
        let shipped = Config::with_overrides(
            include_str!("../degauss.toml"),
            "[colors]\naccent = \"#123456\"\n",
            Path::new("degauss-user.toml"),
        )
        .unwrap();
        assert_eq!(shipped.colors.accent, palette.colors.accent);
        assert_eq!(shipped.colors.background, Colors::default().background);
    }

    #[test]
    fn invalid_user_file_is_ignored_whole_and_never_written() {
        let root = std::env::temp_dir().join(format!("degauss-user-config-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("custom-config.toml");
        let user_path = root.join("degauss-user.toml");
        let base = "game_roots = [\"/media/fat/games\"]\n[app]\nart_cache = 200\n";
        std::fs::write(&path, base).unwrap();
        assert_eq!(Config::load(&path).unwrap().app.art_cache, 200);
        for invalid in [
            "[app\nart_cache = 123",
            "unknown_key = true\n[app]\nart_cache = 123",
            "[app]\nart_cache = 123\nleft_right = \"invalid\"",
            "wait_for_mounts = [\"relative/path\"]\n[app]\nart_cache = 123",
            "[app]\nart_cache = \"invalid\"",
        ] {
            std::fs::write(&user_path, invalid).unwrap();
            let config = Config::load(&path).unwrap();
            assert_eq!(
                config.app.art_cache, 200,
                "invalid overrides must not apply partially"
            );
            assert_eq!(std::fs::read_to_string(&user_path).unwrap(), invalid);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), base);
        }
        std::fs::write(&user_path, "[app]\nart_cache = 123\n").unwrap();
        assert_eq!(Config::load(&path).unwrap().app.art_cache, 123);
        std::fs::remove_file(&user_path).unwrap();
        std::fs::create_dir(&user_path).unwrap();
        assert_eq!(Config::load(&path).unwrap().app.art_cache, 200);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_left_right_value_nothing_answers_to_is_refused_by_name() {
        // Silently meaning the default would read as the setting not
        // working; the refusal names the word and the choices.
        let err = Config::parse("[app]\nleft_right = \"leftr\"\n", Path::new("t"))
            .expect_err("a typo'd mode must not parse");
        let text = format!("{err}");
        assert!(text.contains("leftr"), "got: {text}");
        assert!(text.contains("letter"), "the choices are named: {text}");
    }

    #[test]
    fn a_config_from_every_release_that_used_the_old_folder_still_parses() {
        // The migration moves a user-edited degauss.toml over the shipped
        // one, so a config first written for v0.1.0 or v0.2.0 must stay
        // valid in every later version. These are the exact shipped bytes;
        // an edited file differs only in values and in keys REMOVED, and
        // removals only make it more permissive. What this pins is the
        // other direction: renaming or deleting a key in the current code
        // fails here before it can ship.
        for (tag, text) in [
            (
                "v0.1.0",
                include_str!("../tests/fixtures/v0.1.0-degauss.toml"),
            ),
            (
                "v0.2.0",
                include_str!("../tests/fixtures/v0.2.0-degauss.toml"),
            ),
        ] {
            Config::parse(text, Path::new(tag))
                .unwrap_or_else(|e| panic!("{tag} degauss.toml must keep parsing: {e}"));
        }
    }

    const SAMPLE: &str = r##"
[app]
overscan_x = 4
overscan_y = 6

[colors]
background = "#000000"
panel = "#111111"
text = "#ffffff"
text_dim = "#888888"
accent = "#ffcd09"
accent_text = "#03132d"
favorite = "#fe2e1d"
"##;

    fn parse(text: &str) -> Result<Config> {
        Config::parse(text, Path::new("degauss.toml"))
    }

    #[test]
    fn a_config_parses_and_fills_in_documented_defaults() {
        let config = parse(SAMPLE).expect("sample config parses");
        assert_eq!(config.colors.accent, Color::new(0xff, 0xcd, 0x09));
        assert_eq!(config.app.cover_size, 160, "defaults fill in");
        assert_eq!(config.app.layout, "details");
        assert_eq!(config.app.left_right, "speed");
        assert_eq!(config.app.font, "smooth");
        assert!(config.wait_for_mounts.is_empty());
        assert!(
            config.game_roots.iter().any(|r| r == "/media/fat/games"),
            "the usual games root applies without being written out"
        );
        let direct = config
            .game_roots
            .iter()
            .position(|root| root == "/media/fat/cifs")
            .unwrap();
        let nested = config
            .game_roots
            .iter()
            .position(|root| root == "/media/fat/cifs/games")
            .unwrap();
        assert_eq!(nested, direct + 1, "direct CIFS folders take priority");
        let direct_card = config
            .game_roots
            .iter()
            .position(|root| root == "/media/fat")
            .unwrap();
        let nested_card = config
            .game_roots
            .iter()
            .position(|root| root == "/media/fat/games")
            .unwrap();
        assert_eq!(
            nested_card,
            direct_card + 1,
            "direct card folders take priority"
        );
    }

    #[test]
    fn shipped_config_checks_direct_card_folders_first() {
        let config = parse(include_str!("../degauss.toml")).unwrap();
        let direct = config
            .game_roots
            .iter()
            .position(|root| root == "/media/fat")
            .unwrap();
        let nested = config
            .game_roots
            .iter()
            .position(|root| root == "/media/fat/games")
            .unwrap();
        assert_eq!(nested, direct + 1);
    }

    #[test]
    fn explicit_game_roots_are_not_changed_by_new_defaults() {
        let text = format!("game_roots = [\"/custom/games\"]\n{SAMPLE}");
        assert_eq!(parse(&text).unwrap().game_roots, ["/custom/games"]);
    }

    #[test]
    fn required_mounts_are_separate_from_game_roots_and_must_be_absolute() {
        let text = format!(
            "game_roots = [\"/media/fat/cifs/games\"]\nwait_for_mounts = [\"/media/fat/cifs\"]\n{SAMPLE}"
        );
        let config = parse(&text).unwrap();
        assert_eq!(config.game_roots, ["/media/fat/cifs/games"]);
        assert_eq!(config.wait_for_mounts, ["/media/fat/cifs"]);

        let text = format!("wait_for_mounts = [\"cifs\"]\n{SAMPLE}");
        let error = parse(&text).unwrap_err().to_string();
        assert!(error.contains("wait_for_mounts"));
        assert!(error.contains("absolute"));
    }

    #[test]
    fn a_bad_colour_is_rejected_with_the_offending_value() {
        let text = SAMPLE.replace(r##"accent = "#ffcd09""##, r##"accent = "yellow""##);
        let err = parse(&text).expect_err("must reject a non-hex colour");
        assert!(err.to_string().contains("rrggbb"), "got: {err}");
    }

    #[test]
    fn unknown_keys_are_rejected_rather_than_ignored() {
        // A typo'd key that silently does nothing is how a setting "does not
        // apply" with no explanation.
        let text = SAMPLE.replace("[app]", "[app]\nrowz = 4");
        assert!(parse(&text).is_err());
    }

    #[test]
    fn extension_matching_is_case_insensitive_both_ways() {
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "C64".into(),
            path: "/games/C64".into(),
            extensions: vec!["d64".into(), "prg".into()],
            rbf: "_Computer/C64".into(),
            launch: Vec::new(),
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            extra_paths: Vec::new(),
        };
        assert!(system.accepts(Path::new("/x/Game.D64")));
        assert!(system.accepts(Path::new("/x/game.prg")));
        assert!(!system.accepts(Path::new("/x/game.zip")));
        assert!(!system.accepts(Path::new("/x/noextension")));
    }

    #[test]
    fn atari_bin_uses_the_deepest_matching_configured_root() {
        let mut system = SystemConfig {
            preserve_rbf_stem: false,
            name: "Atari 2600".into(),
            path: "/games/Atari2600".into(),
            extensions: vec!["a26".into()],
            rbf: "_Console/Atari2600".into(),
            launch: Vec::new(),
            skip_folders: Vec::new(),
            setname: Some("Atari2600".into()),
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            extra_paths: vec!["/games/Atari2600/ATARI7800".into()],
        };
        assert!(!system.accepts(Path::new("/games/Atari2600/ATARI7800/Game.bin")));

        system.path = "/games/ATARI7800".into();
        system.extra_paths = vec!["/games/ATARI7800/Atari2600".into()];
        assert!(system.accepts(Path::new("/games/ATARI7800/Atari2600/Game.bin")));
    }

    #[test]
    fn the_launch_rule_for_a_file_comes_from_its_extension() {
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "C64".into(),
            path: "/games/C64".into(),
            extensions: vec!["d64".into(), "prg".into()],
            rbf: "_Computer/C64".into(),
            launch: vec![LaunchRule {
                extensions: vec!["d64".into()],
                rbf: None,
                kind: "s".into(),
                index: 0,
                delay: 1,
                reset_delay: None,
                reset_hold: None,
                companion_extensions: Vec::new(),
                companion_index: None,
            }],
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            extra_paths: Vec::new(),
        };
        let rule = system.rule_for(Path::new("/x/Game.D64")).expect("d64 rule");
        assert_eq!(rule.kind, "s");
        assert_eq!(rule.index, 0);
        assert!(
            system.rule_for(Path::new("/x/Game.prg")).is_none(),
            "an extension with no rule must report none, not a guessed default"
        );
    }
}
