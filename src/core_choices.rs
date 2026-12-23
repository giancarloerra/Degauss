//! Explicit per-system core versions. Choices are resolved from current files
//! at launch time; catalog rows and systems tables retain their old identity.
use std::path::{Component, Path, PathBuf};

use crate::config::SystemConfig;
use crate::core_variants::{self, EffectiveCore};
use crate::error::{DegaussError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreChoice {
    pub key: String,
    pub label: String,
    pub available: bool,
}

fn core_stem(reference: &str) -> &str {
    let name = reference.rsplit('/').next().unwrap_or(reference);
    if name
        .get(name.len().saturating_sub(4)..)
        .is_some_and(|suffix| suffix.eq_ignore_ascii_case(".rbf"))
    {
        &name[..name.len() - 4]
    } else {
        name
    }
}

pub(crate) fn nightly_meets_minimum(stem: &str, minimum: Option<&str>) -> bool {
    minimum.is_none_or(|minimum| {
        let lower = stem.to_ascii_lowercase();
        lower
            .rfind("_unstable_")
            .and_then(|at| stem.get(at + 10..at + 18))
            .or_else(|| crate::systems::core_build_date(stem))
            .is_some_and(|date| date >= minimum)
    })
}

pub(crate) fn nightly_matches(stem: &str, reference: &str) -> bool {
    if crate::systems::dual_sdram_folder(reference) {
        return false;
    }
    let wanted = crate::systems::core_name(core_stem(reference));
    if wanted.is_empty() {
        return false;
    }
    if crate::systems::core_name(stem) == wanted {
        return true;
    }
    if let Some((base, _)) = crate::systems::db9_unstable_parts(stem) {
        return crate::systems::core_name(base) == wanted;
    }
    // The official nightly suffix is bounded, not a loose core-name prefix.
    let lower = stem.to_ascii_lowercase();
    let Some(at) = lower.rfind("_unstable_") else {
        return false;
    };
    let suffix = &stem[at + "_unstable_".len()..];
    let Some((date, hash)) = suffix.split_once('_') else {
        return false;
    };
    date.len() == 8
        && date.bytes().all(|byte| byte.is_ascii_digit())
        && !hash.is_empty()
        && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        && crate::systems::core_name(&stem[..at]) == wanted
}

/// Recognize a nightly reference even after removal, so a saved favourite
/// can retain its owning system and report its missing selected version.
pub fn is_unstable_reference(system: &SystemConfig, reference: &str) -> bool {
    let path = Path::new(reference);
    path.components()
        .all(|component| matches!(component, Component::Normal(_)))
        && path.components().next() == Some(Component::Normal("_Unstable".as_ref()))
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                system
                    .core_family_configs()
                    .iter()
                    .any(|family| nightly_matches(core_stem(name), &family.rbf))
            })
}

fn nightlies(system: &SystemConfig, root: &Path) -> Result<Vec<CoreChoice>> {
    let folder = root.join("_Unstable");
    match std::fs::metadata(&folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(DegaussError::io("Unstable directory", &folder, error)),
        Ok(_) => {}
    }
    let mut result = Vec::new();
    walk_nightlies(system, root, &folder, &mut Vec::new(), &mut result)?;
    result.sort_by(|a, b| {
        a.key
            .to_ascii_lowercase()
            .as_bytes()
            .cmp(b.key.to_ascii_lowercase().as_bytes())
            .then_with(|| a.key.as_bytes().cmp(b.key.as_bytes()))
    });
    Ok(result)
}

/// Whether this core family has an installed Unstable build. Launch Core uses
/// the same exact recognition as Core Version rather than inventing a second
/// filename rule.
pub(crate) fn has_unstable_version(system: &SystemConfig, root: &Path) -> Result<bool> {
    nightlies(system, root).map(|choices| !choices.is_empty())
}

