//! The systems table, and which of them this card actually has.
//!
//! The table says which core runs a system and which of that core's slots a
//! file goes into. It is compiled from public community data and shipped as
//! `systems.toml`, which the user is free to edit: nothing regenerates it
//! behind their back.
//!
//! Discovery is deliberately cheap. Checking that a folder exists costs one
//! lookup; counting what is inside it costs a directory walk, and on this
//! hardware a walk of a large library takes seconds. With a hundred systems
//! that would be a minute of staring at nothing before the first frame, so
//! nothing is counted until a system is opened.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::{CoreProfile, LaunchRule};
use crate::error::{DegaussError, Result};

/// Favorites semantics also apply to custom collection names and category casing.
pub fn is_favorites(category: &str) -> bool {
    category.eq_ignore_ascii_case("Favorites")
}

/// One row of the systems table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemDef {
    /// Human name, e.g. "Commodore 64".
    pub name: String,
    /// Short identifier used by MiSTer tooling, e.g. "C64".
    pub id: String,
    /// Folder names this system's games live in, relative to a games root.
    pub folders: Vec<String>,
    /// Core to load, in MiSTer's own form, e.g. `_Computer/C64`.
    pub rbf: String,
    /// Every launchable extension, lowercase and without the dot.
    pub extensions: Vec<String>,
    #[serde(default)]
    pub launch: Vec<LaunchRule>,
    /// Optional artwork for the system itself. Point this at a file on the
    /// card and it will be used; otherwise a logo of the system's own name
    /// from the `logos` folder is drawn, and failing that the name itself.
    #[serde(default)]
    pub logo: Option<String>,
    /// Which group this belongs to in the browser: Arcade, Computer,
    /// Console or Other, mirroring how MiSTer's own menu is organised.
    ///
    /// Left out of the table for most systems because the core's own path
    /// already says it: a core under `_Console` is a console. An explicit
    /// value wins when the guess would be wrong.
    #[serde(default)]
    pub category: Option<String>,
    /// Whether this logical system is handheld hardware. Presentation may
    /// use this to separate it from MiSTer's physical core-folder category;
    /// discovery, launch and cache identity continue to use the normal data.
    #[serde(default)]
    pub handheld: bool,
    /// Folder names to skip while scanning this system.
    ///
    /// Some collections ship the same games several times over: a card's
    /// _Arcade folder typically holds a few thousand real .mra files and
    /// twenty thousand symlinks to them, sorted by genre and manufacturer.
    /// Listing all of them would be slow and would show every game a dozen
    /// times.
    #[serde(default)]
    pub skip_folders: Vec<String>,
    /// Set name for a core that presents itself as several systems, e.g.
    /// the Atari 7800 core running Atari 2600 games.
    #[serde(default)]
    pub(crate) setname: Option<String>,
    #[serde(default)]
    same_dir: bool,
    /// Ordered core families that are compatible with the same extensions
    /// and launch rules. The system-level `rbf` remains preferred.
    #[serde(default)]
    pub compatible_cores: Vec<CoreProfile>,
}

impl SystemDef {
    /// Core families this system may launch through, in automatic priority.
    pub fn core_references(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.rbf.as_str()).chain(
            self.compatible_cores
                .iter()
                .map(|profile| profile.rbf.as_str()),
        )
    }

    /// Whether this logical system belongs in the optional Handheld category.
    ///
    /// Released systems tables predate the `handheld` field and customised
    /// copies are deliberately preserved during upgrades. Stable built-in IDs
    /// therefore carry the same classification without rewriting user files;
    /// the field remains available for user-added systems.
    pub fn is_handheld(&self) -> bool {
        self.handheld
            || matches!(
                self.id.as_str(),
                "Arduboy"
                    | "AtariLynx"
                    | "GBA"
                    | "GBA2P"
                    | "Gamate"
                    | "GameGear"
                    | "GameGear2P"
                    | "GameNWatch"
                    | "Gameboy"
                    | "Gameboy2P"
                    | "GameboyColor"
                    | "MegaDuck"
                    | "NeoGeoPocket"
                    | "NeoGeoPocketColor"
                    | "PocketChallengeV2"
                    | "PokemonMini"
                    | "SuperVision"
                    | "WonderSwan"
                    | "WonderSwanColor"
            )
    }

    /// The group this system belongs to.
    pub fn category(&self) -> &str {
        if let Some(explicit) = self.category.as_deref() {
            return explicit;
        }
        // MiSTer's own layout: cores live under _Console, _Computer,
        // _Arcade, _Other or _Utility, and that is exactly the grouping the
        // main menu shows.
        match self.rbf.split('/').next().unwrap_or_default() {
            "_Console" => "Console",
            "_Computer" => "Computer",
            "_Arcade" => "Arcade",
            "_Utility" => "Utility",
            _ => "Other",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SystemsFile {
    systems: Vec<SystemDef>,
}

/// A system whose folder is present on this machine.
#[derive(Debug, Clone)]
pub struct FoundSystem {
    pub def: SystemDef,
    /// Every folder of this system's that exists, absolute.
    ///
    /// Systems really do keep their games in more than one place: a system's
    /// first listed folder can exist and hold nothing while its games sit in
    /// a later one, so every folder that exists is used, not just the first.
    pub paths: Vec<PathBuf>,
    /// Where to look for a logo named after this system.
    pub logo_dir: Option<PathBuf>,
    /// The menu folder this system's core actually sits in on this card,
    /// when it could be found. The table's own guess is the fallback.
    pub menu_folder: Option<String>,
}

impl FoundSystem {
    pub fn name(&self) -> &str {
        &self.def.name
    }

    /// Which group this system appears under.
    ///
    /// Where the core actually is on this card wins over what the table
    /// guessed. The stock menu is a listing of the `_`-prefixed folders at
    /// the top of the card, so a core in `_Console` is a console however it
    /// is described elsewhere; anything else puts systems in groups the
    /// user does not see in their own menu.
    pub fn category(&self) -> &str {
        self.menu_folder
            .as_deref()
            .unwrap_or_else(|| self.def.category())
    }

    /// The folder shown to the user, and where a scan starts.
    pub fn path(&self) -> &Path {
        self.paths
            .first()
            .map(|p| p.as_path())
            .unwrap_or(Path::new(""))
    }

    /// The system as the catalog and launcher want it: a folder, the
    /// extensions that count, and how to start each of them.
    pub fn to_config(&self) -> crate::config::SystemConfig {
        let mut skip_folders = self.def.skip_folders.clone();
        if is_favorites(self.category())
            && !skip_folders
                .iter()
                .any(|name| name.eq_ignore_ascii_case("cores"))
        {
            // `cores` is support data used by MiSTer's native Arcade
            // favourites, never a user-created shelf. Enforce this in code
            // so tables retained from earlier releases are safe too.
            skip_folders.push("cores".into());
        }
        crate::config::SystemConfig {
            preserve_rbf_stem: self.category() == "Unstable",
            name: self.def.name.clone(),
            path: self.path().to_string_lossy().into_owned(),
            extra_paths: self
                .paths
                .iter()
                .skip(1)
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            extensions: self.def.extensions.clone(),
            rbf: self.def.rbf.clone(),
            launch: self.def.launch.clone(),
            skip_folders,
            setname: self.def.setname.clone(),
            same_dir: self.def.same_dir,
            compatible_cores: self.def.compatible_cores.clone(),
            minimum_build: None,
        }
    }

    /// Artwork for the system.
    ///
    /// Either the table names a file, or one sits in the `logos` folder
    /// under whatever name the system has. Anything dropped into that
    /// folder by hand works the same way.
    pub fn logo(&self) -> Option<PathBuf> {
        if let Some(named) = self.def.logo.as_deref() {
            let path = PathBuf::from(named);
            return path.is_file().then_some(path);
        }
        let dir = self.logo_dir.as_ref()?;
        for extension in ["png", "jpg"] {
            let path = dir.join(format!("{}.{extension}", self.def.id));
            if path.is_file() {
                return Some(path);
            }
        }
        None
    }
}

/// Load the table. A malformed table is an error: a frontend that silently
/// lost half its systems would be blamed on the card.
pub fn load_table(path: &Path) -> Result<Vec<SystemDef>> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| DegaussError::io("reading systems table", path, e))?;
    parse_table(&text, path)
}

pub fn parse_table(text: &str, origin: &Path) -> Result<Vec<SystemDef>> {
    let file: SystemsFile = toml::from_str(text)
        .map_err(|e| DegaussError::malformed("systems table", origin, e.to_string()))?;
    if file.systems.is_empty() {
        return Err(DegaussError::malformed(
            "systems table",
            origin,
            "no [[systems]] entries",
        ));
    }
    validate_core_profiles(&file.systems, origin)?;
    Ok(file.systems)
}