fn walk_nightlies(
    system: &SystemConfig,
    root: &Path,
    folder: &Path,
    ancestors: &mut Vec<PathBuf>,
    result: &mut Vec<CoreChoice>,
) -> Result<()> {
    if ancestors.len() > crate::browse::MAX_DEPTH {
        return Err(DegaussError::unsupported(
            "Unstable directory",
            "maximum folder depth exceeded",
        ));
    }
    let identity = std::fs::canonicalize(folder)
        .map_err(|error| DegaussError::io("Unstable directory", folder, error))?;
    if ancestors.contains(&identity) {
        return Err(DegaussError::unsupported(
            "Unstable directory",
            format!("directory cycle at {}", folder.display()),
        ));
    }
    ancestors.push(identity);
    let listing = std::fs::read_dir(folder)
        .map_err(|error| DegaussError::io("Unstable directory", folder, error))?;
    for entry in listing {
        let entry =
            entry.map_err(|error| DegaussError::io("Unstable directory entry", folder, error))?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        let metadata = std::fs::metadata(&path)
            .map_err(|error| DegaussError::io("Unstable core entry", &path, error))?;
        if metadata.is_dir() {
            walk_nightlies(system, root, &path, ancestors, result)?;
        } else if metadata.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rbf"))
        {
            let stem = path
                .file_stem()
                .and_then(|name| name.to_str())
                .ok_or_else(|| {
                    DegaussError::unsupported("Unstable core", "filename is not valid UTF-8")
                })?;
            if nightly_matches(stem, &system.rbf)
                && nightly_meets_minimum(stem, system.minimum_build.as_deref())
            {
                let relative = path.strip_prefix(root).expect("scan remains beneath root");
                let key = relative.to_str().ok_or_else(|| {
                    DegaussError::unsupported("Unstable core", "path is not valid UTF-8")
                })?;
                result.push(CoreChoice {
                    key: key.into(),
                    label: key.into(),
                    available: true,
                });
            }
        }
    }
    ancestors.pop();
    Ok(())
}

/// Main's MGL loader chooses the greatest original filename among
/// case-insensitive stem-prefix matches followed by '.' or '_'. Validate
/// that its native lookup will select the exact saved choice.
/// Contract: Degauss-Main f8dc68e3dcf4694f5593e6552aea56cd852982af,
/// support/arcade/mra_loader.cpp::get_rbf (case-insensitive match, strcmp winner).
fn validate_native_choice(actual: &Path) -> Result<()> {
    let directory = actual.parent().expect("Unstable file has a parent");
    let selected = actual
        .file_name()
        .expect("Unstable file has a name")
        .as_encoded_bytes();
    let prefix = &selected[..selected.len() - 4];
    if native_rbf_winner(directory, prefix)?.as_deref() != Some(selected) {
        return Err(DegaussError::unsupported("selected core version", format!(
            "MiSTer's filename lookup would not select {}; another matching filename shadows this build",
            actual.display())));
    }
    Ok(())
}

/// Can a saved MGL keep an undated reference without selecting a
/// different build from the one used for media validation?
pub(crate) fn native_reference_selects(
    root: &Path,
    reference: &str,
    selected: &str,
) -> Result<bool> {
    let reference = Path::new(reference);
    let directory = root.join(reference.parent().unwrap_or(Path::new("")));
    let basename = reference.file_name().unwrap_or_default().as_encoded_bytes();
    let expected = core_stem(selected).as_bytes();
    Ok(native_rbf_winner(&directory, basename)?
        .is_some_and(|winner| &winner[..winner.len() - 4] == expected))
}

fn native_rbf_winner(directory: &Path, prefix: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut winner: Option<Vec<u8>> = None;
    let entries = std::fs::read_dir(directory)
        .map_err(|error| DegaussError::io("selected core directory", directory, error))?;
    for entry in entries {
        let entry = entry
            .map_err(|error| DegaussError::io("selected core directory entry", directory, error))?;
        let name = entry.file_name();
        let bytes = name.as_encoded_bytes();
        if bytes.len() <= prefix.len()
            || bytes.len() <= 4
            || !bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".rbf")
            || !bytes[..prefix.len()].eq_ignore_ascii_case(prefix)
            || !matches!(bytes[prefix.len()], b'.' | b'_')
        {
            continue;
        }
        let kind = entry
            .file_type()
            .map_err(|error| DegaussError::io("selected core entry", entry.path(), error))?;
        if kind.is_dir() {
            continue;
        }
        if winner
            .as_ref()
            .is_none_or(|current| current.as_slice() < bytes)
        {
            winner = Some(bytes.to_vec());
        }
    }
    Ok(winner)
}

/// An existing 7300 MGL may deliberately name the older 100 MHz build.
/// Only use the renamed spelling if Main can no longer open the original.
pub(crate) fn preserve_mac_ppc_mgl(
    root: &Path,
    reference: &str,
    core: &mut EffectiveCore,
) -> Result<()> {
    if core_variants::mac_ppc_oc(&core.rbf)
        && core_variants::mac_ppc_oc(reference)
        && !core.rbf.eq_ignore_ascii_case(reference)
        && native_rbf_winner(&root.join("_Computer"), core_stem(reference).as_bytes())?.is_some()
    {
        reference.clone_into(&mut core.rbf);
    }
    Ok(())
}

/// N64 and Neo Geo Turbo can share their regular core's loose Main prefix.
/// Sharp MZ, TK2000 and VideoBrain also need the installed build date for media support.
/// Resolve these references without changing other families or pinned filenames.
fn standard_reference(reference: &str, root: &Path) -> Result<String> {
    standard_reference_after(reference, root, None)?.ok_or_else(|| {
        DegaussError::unsupported(
            "standard core",
            format!(
                "no regular {} core is installed",
                Path::new(reference)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
            ),
        )
    })
}

pub(crate) fn standard_reference_after(
    reference: &str,
    root: &Path,
    minimum: Option<&str>,
) -> Result<Option<String>> {
    let path = Path::new(reference);
    let mac_oc = minimum.is_none() && core_variants::mac_ppc_oc(reference);
    let mac_regular = minimum.is_none() && core_variants::mac_ppc_regular(reference);
    let Some(wanted) = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| {
            minimum.is_some()
                || mac_oc
                || mac_regular
                || ["N64", "NeoGeo", "SharpMZ", "TK2000"]
                    .iter()
                    .any(|core| name.eq_ignore_ascii_case(core))
                || core_variants::undated_media_core(name)
        })
    else {
        return Ok(Some(reference.to_string()));
    };
    let directory = root.join(path.parent().unwrap_or(Path::new("")));
    let entries = std::fs::read_dir(&directory)
        .map_err(|error| DegaussError::io("standard core directory", &directory, error))?;
    let mut latest: Option<PathBuf> = None;
    let mut renamed_oc: Option<PathBuf> = None;
    let mut neogeo_turbo_collision = false;
    for entry in entries {
        let entry =
            entry.map_err(|error| DegaussError::io("standard core entry", &directory, error))?;
        let actual = entry.path();
        if !actual
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("rbf"))
        {
            continue;
        }
        let Some(stem) = actual.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if minimum.is_some_and(|minimum| {
            !crate::systems::core_build_date(stem).is_some_and(|date| date >= minimum)
        }) {
            continue;
        }
        let regular = core_variants::same_core_identity(stem, wanted);
        let turbo = wanted.eq_ignore_ascii_case("NeoGeo")
            && ["NeoGeo_Turbo", "NeoGeo_TurboV2"]
                .iter()
                .any(|name| core_variants::same_core_identity(stem, name));
        if !regular && !turbo {
            continue;
        }
        let metadata = std::fs::metadata(&actual)
            .map_err(|error| DegaussError::io("standard core file", &actual, error))?;
        if turbo {
            neogeo_turbo_collision |= metadata.is_file();
            continue;
        }
        // Main matches a literal prefix. Prefer the renamed OC family on
        // upgraded cards even though the legacy underscore sorts last.
        let candidate = if mac_oc
            && crate::systems::undated_core_stem(stem).eq_ignore_ascii_case("MacPPC7300OC")
        {
            &mut renamed_oc
        } else {
            &mut latest
        };
        if metadata.is_file()
            && candidate
                .as_ref()
                .is_none_or(|current| current.file_name() < actual.file_name())
        {
            *candidate = Some(actual);
        }
    }
    if minimum.is_none() && wanted.eq_ignore_ascii_case("NeoGeo") && !neogeo_turbo_collision {
        return Ok(Some(reference.to_string()));
    }
    let Some(actual) = renamed_oc.or(latest) else {
        return Ok(None);
    };
    validate_native_choice(&actual)?;
    let selected =
        actual.strip_prefix(root).unwrap().to_str().ok_or_else(|| {
            DegaussError::unsupported("standard core", "filename is not valid UTF-8")
        })?;
    let selected = &selected[..selected.len() - 4];
    if mac_oc || mac_regular {
        let base = crate::systems::undated_core_stem(selected);
        if native_reference_selects(root, base, selected)? {
            return Ok(Some(base.to_string()));
        }
    }
    Ok(Some(selected.to_string()))
}