fn validate_core_profiles(table: &[SystemDef], origin: &Path) -> Result<()> {
    for system in table {
        let mut profile_ids = BTreeSet::new();
        for profile in &system.compatible_cores {
            if profile
                .minimum_build
                .as_deref()
                .is_some_and(|date| date.len() != 8 || !date.bytes().all(|b| b.is_ascii_digit()))
            {
                return Err(DegaussError::malformed(
                    "systems table",
                    origin,
                    format!(
                        "{} compatible core {:?} requires minimum_build in YYYYMMDD form",
                        system.id, profile.id
                    ),
                ));
            }

            if profile.id.trim().is_empty()
                || profile.label.trim().is_empty()
                || profile.rbf.trim().is_empty()
            {
                return Err(DegaussError::malformed(
                    "systems table",
                    origin,
                    format!(
                        "{} has a compatible core {:?} whose id, label or rbf is empty",
                        system.id, profile.id
                    ),
                ));
            }
            if Path::new(&profile.rbf)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("rbf"))
            {
                return Err(DegaussError::malformed(
                    "systems table",
                    origin,
                    format!(
                        "{} compatible core {:?} requires an extensionless rbf; remove the trailing .rbf",
                        system.id, profile.id
                    ),
                ));
            }
            if profile
                .id
                .eq_ignore_ascii_case(crate::launch_cores::PRIMARY_PROFILE_ID)
            {
                return Err(DegaussError::malformed(
                    "systems table",
                    origin,
                    format!(
                        "{} uses reserved compatible core id {:?}",
                        system.id, profile.id
                    ),
                ));
            }
            if !profile_ids.insert(profile.id.as_str()) {
                return Err(DegaussError::malformed(
                    "systems table",
                    origin,
                    format!(
                        "{} has duplicate compatible core id {:?}",
                        system.id, profile.id
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Merge only supplied launch fields, leaving shipped library definitions and
/// every untouched compatible profile current across updates.
pub(crate) fn with_core_overrides(
    table: &[SystemDef],
    overrides: &BTreeMap<String, crate::config::CoreOverride>,
    origin: &Path,
) -> Result<Vec<SystemDef>> {
    let mut updated = table.to_vec();
    for (id, changes) in overrides {
        let system = updated
            .iter_mut()
            .find(|system| system.id == *id)
            .ok_or_else(|| {
                DegaussError::malformed(
                    "core overrides",
                    origin,
                    format!("unknown system ID {id:?}"),
                )
            })?;
        if let Some(rbf) = &changes.rbf {
            if rbf.trim().is_empty() {
                return Err(DegaussError::malformed(
                    "core overrides",
                    origin,
                    format!("{id} has an empty preferred rbf"),
                ));
            }
            if Path::new(rbf)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("rbf"))
            {
                return Err(DegaussError::malformed(
                    "core overrides",
                    origin,
                    format!(
                        "{id} requires an extensionless preferred rbf; remove the trailing .rbf"
                    ),
                ));
            }
            system.rbf = rbf.clone();
        }
        if let Some(setname) = &changes.setname {
            system.setname = (!setname.is_empty()).then(|| setname.clone());
        }
        if let Some(same_dir) = changes.same_dir {
            system.same_dir = same_dir;
        }
        for (profile_id, changes) in &changes.compatible_cores {
            let profile = if let Some(index) = system
                .compatible_cores
                .iter()
                .position(|profile| profile.id == *profile_id)
            {
                &mut system.compatible_cores[index]
            } else {
                system.compatible_cores.push(CoreProfile {
                    id: profile_id.clone(),
                    label: String::new(),
                    rbf: String::new(),
                    setname: None,
                    same_dir: false,
                    launch: Vec::new(),
                    minimum_build: None,
                });
                system.compatible_cores.last_mut().unwrap()
            };
            if let Some(label) = &changes.label {
                profile.label = label.clone();
            }
            if let Some(rbf) = &changes.rbf {
                profile.rbf = rbf.clone();
            }
            if let Some(setname) = &changes.setname {
                profile.setname = (!setname.is_empty()).then(|| setname.clone());
            }
            if let Some(same_dir) = changes.same_dir {
                profile.same_dir = same_dir;
            }
        }
    }
    validate_core_profiles(&updated, origin)?;
    Ok(updated)
}

/// Append user locations without replacing the selected table's defaults.
pub(crate) fn with_library_folders(
    table: &[SystemDef],
    additions: &BTreeMap<String, Vec<String>>,
    menu_root: &Path,
    origin: &Path,
) -> Result<Vec<SystemDef>> {
    let mut updated = table.to_vec();
    for (id, folders) in additions {
        let mut position = table.iter().position(|system| system.id == *id);
        if position.is_none() {
            if let Some((_, category, folder)) =
                COLLECTIONS.iter().find(|(builtin, _, _)| *builtin == id)
            {
                let target = collection_identity(&menu_root.join(folder))?;
                for (index, system) in table.iter().enumerate() {
                    if direct_collection(system)
                        && system.category.as_deref() == Some(*category)
                        && Path::new(&system.folders[0]).is_absolute()
                        && collection_identity(Path::new(&system.folders[0]))? == target
                    {
                        position = Some(index);
                        break;
                    }
                }
            }
        }
        let position = position.ok_or_else(|| {
            DegaussError::malformed(
                "library folders",
                origin,
                format!("unknown system ID {id:?}"),
            )
        })?;
        let system = &mut updated[position];
        for folder in folders {
            if folder.trim().is_empty() {
                return Err(DegaussError::malformed(
                    "library folders",
                    origin,
                    format!("{id} has an empty folder path"),
                ));
            }
            if !system.folders.contains(folder) {
                system.folders.push(folder.clone());
            }
        }
    }
    Ok(updated)
}

/// Built-in collection identity is reserved only for the exact legacy path
/// and raw-core shape. User-authored absolute folders otherwise stay literal.
const COLLECTIONS: [(&str, &str, &str); 4] = [
    ("OtherCores", "Other", "_Other"),
    ("UtilityCores", "Utility", "_Utility"),
    ("UnstableCores", "Unstable", "_Unstable"),
    ("Favorites", "Favorites", "_@Favorites"),
];

fn direct_collection(def: &SystemDef) -> bool {
    def.rbf.is_empty()
        && def.launch.is_empty()
        && def.folders.len() == 1
        && ["rbf", "mra", "mgl"].iter().all(|extension| {
            def.extensions
                .iter()
                .any(|held| held.eq_ignore_ascii_case(extension))
        })
        && def.extensions.len() == 3
}

fn collection_identity(path: &Path) -> Result<PathBuf> {
    match std::fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(path.to_path_buf()),
        Err(error) => Err(DegaussError::io("resolving collection folder", path, error)),
    }
}

/// Resolve shipped collection paths without rewriting the user's table.
/// Existing equivalent rows keep their IDs, labels, artwork and hidden state.
pub fn prepare_table(mut table: Vec<SystemDef>, menu_root: &Path) -> Result<Vec<SystemDef>> {
    for def in &mut table {
        if !direct_collection(def) {
            continue;
        }
        for (id, category, folder) in COLLECTIONS {
            if def.id == id
                && def.category.as_deref() == Some(category)
                && (def.folders[0] == folder || def.folders[0] == format!("/media/fat/{folder}"))
            {
                def.folders[0] = menu_root.join(folder).to_string_lossy().into_owned();
            }
        }
    }
    // Compare resolved directory identities, including symlink aliases when
    // present. A missing folder remains a literal identity until discovery.
    let mut targets = Vec::new();
    for (_, category, folder) in COLLECTIONS {
        targets.push((category, collection_identity(&menu_root.join(folder))?));
    }
    let mut seen = BTreeMap::<&str, usize>::new();
    let mut prepared: Vec<SystemDef> = Vec::new();
    for mut def in table {
        if direct_collection(&def) && Path::new(&def.folders[0]).is_absolute() {
            let path = collection_identity(Path::new(&def.folders[0]))?;
            if let Some((category, _)) = targets.iter().find(|(_, target)| *target == path) {
                def.category = Some((*category).to_string());
                if let Some(&position) = seen.get(category) {
                    let builtin_id = COLLECTIONS
                        .iter()
                        .find(|(_, label, _)| label == category)
                        .map(|(id, _, _)| *id)
                        .expect("known collection");
                    // Prefer a user's already-existing identity over a newly
                    // shipped duplicate, regardless of table order.
                    if prepared[position].id == builtin_id && def.id != builtin_id {
                        prepared[position] = def;
                    }
                    continue;
                }
                seen.insert(*category, prepared.len());
            }
        }
        prepared.push(def);
    }
    if !seen.contains_key("Unstable") {
        // A reserved ID used for a different user collection must not collide
        // with persisted cache and hidden-state keys.
        let mut id = "UnstableCores".to_string();
        while prepared.iter().any(|def| def.id == id) {
            id.push('_');
        }
        prepared.push(SystemDef {
            name: "Cores".into(),
            id,
            folders: vec![menu_root.join("_Unstable").to_string_lossy().into_owned()],
            rbf: String::new(),
            extensions: vec!["rbf".into(), "mra".into(), "mgl".into()],
            launch: Vec::new(),
            logo: None,
            category: Some("Unstable".into()),
            handheld: false,
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
        });
    }
    Ok(prepared)
}

/// Find the systems whose folders exist under any of the given roots.
///
/// Order follows the table, so the list reads the same on every machine.
/// A system with several possible folder names contributes once, using the
/// first that exists.
pub fn discover_checked(
    table: &[SystemDef],
    roots: &[PathBuf],
    logo_dir: Option<&Path>,
    cores: &CoreIndex,
) -> Result<Vec<FoundSystem>> {
    discover_checked_excluding(table, roots, logo_dir, cores, &[])
}

/// Discover systems while ignoring game folders below unavailable storage.
///
/// Startup uses this only after the user explicitly chooses to continue
/// without a boot-managed network library. The usual discovery path keeps
/// its existing root priority unchanged.
pub(crate) fn discover_checked_excluding(
    table: &[SystemDef],
    roots: &[PathBuf],
    logo_dir: Option<&Path>,
    cores: &CoreIndex,
    excluded: &[PathBuf],
) -> Result<Vec<FoundSystem>> {
    let mut found = Vec::new();
    for def in table {
        let paths = existing_folders_checked_excluding(def, roots, excluded)?;
        if paths.is_empty() {
            continue;
        }
        let def = cores.with_dual_sdram_profiles(def);
        found.push(FoundSystem {
            // The core the table names, or failing that a core named after
            // the system itself. A table entry can name a core this card
            // does not have: several systems run on more than one core, and
            // the table can only name one of them.
            menu_folder: if direct_collection(&def) {
                None
            } else {
                def.core_references()
                    .find_map(|rbf| cores.folder_of(rbf))
                    .or_else(|| cores.folder_of(&def.id))
                    .map(str::to_string)
            },
            def,
            paths,
            logo_dir: logo_dir.map(|d| d.to_path_buf()),
        });
    }
    Ok(found)
}

#[cfg(test)]
fn discover(
    table: &[SystemDef],
    roots: &[PathBuf],
    logo_dir: Option<&Path>,
    cores: &CoreIndex,
) -> Vec<FoundSystem> {
    discover_checked(table, roots, logo_dir, cores).unwrap()
}

/// Which menu folder each installed core sits in.
///
/// MiSTer's main menu is a listing of the `_`-prefixed folders at the top of
/// the card, and a core belongs to whichever one holds its `.rbf`. Reading
/// that is the only way to group systems the way the user's own menu groups
/// them: a table can only guess, and guesses go wrong in ways that read as
/// nonsense, like a handheld filed under Arcade because some other core of
/// a similar name is an arcade board.
#[derive(Debug, Default)]
pub struct CoreIndex {
    root: PathBuf,
    /// Lowercased core name, without its date stamp, to the menu folder
    /// holding it and how deep inside that folder it sits.
    folders: BTreeMap<String, Vec<CoreCandidate>>,
    /// Launchable files found by the same shallow walk. The catalogue is
    /// derived from these after the systems table has supplied stable names.
    launchers: Vec<ScannedCore>,
    /// Installed launchers that could supply a Dual SDRAM profile, by core name.
    /// Indices refer to this same menu walk, never to a previous card snapshot.
    dual_candidates: BTreeMap<String, Vec<usize>>,
    /// RA runtime binaries validate the launchers beside them, but are never
    /// rows in the Cores browser themselves.
    ra_support: Vec<String>,
}

#[derive(Debug)]
struct CoreCandidate {
    folder: String,
    depth: usize,
    relative: Vec<u8>,
    folded: Vec<u8>,
}

#[derive(Debug)]
struct ScannedCore {
    path: PathBuf,
    folder: String,
    stem: String,
    depth: usize,
    kind: ScannedCoreKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScannedCoreKind {
    Standard,
    MenuLauncher,
    RetroAchievements,
    Unstable,
}

/// One explicit launch target in the cached Cores browser.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CoreEntry {
    pub name: String,
    pub category: String,
    pub variant: CoreVariant,
    pub path: PathBuf,
    /// Stable system id used only to reuse an installed logo when one exists.
    pub logo_id: Option<String>,
}

impl CoreEntry {
    pub fn label(&self) -> String {
        format!("{} [{}]", self.name, self.variant.label())
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum CoreVariant {
    Standard,
    Launcher,
    RetroAchievements,
    Unstable(String),
}

impl CoreVariant {
    pub fn label(&self) -> String {
        match self {
            Self::Standard => "Standard".into(),
            Self::Launcher => "Launcher".into(),
            Self::RetroAchievements => "RA".into(),
            Self::Unstable(build) if build.is_empty() => "Unstable".into(),
            Self::Unstable(build) => format!("Unstable: {build}"),
        }
    }

    fn order(&self) -> u8 {
        match self {
            Self::Standard => 0,
            Self::Launcher => 1,
            Self::RetroAchievements => 2,
            Self::Unstable(_) => 3,
        }
    }
}

/// Persisted separately from game indexes so older caches remain valid.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CoreCatalogue {
    pub format: u32,
    pub entries: Vec<CoreEntry>,
}

impl Default for CoreCatalogue {
    fn default() -> Self {
        Self {
            format: Self::FORMAT,
            entries: Vec::new(),
        }
    }
}

impl CoreCatalogue {
    pub const FORMAT: u32 = 2;

    pub fn categories(&self) -> Vec<(String, usize)> {
        const FIRST: [&str; 4] = ["Console", "Computer", "Utility", "Other"];
        let mut counts = BTreeMap::<String, usize>::new();
        for entry in &self.entries {
            *counts.entry(entry.category.clone()).or_default() += 1;
        }
        let mut categories = Vec::new();
        for name in FIRST {
            if let Some(count) = counts.remove(name) {
                categories.push((name.to_string(), count));
            }
        }
        let unmatched = counts.remove("Unmatched Unstable");
        categories.extend(counts);
        if let Some(count) = unmatched {
            categories.push(("Unmatched Unstable".into(), count));
        }
        categories
    }

    pub fn in_category<'a>(
        &'a self,
        category: &'a str,
    ) -> impl Iterator<Item = &'a CoreEntry> + 'a {
        self.entries
            .iter()
            .filter(move |entry| entry.category == category)
    }
}

impl CoreCandidate {
    fn rank(&self) -> (usize, &[u8], &[u8]) {
        (self.depth, &self.folded, &self.relative)
    }
}

impl CoreIndex {
    /// Read every core on the card. One walk of the menu folders, which
    /// hold a few hundred files between them.
    pub fn read(root: &Path) -> Self {
        Self::read_with(root, false).unwrap_or_default()
    }

    /// The same shallow walk for an explicit user-requested rebuild, where
    /// an unreadable directory is a failure rather than an apparently empty
    /// catalogue.
    pub fn read_checked(root: &Path) -> Result<Self> {
        Self::read_with(root, true)
    }

    fn read_with(root: &Path, checked: bool) -> Result<Self> {
        let mut index = CoreIndex {
            root: root.to_path_buf(),
            ..CoreIndex::default()
        };
        let listing = match std::fs::read_dir(root) {
            Ok(listing) => listing,
            Err(error) if checked => {
                return Err(DegaussError::io("reading the MiSTer menu", root, error));
            }
            Err(_) => return Ok(index),
        };
        for item in listing {
            let item = match item {
                Ok(item) => item,
                Err(error) if checked => {
                    return Err(DegaussError::io("reading a MiSTer menu entry", root, error));
                }
                Err(_) => continue,
            };
            let name = item.file_name().to_string_lossy().into_owned();
            let path = item.path();
            let metadata = match std::fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) if checked => {
                    return Err(DegaussError::io(
                        "checking a MiSTer menu entry",
                        &path,
                        error,
                    ));
                }
                Err(_) => continue,
            };
            if !name.starts_with('_') || !metadata.is_dir() {
                continue;
            }
            // What the stock menu prints: the folder without its marker.
            let label = name.trim_start_matches('_').to_string();
            index.walk(root, &path, &label, 0, checked)?;
        }
        for (i, entry) in index.launchers.iter().enumerate() {
            let folder_variant = entry.folder.ends_with(" (Dual SDRAM)");
            let mut add = |stem: &str| {
                let key = core_name(stem);
                if folder_variant || key.ends_with("dualsdram") {
                    let group = index.dual_candidates.entry(key).or_default();
                    if group.last() != Some(&i) {
                        group.push(i);
                    }
                }
            };
            match entry.kind {
                ScannedCoreKind::Standard => add(&entry.stem),
                ScannedCoreKind::Unstable => {
                    add(&entry.stem);
                    add(&unstable_core_name(&entry.stem));
                }
                ScannedCoreKind::RetroAchievements => {
                    add(&entry.stem);
                    if let Some((prefix, name)) = entry.stem.split_once('_') {
                        if prefix.eq_ignore_ascii_case("RA") {
                            add(name);
                        }
                    }
                }
                ScannedCoreKind::MenuLauncher => {}
            }
        }
        Ok(index)
    }

    fn walk(
        &mut self,
        root: &Path,
        dir: &Path,
        label: &str,
        depth: usize,
        checked: bool,
    ) -> Result<()> {
        // Cores sit at the top of a menu folder, or one level in, in the
        // `*_extra` folders the community ships. Nothing deeper is a core
        // the menu offers, and going further means reading every genre
        // folder of an organised arcade collection to learn nothing.
        if depth > 1 {
            return Ok(());
        }
        let listing = match std::fs::read_dir(dir) {
            Ok(listing) => listing,
            Err(error) if checked => {
                return Err(DegaussError::io("reading a core menu folder", dir, error));
            }
            Err(_) => return Ok(()),
        };
        for item in listing {
            let item = match item {
                Ok(item) => item,
                Err(error) if checked => {
                    return Err(DegaussError::io("reading a core menu entry", dir, error));
                }
                Err(_) => continue,
            };
            let path = item.path();
            let metadata = match std::fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) if checked => {
                    return Err(DegaussError::io("checking a core menu entry", &path, error));
                }
                Err(_) => continue,
            };
            if metadata.is_dir() {
                let child = item.file_name();
                let child = child.to_string_lossy();
                // Arcade runtime binaries are support files, not direct core
                // launchers. They must not become rows or satisfy grouping.
                if label.eq_ignore_ascii_case("Arcade") && child.eq_ignore_ascii_case("cores") {
                    continue;
                }
                self.walk(root, &path, label, depth + 1, checked)?;
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
                continue;
            };
            if extension.eq_ignore_ascii_case("mgl")
                && label.eq_ignore_ascii_case("Console")
                && depth == 0
            {
                let Some(stem) = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(str::to_string)
                else {
                    continue;
                };
                self.launchers.push(ScannedCore {
                    path,
                    folder: label.to_string(),
                    stem,
                    depth,
                    kind: ScannedCoreKind::MenuLauncher,
                });
                continue;
            }
            if extension.eq_ignore_ascii_case("mgl")
                && label.eq_ignore_ascii_case("RA_Cores")
                && depth == 0
            {
                let Some(stem) = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(str::to_string)
                else {
                    continue;
                };
                self.launchers.push(ScannedCore {
                    path,
                    folder: label.to_string(),
                    stem,
                    depth,
                    kind: ScannedCoreKind::RetroAchievements,
                });
                continue;
            }
            if !extension.eq_ignore_ascii_case("rbf") {
                continue;
            }
            let Some(stem) = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            if label.eq_ignore_ascii_case("RA_Cores")
                && path.parent().is_some_and(|parent| {
                    parent
                        .file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case("Cores"))
                })
            {
                self.ra_support.push(core_name(&stem));
                continue;
            }
            let kind = if label.eq_ignore_ascii_case("Unstable") {
                ScannedCoreKind::Unstable
            } else {
                ScannedCoreKind::Standard
            };
            // Earlier releases did not use _Unstable to classify ordinary
            // systems. Keep that behaviour while retaining the file as an
            // explicit Unstable launch target for the optional catalogue.
            if kind == ScannedCoreKind::Standard {
                let relative = path
                    .strip_prefix(root)
                    .expect("walk stays under root")
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec();
                let folded = relative.iter().map(u8::to_ascii_lowercase).collect();
                self.folders
                    .entry(core_name(&stem))
                    .or_default()
                    .push(CoreCandidate {
                        folder: label.to_string(),
                        depth,
                        relative,
                        folded,
                    });
            }
            if !label.eq_ignore_ascii_case("Arcade") && !label.eq_ignore_ascii_case("RA_Cores") {
                self.launchers.push(ScannedCore {
                    path,
                    folder: label.to_string(),
                    stem,
                    depth,
                    kind,
                });
            }
        }
        Ok(())
    }

    /// The menu folder holding the core named by an `rbf` field, which is
    /// written in MiSTer's own form, e.g. `_Console/NeoGeo`.
    pub fn folder_of(&self, rbf: &str) -> Option<&str> {
        let core = rbf.rsplit('/').next().unwrap_or(rbf);
        if core.is_empty() {
            return None;
        }
        let candidates = self.folders.get(&core_name(core))?;
        let declared = rbf
            .split_once('/')
            .map(|(folder, _)| folder.trim_start_matches('_'));
        let preferred = candidates
            .iter()
            .filter(|candidate| declared.is_some_and(|folder| folder == candidate.folder))
            .min_by(|a, b| a.rank().cmp(&b.rank()));
        preferred
            .or_else(|| candidates.iter().min_by(|a, b| a.rank().cmp(&b.rank())))
            .map(|candidate| candidate.folder.as_str())
    }

    /// Add installed variants from the published folder and filename layouts.
    /// These runtime profiles never rewrite a user's systems table or caches.
    fn with_dual_sdram_profiles(&self, system: &SystemDef) -> SystemDef {
        let mut result = system.clone();
        if self.dual_candidates.is_empty() {
            return result;
        }
        let families = std::iter::once((
            system.rbf.as_str(),
            system.setname.as_ref(),
            system.same_dir,
            system.launch.as_slice(),
            None,
        ))
        .chain(system.compatible_cores.iter().map(|profile| {
            (
                profile.rbf.as_str(),
                profile.setname.as_ref(),
                profile.same_dir,
                if profile.launch.is_empty() {
                    system.launch.as_slice()
                } else {
                    profile.launch.as_slice()
                },
                profile.minimum_build.as_ref(),
            )
        }));
        for (rbf, setname, same_dir, launch, minimum_build) in families {
            let reference = Path::new(rbf);
            let Some(name) = reference.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let name = undated_core_stem(name);
            if name.is_empty() || name.ends_with("_DualSDRAM") || dual_sdram_folder(rbf) {
                continue;
            }
            let Some(parent) = reference.parent().and_then(Path::to_str) else {
                continue;
            };
            let (menu_folder, nested) = parent.split_once('/').unwrap_or((parent, ""));
            if !menu_folder.starts_with('_') || menu_folder == "_Unstable" {
                continue;
            }
            let dual_folder = Path::new(&format!("{menu_folder} (Dual SDRAM)"))
                .join(nested)
                .join(name)
                .to_string_lossy()
                .into_owned();
            let dual_name = reference
                .with_file_name(format!("{name}_DualSDRAM"))
                .to_string_lossy()
                .into_owned();
            for variant in [dual_folder, dual_name] {
                if result.core_references().any(|existing| existing == variant) {
                    continue;
                }
                let path = Path::new(&variant);
                let basename = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("");
                let key = core_name(basename);
                let Some(candidates) = self.dual_candidates.get(&key) else {
                    continue;
                };
                let parent = self.root.join(path.parent().unwrap_or(Path::new("")));
                let installed = candidates.iter().any(|&i| {
                    let entry = &self.launchers[i];
                    match entry.kind {
                        ScannedCoreKind::Standard => entry.path.parent() == Some(parent.as_path()),
                        ScannedCoreKind::Unstable => {
                            crate::core_choices::nightly_matches(&entry.stem, &variant)
                        }
                        ScannedCoreKind::RetroAchievements => {
                            !dual_sdram_folder(&variant)
                                && self.ra_support.contains(&key)
                                && (entry.stem.eq_ignore_ascii_case(basename)
                                    || entry.stem.eq_ignore_ascii_case(&format!("RA_{basename}")))
                        }
                        ScannedCoreKind::MenuLauncher => false,
                    }
                });
                if !installed {
                    continue;
                }
                let id = format!("dual-sdram:{variant}");
                if result
                    .compatible_cores
                    .iter()
                    .any(|profile| profile.id == id)
                {
                    continue;
                }
                result.compatible_cores.push(CoreProfile {
                    id,
                    label: format!(
                        "{name} (Dual SDRAM, {})",
                        path.parent().unwrap_or(Path::new("")).display()
                    ),
                    rbf: variant,
                    setname: setname.cloned(),
                    same_dir,
                    launch: launch.to_vec(),
                    minimum_build: minimum_build.cloned(),
                });
            }
        }
        result
    }

    /// Build the direct-launch catalogue from the files already seen by this
    /// index. No directory is opened here.
    pub fn catalogue(&self, table: &[SystemDef]) -> CoreCatalogue {
        let table: Vec<_> = table
            .iter()
            .map(|system| self.with_dual_sdram_profiles(system))
            .collect();
        let mut entries = Vec::new();
        let mut standard_by_identity = BTreeMap::<(String, bool), Vec<&ScannedCore>>::new();
        for scanned in self
            .launchers
            .iter()
            .filter(|entry| entry.kind == ScannedCoreKind::Standard)
        {
            standard_by_identity
                .entry((
                    core_name(&scanned.stem),
                    scanned.folder.ends_with(" (Dual SDRAM)"),
                ))
                .or_default()
                .push(scanned);
        }

        let mut installed_categories = BTreeMap::<String, String>::new();
        for ((identity, folder_variant), mut candidates) in standard_by_identity {
            let system = system_for_core(&table, &identity);
            let declared = system
                .and_then(|system| system.rbf.split_once('/').map(|(folder, _)| folder))
                .map(|folder| folder.trim_start_matches('_'));
            candidates.sort_by(|left, right| {
                let left_preferred = declared.is_some_and(|folder| folder == left.folder);
                let right_preferred = declared.is_some_and(|folder| folder == right.folder);
                right_preferred
                    .cmp(&left_preferred)
                    .then_with(|| left.depth.cmp(&right.depth))
                    .then_with(|| left.path.as_os_str().cmp(right.path.as_os_str()))
            });
            let Some(chosen) = candidates.first() else {
                continue;
            };
            if !folder_variant {
                installed_categories.insert(identity, chosen.folder.clone());
            }
            let dual = folder_variant || undated_core_stem(&chosen.stem).ends_with("_DualSDRAM");
            let name = system.map(|system| system.name.clone()).unwrap_or_else(|| {
                undated_core_stem(&chosen.stem)
                    .strip_suffix("_DualSDRAM")
                    .unwrap_or_else(|| undated_core_stem(&chosen.stem))
                    .to_string()
            });
            entries.push(CoreEntry {
                name: if dual {
                    format!("{name} (Dual SDRAM)")
                } else {
                    name
                },
                category: chosen.folder.clone(),
                variant: CoreVariant::Standard,
                path: chosen.path.clone(),
                logo_id: system.map(|system| system.id.clone()),
            });
        }

        let mut ra_seen = BTreeMap::<String, &ScannedCore>::new();
        for scanned in self
            .launchers
            .iter()
            .filter(|entry| entry.kind == ScannedCoreKind::RetroAchievements)
        {
            let Ok(identity) = crate::core_variants::ra_launcher_identity(&scanned.path) else {
                continue;
            };
            if !self.ra_support.iter().any(|support| support == &identity) {
                continue;
            }
            ra_seen
                .entry(identity)
                .and_modify(|current| {
                    if scanned.path.as_os_str() < current.path.as_os_str() {
                        *current = scanned;
                    }
                })
                .or_insert(scanned);
        }
        for (identity, scanned) in ra_seen {
            let system = system_for_core(&table, &identity);
            let category = installed_categories
                .get(&identity)
                .cloned()
                .or_else(|| system.map(|system| system.category().to_string()))
                .unwrap_or_else(|| "Other".to_string());
            entries.push(CoreEntry {
                name: system
                    .map(|system| {
                        if scanned.stem.ends_with("_DualSDRAM") {
                            format!("{} (Dual SDRAM)", system.name)
                        } else {
                            system.name.clone()
                        }
                    })
                    .unwrap_or_else(|| scanned.stem.trim_start_matches("RA_").to_string()),
                category,
                variant: CoreVariant::RetroAchievements,
                path: scanned.path.clone(),
                logo_id: system.map(|system| system.id.clone()),
            });
        }

        for scanned in self
            .launchers
            .iter()
            .filter(|entry| entry.kind == ScannedCoreKind::MenuLauncher)
        {
            entries.push(CoreEntry {
                name: scanned.stem.clone(),
                category: scanned.folder.clone(),
                variant: CoreVariant::Launcher,
                path: scanned.path.clone(),
                logo_id: None,
            });
        }

        for scanned in self
            .launchers
            .iter()
            .filter(|entry| entry.kind == ScannedCoreKind::Unstable)
        {
            let system = table
                .iter()
                .filter(|system| !system.rbf.is_empty())
                .find(|system| {
                    system
                        .core_references()
                        .any(|rbf| crate::core_choices::nightly_matches(&scanned.stem, rbf))
                });
            let base = unstable_core_name(&scanned.stem);
            let identity = system.map(|_| core_name(&base));
            entries.push(CoreEntry {
                name: system
                    .map(|system| {
                        if base.ends_with("_DualSDRAM") {
                            format!("{} (Dual SDRAM)", system.name)
                        } else {
                            system.name.clone()
                        }
                    })
                    .unwrap_or_else(|| unstable_core_name(&scanned.stem)),
                category: identity
                    .as_ref()
                    .and_then(|identity| installed_categories.get(identity))
                    .cloned()
                    .or_else(|| system.map(|system| system.category().to_string()))
                    .unwrap_or_else(|| "Unmatched Unstable".to_string()),
                variant: CoreVariant::Unstable(unstable_build(&scanned.stem)),
                path: scanned.path.clone(),
                logo_id: system.map(|system| system.id.clone()),
            });
        }

        entries.sort_by(|left, right| {
            left.name
                .to_ascii_lowercase()
                .cmp(&right.name.to_ascii_lowercase())
                .then_with(|| left.name.cmp(&right.name))
                .then_with(|| left.variant.order().cmp(&right.variant.order()))
                .then_with(|| left.variant.label().cmp(&right.variant.label()))
                .then_with(|| left.path.as_os_str().cmp(right.path.as_os_str()))
        });
        CoreCatalogue {
            format: CoreCatalogue::FORMAT,
            entries,
        }
    }

    /// Old optional catalogues collapsed these targets. Refresh only that
    /// affected catalogue from the shallow walk already completed at startup.
    pub(crate) fn has_dual_sdram(&self) -> bool {
        self.launchers.iter().any(|entry| {
            entry.folder.ends_with(" (Dual SDRAM)")
                || undated_core_stem(&entry.stem).ends_with("_DualSDRAM")
                || unstable_core_name(&entry.stem).ends_with("_DualSDRAM")
        })
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn len(&self) -> usize {
        self.folders.len()
    }
}