fn first_installed_family(system: &SystemConfig, root: &Path) -> Result<SystemConfig> {
    let families = system.core_family_configs();
    for family in &families {
        if core_variants::installed_standard(family, root)?.is_some() {
            return Ok(family.clone());
        }
        match core_variants::installed_ra(family, root) {
            Ok(Some(_)) | Err(_) => return Ok(family.clone()),
            Ok(None) => {}
        }
        if !nightlies(family, root)?.is_empty() {
            return Ok(family.clone());
        }
    }
    Ok(families
        .into_iter()
        .next()
        .expect("every system has its preferred core family"))
}

pub(crate) fn available_for_family(system: &SystemConfig, root: &Path) -> Result<Vec<CoreChoice>> {
    if system.rbf.is_empty() {
        return Ok(Vec::new());
    }
    let mut choices = Vec::new();
    if core_variants::installed_standard(system, root)?.is_some() {
        choices.push(CoreChoice {
            key: "standard".into(),
            label: "Standard".into(),
            available: true,
        });
    }
    match core_variants::installed_ra(system, root) {
        Ok(Some(_)) => choices.push(CoreChoice {
            key: "ra".into(),
            label: "RetroAchievements".into(),
            available: true,
        }),
        Ok(None) => {}
        Err(error) => choices.push(CoreChoice {
            key: "ra".into(),
            label: format!("RetroAchievements unavailable: {error}"),
            available: false,
        }),
    }
    choices.extend(nightlies(system, root)?);
    Ok(choices)
}

/// Installed versions for the first available compatible core family, plus a
/// labelled RA error when that installation is invalid. The UI adds Default;
/// no default is persisted.
pub fn available(system: &SystemConfig, root: &Path) -> Result<Vec<CoreChoice>> {
    if system.rbf.is_empty() {
        return Ok(Vec::new());
    }
    let family = first_installed_family(system, root)?;
    available_for_family(&family, root)
}

/// Explicit choices fail if missing. Default preserves the Standard/RA rule
/// and never silently selects an Unstable core, even if only one exists.
pub fn resolve(
    system: &SystemConfig,
    root: &Path,
    selected: Option<&str>,
    ra_first: bool,
) -> Result<EffectiveCore> {
    let Some(selected) = selected else {
        let mut core = core_variants::resolve(system, root, ra_first)?;
        if system
            .core_family_configs()
            .iter()
            .any(|family| family.rbf == core.rbf)
        {
            core.rbf = standard_reference(&core.rbf, root)?;
        }
        return Ok(core);
    };
    let missing = || {
        DegaussError::unsupported(
            "selected core version",
            format!("{selected} is not installed for {}", system.name),
        )
    };
    match selected {
        "standard" => {
            for family in system.core_family_configs() {
                if let Some(mut core) = core_variants::installed_standard(&family, root)? {
                    core.rbf = standard_reference(&core.rbf, root)?;
                    return Ok(core);
                }
            }
            Err(missing())
        }
        "ra" => {
            for family in system.core_family_configs() {
                if let Some(core) = core_variants::installed_ra(&family, root)? {
                    return Ok(core);
                }
            }
            Err(missing())
        }
        _ => {
            let path = Path::new(selected);
            if !path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("rbf"))
            {
                return Err(DegaussError::unsupported(
                    "selected core version",
                    format!("invalid Unstable choice {selected}"),
                ));
            }
            let Some(family) = system.core_family_configs().into_iter().find(|family| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| nightly_matches(core_stem(name), &family.rbf))
            }) else {
                return Err(DegaussError::unsupported(
                    "selected core version",
                    format!("invalid Unstable choice {selected}"),
                ));
            };
            if !nightly_meets_minimum(core_stem(selected), family.minimum_build.as_deref()) {
                return Err(missing());
            }
            let actual = root.join(path);
            match std::fs::metadata(&actual) {
                Ok(metadata) if metadata.is_file() => {}
                Ok(_) => return Err(missing()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(missing()),
                Err(error) => {
                    return Err(DegaussError::io("selected Unstable core", &actual, error))
                }
            }
            validate_native_choice(&actual)?;
            let mut core = core_variants::standard(&family);
            // Main appends/matches the extension itself. Keep the complete
            // dated/hash stem so the native lookup retains this exact build.
            core.rbf = selected[..selected.len() - 4].into();
            Ok(core)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("degauss-core-choices-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn system() -> SystemConfig {
        SystemConfig {
            preserve_rbf_stem: false,
            name: "NES".into(),
            path: "/games/NES".into(),
            extensions: vec!["nes".into()],
            rbf: "_Console/NES".into(),
            launch: Vec::new(),
            setname: Some("NES".into()),
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            skip_folders: Vec::new(),
            extra_paths: Vec::new(),
        }
    }

    fn write(root: &Path, path: &str, bytes: &[u8]) {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn minimum_build_keeps_qualifying_unstable_versions_for_pcxt_profiles() {
        let root = directory("pcxt-nightly-floor");
        let table = crate::systems::load_table(Path::new("assets/systems.toml")).unwrap();
        let config = crate::systems::FoundSystem {
            def: table.iter().find(|def| def.id == "PCjr").unwrap().clone(),
            paths: vec![root.join("games/PCjr")],
            logo_dir: None,
            menu_folder: None,
        }
        .to_config()
        .core_family_configs()
        .remove(1);
        let older = "_Unstable/PCXT_unstable_20261102_ffffffff.rbf";
        let current = "_Unstable/PCXT_unstable_20261103_12345678.rbf";
        let standard_name = "_Unstable/PCXT_20261104.rbf";
        for path in [older, current, standard_name] {
            write(&root, path, b"core");
        }
        let versions = nightlies(&config, &root).unwrap();
        assert!(!versions.iter().any(|v| v.key == older));
        assert!(versions.iter().any(|v| v.key == current));
        assert!(versions.iter().any(|v| v.key == standard_name));
        assert!(has_unstable_version(&config, &root).unwrap());
        assert!(
            resolve(&config, &root, Some(older), false).is_err(),
            "a saved selection must obey the same minimum as the chooser"
        );
        for selected in [current, standard_name] {
            assert_eq!(
                resolve(&config, &root, Some(selected), false).unwrap().rbf,
                selected.trim_end_matches(".rbf")
            );
        }
        let undated = "_Unstable/PCXT.rbf";
        write(&root, undated, b"core");
        assert!(resolve(&config, &root, Some(undated), false).is_err());
        let mut unrestricted = config.clone();
        unrestricted.minimum_build = None;
        assert_eq!(
            resolve(&unrestricted, &root, Some(older), false)
                .unwrap()
                .rbf,
            older.trim_end_matches(".rbf"),
            "families without a minimum keep their saved versions"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn regular_neogeo_stays_regular_with_user_relocated_turbo_profiles() {
        let root = directory("neogeo-regular");
        let mut neo = system();
        neo.name = "Neo Geo".into();
        neo.rbf = "_Console/NeoGeo".into();
        neo.setname = None;
        write(&root, "_Console/NeoGeo_20260920.rbf", b"regular");
        write(&root, "_Console/NeoGeo_Turbo_20250814.rbf", b"turbo");
        write(&root, "_Console/NeoGeo_TurboV2_20260927.rbf", b"turbo v2");
        for selected in [None, Some("standard")] {
            assert_eq!(
                resolve(&neo, &root, selected, false).unwrap().rbf,
                "_Console/NeoGeo_20260920"
            );
        }
        write(&root, "_Console/NeoGeo_20261013.rbf", b"regular update");
        assert_eq!(
            resolve(&neo, &root, None, false).unwrap().rbf,
            "_Console/NeoGeo_20261013"
        );
        neo.rbf = "_Console/NeoGeo_Turbo".into();
        assert_eq!(
            resolve(&neo, &root, Some("standard"), false).unwrap().rbf,
            neo.rbf
        );
        neo.rbf = "_Console/NeoGeo".into();
        std::fs::remove_file(root.join("_Console/NeoGeo_Turbo_20250814.rbf")).unwrap();
        std::fs::remove_file(root.join("_Console/NeoGeo_TurboV2_20260927.rbf")).unwrap();
        assert_eq!(
            resolve(&neo, &root, None, false).unwrap().rbf,
            neo.rbf,
            "without a collision, existing native favourites keep their released reference"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn regular_n64_uses_the_current_exact_build_without_selecting_turbo() {
        let root = directory("n64-regular");
        let mut n64 = system();
        n64.name = "Nintendo 64".into();
        n64.rbf = "_Console/N64".into();
        n64.setname = None;
        write(&root, "_Console/N64_20260726.rbf", b"regular");
        write(&root, "_Console/N64_80MHz_20250811.rbf", b"turbo");
        for selected in [None, Some("standard")] {
            assert_eq!(
                resolve(&n64, &root, selected, false).unwrap().rbf,
                "_Console/N64_20260726"
            );
        }
        write(
            &root,
            "_Console/N64_20261012_a1b2c3d_DB9.rbf",
            b"regular update",
        );
        assert_eq!(
            resolve(&n64, &root, None, false).unwrap().rbf,
            "_Console/N64_20261012_a1b2c3d_DB9"
        );
        n64.rbf = "_Console/N64_20260726".into();
        assert_eq!(
            resolve(&n64, &root, None, false).unwrap().rbf,
            n64.rbf,
            "an explicit dated reference stays pinned"
        );
        n64.rbf = "_Console/N64_80MHz".into();
        assert_eq!(
            resolve(&n64, &root, Some("standard"), false).unwrap().rbf,
            n64.rbf,
            "the explicit Turbo family remains Turbo"
        );
        n64.rbf = "_Console/N64".into();
        write(&root, "_RA_Cores/Cores/N64.rbf", b"RA");
        write(&root, "_RA_Cores/N64.mgl", br#"<mistergamedescription><rbf>_RA_Cores/Cores/N64</rbf><setname same_dir="1">RA_N64</setname></mistergamedescription>"#);
        assert_eq!(
            resolve(&n64, &root, Some("ra"), false).unwrap().rbf,
            "_RA_Cores/Cores/N64"
        );
        assert_eq!(
            resolve(&n64, &root, None, true).unwrap().rbf,
            "_RA_Cores/Cores/N64"
        );
        let nightly = "_Unstable/N64_unstable_20261012_a1b2.rbf";
        write(&root, nightly, b"nightly");
        assert_eq!(
            resolve(&n64, &root, Some(nightly), false).unwrap().rbf,
            nightly.strip_suffix(".rbf").unwrap()
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_undated_n64_build_must_not_silently_launch_a_shadowing_turbo_file() {
        let root = directory("n64-undated");
        write(&root, "_Console/N64.rbf", b"regular");
        write(&root, "_Console/N64_80MHz_20250811.rbf", b"turbo");
        let mut n64 = system();
        n64.rbf = "_Console/N64".into();
        assert!(resolve(&n64, &root, None, false)
            .unwrap_err()
            .to_string()
            .contains("shadows this build"));
        std::fs::remove_file(root.join("_Console/N64.rbf")).unwrap();
        assert!(resolve(&n64, &root, Some("standard"), false).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn choices_list_installed_standard_ra_and_distinct_matching_nightlies() {
        let root = directory("all");
        write(&root, "_Console/NES_20260901.rbf", b"fixture");
        write(&root, "_RA_Cores/Cores/NES.rbf", b"fixture");
        write(&root, "_RA_Cores/NES.mgl", br#"<mistergamedescription><rbf>_RA_Cores/Cores/NES</rbf><setname same_dir="1">RA_NES</setname></mistergamedescription>"#);
        for filename in [
            "NES_unstable_20260901_a1.rbf",
            "NES_unstable_20260902_b2.RBF",
            "NES_20260903.rbf",
            "NES_RF_20260901.rbf",
            "SNES_unstable_20260901_a1.rbf",
        ] {
            write(&root, &format!("_Unstable/{filename}"), b"fixture");
        }
        let choices = available(&system(), &root).unwrap();
        assert_eq!(choices.len(), 5);
        assert_eq!(choices[0].key, "standard");
        assert_eq!(choices[1].key, "ra");
        assert!(choices
            .iter()
            .all(|choice| !choice.key.contains("NES_RF") && !choice.key.contains("SNES")));
        let ra = resolve(&system(), &root, Some("ra"), false).unwrap();
        assert_eq!(ra.rbf, "_RA_Cores/Cores/NES");
        assert_eq!(
            ra.setname_xml.as_deref(),
            Some("<setname same_dir=\"1\">RA_NES</setname>")
        );
        for key in [
            "_Unstable/NES_unstable_20260901_a1.rbf",
            "_Unstable/NES_unstable_20260902_b2.RBF",
        ] {
            let chosen = resolve(&system(), &root, Some(key), false).unwrap();
            assert_eq!(chosen.rbf, &key[..key.len() - 4]);
            assert_eq!(
                chosen.setname_xml.as_deref(),
                Some("<setname>NES</setname>")
            );
        }
        assert_eq!(
            resolve(&system(), &root, None, false).unwrap().rbf,
            "_Console/NES"
        );
        assert_eq!(
            resolve(&system(), &root, None, true).unwrap().rbf,
            "_RA_Cores/Cores/NES"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nightly_only_system_requires_an_explicit_exact_choice() {
        let root = directory("nightly-only");
        let key = "_Unstable/nested/NES_unstable_20260901_ab12.rbf";
        write(&root, key, b"fixture");
        let choices = available(&system(), &root).unwrap();
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].key, key);
        assert!(resolve(&system(), &root, None, false).is_err());
        assert_eq!(
            resolve(&system(), &root, Some(key), false).unwrap().rbf,
            &key[..key.len() - 4]
        );
        assert!(resolve(&system(), &root, Some("standard"), false).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn removed_explicit_nightly_is_an_error_even_with_standard_installed() {
        let root = directory("missing-selected");
        let key = "_Unstable/NES_unstable_20260901_aa.rbf";
        write(&root, "_Console/NES.rbf", b"fixture");
        write(&root, key, b"fixture");
        assert!(resolve(&system(), &root, Some(key), false).is_ok());
        std::fs::remove_file(root.join(key)).unwrap();
        let error = resolve(&system(), &root, Some(key), false).unwrap_err();
        assert!(error.to_string().contains(key));
        assert!(
            is_unstable_reference(&system(), key),
            "removed favourite retains system identity"
        );
        assert!(resolve(&system(), &root, Some("ra"), false).is_err());
        assert_eq!(
            resolve(&system(), &root, Some("standard"), true)
                .unwrap()
                .rbf,
            "_Console/NES"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn arbitrary_prefixes_and_escaping_paths_are_not_core_versions() {
        let system = system();
        for reference in [
            "_Unstable/NES_RF.rbf",
            "_Unstable/NES_unstable_20260901_NOTHASH.rbf",
            "_Unstable/NES_unstable_2026_abc.rbf",
            "_Unstable/../NES.rbf",
            "/_Unstable/NES.rbf",
            "_Console/NES.rbf",
            "_Unstable/NES.mgl",
        ] {
            assert!(!is_unstable_reference(&system, reference), "{reference}");
        }
        assert!(is_unstable_reference(&system, "_Unstable/NES.rbf"));
        assert!(is_unstable_reference(&system, "_Unstable/NES"));
        assert!(is_unstable_reference(
            &system,
            "_Unstable/NES_unstable_20260901_ab12"
        ));
        assert!(is_unstable_reference(&system, "_Unstable/NES_20260901.rbf"));
        assert!(!nightly_matches("日本語", "_Console/NES"));
        assert_eq!(core_stem("日本語"), "日本語");
    }

    #[test]
    fn db9_unstable_names_match_only_the_exact_supported_shape() {
        assert!(nightly_matches(
            "NES_unstable_20260928_2315_a1b2c3d_DB9",
            "_Console/NES"
        ));
        for malformed in [
            "NES_unstable_20260928_a1b2c3d_DB9",
            "NES_unstable_20260928_2315_a1b2c3_DB9",
            "NES_unstable_20260928_2315_a1b2c3d_db9",
            "SNES_unstable_20260928_2315_a1b2c3d_DB9",
        ] {
            assert!(!nightly_matches(malformed, "_Console/NES"), "{malformed}");
        }
    }

    #[test]
    fn malformed_ra_choice_does_not_remove_a_valid_standard_alternative() {
        let root = directory("malformed-ra");
        write(&root, "_Console/NES.rbf", b"fixture");
        write(&root, "_RA_Cores/NES.mgl", b"malformed XML");
        let choices = available(&system(), &root).unwrap();
        assert_eq!(choices[0].key, "standard");
        assert_eq!(choices[1].key, "ra");
        assert!(choices[1].label.contains("unavailable"));
        assert!(resolve(&system(), &root, Some("standard"), true).is_ok());
        assert!(resolve(&system(), &root, Some("ra"), false).is_err());
        assert!(resolve(&system(), &root, None, false).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn malformed_preferred_ra_remains_visible_instead_of_selecting_legacy_family() {
        let root = directory("malformed-preferred-family");
        let mut system = system();
        system.rbf = "_Console/NGPC".into();
        system.setname = None;
        system.compatible_cores = vec![crate::config::CoreProfile {
            id: "jtngpc".into(),
            label: "JTNGPC (Legacy)".into(),
            rbf: "_Arcade/JTNGPC".into(),
            setname: Some("JTNGPC".into()),
            same_dir: false,
            launch: Vec::new(),
            minimum_build: None,
        }];
        write(&root, "_RA_Cores/NGPC.mgl", b"malformed XML");
        write(&root, "_Arcade/JTNGPC.rbf", b"fixture");

        let choices = available(&system, &root).unwrap();
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].key, "ra");
        assert!(choices[0].label.contains("unavailable"));
        assert!(resolve(&system, &root, None, false).is_err());
        assert!(resolve(&system, &root, Some("ra"), false).is_err());

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ra_only_system_remains_available_without_a_standard_binary() {
        let root = directory("ra-only");
        write(&root, "_RA_Cores/Cores/NES.rbf", b"fixture");
        write(&root, "_RA_Cores/NES.mgl", br#"<mistergamedescription><rbf>_RA_Cores/Cores/NES</rbf><setname same_dir="1">RA_NES</setname></mistergamedescription>"#);
        assert_eq!(available(&system(), &root).unwrap()[0].key, "ra");
        assert_eq!(
            resolve(&system(), &root, None, false).unwrap().rbf,
            "_RA_Cores/Cores/NES"
        );
        assert!(resolve(&system(), &root, Some("standard"), false).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn compatible_family_with_only_an_unstable_build_is_available() {
        let root = directory("compatible-unstable-only");
        let mut system = system();
        system.rbf = "_Console/NGPC".into();
        system.compatible_cores = vec![crate::config::CoreProfile {
            id: "jtngpc".into(),
            label: "JTNGPC (Legacy)".into(),
            rbf: "_Arcade/JTNGPC".into(),
            setname: Some("JTNGPC".into()),
            same_dir: false,
            launch: Vec::new(),
            minimum_build: None,
        }];
        let nightly = "_Unstable/JTNGPC_unstable_20260916_a1.rbf";
        write(&root, nightly, b"fixture");

        let choices = available(&system, &root).unwrap();
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].key, nightly);
        assert_eq!(
            resolve(&system, &root, Some(nightly), false).unwrap().rbf,
            nightly.trim_end_matches(".rbf")
        );

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn native_main_prefix_shadowing_is_reported_instead_of_loading_another_build() {
        let root = directory("native-shadow");
        let key = "_Unstable/NES_unstable_20260901_aa.rbf";
        write(&root, key, b"fixture");
        write(
            &root,
            "_Unstable/NES_unstable_20260901_aa_extra.rbf",
            b"fixture",
        );
        let error = resolve(&system(), &root, Some(key), false).unwrap_err();
        assert!(error.to_string().contains("shadows this build"));
        std::fs::remove_file(root.join("_Unstable/NES_unstable_20260901_aa_extra.rbf")).unwrap();
        assert_eq!(
            resolve(&system(), &root, Some(key), false).unwrap().rbf,
            "_Unstable/NES_unstable_20260901_aa"
        );
        assert!(
            resolve(
                &system(),
                &root,
                Some("_Unstable/NES_unstable_20260901_aa"),
                false
            )
            .is_err(),
            "saved choices require their exact .rbf filename"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