fn system_for_core<'a>(table: &'a [SystemDef], identity: &str) -> Option<&'a SystemDef> {
    table
        .iter()
        .find(|system| !system.rbf.is_empty() && core_name(&system.id) == identity)
        .or_else(|| {
            table.iter().find(|system| {
                !system.rbf.is_empty()
                    && system
                        .core_references()
                        .any(|rbf| core_name(rbf.rsplit('/').next().unwrap_or(rbf)) == identity)
            })
        })
}

/// Folder-distributed dual builds keep the single-RAM filename, but must not
/// inherit that filename's single-RAM RA or Unstable versions.
pub(crate) fn dual_sdram_folder(reference: &str) -> bool {
    Path::new(reference).parent().is_some_and(|parent| {
        parent.components().any(|component| {
            component
                .as_os_str()
                .to_str()
                .is_some_and(|folder| folder.ends_with(" (Dual SDRAM)"))
        })
    })
}

fn db9_standard_parts(stem: &str) -> Option<(&str, &str)> {
    let (before_marker, marker) = stem.rsplit_once('_')?;
    if marker != "DB9" {
        return None;
    }
    let (before_hash, hash) = before_marker.rsplit_once('_')?;
    let (base, date) = before_hash.rsplit_once('_')?;
    (!base.is_empty()
        && !base
            .rsplit_once('_')
            .is_some_and(|(_, suffix)| suffix.eq_ignore_ascii_case("unstable"))
        && date.len() == 8
        && date.bytes().all(|byte| byte.is_ascii_digit())
        && hash.len() == 7
        && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
    .then_some((base, date))
}

pub(crate) fn db9_unstable_parts(stem: &str) -> Option<(&str, &str)> {
    let (before_marker, marker) = stem.rsplit_once('_')?;
    if marker != "DB9" {
        return None;
    }
    let (before_hash, hash) = before_marker.rsplit_once('_')?;
    let (before_time, time) = before_hash.rsplit_once('_')?;
    let (before_date, date) = before_time.rsplit_once('_')?;
    let (base, unstable) = before_date.rsplit_once('_')?;
    (!base.is_empty()
        && unstable.eq_ignore_ascii_case("unstable")
        && date.len() == 8
        && date.bytes().all(|byte| byte.is_ascii_digit())
        && time.len() == 4
        && time.bytes().all(|byte| byte.is_ascii_digit())
        && hash.len() == 7
        && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
    .then_some((base, date))
}

pub(crate) fn undated_core_stem(stem: &str) -> &str {
    if let Some((base, _)) = db9_standard_parts(stem) {
        return base;
    }
    match stem.rsplit_once('_') {
        Some((before, after))
            if after.len() >= 8 && after.as_bytes()[..8].iter().all(u8::is_ascii_digit) =>
        {
            before
        }
        _ => stem,
    }
}

pub(crate) fn core_build_date(stem: &str) -> Option<&str> {
    if let Some((_, date)) = db9_standard_parts(stem) {
        return Some(date);
    }
    if let Some((_, date)) = db9_unstable_parts(stem) {
        return Some(date);
    }
    let (_, suffix) = stem.rsplit_once('_')?;
    let date = suffix.get(..8)?;
    date.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then_some(date)
}

fn unstable_core_name(stem: &str) -> String {
    let lower = stem.to_ascii_lowercase();
    lower
        .rfind("_unstable_")
        .map(|at| stem[..at].to_string())
        .unwrap_or_else(|| undated_core_stem(stem).to_string())
}

fn unstable_build(stem: &str) -> String {
    let lower = stem.to_ascii_lowercase();
    if let Some(at) = lower.rfind("_unstable_") {
        return stem[at + "_unstable_".len()..].to_string();
    }
    stem.rsplit_once('_')
        .filter(|(_, suffix)| {
            suffix.len() >= 8 && suffix.as_bytes()[..8].iter().all(u8::is_ascii_digit)
        })
        .map(|(_, suffix)| suffix.to_string())
        .unwrap_or_default()
}

/// True when the core an MGL naming `rbf` would load is really on the card.
///
/// `rbf` is MiSTer's own reference, e.g. `_Console/NeoGeo`, and MiSTer
/// resolves it against the top of the card: that folder, that name, with
/// the dated builds updaters install answering for the plain name. The
/// index the menu grouping keeps is not usable for this: it matches a core
/// name anywhere at the top of the card, so a support copy under
/// `_Arcade/cores` or a favourite's dangling link would answer for a core
/// whose real file is gone. This looks only where MiSTer will look, and
/// compares through the same `core_name` the walk uses, so a dated file
/// counts and a different core that merely shares a prefix does not.
#[cfg(test)]
pub fn core_file_exists(menu_root: &Path, rbf: &str) -> bool {
    let (folder, core) = match rbf.rsplit_once('/') {
        Some((folder, core)) => (Some(folder), core),
        None => (None, rbf),
    };
    if core.is_empty() {
        return false;
    }
    let dir = match folder {
        Some(folder) => menu_root.join(folder),
        None => menu_root.to_path_buf(),
    };
    let Ok(listing) = std::fs::read_dir(dir) else {
        return false;
    };
    let wanted = core_name(core);
    for item in listing.flatten() {
        // A directory named like a core would pass the name checks, and
        // MiSTer cannot load a directory.
        if !item.path().is_file() {
            continue;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        let Some(stem) = name
            .strip_suffix(".rbf")
            .or_else(|| name.strip_suffix(".RBF"))
        else {
            continue;
        };
        if core_name(stem).eq_ignore_ascii_case(&wanted) {
            return true;
        }
    }
    false
}

/// A core's name reduced to what identifies it: no date stamp, no
/// punctuation, no case.
///
/// `NeoGeo_20260603` and `NeoGeo` are the same core, since a card holds
/// whichever build was installed last. Punctuation goes because the same
/// system is written `NeoGeoPocket-Color` as a file and `NeoGeoPocketColor`
/// as an id, and they have to meet.
pub(crate) fn core_name(stem: &str) -> String {
    let trimmed = undated_core_stem(stem);
    trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Where each of a system's configured folders is, right now.
///
/// Every folder NAME the table lists is looked for, because a system's
/// games are routinely spread across its aliases (MegaDrive and Genesis
/// both). For one name, the FIRST root that has it wins and the rest are
/// not consulted: that is the priority MiSTer's own loader applies, and
/// it is what the configuration has always promised. Different names may
/// resolve under different roots.
///
/// `discover` asks this for every system; the single-system rebuild asks
/// it again for one, because a folder can appear or go after discovery.
pub fn existing_folders_checked(def: &SystemDef, roots: &[PathBuf]) -> Result<Vec<PathBuf>> {
    existing_folders_checked_excluding(def, roots, &[])
}

fn existing_folders_checked_excluding(
    def: &SystemDef,
    roots: &[PathBuf],
    excluded: &[PathBuf],
) -> Result<Vec<PathBuf>> {
    fn directory(path: &Path) -> Result<bool> {
        match std::fs::metadata(path) {
            Ok(meta) => Ok(meta.is_dir()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(DegaussError::io("checking system folder", path, error)),
        }
    }
    let mut found = Vec::new();
    for folder in &def.folders {
        let path = Path::new(folder);
        if path.is_absolute() {
            if !below_any(path, excluded)
                && directory(path)?
                && !found.contains(&path.to_path_buf())
            {
                found.push(path.to_path_buf());
            }
            continue;
        }
        if let Some(candidate) = existing_folder_excluding(folder, roots, excluded) {
            if !found.contains(&candidate) {
                found.push(candidate);
            }
        }
    }
    Ok(found)
}

/// Where one folder name is, right now: under the FIRST root that has it,
/// in the roots' order, which is the priority MiSTer's own loader applies
/// to a core's games folder. Absent or unavailable mounts are ignored.
///
/// Also how an MGL's home directory is found for a name the systems table
/// does not carry, so a descriptor and a system agree on where a folder is.
pub fn existing_folder(name: &str, roots: &[PathBuf]) -> Option<PathBuf> {
    existing_folder_excluding(name, roots, &[])
}

fn existing_folder_excluding(
    name: &str,
    roots: &[PathBuf],
    excluded: &[PathBuf],
) -> Option<PathBuf> {
    roots
        .iter()
        .filter(|root| root.is_dir())
        .map(|root| root.join(name))
        .filter(|candidate| !below_any(candidate, excluded))
        .find(|candidate| candidate.is_dir())
}

fn below_any(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| path.starts_with(root))
}

#[cfg(test)]
fn existing_folders(def: &SystemDef, roots: &[PathBuf]) -> Vec<PathBuf> {
    existing_folders_checked(def, roots).unwrap()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_systems_table_both_old_releases_shipped_still_parses() {
        // The migration keeps a user-edited systems.toml as the active
        // one, so the table format v0.1.0 and v0.2.0 wrote for must stay
        // valid. One fixture: both releases shipped identical bytes.
        let text = include_str!("../tests/fixtures/v0.1.0-and-v0.2.0-systems.toml");
        let table = parse_table(text, Path::new("v0.1.0-and-v0.2.0"))
            .expect("the old shipped systems.toml must keep parsing");
        assert!(table.len() > 100, "the full table, not a stub");
    }

    /// A core file named in anything but ASCII used to take the whole
    /// frontend down before it drew a frame: the date-stamp test sliced the
    /// string at byte eight, and the card is read at startup.
    #[test]
    fn a_core_named_in_a_non_ascii_script_does_not_crash_the_index() {
        assert_eq!(core_name("Core_\u{65e5}\u{672c}\u{8a9e}\u{30c6}"), "core");
        assert_eq!(core_name("NeoGeo_20260603"), "neogeo");
        assert_eq!(core_name("NeoGeo"), "neogeo");
        // Eight bytes but not eight digits: the stamp is not stripped.
        assert_eq!(core_name("Core_abcdefgh"), "coreabcdefgh");
    }

    #[test]
    fn db9_names_are_recognized_only_in_the_published_forms() {
        assert_eq!(core_name("NES_20260928_a1b2c3d_DB9"), "nes");
        assert_eq!(
            db9_unstable_parts("NES_unstable_20260928_2315_a1b2c3d_DB9"),
            Some(("NES", "20260928"))
        );
        assert_eq!(
            core_build_date("NES_unstable_20260928_2315_a1b2c3d_DB9"),
            Some("20260928")
        );
        for malformed in [
            "NES_20260928_a1b2c3_DB9",
            "NES_20260928_a1b2c3d_db9",
            "NES_unstable_20260928_a1b2c3d_DB9",
            "NES_unstable_20260928_2315_a1b2c3_DB9",
            "NES_custom_20260928_2315_a1b2c3d_DB9",
        ] {
            assert!(db9_unstable_parts(malformed).is_none(), "{malformed}");
        }
        assert_ne!(core_name("NES_20260928_a1b2c3_DB9"), "nes");
        assert_ne!(core_name("NES_20260928_a1b2c3d_db9"), "nes");
    }

    use super::*;

    #[test]
    fn user_library_folders_append_to_custom_tables_and_keep_root_priority() {
        let card = temp_dir("user-library-folders");
        let usb = card.join("usb");
        let fat = card.join("fat");
        let isolated = fat.join("_Ongo/_Arcade");
        for folder in [usb.join("_Arcade"), fat.join("_Arcade"), isolated.clone()] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let mut table = load_table(Path::new("assets/systems.toml")).unwrap();
        let arcade = table
            .iter_mut()
            .find(|system| system.id == "Arcade")
            .unwrap();
        arcade.folders.push("Custom Arcade".into());
        let additions = BTreeMap::from([(
            "Arcade".into(),
            vec![
                isolated.to_string_lossy().into_owned(),
                "_Arcade".into(),
                isolated.to_string_lossy().into_owned(),
            ],
        )]);
        let updated =
            with_library_folders(&table, &additions, &card, Path::new("degauss-user.toml"))
                .unwrap();
        let original = table.iter().find(|system| system.id == "Arcade").unwrap();
        let arcade = updated.iter().find(|system| system.id == "Arcade").unwrap();
        assert_eq!(&arcade.folders[..2], &original.folders);
        assert_eq!(arcade.folders.len(), 3);
        assert_eq!(arcade.launch, original.launch);
        assert_eq!(
            existing_folders_checked(arcade, &[usb.clone(), fat]).unwrap(),
            [usb.join("_Arcade"), isolated]
        );
        assert_eq!(
            table
                .iter()
                .find(|system| system.id == "C64")
                .unwrap()
                .folders,
            updated
                .iter()
                .find(|system| system.id == "C64")
                .unwrap()
                .folders
        );
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn additional_folders_preserve_literal_nonempty_whitespace_names() {
        let root = temp_dir("literal-library-spaces");
        for name in ["Original", " leading", "trailing "] {
            std::fs::create_dir_all(root.join(name)).unwrap();
        }
        let mut system = one_system(&["Original"]);
        system.id = "LiteralFolders".into();
        let additions = BTreeMap::from([(
            "LiteralFolders".into(),
            vec![" leading".into(), "trailing ".into()],
        )]);
        let updated =
            with_library_folders(&[system], &additions, &root, Path::new("degauss-user.toml"))
                .unwrap();
        assert_eq!(
            existing_folders_checked(&updated[0], std::slice::from_ref(&root)).unwrap(),
            vec![
                root.join("Original"),
                root.join(" leading"),
                root.join("trailing ")
            ]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn library_folders_follow_the_retained_collection_identity() {
        let menu = temp_dir("retained-library-identity");
        std::fs::create_dir_all(menu.join("_Unstable")).unwrap();
        let mut table = load_table(Path::new("assets/systems.toml")).unwrap();
        let mut custom = table
            .iter()
            .find(|def| def.id == "UnstableCores")
            .unwrap()
            .clone();
        custom.id = "MyNightlies".into();
        custom.name = "My existing cores".into();
        custom.folders = vec![menu.join("_Unstable").to_string_lossy().into_owned()];
        let mut outside = custom.clone();
        outside.id = "OutsideNightlies".into();
        outside.folders = vec![menu.join("outside").to_string_lossy().into_owned()];
        table.insert(0, outside);
        table.push(custom);
        #[cfg(unix)]
        {
            let mut relative = table.last().unwrap().clone();
            relative.id = "RelativeNightlies".into();
            let cwd = std::env::current_dir().unwrap();
            let path = PathBuf::from("../".repeat(cwd.components().count()))
                .join(menu.strip_prefix("/").unwrap())
                .join("_Unstable");
            assert_eq!(
                path.canonicalize().unwrap(),
                menu.join("_Unstable").canonicalize().unwrap()
            );
            relative.folders = vec![path.to_string_lossy().into_owned()];
            table.insert(0, relative);
        }
        let prepared = prepare_table(table, &menu).unwrap();
        assert!(!prepared.iter().any(|def| def.id == "UnstableCores"));
        let extra = menu.join("more-cores").to_string_lossy().into_owned();
        let additions = BTreeMap::from([("UnstableCores".into(), vec![extra.clone()])]);
        let updated =
            with_library_folders(&prepared, &additions, &menu, Path::new("degauss-user.toml"))
                .unwrap();
        let held = updated.iter().find(|def| def.id == "MyNightlies").unwrap();
        assert_eq!(held.name, "My existing cores");
        assert_eq!(held.folders.last(), Some(&extra));
        #[cfg(unix)]
        assert_eq!(
            updated
                .iter()
                .find(|def| def.id == "RelativeNightlies")
                .unwrap()
                .folders
                .len(),
            1,
            "relative folders retain their game-root identity"
        );
        assert_eq!(
            updated
                .iter()
                .find(|def| def.id == "OutsideNightlies")
                .unwrap()
                .folders
                .len(),
            1
        );
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn delivered_computer_media_and_pcxt_profiles_keep_distinct_slots() {
        let table = load_table(Path::new("assets/systems.toml")).unwrap();
        for (id, extension, index) in [
            ("SharpX1", "d88", 0),
            ("SharpX1", "2d", 0),
            ("SharpX1", "tap", 2),
            ("SonySMC777", "1dd", 0),
            ("SonySMC777", "d77", 0),
            ("SonySMC777", "wav", 2),
        ] {
            let def = table.iter().find(|system| system.id == id).unwrap();
            let config = FoundSystem {
                def: def.clone(),
                paths: vec![PathBuf::from("/games")],
                logo_dir: None,
                menu_folder: None,
            }
            .to_config();
            let game = PathBuf::from(format!("game.{extension}"));
            let rule = config.rule_for(&game).unwrap();
            assert_eq!(
                (rule.kind.as_str(), rule.index, rule.reset_delay),
                ("s", index, Some(1))
            );
            assert!(!config.accepts(Path::new("boot.rom")));
        }
        let pcjr = FoundSystem {
            def: table
                .iter()
                .find(|system| system.id == "PCjr")
                .unwrap()
                .clone(),
            paths: vec![PathBuf::from("/games/PCjr")],
            logo_dir: None,
            menu_folder: None,
        }
        .to_config();
        let families = pcjr.core_family_configs();
        assert_eq!(
            families[0].rule_for(Path::new("game.jrc")).unwrap().index,
            2
        );
        assert_eq!(
            families[0].rule_for(Path::new("game.jrt")).unwrap().index,
            4
        );
        assert_eq!(
            families[1].rule_for(Path::new("game.jrc")).unwrap().index,
            5
        );
        assert!(families[1].rule_for(Path::new("game.jrt")).is_none());
        assert_eq!(families[1].setname.as_deref(), Some("PCXT-PCjr"));
        assert!(families[1].same_dir);
        let basic = table
            .iter()
            .find(|system| system.id == "BasicMasterJr")
            .unwrap();
        assert_eq!(basic.rbf, "_Computer/BasicMasterJr");
        assert_eq!(basic.compatible_cores[0].rbf, "_Console/BasicMasterJr");
        assert_eq!(basic.launch[0].index, 1);
    }

    #[test]
    fn level3_and_mz2500_mount_native_media_without_resetting_running_snapshots() {
        let table = load_table(Path::new("assets/systems.toml")).unwrap();
        for (id, extension, kind, index, reset) in [
            ("BasicMasterL3", "d88", "s", 0, Some(1)),
            ("BasicMasterL3", "l3", "s", 2, None),
            ("SharpMZ2500", "d88", "s", 0, Some(1)),
            ("SharpMZ2500", "hdm", "s", 0, Some(1)),
            ("SharpMZ2500", "mzt", "f", 1, Some(1)),
            ("SharpMZ2500", "bin", "f", 2, None),
            ("SharpMZ2500", "dat", "f", 2, None),
        ] {
            let def = table.iter().find(|system| system.id == id).unwrap();
            let config = FoundSystem {
                def: def.clone(),
                paths: vec![PathBuf::from(format!("/games/{id}"))],
                logo_dir: None,
                menu_folder: None,
            }
            .to_config();
            let game = PathBuf::from(format!("/games/{id}/game.{extension}"));
            let rule = config.rule_for(&game).unwrap();
            assert_eq!(
                (rule.kind.as_str(), rule.index, rule.reset_delay),
                (kind, index, reset)
            );
            let plan = crate::launch::plan(&config, &game, Path::new("/tmp/launch.mgl")).unwrap();
            assert!(
                plan.mgl
                    .contains(&format!("type=\"{kind}\" index=\"{index}\"")),
                "{id}/{extension}: native media slot"
            );
            assert_eq!(
                plan.mgl.contains("<reset"),
                reset.is_some(),
                "{id}/{extension}: snapshots must run without a later reset"
            );
            for unsupported in [
                "boot.rom",
                "boot0.rom",
                "source.dsk",
                "source.mfi",
                "source.wav",
                "source.l3b",
                "source.l3c",
            ] {
                assert!(
                    !config.accepts(Path::new(unsupported)),
                    "{id}: {unsupported} needs firmware handling or conversion"
                );
            }
        }
    }

    #[test]
    fn user_core_overrides_merge_by_stable_ids_without_replacing_shipped_profiles() {
        let table = load_table(Path::new("assets/systems.toml")).unwrap();
        let origin = Path::new("degauss-user.toml");
        let config = crate::config::Config::with_overrides(
            include_str!("../degauss.toml"),
            "[core_overrides.NeoGeo]\nrbf = \"_Console/CustomNeoGeo\"\n\
             [core_overrides.NeoGeo.compatible_cores.custom]\nlabel = \"Custom Neo Geo\"\nrbf = \"_Console/MyNeoGeo\"\nsetname = \"NEOGEO\"\n\
             [core_overrides.NeoGeoPocketColor.compatible_cores.jtngpc]\nlabel = \"Legacy Pocket\"\n",
            origin,
        ).unwrap();
        let changed = with_core_overrides(&table, &config.core_overrides, origin).unwrap();
        let original_neo = table.iter().find(|system| system.id == "NeoGeo").unwrap();
        let neo = changed.iter().find(|system| system.id == "NeoGeo").unwrap();
        assert_eq!(neo.rbf, "_Console/CustomNeoGeo");
        assert_eq!(neo.name, original_neo.name);
        assert_eq!(neo.folders, original_neo.folders);
        assert_eq!(neo.extensions, original_neo.extensions);
        assert_eq!(neo.launch, original_neo.launch);
        assert_eq!(neo.setname, original_neo.setname);
        assert_eq!(
            neo.compatible_cores.len(),
            original_neo.compatible_cores.len() + 1
        );
        let custom = neo
            .compatible_cores
            .iter()
            .find(|profile| profile.id == "custom")
            .unwrap();
        assert_eq!(custom.setname.as_deref(), Some("NEOGEO"));
        let old = table
            .iter()
            .find(|system| system.id == "NeoGeoPocketColor")
            .unwrap();
        let pocket = changed.iter().find(|system| system.id == old.id).unwrap();
        assert_eq!(pocket.compatible_cores[0].label, "Legacy Pocket");
        assert_eq!(pocket.compatible_cores[0].rbf, old.compatible_cores[0].rbf);
        assert_eq!(
            pocket.compatible_cores[0].setname,
            old.compatible_cores[0].setname
        );

        let mut next_release = table.clone();
        next_release
            .iter_mut()
            .find(|system| system.id == "NeoGeo")
            .unwrap()
            .compatible_cores
            .push(CoreProfile {
                id: "future-built-in".into(),
                label: "Future compatible build".into(),
                rbf: "_Console/FutureNeoGeo".into(),
                setname: None,
                same_dir: false,
                launch: Vec::new(),
                minimum_build: None,
            });
        let updated = with_core_overrides(&next_release, &config.core_overrides, origin).unwrap();
        let updated_neo = updated.iter().find(|system| system.id == "NeoGeo").unwrap();
        assert!(updated_neo
            .compatible_cores
            .iter()
            .any(|profile| profile.id == "future-built-in"));
        assert!(updated_neo
            .compatible_cores
            .iter()
            .any(|profile| profile.id == "custom"));
        assert_eq!(
            table
                .iter()
                .find(|system| system.id == "NeoGeo")
                .unwrap()
                .rbf,
            "_Console/NeoGeo",
            "merging must not modify the shipped table"
        );
        let none = with_core_overrides(&table, &BTreeMap::new(), origin).unwrap();
        assert_eq!(
            none.iter().map(|system| &system.rbf).collect::<Vec<_>>(),
            table.iter().map(|system| &system.rbf).collect::<Vec<_>>()
        );
    }

    #[test]
    fn user_core_overrides_can_clear_setnames_and_reject_invalid_declarations_atomically() {
        let table = load_table(Path::new("assets/systems.toml")).unwrap();
        let origin = Path::new("degauss-user.toml");
        let overrides = |text| {
            crate::config::Config::with_overrides(include_str!("../degauss.toml"), text, origin)
                .unwrap()
                .core_overrides
        };
        let changes = overrides(
            "[core_overrides.NeoGeoPocketColor.compatible_cores.jtngpc]\nsetname = \"\"\n",
        );
        let changed = with_core_overrides(&table, &changes, origin).unwrap();
        assert!(changed
            .iter()
            .find(|system| system.id == "NeoGeoPocketColor")
            .unwrap()
            .compatible_cores[0]
            .setname
            .is_none());
        for text in [
            "[core_overrides.Unknown]\nrbf = \"_Console/Unknown\"\n",
            "[core_overrides.NeoGeo]\nrbf = \"\"\n",
            "[core_overrides.NeoGeo.compatible_cores.incomplete]\nrbf = \"_Console/Custom\"\n",
            "[core_overrides.NeoGeo.compatible_cores.primary]\nlabel = \"Reserved\"\nrbf = \"_Console/Custom\"\n",
        ] {
            let error = with_core_overrides(&table, &overrides(text), origin).unwrap_err();
            assert!(error.to_string().contains("degauss-user.toml"));
            assert_eq!(table.iter().find(|system| system.id == "NeoGeo").unwrap().rbf, "_Console/NeoGeo");
        }
    }

    const TABLE: &str = r#"
[[systems]]
name = "Commodore 64"
id = "C64"
folders = ["C64"]
rbf = "_Computer/C64"
extensions = ["d64", "prg"]

[[systems.launch]]
extensions = ["d64"]
type = "s"
index = 0
delay = 1

[[systems]]
name = "Genesis"
id = "Genesis"
folders = ["MegaDrive", "Genesis"]
rbf = "_Console/MegaDrive"
extensions = ["md", "bin"]
"#;

    fn one_system(folders: &[&str]) -> SystemDef {
        SystemDef {
            name: "Test".into(),
            id: "Test".into(),
            folders: folders.iter().map(|f| f.to_string()).collect(),
            rbf: "_Console/Test".into(),
            extensions: vec!["bin".into()],
            launch: Vec::new(),
            logo: None,
            category: None,
            handheld: false,
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
        }
    }

    #[test]
    fn the_first_root_holding_a_folder_wins_over_the_later_ones() {
        // MiSTer's own loader searches the USB sticks before the card, so
        // a system present on both is the USB one. Collecting both
        // instead showed one list stitched from two places, and
        // contradicted what the configuration promises.
        let base = temp_dir("root-priority");
        std::fs::create_dir_all(base.join("usb0/games/SNES")).unwrap();
        std::fs::create_dir_all(base.join("fat/games/SNES")).unwrap();
        let roots = [base.join("usb0/games"), base.join("fat/games")];
        let found = existing_folders(&one_system(&["SNES"]), &roots);
        assert_eq!(found, vec![base.join("usb0/games/SNES")]);
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn a_folder_the_earlier_roots_lack_falls_back_to_the_card() {
        let base = temp_dir("root-fallback");
        std::fs::create_dir_all(base.join("usb0/games")).unwrap();
        std::fs::create_dir_all(base.join("fat/games/SNES")).unwrap();
        let roots = [base.join("usb0/games"), base.join("fat/games")];
        let found = existing_folders(&one_system(&["SNES"]), &roots);
        assert_eq!(found, vec![base.join("fat/games/SNES")]);
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn cifs_direct_folders_win_over_nested_folders_and_absence_falls_through() {
        let base = temp_dir("cifs-direct-priority");
        let direct = base.join("fat/cifs");
        let nested = direct.join("games");
        let local = base.join("fat/games");
        std::fs::create_dir_all(direct.join("SNES")).unwrap();
        std::fs::create_dir_all(nested.join("SNES")).unwrap();
        std::fs::create_dir_all(nested.join("NES")).unwrap();
        std::fs::create_dir_all(local.join("SNES")).unwrap();
        std::fs::create_dir_all(local.join("Gameboy")).unwrap();
        let roots = [direct.clone(), nested.clone(), local.clone()];

        assert_eq!(existing_folder("SNES", &roots), Some(direct.join("SNES")));
        assert_eq!(existing_folder("NES", &roots), Some(nested.join("NES")));
        assert_eq!(
            existing_folder("Gameboy", &roots),
            Some(local.join("Gameboy"))
        );

        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn direct_card_folder_wins_over_games_and_absence_falls_through() {
        let base = temp_dir("card-direct-priority");
        let card = base.join("fat");
        let nested = card.join("games");
        std::fs::create_dir_all(card.join("SNES")).unwrap();
        std::fs::create_dir_all(nested.join("SNES")).unwrap();
        let roots = [card.clone(), nested.clone()];

        assert_eq!(existing_folder("SNES", &roots), Some(card.join("SNES")));
        std::fs::remove_dir_all(card.join("SNES")).unwrap();
        assert_eq!(existing_folder("SNES", &roots), Some(nested.join("SNES")));

        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn an_excluded_network_folder_falls_back_to_the_later_local_root() {
        let base = temp_dir("excluded-root-fallback");
        let network = base.join("fat/cifs/games");
        let local = base.join("fat/games");
        std::fs::create_dir_all(network.join("SNES")).unwrap();
        std::fs::create_dir_all(local.join("SNES")).unwrap();
        let roots = [network.clone(), local.clone()];

        let found = existing_folders_checked_excluding(
            &one_system(&["SNES"]),
            &roots,
            &[base.join("fat/cifs")],
        )
        .unwrap();

        assert_eq!(found, vec![local.join("SNES")]);
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn each_folder_alias_resolves_on_its_own_root() {
        // Priority is per NAME, not per system: a card keeping MegaDrive
        // on the stick and Genesis on the card still browses both. This
        // is the Atari 2600 lesson in root form: games are routinely
        // spread across a system's aliases.
        let base = temp_dir("root-aliases");
        std::fs::create_dir_all(base.join("usb0/games/MegaDrive")).unwrap();
        std::fs::create_dir_all(base.join("fat/games/Genesis")).unwrap();
        let roots = [base.join("usb0/games"), base.join("fat/games")];
        let found = existing_folders(&one_system(&["MegaDrive", "Genesis"]), &roots);
        assert_eq!(
            found,
            vec![
                base.join("usb0/games/MegaDrive"),
                base.join("fat/games/Genesis")
            ]
        );
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn roots_that_are_not_mounted_are_quietly_ignored() {
        // Six USB slots sit in the defaults and most machines have none
        // of them: an absent mount must cost nothing and change nothing.
        let base = temp_dir("root-unmounted");
        std::fs::create_dir_all(base.join("fat/games/SNES")).unwrap();
        let roots = [
            base.join("usb0/games"),
            base.join("usb1/games"),
            base.join("network/games"),
            base.join("fat/games"),
        ];
        let found = existing_folders(&one_system(&["SNES"]), &roots);
        assert_eq!(found, vec![base.join("fat/games/SNES")]);
        std::fs::remove_dir_all(&base).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_reached_through_a_symlink_still_counts() {
        // Cards really do this: a folder on the stick linked under the
        // card's own games folder. The link answers as a directory and
        // must keep doing so.
        let base = temp_dir("root-symlink");
        std::fs::create_dir_all(base.join("elsewhere/SNES")).unwrap();
        std::fs::create_dir_all(base.join("fat/games")).unwrap();
        std::os::unix::fs::symlink(base.join("elsewhere/SNES"), base.join("fat/games/SNES"))
            .unwrap();
        let roots = [base.join("fat/games")];
        let found = existing_folders(&one_system(&["SNES"]), &roots);
        assert_eq!(found, vec![base.join("fat/games/SNES")]);
        std::fs::remove_dir_all(&base).ok();
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("degauss-systems-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn a_dated_core_build_answers_for_the_plain_name() {
        // Updaters install cores as NeoGeo_20260101.rbf, and MiSTer loads
        // that file for an MGL saying _Console/NeoGeo. Presence has to be
        // judged the way MiSTer resolves, or every updated card looks like
        // it has no cores at all.
        let root = temp_dir("core-dated");
        std::fs::create_dir_all(root.join("_Console")).unwrap();
        std::fs::write(root.join("_Console/NeoGeo_20260101.rbf"), b"x").unwrap();
        assert!(core_file_exists(&root, "_Console/NeoGeo"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_core_that_merely_shares_a_prefix_does_not_answer() {
        // NeoGeoPocket.rbf sitting beside a missing NeoGeo.rbf must not
        // make Neo Geo launchable: a bare prefix match would say it is.
        let root = temp_dir("core-prefix");
        std::fs::create_dir_all(root.join("_Console")).unwrap();
        std::fs::write(root.join("_Console/NeoGeoPocket.rbf"), b"x").unwrap();
        assert!(!core_file_exists(&root, "_Console/NeoGeo"));
        assert!(core_file_exists(&root, "_Console/NeoGeoPocket"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_copy_of_the_core_somewhere_else_does_not_answer() {
        // _Arcade/cores holds support copies of console cores for .mra
        // loading. MiSTer resolves an MGL's rbf against the named folder
        // only, so a copy elsewhere must not make the launch look safe.
        let root = temp_dir("core-elsewhere");
        std::fs::create_dir_all(root.join("_Arcade/cores")).unwrap();
        std::fs::write(root.join("_Arcade/cores/NES.rbf"), b"x").unwrap();
        assert!(!core_file_exists(&root, "_Console/NES"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_directory_named_like_a_core_does_not_answer() {
        // MiSTer cannot load a directory, however it is named. Only a real
        // file counts as the core being present.
        let root = temp_dir("core-dir");
        std::fs::create_dir_all(root.join("_Console/NeoGeo.rbf")).unwrap();
        assert!(!core_file_exists(&root, "_Console/NeoGeo"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_missing_folder_means_the_core_is_missing_not_a_crash() {
        let root = temp_dir("core-nofolder");
        assert!(!core_file_exists(&root, "_Console/NeoGeo"));
        assert!(!core_file_exists(&root, ""));
        assert!(!core_file_exists(&root, "_Console/"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn pc_windows_collections_extend_dos_without_a_new_system_or_launcher() {
        let table = load_table(Path::new("assets/systems.toml")).unwrap();
        let pc = table.iter().find(|system| system.id == "DOS").unwrap();
        assert_eq!(pc.name, "PC (DOS)");
        assert_eq!(pc.rbf, "_Computer/ao486");
        assert_eq!(
            pc.folders,
            [
                "AO486",
                "/media/fat/_DOS Games",
                "/media/fat/_Win 3.1 Games",
                "/media/fat/_Win 95 Games",
                "/media/fat/_W95 Games",
            ]
        );

        let base = temp_dir("pc-windows-collections");
        for selected in [&[0][..], &[1], &[2], &[3], &[4], &[0, 1, 2, 3, 4]] {
            let card = base.join(format!("case-{selected:?}"));
            let mut configured = pc.clone();
            for folder in configured.folders.iter_mut().skip(1) {
                let name = Path::new(folder).file_name().unwrap();
                *folder = card.join(name).to_string_lossy().into_owned();
            }
            let paths: Vec<_> = configured
                .folders
                .iter()
                .map(|folder| {
                    if Path::new(folder).is_absolute() {
                        PathBuf::from(folder)
                    } else {
                        card.join("games").join(folder)
                    }
                })
                .collect();
            for &index in selected {
                std::fs::create_dir_all(&paths[index]).unwrap();
            }
            assert_eq!(
                existing_folders(&configured, &[card.join("games")]),
                selected
                    .iter()
                    .map(|&index| paths[index].clone())
                    .collect::<Vec<_>>(),
                "only installed roots are discovered, independently or together"
            );
        }
        let legacy = parse_table(
            include_str!("../tests/fixtures/v0.1.0-and-v0.2.0-systems.toml"),
            Path::new("legacy"),
        )
        .unwrap();
        assert_eq!(
            legacy
                .iter()
                .find(|system| system.id == "DOS")
                .unwrap()
                .folders,
            ["AO486", "/media/fat/_DOS Games"],
            "customised older tables remain valid and are not rewritten"
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn the_shipped_table_parses_and_covers_the_systems_people_have() {
        // The real file, not a fixture: a table that stopped parsing would
        // leave the browser empty.
        let path = Path::new("assets/systems.toml");
        let table = load_table(path).expect("the shipped systems table parses");
        assert!(
            table.len() > 90,
            "expected the full table, got {}",
            table.len()
        );

        let c64 = table
            .iter()
            .find(|s| s.id == "C64")
            .expect("C64 is in the table");
        assert_eq!(c64.rbf, "_Computer/C64");
        assert!(c64.extensions.iter().any(|e| e == "prg"));
        assert!(
            c64.launch.iter().any(|r| r.kind == "s" && r.index == 0),
            "the disk slot must survive generation"
        );
        let adam = table
            .iter()
            .find(|system| system.id == "ColecoAdam")
            .expect("Coleco Adam is in the table");
        assert_eq!(adam.name, "Coleco Adam");
        assert_eq!(adam.folders, ["Adam"]);
        assert_eq!(adam.rbf, "_Computer/ColecoAdam");
        assert_eq!(adam.category(), "Computer");
        assert_eq!(adam.extensions, ["col", "bin", "rom", "dsk", "ddp", "mgl"]);
        assert!(adam.launch.iter().any(|rule| {
            rule.extensions == ["col", "bin", "rom"] && rule.kind == "f" && rule.index == 1
        }));
        assert!(adam
            .launch
            .iter()
            .any(|rule| { rule.extensions == ["dsk"] && rule.kind == "s" && rule.index == 0 }));
        assert!(adam
            .launch
            .iter()
            .any(|rule| { rule.extensions == ["ddp"] && rule.kind == "s" && rule.index == 4 }));
        let colecovision = table
            .iter()
            .find(|system| system.id == "ColecoVision")
            .expect("ColecoVision remains in the table");
        assert_eq!(colecovision.folders, ["Coleco"]);
        assert_eq!(colecovision.rbf, "_Console/ColecoVision");
        let pocket = table
            .iter()
            .find(|system| system.id == "NeoGeoPocket")
            .expect("Neo Geo Pocket is in the table");
        assert_eq!(pocket.folders, ["NGP", "NGPC"]);
        assert_eq!(pocket.rbf, "_Console/NGPC");
        assert_eq!(pocket.setname, None);
        assert_eq!(pocket.extensions, ["ngp", "mgl"]);
        assert_eq!(pocket.compatible_cores.len(), 1);
        assert_eq!(pocket.compatible_cores[0].id, "jtngp");
        assert_eq!(pocket.compatible_cores[0].rbf, "_Arcade/JTNGP");
        assert_eq!(
            pocket.compatible_cores[0].setname.as_deref(),
            Some("NeoGeoPocket")
        );
        let colour = table
            .iter()
            .find(|system| system.id == "NeoGeoPocketColor")
            .expect("Neo Geo Pocket Color is in the table");
        assert_eq!(colour.folders, ["NGPC"]);
        assert_eq!(colour.rbf, "_Console/NGPC");
        assert_eq!(colour.setname, None);
        assert_eq!(colour.extensions, ["ngc", "npc", "mgl"]);
        assert_eq!(colour.compatible_cores.len(), 1);
        assert_eq!(colour.compatible_cores[0].id, "jtngpc");
        assert_eq!(colour.compatible_cores[0].rbf, "_Arcade/JTNGPC");
        assert_eq!(
            colour.compatible_cores[0].setname.as_deref(),
            Some("JTNGPC")
        );
        for system in [pocket, colour] {
            let cartridge = system
                .launch
                .first()
                .expect("each Pocket system has a cartridge rule");
            assert_eq!(cartridge.kind, "f");
            assert_eq!(cartridge.index, 1);
        }
        let handhelds: std::collections::BTreeSet<&str> = table
            .iter()
            .filter(|system| system.is_handheld())
            .map(|system| system.id.as_str())
            .collect();
        assert_eq!(
            handhelds,
            [
                "Arduboy",
                "AtariLynx",
                "GameCom",
                "GameKing",
                "GBA",
                "GBA2P",
                "Gamate",
                "GameGear",
                "GameGear2P",
                "GameNWatch",
                "Gameboy",
                "Gameboy2P",
                "GameboyColor",
                "MegaDuck",
                "NeoGeoPocket",
                "NeoGeoPocketColor",
                "NGage",
                "PocketChallengeV2",
                "PokemonMini",
                "PocketStation",
                "SuperVision",
                "WonderSwan",
                "WonderSwanColor",
            ]
            .into_iter()
            .collect(),
            "the opt-in category follows logical systems rather than core folders"
        );
        for id in ["AdventureVision", "SuperGameboy", "VirtualBoy"] {
            assert!(
                !table
                    .iter()
                    .find(|system| system.id == id)
                    .unwrap()
                    .is_handheld(),
                "{id} remains a Console system"
            );
        }
        // Every system must be startable: either it says which slot a file
        // goes into, or its files say it themselves (.mra, .mgl and .rbf
        // name their own core).
        const SELF_DESCRIBING: [&str; 3] = ["mra", "mgl", "rbf"];
        for system in &table {
            let self_describing = system
                .extensions
                .iter()
                .all(|e| SELF_DESCRIBING.contains(&e.as_str()));
            assert!(
                !system.launch.is_empty() || self_describing,
                "{} has no launch rule and no self-describing files, so nothing could start",
                system.name
            );
        }
    }

    #[test]
    fn only_systems_with_a_folder_on_this_card_are_offered() {
        let root = temp_dir("discover");
        std::fs::create_dir_all(root.join("C64")).unwrap();

        let table = parse_table(TABLE, Path::new("systems.toml")).unwrap();
        let found = discover(
            &table,
            std::slice::from_ref(&root),
            None,
            &CoreIndex::default(),
        );

        assert_eq!(found.len(), 1, "Genesis has no folder here");
        assert_eq!(found[0].name(), "Commodore 64");
        assert_eq!(found[0].path(), root.join("C64"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn additional_game_systems_use_their_native_loader_slots() {
        let table = load_table(Path::new("assets/systems.toml")).unwrap();
        let cases = [
            ("3B1", "vhd", "s", 0),
            ("3B1", "img", "s", 1),
            ("Apple-III", "woz", "s", 0),
            ("Apple-III", "dsk", "s", 0),
            ("Apple-III", "do", "s", 0),
            ("Apple-III", "nib", "s", 0),
            ("Apple-III", "hdv", "s", 4),
            ("MacQuadra800", "hda", "s", 0),
            ("MacQuadra800", "vhd", "s", 0),
            ("MacQuadra800", "iso", "s", 4),
            ("MacQuadra800", "toast", "s", 4),
            ("MacQuadra800", "cue", "s", 4),
            ("MacQuadra800", "bin", "s", 4),
            ("MacQuadra800", "chd", "s", 4),
            ("NeXT-Color", "hda", "s", 0),
            ("NeXT-Color", "vhd", "s", 0),
            ("NeXT-Color", "iso", "s", 3),
            ("NeXT-Color", "cue", "s", 3),
            ("NeXT-Color", "bin", "s", 3),
            ("NeXT-Color", "chd", "s", 3),
            ("NeXT-Color", "ima", "s", 4),
            ("NeXT-Color", "flp", "s", 4),
            ("NeXT-Color", "vfd", "s", 4),
            ("NeXT-Color", "fd", "s", 4),
            ("Sun-2", "img", "s", 0),
            ("Sun-2", "vhd", "s", 0),
            ("Sun-2", "qic", "s", 1),
            ("Sun-3", "img", "s", 0),
            ("Sun-3", "vhd", "s", 0),
            ("Sun-3", "qic", "s", 2),
            ("Sun-3", "iso", "s", 4),
            ("UKNC", "dsk", "s", 0),
            ("UKNC", "vhd", "s", 2),
            ("IQ151", "dsk", "s", 1),
            ("VideoBrain", "bin", "f", 1),
            ("VideoBrain", "vbc", "f", 1),
            ("BasicMasterJr", "bmt", "f", 1),
            ("BasicMasterJr", "bin", "f", 1),
            ("BasicMasterJr", "sav", "f", 1),
            ("BasicMasterJr", "cmt", "f", 1),
            ("Neon", "dsk", "s", 0),
            ("Neon", "img", "s", 2),
            ("SunSparcStation", "vhd", "s", 0),
            ("SunSparcStation", "img", "s", 0),
            ("SunSparcStation", "hda", "s", 0),
            ("SunSparcStation", "raw", "s", 0),
            ("SunSparcStation", "iso", "s", 2),
            ("SunSparcStation", "cue", "s", 2),
            ("SunSparcStation", "chd", "s", 2),
            ("AppleII", "woz", "s", 0),
            ("MACSE30", "dsk", "s", 0),
            ("MACSE30", "vhd", "s", 2),
            ("MACSE30", "iso", "s", 4),
            ("MACSE30", "toast", "s", 4),
            ("MACIICX", "dsk", "s", 0),
            ("MACIICX", "vhd", "s", 2),
            ("MACIICX", "iso", "s", 4),
            ("MACIICX", "toast", "s", 4),
            ("Marty", "cue", "s", 0),
            ("Marty", "chd", "s", 0),
            ("Marty", "iso", "s", 0),
            ("Marty", "d88", "s", 1),
            ("Marty", "d77", "s", 1),
            ("Marty", "bin", "s", 1),
            ("Marty", "hdm", "s", 1),
            ("Marty", "icm", "s", 2),
            ("Marty", "vhd", "s", 4),
            ("Marty", "hdd", "s", 4),
            ("Marty", "h0", "s", 4),
            ("Marty", "h1", "s", 6),
            ("AtariST", "st", "s", 0),
            ("AtariST", "msa", "s", 0),
            ("AtariST", "stx", "s", 0),
            ("AtariST", "vhd", "s", 2),
            ("AtariST", "stc", "f", 0),
            ("Archie", "adf", "s", 0),
            ("Archie", "hdf", "s", 2),
            ("SharpMZ", "mzf", "f", 1),
            ("SharpMZ", "mzt", "s", 0),
            ("SharpMZ", "dsk", "s", 1),
            ("SharpMZ", "d88", "s", 1),
            ("SharpMZ", "d77", "s", 1),
            ("SharpMZ", "qdf", "s", 3),
            ("SharpMZ", "mzq", "s", 3),
            ("Altair8800", "rom", "f", 0),
            ("C128", "d71", "s", 0),
            ("C128", "prg", "f", 2),
            ("CBM-II", "d80", "s", 0),
            ("CBM-II", "prg", "f", 9),
            ("CoCo3", "ccc", "f", 1),
            ("CoCo3", "dsk", "s", 0),
            ("Enterprise", "vhd", "s", 0),
            ("Enterprise", "dsk", "s", 1),
            ("FM-7", "t77", "f", 1),
            ("FM-7", "d88", "s", 0),
            ("Homelab", "htp", "f", 1),
            ("JR100", "prg", "f", 1),
            ("JR100", "cmt", "s", 1),
            ("MacLC", "dsk", "s", 6),
            ("MacLC", "hda", "s", 0),
            ("MacLC", "chd", "s", 4),
            ("NeXT", "vhd", "s", 0),
            ("NeXT", "chd", "s", 3),
            ("NeXT", "vfd", "s", 4),
            ("NeXT", "mo", "s", 5),
            ("PC6001", "cas", "f", 1),
            ("PC6001", "p6", "f", 1),
            ("PC6001", "p6t", "f", 1),
            ("PC6001", "rom", "f", 2),
            ("PC6001", "bin", "f", 2),
            ("PC6001", "60", "f", 2),
            ("PC6001", "d88", "s", 0),
            ("PC8001", "d88", "s", 0),
            ("PC8001", "cmt", "f", 1),
            ("PC8001", "t88", "f", 1),
            ("PC8001", "n80", "f", 3),
            ("PC8001", "rom", "f", 2),
            ("PC8001", "bin", "f", 2),
            ("MTX512", "mtx", "f", 1),
            ("MTX512", "wav", "f", 1),
            ("MTX512", "mfl", "s", 1),
            ("MTX512", "dsk", "s", 1),
            ("AcornAtom", "vhd", "s", 0),
            ("AcornAtom", "uef", "f", 1),
            ("AcornAtom", "csw", "f", 1),
            ("AcornElectron", "vhd", "s", 0),
            ("AcornElectron", "uef", "f", 2),
            ("AcornElectron", "cas", "f", 2),
            ("AcornElectron", "rom", "f", 3),
            ("AcornElectron", "adf", "s", 1),
            ("AcornElectron", "adl", "s", 1),
            ("AcornElectron", "adm", "s", 1),
            ("AcornElectron", "ssd", "s", 1),
            ("AcornElectron", "dsd", "s", 1),
            ("SharpMZ2500", "hdm", "s", 0),
            ("PC88", "d88", "s", 0),
            ("PC88", "cmt", "s", 4),
            ("PC88", "t88", "s", 4),
            ("PCjr", "img", "s", 0),
            ("PCjr", "jrc", "f", 2),
            ("SGIIndy", "img", "s", 1),
            ("SGIIndy", "chd", "s", 3),
            ("TK2000", "nib", "s", 0),
            ("TK2000", "ct2", "f", 2),
            ("Tandy1000", "vhd", "s", 2),
            ("EG2000", "cas", "f", 1),
            ("BBCBridgeCompanion", "bin", "f", 1),
            ("GameCom", "tgc", "f", 1),
            ("GameKing", "bin", "f", 1),
            ("Loopy", "bin", "f", 1),
            ("MyVision", "bin", "f", 1),
            ("PocketStation", "gme", "f", 1),
            ("PocketStation", "mcd", "s", 1),
            ("SCV", "rom", "f", 1),
            ("Studio-II", "st2", "f", 1),
            ("Studio-II", "ch8", "f", 3),
            ("SuperAcan", "bin", "f", 1),
            ("SuperVision8000", "bin", "f", 1),
        ];
        let card = temp_dir("additional-native-systems");
        for (id, extension, kind, index) in cases {
            let def = table.iter().find(|def| def.id == id).unwrap();
            let folder = card.join(&def.folders[0]);
            std::fs::create_dir_all(&folder).unwrap();
            let game = folder.join(format!("Game.{extension}"));
            std::fs::write(&game, b"loader fixture").unwrap();
            let found = FoundSystem {
                def: def.clone(),
                paths: vec![folder],
                logo_dir: None,
                menu_folder: None,
            };
            let config = found.to_config();
            let library = crate::browse::Library::open(&config).unwrap();
            let cache = crate::cache::build_system(&library);
            let start = crate::browse::Place::Dir(found.path().to_path_buf());
            assert!(
                cache.get(&start).unwrap().rows.iter().any(|row| {
                    row.kind == crate::browse::Kind::Play(crate::browse::Launch::File(game.clone()))
                }),
                "{id} must discover its game format"
            );
            let rule = config.rule_for(&game).unwrap();
            assert_eq!(
                (rule.kind.as_str(), rule.index),
                (kind, index),
                "{id}/{extension}"
            );
            let plan = crate::launch::plan(&config, &game, &card.join("launch.mgl")).unwrap();
            if id == "MACIICX" {
                assert!(
                    !config.extensions.iter().any(|extension| extension == "img"),
                    "IIcx IMG media needs an explicit MGL, not a guessed slot"
                );
                assert_eq!(
                    plan.mgl.matches("<file ").count(),
                    1,
                    "IIcx media must not be mounted in both SCSI slots"
                );
            }
            assert!(
                plan.mgl.contains(&format!("type=\"{kind}\"")),
                "{id}: {}",
                plan.mgl
            );
            assert!(
                plan.mgl.contains(&format!("index=\"{index}\"")),
                "{id}: {}",
                plan.mgl
            );
            if matches!(
                id,
                "IQ151" | "VideoBrain" | "BasicMasterJr" | "Neon" | "PC88" | "UKNC" | "Sun-3"
            ) {
                assert_eq!(
                    plan.mgl.matches("<file ").count(),
                    1,
                    "{id}: one media entry must mount once"
                );
                let favourite = crate::launch::favorite_mgl(&config, &game)
                    .unwrap()
                    .unwrap();
                assert!(
                    favourite.contains(&format!("type=\"{kind}\"")),
                    "{id}: {favourite}"
                );
                assert!(
                    favourite.contains(&format!("index=\"{index}\"")),
                    "{id}: {favourite}"
                );
                assert_eq!(favourite.matches("<file ").count(), 1);
            }
        }
        for (id, core) in [
            ("PCXT", "_Computer/PCXT-EGA"),
            ("AtariLynx", "_Console/AtariLynx2P"),
        ] {
            let def = table.iter().find(|def| def.id == id).unwrap();
            assert!(def
                .compatible_cores
                .iter()
                .any(|profile| profile.rbf == core));
        }
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn new_system_libraries_keep_gamelist_data_and_skip_core_support_files() {
        let table = load_table(Path::new("assets/systems.toml")).unwrap();
        let card = temp_dir("new-system-library-data");
        for (id, extension) in [
            ("PC6001", "rom"),
            ("PC8001", "rom"),
            ("MTX512", "mtx"),
            ("AcornAtom", "uef"),
            ("AcornElectron", "rom"),
            ("3B1", "vhd"),
            ("TK2000", "ct2"),
            ("Apple-III", "dsk"),
            ("MacQuadra800", "vhd"),
            ("NeXT-Color", "vhd"),
            ("Sun-2", "vhd"),
            ("Sun-3", "vhd"),
            ("UKNC", "vhd"),
            ("IQ151", "dsk"),
            ("VideoBrain", "bin"),
            ("BasicMasterJr", "bmt"),
            ("Neon", "img"),
            ("PC88", "cmt"),
            ("SunSparcStation", "vhd"),
            ("MACSE30", "dsk"),
            ("MACIICX", "dsk"),
            ("Marty", "iso"),
        ] {
            let def = table.iter().find(|def| def.id == id).unwrap();
            let folder = card.join(&def.folders[0]);
            std::fs::create_dir_all(folder.join("media/covers")).unwrap();
            let game = folder.join(format!("Game.{extension}"));
            std::fs::write(&game, b"game fixture").unwrap();
            let image = folder.join("media/covers/game.jpg");
            std::fs::write(&image, b"cover path fixture").unwrap();
            if matches!(id, "MACSE30" | "MACIICX") {
                std::fs::write(folder.join("Ambiguous.img"), b"ambiguous media fixture").unwrap();
            }
            for filename in [
                "boot.rom",
                "boot0.rom",
                "boot1.rom",
                "boot2.rom",
                "boot3.rom",
                "boot3.vhd",
                "blank.vhd",
                "MacSE30.nvr",
                "MacIIcx.nvr",
                "mrom.m36",
                "mrom.m37",
            ] {
                std::fs::write(folder.join(filename), b"support fixture").unwrap();
            }
            if id == "AcornElectron" {
                std::fs::write(
                    folder.join("Unsupported.bin"),
                    b"not a launchable cartridge",
                )
                .unwrap();
            }
            std::fs::write(folder.join("gamelist.xml"), format!("<gameList><game><path>Game.{extension}</path><name>Named Game</name><desc>Game description</desc><publisher>Publisher</publisher><image>./media/covers/game.jpg</image></game></gameList>")).unwrap();
            let found = FoundSystem {
                def: def.clone(),
                paths: vec![folder.clone()],
                logo_dir: None,
                menu_folder: None,
            };
            assert_eq!(
                found.category(),
                if id == "Marty" { "Console" } else { "Computer" }
            );
            let library = crate::browse::Library::open(&found.to_config()).unwrap();
            let cache = crate::cache::build_system(&library);
            let rows = &cache.get(&crate::browse::Place::Dir(folder)).unwrap().rows;
            let games: Vec<_> = rows
                .iter()
                .filter(|row| matches!(row.kind, crate::browse::Kind::Play(_)))
                .collect();
            assert_eq!(
                games.len(),
                1,
                "{id}: support files must not appear as games"
            );
            assert_eq!(
                games[0].kind,
                crate::browse::Kind::Play(crate::browse::Launch::File(game))
            );
            assert_eq!(games[0].name, "Named Game");
            assert_eq!(games[0].cover, Some(image));
            assert_eq!(games[0].details.publisher, "Publisher");
            assert_eq!(games[0].details.desc, "Game description");
        }
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn new_computer_catalogue_entries_preserve_explicit_multi_media_launchers() {
        let table = load_table(Path::new("assets/systems.toml")).unwrap();
        let card = temp_dir("computer-multi-media-launchers");
        for (id, files) in [
            ("PC6001", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"A.d88\"/><file delay=\"1\" type=\"s\" index=\"1\" path=\"B.d88\"/>"),
            ("PC8001", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"A.d88\"/><file delay=\"1\" type=\"s\" index=\"1\" path=\"B.d88\"/>"),
            ("MTX512", "<file delay=\"1\" type=\"s\" index=\"1\" path=\"A.mfl\"/><file delay=\"1\" type=\"s\" index=\"2\" path=\"B.mfl\"/>"),
            ("AcornAtom", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"Disk.vhd\"/><file delay=\"1\" type=\"f\" index=\"1\" path=\"Tape.uef\"/>"),
            ("AcornElectron", "<file delay=\"1\" type=\"s\" index=\"2\" path=\"Disk.adl\"/><file delay=\"1\" type=\"f\" index=\"4\" path=\"Cartridge.rom\"/>"),
            ("3B1", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"Disk.vhd\"/><file delay=\"1\" type=\"s\" index=\"1\" path=\"Floppy.img\"/>"),
            ("TK2000", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"A.dsk\"/><file delay=\"1\" type=\"s\" index=\"1\" path=\"B.dsk\"/>"),
            ("BasicMasterL3", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"A.d88\"/><file delay=\"1\" type=\"s\" index=\"1\" path=\"B.d88\"/><reset delay=\"1\" hold=\"1\"/>"),
            ("SharpMZ2500", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"Program.d88\"/><file delay=\"1\" type=\"s\" index=\"1\" path=\"User.d88\"/><reset delay=\"1\" hold=\"1\"/>"),
            ("BasicMasterJr", "<file delay=\"1\" type=\"f\" index=\"1\" path=\"Tape.bmt\"/>"),
            ("IQ151", "<file delay=\"1\" type=\"s\" index=\"1\" path=\"A.dsk\"/><file delay=\"1\" type=\"s\" index=\"0\" path=\"B.dsk\"/>"),
            ("VideoBrain", "<file delay=\"1\" type=\"f\" index=\"1\" path=\"Cart.bin\"/><file delay=\"1\" type=\"f\" index=\"4\" path=\"Keys.vbk\"/><file delay=\"1\" type=\"s\" index=\"0\" path=\"Play.vbt\"/><file delay=\"1\" type=\"s\" index=\"1\" path=\"Record.vbt\"/><file delay=\"1\" type=\"s\" index=\"2\" path=\"Print.vbp\"/>"),
            ("Neon", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"A.dsk\"/><file delay=\"1\" type=\"s\" index=\"1\" path=\"B.dsk\"/><file delay=\"1\" type=\"s\" index=\"2\" path=\"Disk.img\"/>"),
            ("PC88", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"A.d88\"/><file delay=\"1\" type=\"s\" index=\"1\" path=\"B.d88\"/><file delay=\"1\" type=\"s\" index=\"4\" path=\"Tape.t88\"/>"),
            ("UKNC", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"A.dsk\"/><file delay=\"1\" type=\"s\" index=\"1\" path=\"B.dsk\"/><file delay=\"1\" type=\"s\" index=\"2\" path=\"Disk.vhd\"/>"),
            ("Sun-3", "<file delay=\"1\" type=\"s\" index=\"0\" path=\"Disk.img\"/><file delay=\"1\" type=\"s\" index=\"4\" path=\"CD.iso\"/>"),
        ] {
            let def = table.iter().find(|def| def.id == id).unwrap();
            let folder = card.join(&def.folders[0]);
            std::fs::create_dir_all(&folder).unwrap();
            let launcher = folder.join("Setup.mgl");
            let original = format!("<mistergamedescription><rbf>{}</rbf>{files}</mistergamedescription>", def.rbf);
            std::fs::write(&launcher, &original).unwrap();
            let found = FoundSystem {
                def: def.clone(),
                paths: vec![folder.clone()],
                logo_dir: None,
                menu_folder: None,
            };
            let config = found.to_config();
            let library = crate::browse::Library::open(&config).unwrap();
            let cache = crate::cache::build_system(&library);
            let rows = &cache.get(&crate::browse::Place::Dir(folder)).unwrap().rows;
            assert!(rows.iter().any(|row| row.kind == crate::browse::Kind::Play(crate::browse::Launch::File(launcher.clone()))), "{id}: explicit setup must remain indexed");
            let plan = crate::launch::plan(&config, &launcher, &card.join("launch.mgl")).unwrap();
            assert!(plan.mgl.is_empty(), "{id}: existing multi-image setup must not be rewritten");
            assert!(plan.command.contains(launcher.to_str().unwrap()));
            assert!(crate::launch::favorite_mgl(&config, &launcher).unwrap().is_none());
            assert_eq!(std::fs::read_to_string(&launcher).unwrap(), original);
        }
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn new_computer_definitions_resolve_delivered_dated_cores_and_native_folders() {
        let table = load_table(Path::new("assets/systems.toml")).unwrap();
        let card = temp_dir("computer-dated-core-discovery");
        let games = card.join("games");
        std::fs::create_dir_all(card.join("_Computer")).unwrap();
        std::fs::create_dir_all(card.join("_Console")).unwrap();
        for (id, date) in [
            ("PC6001", "20261112"),
            ("PC8001", "20261114"),
            ("MTX512", "20261108"),
            ("AcornAtom", "20261113"),
            ("AcornElectron", "20261111"),
            ("BasicMasterL3", "20261104"),
            ("SharpMZ2500", "20261104"),
            ("IQ151", "20261028"),
            ("VideoBrain", "20261027"),
            ("Neon", "20261025"),
            ("BasicMasterJr", "20261028"),
        ] {
            let def = table.iter().find(|def| def.id == id).unwrap();
            std::fs::create_dir_all(games.join(&def.folders[0])).unwrap();
            std::fs::write(
                card.join(format!("{}_{date}.rbf", def.rbf)),
                b"core fixture",
            )
            .unwrap();
        }
        let index = CoreIndex::read(&card);
        for id in [
            "PC6001",
            "PC8001",
            "MTX512",
            "AcornAtom",
            "AcornElectron",
            "BasicMasterL3",
            "SharpMZ2500",
            "IQ151",
            "VideoBrain",
            "Neon",
            "BasicMasterJr",
        ] {
            let def = table.iter().find(|def| def.id == id).unwrap();
            let found = discover(
                std::slice::from_ref(def),
                std::slice::from_ref(&games),
                None,
                &index,
            );
            assert_eq!(
                found.len(),
                1,
                "{id}: dated installed core must be discoverable"
            );
            let category = "Computer";
            assert_eq!(found[0].category(), category);
            assert_eq!(found[0].menu_folder.as_deref(), Some(category));
            assert_eq!(found[0].path(), games.join(&def.folders[0]));
        }
        let videobrain = table.iter().find(|def| def.id == "VideoBrain").unwrap();
        for extension in ["rom", "vbt", "vbp", "vbk"] {
            assert!(
                !videobrain.extensions.iter().any(|ext| ext == extension),
                "VideoBrain {extension} is support data, not standalone software"
            );
        }
        let pc88 = table.iter().find(|def| def.id == "PC88").unwrap();
        assert_eq!(pc88.folders, ["PC8801", "PC88"]);
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn cray_index_lists_launchers_not_support_files() {
        let card = temp_dir("cray-support-files");
        let table = load_table(Path::new("assets/systems.toml")).unwrap();
        let def = table.into_iter().find(|def| def.id == "Cray-XMP").unwrap();
        let folder = card.join("Cray-XMP");
        std::fs::create_dir_all(&folder).unwrap();
        for name in [
            "exp_disk.img",
            "drives.img",
            "printer.txt",
            "cos117.ios",
            "tape.tap",
            "Cray-XMP_COS-1.17.zip",
        ] {
            std::fs::write(folder.join(name), b"support fixture").unwrap();
        }
        let launcher = folder.join("COS117.mgl");
        std::fs::write(
            &launcher,
            include_bytes!("../docs/launchers/Cray-XMP-COS117.mgl"),
        )
        .unwrap();
        let found = FoundSystem {
            def,
            paths: vec![folder.clone()],
            logo_dir: None,
            menu_folder: None,
        };
        assert_eq!(found.category(), "Computer");
        let library = crate::browse::Library::open(&found.to_config()).unwrap();
        let cache = crate::cache::build_system(&library);
        let rows = &cache.get(&crate::browse::Place::Dir(folder)).unwrap().rows;
        let games: Vec<_> = rows
            .iter()
            .filter(|row| matches!(row.kind, crate::browse::Kind::Play(_)))
            .collect();
        assert_eq!(games.len(), 1);
        assert_eq!(
            games[0].kind,
            crate::browse::Kind::Play(crate::browse::Launch::File(launcher))
        );
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn coleco_adam_is_discovered_as_a_computer_from_its_standard_folder() {
        let card = temp_dir("coleco-adam-discovery");
        let games = card.join("games");
        std::fs::create_dir_all(games.join("Adam")).unwrap();
        std::fs::create_dir_all(card.join("_Computer")).unwrap();
        std::fs::write(card.join("_Computer/ColecoAdam_20260922.rbf"), b"core").unwrap();

        let adam = load_table(Path::new("assets/systems.toml"))
            .unwrap()
            .into_iter()
            .find(|system| system.id == "ColecoAdam")
            .expect("Coleco Adam definition");
        let found = discover(
            &[adam],
            std::slice::from_ref(&games),
            None,
            &CoreIndex::read(&card),
        );

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name(), "Coleco Adam");
        assert_eq!(found[0].path(), games.join("Adam"));
        assert_eq!(found[0].category(), "Computer");
        std::fs::remove_dir_all(card).ok();
    }

    #[test]
    fn a_second_discovery_sees_systems_and_cores_added_after_the_first() {
        // Discovery answers from the card, never from an earlier answer.
        // The full rebuild depends on exactly this: it runs discovery
        // again so a folder or core added while Degauss was running is
        // picked up without a restart.
        let root = temp_dir("rediscover");
        std::fs::create_dir_all(root.join("C64")).unwrap();
        let table = parse_table(TABLE, Path::new("systems.toml")).unwrap();
        let found = discover(
            &table,
            std::slice::from_ref(&root),
            None,
            &CoreIndex::read(&root),
        );
        assert_eq!(found.len(), 1);

        std::fs::create_dir_all(root.join("Genesis")).unwrap();
        std::fs::create_dir_all(root.join("_Retro")).unwrap();
        std::fs::write(root.join("_Retro/MegaDrive.rbf"), b"core").unwrap();
        let found = discover(
            &table,
            std::slice::from_ref(&root),
            None,
            &CoreIndex::read(&root),
        );
        assert_eq!(found.len(), 2, "the new folder is a system now");
        let genesis = found.iter().find(|s| s.def.id == "Genesis").expect("found");
        assert_eq!(
            genesis.category(),
            "Retro",
            "the group comes from where the new core actually sits"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn every_folder_a_system_names_is_used_not_just_the_first() {
        // A system's first listed folder can exist and hold nothing while its
        // games sit in a later one; stopping at the first would lose them all.
        let root = temp_dir("multi");
        std::fs::create_dir_all(root.join("MegaDrive")).unwrap();
        std::fs::create_dir_all(root.join("Genesis")).unwrap();

        let table = parse_table(TABLE, Path::new("systems.toml")).unwrap();
        let found = discover(
            &table,
            std::slice::from_ref(&root),
            None,
            &CoreIndex::default(),
        );

        let genesis = found.iter().find(|s| s.def.id == "Genesis").expect("found");
        assert_eq!(genesis.paths.len(), 2, "both folders must be scanned");
        assert_eq!(genesis.path(), root.join("MegaDrive"), "the first is shown");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_system_with_several_folder_names_uses_the_one_that_exists() {
        let root = temp_dir("alias");
        std::fs::create_dir_all(root.join("Genesis")).unwrap();

        let table = parse_table(TABLE, Path::new("systems.toml")).unwrap();
        let found = discover(
            &table,
            std::slice::from_ref(&root),
            None,
            &CoreIndex::default(),
        );

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path(), root.join("Genesis"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn several_roots_are_searched_in_order() {
        let first = temp_dir("root-a");
        let second = temp_dir("root-b");
        std::fs::create_dir_all(second.join("C64")).unwrap();

        let table = parse_table(TABLE, Path::new("systems.toml")).unwrap();
        let found = discover(
            &table,
            &[first.clone(), second.clone()],
            None,
            &CoreIndex::default(),
        );

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path(), second.join("C64"));
        std::fs::remove_dir_all(&first).ok();
        std::fs::remove_dir_all(&second).ok();
    }

    #[test]
    fn a_logo_is_found_by_the_system_id_without_any_configuration() {
        // Dropping C64.png into the logos folder should be all it takes.
        let dir = temp_dir("logos");
        let logos = dir.join("logos");
        std::fs::create_dir_all(&logos).unwrap();
        std::fs::write(logos.join("C64.png"), b"art").unwrap();
        std::fs::create_dir_all(dir.join("C64")).unwrap();

        let table = parse_table(TABLE, Path::new("systems.toml")).unwrap();
        let found = discover(
            &table,
            std::slice::from_ref(&dir),
            Some(&logos),
            &CoreIndex::default(),
        );

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].logo(), Some(logos.join("C64.png")));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_category_comes_from_the_core_path_unless_it_is_stated() {
        // MiSTer keeps cores under _Console, _Computer and so on, and that
        // is the grouping its own menu shows, so it needs no second table.
        let table = parse_table(TABLE, Path::new("systems.toml")).unwrap();
        let c64 = &table[0];
        assert_eq!(c64.category(), "Computer", "_Computer/C64");
        let genesis = &table[1];
        assert_eq!(genesis.category(), "Console", "_Console/MegaDrive");
        assert!(!c64.handheld);
        assert!(!genesis.handheld, "old tables default to not handheld");

        let stated = SystemDef {
            category: Some("Arcade".into()),
            ..c64.clone()
        };
        assert_eq!(stated.category(), "Arcade", "an explicit value wins");
    }

    #[test]
    fn released_custom_systems_tables_keep_builtin_handheld_classification() {
        let table = parse_table(
            include_str!("../tests/fixtures/v0.1.0-and-v0.2.0-systems.toml"),
            Path::new("v0.2.0-systems.toml"),
        )
        .unwrap();

        for id in ["AtariLynx", "Gameboy", "GBA", "GameGear", "WonderSwan"] {
            let system = table.iter().find(|system| system.id == id).unwrap();
            assert!(
                !system.handheld,
                "the released table intentionally has no new field"
            );
            assert!(
                system.is_handheld(),
                "the stable {id} identity supplies upgrade classification"
            );
        }
        assert!(!table
            .iter()
            .find(|system| system.id == "NES")
            .unwrap()
            .is_handheld());
    }

    #[test]
    fn a_malformed_table_is_an_error_rather_than_an_empty_browser() {
        assert!(parse_table("systems = []", Path::new("t.toml")).is_err());
        assert!(parse_table("nonsense", Path::new("t.toml")).is_err());
    }

    fn dual_fixture(name: &str) -> SystemDef {
        parse_table(&format!(
            "[[systems]]\nname = \"{name}\"\nid = \"{name}\"\nfolders = [\"{name}\"]\nrbf = \"_Console/{name}\"\nextensions = [\"chd\"]\n"
        ), Path::new("dual SDRAM fixture")).unwrap().remove(0)
    }

    fn dual_file(root: &Path, file: &str) {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"fixture").unwrap();
    }

    #[test]
    fn dual_lookup_only_considers_the_matching_family_and_preserves_version_rules() {
        let menu = temp_dir("dual-lookup");
        for name in [
            "_Console/Ordinary.rbf",
            "_Console/My-Core_DuAlSdRaM_20260901.rbf",
            "_Unstable/Nightly_DualSDRAM_unstable_20260929_a1b2.rbf",
            "_Unstable/Db9_DualSDRAM_unstable_20260929_1200_a1b2c3d_DB9.rbf",
            "_Unstable/Bad_DualSDRAM_unstable_20260929_not-hex.rbf",
            "_RA_Cores/rA_Retro_DualSDRAM.mgl",
            "_RA_Cores/Cores/Retro_DualSDRAM.rbf",
            "_RA_Cores/RA_Orphan_DualSDRAM.mgl",
            "_Computer/WrongFolder_DualSDRAM.rbf",
        ] {
            dual_file(&menu, name);
        }
        let index = CoreIndex::read_checked(&menu).unwrap();
        assert!(!index.dual_candidates.contains_key("ordinary"));
        for (name, present) in [
            ("MyCore", true),
            ("Nightly", true),
            ("Db9", true),
            ("Retro", true),
            ("Ordinary", false),
            ("Bad", false),
            ("Orphan", false),
            ("WrongFolder", false),
        ] {
            let def = index.with_dual_sdram_profiles(&dual_fixture(name));
            let expected = format!("_Console/{name}_DualSDRAM");
            assert_eq!(
                def.compatible_cores.iter().any(|p| p.rbf == expected),
                present,
                "{name}"
            );
        }
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn dual_sdram_layouts_work_for_existing_and_future_core_families() {
        let menu = temp_dir("dual-sdram-layouts");
        let games = menu.join("games");
        let table: Vec<_> = ["PSX", "Saturn", "FutureConsole"]
            .into_iter()
            .map(dual_fixture)
            .collect();
        for name in ["PSX", "Saturn", "FutureConsole"] {
            std::fs::create_dir_all(games.join(name)).unwrap();
            dual_file(&menu, &format!("_Console/{name}_20260901.rbf"));
            dual_file(&menu, &format!("_Console (Dual SDRAM)/{name}_20260901.rbf"));
            dual_file(
                &menu,
                &format!("_Console/{name}_DualSDRAM_20260929_a1b2c3d_DB9.rbf"),
            );
        }
        let cores = CoreIndex::read_checked(&menu).unwrap();
        let found = discover_checked(&table, &[games], None, &cores).unwrap();
        for system in &found {
            let config = system.to_config();
            assert_eq!(config.compatible_cores.len(), 2);
            assert_eq!(crate::launch_cores::resolve(&config, &menu, None).unwrap().rbf, system.def.rbf,
                "installing dual variants does not change Automatic when the preferred family exists");
            for profile in &config.compatible_cores {
                let selected =
                    crate::launch_cores::resolve(&config, &menu, Some(&profile.id)).unwrap();
                assert_eq!(selected.rbf, profile.rbf);
                assert_eq!(selected.path, config.path);
                assert_eq!(selected.extensions, config.extensions);
                assert!(crate::launch_cores::game_choices_for_version(
                    &config,
                    &menu,
                    Some(&profile.id),
                    None,
                    None,
                    false
                )
                .iter()
                .any(|choice| choice.id == profile.id && choice.available));
            }
        }
        let catalogue = cores.catalogue(&table);
        assert_eq!(
            catalogue.entries.len(),
            9,
            "single and both dual layouts are separate targets"
        );
        assert_eq!(
            catalogue
                .entries
                .iter()
                .filter(|entry| entry.label().contains("Dual SDRAM"))
                .count(),
            6
        );
        for entry in &catalogue.entries {
            assert!(entry.path.is_file());
        }
        assert!(
            table
                .iter()
                .all(|system| system.compatible_cores.is_empty()),
            "no config migration"
        );
        crate::cache::save_core_catalogue(&menu.join("cache"), &catalogue).unwrap();
        assert_eq!(
            crate::cache::load_core_catalogue(&menu.join("cache")).unwrap(),
            catalogue
        );
        assert_eq!(CoreCatalogue::FORMAT, 2);
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn dual_only_and_removed_saved_choices_do_not_select_another_build() {
        let menu = temp_dir("dual-sdram-missing");
        let def = dual_fixture("PSX");
        let filename = "_Console (Dual SDRAM)/PSX_20260901.rbf";
        dual_file(&menu, filename);
        let runtime = CoreIndex::read_checked(&menu)
            .unwrap()
            .with_dual_sdram_profiles(&def);
        let profile = runtime.compatible_cores[0].clone();
        let found = FoundSystem {
            def: runtime,
            paths: vec![menu.join("games/PSX")],
            logo_dir: None,
            menu_folder: None,
        };
        let config = found.to_config();
        assert_eq!(
            crate::launch_cores::resolve(&config, &menu, None)
                .unwrap()
                .rbf,
            profile.rbf
        );
        std::fs::remove_file(menu.join(filename)).unwrap();
        dual_file(&menu, "_Console/PSX_20260901.rbf");
        assert!(crate::launch_cores::resolve(&config, &menu, Some(&profile.id)).is_err());
        let after_restart = CoreIndex::read_checked(&menu)
            .unwrap()
            .with_dual_sdram_profiles(&def);
        let mut restarted = found;
        restarted.def = after_restart;
        let config = restarted.to_config();
        assert!(crate::launch_cores::resolve(&config, &menu, Some(&profile.id)).is_err());
        assert!(
            crate::launch_cores::choices(&config, &menu, Some(&profile.id))
                .iter()
                .any(|choice| choice.id == profile.id && !choice.available)
        );
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn dual_folder_never_borrows_single_ram_versions() {
        let menu = temp_dir("dual-sdram-versions");
        for filename in [
            "_Console (Dual SDRAM)/PSX_20260901.rbf",
            "_Unstable/PSX_unstable_20260901_a1.rbf",
            "_RA_Cores/Cores/PSX.rbf",
        ] {
            dual_file(&menu, filename);
        }
        std::fs::write(menu.join("_RA_Cores/PSX.mgl"),
            "<mistergamedescription><rbf>_RA_Cores/Cores/PSX</rbf><setname same_dir=\"1\">RA_PSX</setname></mistergamedescription>").unwrap();
        let mut config = FoundSystem {
            def: dual_fixture("PSX"),
            paths: vec![menu.join("games/PSX")],
            logo_dir: None,
            menu_folder: None,
        }
        .to_config();
        config.rbf = "_Console (Dual SDRAM)/PSX".into();
        assert!(crate::core_variants::installed_ra(&config, &menu)
            .unwrap()
            .is_none());
        assert!(!crate::core_choices::has_unstable_version(&config, &menu).unwrap());
        assert!(crate::core_choices::resolve(&config, &menu, Some("ra"), false).is_err());
        assert!(crate::core_choices::resolve(
            &config,
            &menu,
            Some("_Unstable/PSX_unstable_20260901_a1.rbf"),
            false
        )
        .is_err());
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn named_dual_versions_and_explicit_profiles_remain_in_their_family() {
        let menu = temp_dir("dual-sdram-named");
        for filename in [
            "_Console/PSX_DualSDRAM_20260929_a1b2c3d_DB9.rbf",
            "_Unstable/_PSX_DualSDRAM/PSX_DualSDRAM_unstable_20260929_1200_a1b2c3d_DB9.rbf",
            "_Unstable/PSX_unstable_20260929_a1.rbf",
            "_RA_Cores/Cores/PSX_DualSDRAM.rbf",
        ] {
            dual_file(&menu, filename);
        }
        std::fs::write(menu.join("_RA_Cores/PSX_DualSDRAM.mgl"),
            "<mistergamedescription><rbf>_RA_Cores/Cores/PSX_DualSDRAM</rbf><setname same_dir=\"1\">RA_PSX_DualSDRAM</setname></mistergamedescription>").unwrap();
        let def = dual_fixture("PSX");
        let index = CoreIndex::read_checked(&menu).unwrap();
        let runtime = index.with_dual_sdram_profiles(&def);
        assert_eq!(runtime.compatible_cores.len(), 1);
        let profile = runtime.compatible_cores[0].clone();
        let config = FoundSystem {
            def: runtime.clone(),
            paths: vec![menu.join("games/PSX")],
            logo_dir: None,
            menu_folder: None,
        }
        .to_config();
        let family = crate::launch_cores::resolve(&config, &menu, Some(&profile.id)).unwrap();
        let choices = crate::core_choices::available(&family, &menu).unwrap();
        assert_eq!(
            choices.len(),
            3,
            "Standard, matching RA and matching Unstable only"
        );
        assert!(!choices
            .iter()
            .any(|choice| choice.key == "_Unstable/PSX_unstable_20260929_a1.rbf"));
        assert_eq!(
            index.with_dual_sdram_profiles(&runtime).compatible_cores,
            runtime.compatible_cores,
            "explicit profiles are not duplicated or relabelled"
        );
        let catalogue = index.catalogue(&[def]);
        assert_eq!(
            catalogue
                .entries
                .iter()
                .filter(|entry| entry.label().contains("Dual SDRAM"))
                .count(),
            3
        );
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn dual_profiles_do_not_guess_from_similar_or_malformed_names() {
        let menu = temp_dir("dual-sdram-names");
        for filename in [
            "_Console/PSX_DualSDRAM_custom.rbf",
            "_Console/PSX2_DualSDRAM_20260901.rbf",
            "_Console/PSX_DualSDRAM_20260929_bad_DB9.rbf",
            "_Console (Dual SDRAM extra)/PSX_20260901.rbf",
        ] {
            dual_file(&menu, filename);
        }
        assert!(CoreIndex::read_checked(&menu)
            .unwrap()
            .with_dual_sdram_profiles(&dual_fixture("PSX"))
            .compatible_cores
            .is_empty());
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn compatible_core_profiles_require_stable_complete_identifiers() {
        let base = "[[systems]]\nname = \"Test\"\nid = \"Test\"\nfolders = [\"Test\"]\nrbf = \"_Console/Test\"\nextensions = [\"rom\"]\n";
        for profile in [
            "[[systems.compatible_cores]]\nid = \"\"\nlabel = \"Legacy\"\nrbf = \"_Arcade/Legacy\"\n",
            "[[systems.compatible_cores]]\nid = \"legacy\"\nlabel = \"\"\nrbf = \"_Arcade/Legacy\"\n",
            "[[systems.compatible_cores]]\nid = \"legacy\"\nlabel = \"Legacy\"\nrbf = \"\"\n",
            "[[systems.compatible_cores]]\nid = \"PRIMARY\"\nlabel = \"Reserved\"\nrbf = \"_Arcade/Legacy\"\n",
        ] {
            assert!(
                parse_table(&format!("{base}{profile}"), Path::new("profiles.toml")).is_err(),
                "an incomplete profile must not become a launch choice"
            );
        }
        let duplicate = format!(
            "{base}{}{}",
            "[[systems.compatible_cores]]\nid = \"legacy\"\nlabel = \"Legacy one\"\nrbf = \"_Arcade/One\"\n",
            "[[systems.compatible_cores]]\nid = \"legacy\"\nlabel = \"Legacy two\"\nrbf = \"_Arcade/Two\"\n"
        );
        assert!(parse_table(&duplicate, Path::new("profiles.toml")).is_err());
    }

    #[test]
    fn ngpc_systems_follow_the_first_installed_compatible_core_family() {
        let card = temp_dir("ngpc-core-family");
        let games = temp_dir("ngpc-core-family-games");
        std::fs::create_dir_all(games.join("NGP")).unwrap();
        std::fs::create_dir_all(games.join("NGPC")).unwrap();
        let table: Vec<_> = load_table(Path::new("assets/systems.toml"))
            .unwrap()
            .into_iter()
            .filter(|system| matches!(system.id.as_str(), "NeoGeoPocket" | "NeoGeoPocketColor"))
            .collect();

        std::fs::create_dir_all(card.join("_Console")).unwrap();
        std::fs::write(card.join("_Console/NGPC_20260916.rbf"), b"core").unwrap();
        let current = discover(
            &table,
            std::slice::from_ref(&games),
            None,
            &CoreIndex::read(&card),
        );
        assert_eq!(current.len(), 2);
        assert!(current.iter().all(|system| system.category() == "Console"));

        std::fs::remove_file(card.join("_Console/NGPC_20260916.rbf")).unwrap();
        std::fs::create_dir_all(card.join("_Arcade")).unwrap();
        std::fs::write(card.join("_Arcade/JTNGP.rbf"), b"core").unwrap();
        std::fs::write(card.join("_Arcade/JTNGPC.rbf"), b"core").unwrap();
        let legacy = discover(
            &table,
            std::slice::from_ref(&games),
            None,
            &CoreIndex::read(&card),
        );
        assert_eq!(legacy.len(), 2);
        assert!(legacy.iter().all(|system| system.category() == "Arcade"));

        std::fs::write(card.join("_Console/NGPC_20260916.rbf"), b"core").unwrap();
        let both = discover(
            &table,
            std::slice::from_ref(&games),
            None,
            &CoreIndex::read(&card),
        );
        assert!(both.iter().all(|system| system.category() == "Console"));
        std::fs::remove_dir_all(card).ok();
        std::fs::remove_dir_all(games).ok();
    }

    #[test]
    fn a_logo_is_only_offered_when_the_file_is_really_there() {
        let table = parse_table(TABLE, Path::new("systems.toml")).unwrap();
        let system = FoundSystem {
            menu_folder: None,
            def: SystemDef {
                logo: Some("/definitely/not/here.png".into()),
                ..table[0].clone()
            },
            paths: vec![PathBuf::from("/games/C64")],
            logo_dir: None,
        };
        assert!(
            system.logo().is_none(),
            "a missing logo must fall back to the name, not draw a broken image"
        );
    }

    #[test]
    fn a_core_is_grouped_by_the_menu_folder_it_actually_sits_in() {
        // The table guessed Arcade for this handheld because a core of a
        // similar name is an arcade board. The card says otherwise, and the
        // card is what the user's own menu shows.
        let card = temp_dir("cores");
        std::fs::create_dir_all(card.join("_Console")).unwrap();
        std::fs::create_dir_all(card.join("_Computer")).unwrap();
        std::fs::write(card.join("_Console/NeoGeoPocket.rbf"), b"core").unwrap();
        std::fs::write(card.join("_Computer/ao486_20260603.rbf"), b"core").unwrap();

        let cores = CoreIndex::read(&card);
        assert_eq!(cores.folder_of("_Arcade/NeoGeoPocket"), Some("Console"));
        // A date stamp is part of every release and not part of the name.
        assert_eq!(cores.folder_of("_Computer/ao486"), Some("Computer"));
        assert_eq!(cores.folder_of("_Console/NotInstalled"), None);
        assert_eq!(cores.folder_of(""), None);
        std::fs::remove_dir_all(&card).ok();
    }

    #[test]
    fn a_core_is_found_however_its_name_is_punctuated() {
        // The card writes it `NeoGeoPocket-Color.rbf`; the table calls the
        // system `NeoGeoPocketColor`. Same core.
        let card = temp_dir("cores-punct");
        std::fs::create_dir_all(card.join("_Console")).unwrap();
        std::fs::write(card.join("_Console/NeoGeoPocket-Color.rbf"), b"core").unwrap();

        let cores = CoreIndex::read(&card);
        assert_eq!(cores.folder_of("NeoGeoPocketColor"), Some("Console"));
        std::fs::remove_dir_all(&card).ok();
    }

    #[test]
    fn a_system_whose_named_core_is_not_installed_falls_back_to_its_own_name() {
        // The table names Jotego's arcade board for the Neo Geo Pocket. A
        // card that does not have it, but does have the console core, must
        // still show the system where its menu shows it.
        let card = temp_dir("cores-fallback");
        std::fs::create_dir_all(card.join("_Console")).unwrap();
        std::fs::write(card.join("_Console/NeoGeoPocket.rbf"), b"core").unwrap();
        let root = temp_dir("cores-fallback-games");
        std::fs::create_dir_all(root.join("NGP")).unwrap();

        let table = parse_table(
            r#"
[[systems]]
name = "Neo Geo Pocket"
id = "NeoGeoPocket"
folders = ["NGP"]
rbf = "_Arcade/JTNGP"
extensions = ["ngp"]
"#,
            Path::new("test"),
        )
        .unwrap();

        let found = discover(
            &table,
            std::slice::from_ref(&root),
            None,
            &CoreIndex::read(&card),
        );
        assert_eq!(found[0].category(), "Console");
        std::fs::remove_dir_all(&card).ok();
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_support_copy_of_a_core_does_not_decide_the_group() {
        // `_Arcade/cores` holds a copy of the Master System core, because
        // that is where an .mra loads its core from. It is never shown in
        // the menu, and letting it answer files a console under Arcade.
        let card = temp_dir("cores-support");
        std::fs::create_dir_all(card.join("_Arcade/cores")).unwrap();
        std::fs::create_dir_all(card.join("_Console")).unwrap();
        std::fs::write(card.join("_Arcade/cores/SMS_20260603.rbf"), b"core").unwrap();
        std::fs::write(card.join("_Console/SMS_20260603.rbf"), b"core").unwrap();

        let cores = CoreIndex::read(&card);
        assert_eq!(cores.folder_of("_Console/SMS"), Some("Console"));
        std::fs::remove_dir_all(&card).ok();
    }

    #[test]
    fn cores_filed_one_level_into_a_menu_folder_still_count() {
        // Community core packs ship in `<menu>/<something>_extra`.
        let card = temp_dir("cores-nested");
        std::fs::create_dir_all(card.join("_Console/console_extra")).unwrap();
        std::fs::write(
            card.join("_Console/console_extra/NeoGeo_Turbo_20250814.rbf"),
            b"core",
        )
        .unwrap();

        let cores = CoreIndex::read(&card);
        assert_eq!(cores.folder_of("_Console/NeoGeo_Turbo"), Some("Console"));
        std::fs::remove_dir_all(&card).ok();
    }

    #[test]
    fn a_folder_that_is_not_a_menu_folder_is_not_read() {
        let card = temp_dir("not-menu");
        std::fs::create_dir_all(card.join("games")).unwrap();
        std::fs::write(card.join("games/Stray.rbf"), b"core").unwrap();

        assert_eq!(CoreIndex::read(&card).len(), 0);
        std::fs::remove_dir_all(&card).ok();
    }

    #[test]
    fn a_card_with_no_menu_folders_leaves_the_table_in_charge() {
        // Running on a desktop, where none of this exists.
        let cores = CoreIndex::read(Path::new("/definitely/not/a/card"));
        assert_eq!(cores.len(), 0);
        assert_eq!(cores.folder_of("_Console/NeoGeo"), None);
    }

    #[test]
    fn legacy_collections_follow_menu_root_without_game_mounts() {
        let menu = temp_dir("legacy-collections");
        for (_, _, folder) in COLLECTIONS {
            std::fs::create_dir_all(menu.join(folder)).unwrap();
            std::fs::write(menu.join(folder).join("Core.rbf"), b"fixture").unwrap();
        }
        let legacy = parse_table(
            include_str!("../tests/fixtures/v0.1.0-and-v0.2.0-systems.toml"),
            Path::new("legacy"),
        )
        .unwrap();
        let table = prepare_table(legacy, &menu).unwrap();
        let found = discover_checked(&table, &[], None, &CoreIndex::read(&menu)).unwrap();
        for (_, category, folder) in COLLECTIONS {
            let rows: Vec<_> = found
                .iter()
                .filter(|row| row.category() == category)
                .collect();
            assert_eq!(rows.len(), 1, "one {category} collection");
            assert_eq!(rows[0].path(), menu.join(folder));
        }
        let favorites = found
            .iter()
            .find(|row| is_favorites(row.category()))
            .expect("legacy Favorites collection");
        assert_eq!(
            favorites
                .to_config()
                .skip_folders
                .iter()
                .filter(|name| name.eq_ignore_ascii_case("cores"))
                .count(),
            1,
            "old retained tables gain the native support-folder exclusion"
        );
        let again = prepare_table(table, &menu).unwrap();
        assert_eq!(
            again
                .iter()
                .filter(|def| def.category.as_deref() == Some("Unstable"))
                .count(),
            1
        );
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn custom_absolute_collections_keep_their_paths_and_identity() {
        let menu = temp_dir("custom-collections");
        let outside = temp_dir("outside-collections");
        let mut def = one_system(&[outside.to_str().unwrap()]);
        def.id = "OtherCores".into();
        def.rbf.clear();
        def.launch.clear();
        def.extensions = vec!["rbf".into(), "mra".into(), "mgl".into()];
        def.category = Some("Other".into());
        let table = prepare_table(vec![def], &menu).unwrap();
        assert_eq!(table[0].folders, vec![outside.to_string_lossy()]);
        assert_eq!(
            existing_folders_checked(&table[0], &[]).unwrap(),
            vec![outside.clone()]
        );
        std::fs::remove_dir_all(menu).unwrap();
        std::fs::remove_dir_all(outside).unwrap();
    }

    #[test]
    fn equivalent_unstable_collection_keeps_custom_id_without_duplicate() {
        let menu = temp_dir("deduplicate-unstable");
        std::fs::create_dir_all(menu.join("_Unstable")).unwrap();
        let mut table = prepare_table(vec![one_system(&["NES"])], &menu).unwrap();
        let mut custom = table.last().unwrap().clone();
        custom.id = "MyNightlies".into();
        custom.name = "My builds".into();
        table.push(custom);
        let prepared = prepare_table(table, &menu).unwrap();
        let collections: Vec<_> = prepared
            .iter()
            .filter(|def| def.category.as_deref() == Some("Unstable"))
            .collect();
        assert_eq!(collections.len(), 1);
        assert_eq!(collections[0].id, "MyNightlies");
        assert_eq!(collections[0].name, "My builds");
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn collection_symlink_aliases_are_deduplicated() {
        let menu = temp_dir("collection-symlink");
        std::fs::create_dir_all(menu.join("_Unstable")).unwrap();
        std::os::unix::fs::symlink(menu.join("_Unstable"), menu.join("alias")).unwrap();
        let mut table = prepare_table(vec![one_system(&["NES"])], &menu).unwrap();
        let mut alias = table.last().unwrap().clone();
        alias.id = "Alias".into();
        alias.folders = vec![menu.join("alias").to_string_lossy().into_owned()];
        table.insert(0, alias);
        let prepared = prepare_table(table, &menu).unwrap();
        assert_eq!(
            prepared
                .iter()
                .filter(|def| def.category.as_deref() == Some("Unstable"))
                .count(),
            1
        );
        assert_eq!(prepared[0].id, "Alias");
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn nightly_and_ra_support_copies_cannot_classify_normal_systems() {
        for reverse in [false, true] {
            let menu = temp_dir(if reverse {
                "collision-reverse"
            } else {
                "collision-forward"
            });
            let mut files = vec![
                "_Console/NES.rbf",
                "_Unstable/NES_20260101.rbf",
                "_RA_Cores/Cores/NES.rbf",
            ];
            if reverse {
                files.reverse();
            }
            for file in files {
                let path = menu.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, b"fixture").unwrap();
            }
            let index = CoreIndex::read(&menu);
            assert_eq!(index.folder_of("_Console/NES"), Some("Console"));
            assert_eq!(index.folder_of("NES"), Some("Console"));
            std::fs::remove_file(menu.join("_Console/NES.rbf")).unwrap();
            assert_eq!(CoreIndex::read(&menu).folder_of("NES"), None);
            std::fs::remove_dir_all(menu).unwrap();
        }
    }

    #[test]
    fn db9_builds_participate_in_discovery_and_the_core_catalogue() {
        let menu = temp_dir("db9-core-catalogue");
        for directory in ["_Console", "_Unstable"] {
            std::fs::create_dir_all(menu.join(directory)).unwrap();
        }
        let standard = "_Console/NES_20260928_a1b2c3d_DB9.rbf";
        let unstable = "_Unstable/NES_unstable_20260928_2315_a1b2c3d_DB9.rbf";
        for file in [standard, unstable] {
            std::fs::write(menu.join(file), b"fixture").unwrap();
        }
        std::fs::write(
            menu.join("_Console/SNES_20260928_a1b2c3_DB9.rbf"),
            b"malformed fixture",
        )
        .unwrap();
        let table = parse_table(
            r#"
[[systems]]
name = "Nintendo Entertainment System"
id = "NES"
folders = ["NES"]
rbf = "_Console/NES"
extensions = ["nes"]
"#,
            Path::new("DB9 core catalogue fixture"),
        )
        .unwrap();

        let index = CoreIndex::read(&menu);
        assert_eq!(index.folder_of("_Console/NES"), Some("Console"));
        assert_eq!(index.folder_of("_Console/SNES"), None);
        let catalogue = index.catalogue(&table);
        assert_eq!(
            catalogue
                .in_category("Console")
                .map(CoreEntry::label)
                .collect::<Vec<_>>(),
            vec![
                "Nintendo Entertainment System [Standard]",
                "Nintendo Entertainment System [Unstable: 20260928_2315_a1b2c3d_DB9]",
                "SNES_20260928_a1b2c3_DB9 [Standard]",
            ]
        );
        assert!(catalogue
            .entries
            .iter()
            .any(|entry| entry.path == menu.join(standard)));
        assert!(catalogue
            .entries
            .iter()
            .any(|entry| entry.path == menu.join(unstable)));
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn the_core_catalogue_contains_only_explicit_launch_targets_from_the_shallow_walk() {
        let menu = temp_dir("core-catalogue");
        for directory in [
            "_Console",
            "_Console/console_extra",
            "_Console/console_extra/too_deep",
            "_Utility",
            "_Custom",
            "_RA_Cores/Cores",
            "_Unstable",
            "_Arcade/cores",
        ] {
            std::fs::create_dir_all(menu.join(directory)).unwrap();
        }
        for file in [
            "_Console/NES_20260901.rbf",
            "_Console/BSX.mgl",
            "_Console/SFC.mgl",
            "_Console/console_extra/MegaDrive.rbf",
            "_Console/console_extra/Nested.mgl",
            "_Console/console_extra/too_deep/Hidden.rbf",
            "_Utility/TapeLoad.rbf",
            "_Custom/MyCore.rbf",
            "_RA_Cores/Cores/NES_20260901.rbf",
            "_RA_Cores/Cores/SNES.rbf",
            "_Unstable/NES_unstable_20260912_ab12cd.rbf",
            "_Unstable/Mystery_unstable_20260913_beef.rbf",
            "_Unstable/NoBuild.rbf",
            "_Arcade/cores/NES.rbf",
            "_Arcade/Game.mra",
            "_Custom/Arbitrary.mgl",
        ] {
            std::fs::write(menu.join(file), b"fixture").unwrap();
        }
        let launcher = |core: &str| {
            format!(
                "<mistergamedescription><rbf>_RA_Cores/Cores/{core}</rbf><setname same_dir=\"1\">RA_{core}</setname></mistergamedescription>"
            )
        };
        std::fs::write(menu.join("_RA_Cores/NES.mgl"), launcher("NES")).unwrap();
        std::fs::write(menu.join("_RA_Cores/SNES.mgl"), launcher("SNES")).unwrap();
        std::fs::write(menu.join("_RA_Cores/GBA.mgl"), launcher("GBA")).unwrap();
        std::fs::write(menu.join("_RA_Cores/Broken.mgl"), b"not xml").unwrap();

        let table = parse_table(
            r#"
[[systems]]
name = "Nintendo Entertainment System"
id = "NES"
folders = ["NES"]
rbf = "_Console/NES"
extensions = ["nes"]

[[systems]]
name = "Super Nintendo"
id = "SNES"
folders = ["SNES"]
rbf = "_Console/SNES"
extensions = ["sfc"]

[[systems]]
name = "Mega Drive"
id = "Genesis"
folders = ["Genesis"]
rbf = "_Console/MegaDrive"
extensions = ["md"]
"#,
            Path::new("core catalogue fixture"),
        )
        .unwrap();
        let index = CoreIndex::read(&menu);
        let catalogue = index.catalogue(&table);

        assert_eq!(
            catalogue.categories(),
            vec![
                ("Console".into(), 7),
                ("Utility".into(), 1),
                ("Custom".into(), 1),
                ("Unmatched Unstable".into(), 2),
            ]
        );
        assert_eq!(
            catalogue
                .in_category("Console")
                .map(CoreEntry::label)
                .collect::<Vec<_>>(),
            vec![
                "BSX [Launcher]",
                "Mega Drive [Standard]",
                "Nintendo Entertainment System [Standard]",
                "Nintendo Entertainment System [RA]",
                "Nintendo Entertainment System [Unstable: 20260912_ab12cd]",
                "SFC [Launcher]",
                "Super Nintendo [RA]",
            ]
        );
        let all_paths = catalogue
            .entries
            .iter()
            .map(|entry| entry.path.strip_prefix(&menu).unwrap().to_path_buf())
            .collect::<Vec<_>>();
        for excluded in [
            "_RA_Cores/Cores/NES_20260901.rbf",
            "_RA_Cores/Cores/SNES.rbf",
            "_RA_Cores/GBA.mgl",
            "_RA_Cores/Broken.mgl",
            "_Arcade/cores/NES.rbf",
            "_Arcade/Game.mra",
            "_Custom/Arbitrary.mgl",
            "_Console/console_extra/Nested.mgl",
            "_Console/console_extra/too_deep/Hidden.rbf",
        ] {
            assert!(
                !all_paths.contains(&PathBuf::from(excluded)),
                "{excluded} is not a launchable catalogue row"
            );
        }
        assert_eq!(
            index.folder_of("_Console/NES"),
            Some("Console"),
            "support and Unstable copies do not change existing grouping"
        );
        let console_launchers = catalogue
            .entries
            .iter()
            .filter(|entry| entry.variant == CoreVariant::Launcher)
            .map(|entry| {
                (
                    entry.name.as_str(),
                    entry.path.strip_prefix(&menu).unwrap().to_path_buf(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            console_launchers,
            vec![
                ("BSX", PathBuf::from("_Console/BSX.mgl")),
                ("SFC", PathBuf::from("_Console/SFC.mgl")),
            ],
            "direct Console MGL profiles keep their own filename identity and exact launch path"
        );
        assert_eq!(
            catalogue
                .in_category("Unmatched Unstable")
                .map(CoreEntry::label)
                .collect::<Vec<_>>(),
            vec!["Mystery [Unstable: 20260913_beef]", "NoBuild [Unstable]",],
            "an Unstable filename without a build marker has a clean variant label"
        );
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn duplicate_standard_core_paths_choose_the_ascending_tie_break() {
        let menu = temp_dir("core-catalogue-tie");
        for file in ["_Zeta/NES.rbf", "_Alpha/NES.rbf"] {
            let path = menu.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"fixture").unwrap();
        }
        let table = parse_table(
            r#"
[[systems]]
name = "Nintendo Entertainment System"
id = "NES"
folders = ["NES"]
rbf = "_Missing/NES"
extensions = ["nes"]
"#,
            Path::new("core catalogue tie fixture"),
        )
        .unwrap();

        let catalogue = CoreIndex::read(&menu).catalogue(&table);
        let standard = catalogue
            .entries
            .iter()
            .find(|entry| entry.variant == CoreVariant::Standard)
            .expect("one deterministic Standard row");
        assert_eq!(standard.path, menu.join("_Alpha/NES.rbf"));
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn an_explicit_core_catalogue_rebuild_reports_an_unreadable_menu_root() {
        let root = temp_dir("missing-core-menu");
        std::fs::remove_dir_all(&root).ok();

        assert!(CoreIndex::read(&root).catalogue(&[]).entries.is_empty());
        let error = CoreIndex::read_checked(&root).expect_err("the requested rebuild must fail");
        assert!(error.to_string().contains("reading the MiSTer menu"));
        assert!(error.to_string().contains(&root.display().to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn an_explicit_core_catalogue_rebuild_skips_disappeared_entries() {
        let menu = temp_dir("disappeared-core-entry");
        let console = menu.join("_Console");
        std::fs::create_dir_all(&console).unwrap();
        std::fs::write(console.join("NES.rbf"), b"fixture").unwrap();
        std::os::unix::fs::symlink(menu.join("missing-folder"), menu.join("_Gone")).unwrap();
        std::os::unix::fs::symlink(console.join("missing-core"), console.join("Gone.rbf")).unwrap();

        let index = CoreIndex::read_checked(&menu).unwrap();
        assert_eq!(index.folder_of("_Console/NES"), Some("Console"));
        std::fs::remove_dir_all(menu).unwrap();
    }

    #[test]
    fn declared_folder_wins_then_fallback_is_shallow_and_deterministic() {
        for reverse in [false, true] {
            let menu = temp_dir(if reverse {
                "ordering-reverse"
            } else {
                "ordering-forward"
            });
            let mut files = vec![
                "_Zeta/NES.rbf",
                "_Alpha/extra/NES.rbf",
                "_Console/extra/NES_20260907.rBf",
            ];
            if reverse {
                files.reverse();
            }
            for file in files {
                let path = menu.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, b"fixture").unwrap();
            }
            let index = CoreIndex::read(&menu);
            assert_eq!(index.folder_of("_Console/NES"), Some("Console"));
            assert_eq!(index.folder_of("_Missing/NES"), Some("Zeta"));
            std::fs::write(menu.join("_Alpha/NES.rbf"), b"fixture").unwrap();
            assert_eq!(
                CoreIndex::read(&menu).folder_of("_Missing/NES"),
                Some("Alpha")
            );
            std::fs::remove_dir_all(menu).unwrap();
        }
        // Exercise case-only ties even on a case-insensitive host filesystem.
        let first = CoreCandidate {
            folder: "lower".into(),
            depth: 0,
            relative: b"_alpha/NES.rbf".to_vec(),
            folded: b"_alpha/nes.rbf".to_vec(),
        };
        let second = CoreCandidate {
            folder: "upper".into(),
            depth: 0,
            relative: b"_Alpha/NES.rbf".to_vec(),
            folded: b"_alpha/nes.rbf".to_vec(),
        };
        assert!(second.rank() < first.rank());
    }

    #[test]
    fn prepared_table_discovers_collection_added_after_startup() {
        let menu = temp_dir("collection-added-later");
        let table =
            prepare_table(load_table(Path::new("assets/systems.toml")).unwrap(), &menu).unwrap();
        assert!(!discover_checked(&table, &[], None, &CoreIndex::default())
            .unwrap()
            .iter()
            .any(|system| system.category() == "Unstable"));
        std::fs::create_dir_all(menu.join("_Unstable")).unwrap();
        let found: Vec<_> = discover_checked(&table, &[], None, &CoreIndex::read(&menu))
            .unwrap()
            .into_iter()
            .filter(|system| system.category() == "Unstable")
            .collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].category(), "Unstable");
        // Discovery retains an empty collection; the existing Show Empty
        // policy owns whether it is displayed after counting its contents.
        assert_eq!(found[0].path(), menu.join("_Unstable"));
        std::fs::remove_dir_all(menu).unwrap();
    }
}
