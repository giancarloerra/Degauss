//! Runtime core selection. Installed launchers supply RA's set name and attributes;
//! no variant information is persisted in systems tables or catalog caches.
use crate::{
    config::SystemConfig,
    error::{DegaussError, Result},
};
use quick_xml::{events::Event, Reader};
use std::ops::Range;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct EffectiveCore {
    pub rbf: String,
    /// Complete XML element, including the installer's same_dir attribute.
    pub setname_xml: Option<String>,
}

#[derive(Debug)]
struct Element {
    range: Range<usize>,
    inner: Range<usize>,
    value: String,
    follows_media_build: bool,
}

const FOLLOW_MEDIA_BUILD: &str = "degauss-follow-core";

fn elements(text: &str, path: &Path) -> Result<(Element, Option<Element>)> {
    let mut reader = Reader::from_str(text);
    let mut depth = 0usize;
    let mut root_seen = false;
    let mut active: Option<(bool, usize, usize, bool)> = None;
    let mut rbf = None;
    let mut setname = None;
    let bad = |message: &str| DegaussError::malformed("core launcher", path, message.to_string());
    loop {
        let start = reader.buffer_position() as usize;
        match reader.read_event().map_err(|e| bad(&e.to_string()))? {
            Event::Start(e) => {
                if depth == 0 {
                    if root_seen
                        || !e
                            .name()
                            .as_ref()
                            .eq_ignore_ascii_case("mistergamedescription")
                    {
                        return Err(bad("expected a single mistergamedescription root"));
                    }
                    root_seen = true;
                }
                if active.is_some() {
                    return Err(bad("nested core or setname element"));
                }
                if e.name().as_ref().eq_ignore_ascii_case("rbf")
                    || e.name().as_ref().eq_ignore_ascii_case("setname")
                {
                    if depth != 1 {
                        return Err(bad("core and setname must be root children"));
                    }
                    let is_rbf = e.name().as_ref().eq_ignore_ascii_case("rbf");
                    let mut follows_media_build = false;
                    for attribute in e.attributes() {
                        let attribute = attribute.map_err(|e| bad(&e.to_string()))?;
                        if is_rbf && attribute.key.as_ref() == FOLLOW_MEDIA_BUILD {
                            follows_media_build = attribute.value.as_ref() == "1";
                        }
                    }
                    active = Some((
                        is_rbf,
                        start,
                        reader.buffer_position() as usize,
                        follows_media_build,
                    ));
                }
                depth += 1;
            }
            Event::End(_) => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| bad("unexpected closing element"))?;
                if let Some((is_rbf, begin, inner, follows_media_build)) = active.take() {
                    let value = quick_xml::escape::unescape(text[inner..start].trim())
                        .map_err(|e| bad(&e.to_string()))?
                        .into_owned();
                    if value.is_empty() {
                        return Err(bad("empty core or setname"));
                    }
                    let slot = if is_rbf { &mut rbf } else { &mut setname };
                    if slot.is_some() {
                        return Err(bad("duplicate core or setname"));
                    }
                    *slot = Some(Element {
                        range: begin..reader.buffer_position() as usize,
                        inner: inner..start,
                        value,
                        follows_media_build,
                    });
                }
            }
            Event::Empty(e)
                if e.name().as_ref().eq_ignore_ascii_case("rbf")
                    || e.name().as_ref().eq_ignore_ascii_case("setname") =>
            {
                return Err(bad("empty core or setname"))
            }
            Event::Empty(_) if active.is_some() => {
                return Err(bad("nested core or setname element"))
            }
            // Main accepts and ignores a DOCTYPE declaration. quick_xml does
            // not fetch external declarations; retaining it preserves native
            // custom MGLs without adding entity expansion or network access.
            Event::DocType(_) => {}
            Event::Eof => break,
            _ => {}
        }
    }
    if depth != 0 {
        return Err(bad("unclosed XML element"));
    }
    Ok((rbf.ok_or_else(|| bad("missing rbf element"))?, setname))
}

fn read_launcher(path: &Path) -> Result<String> {
    crate::favorites::read_mgl_text(path, "core launcher")
}

/// Validate one installer-provided RA launcher without scanning its folder.
/// The caller already owns the shallow menu walk and separately confirms the
/// referenced support core was found in `_RA_Cores/Cores` during that pass.
pub(crate) fn ra_launcher_identity(path: &Path) -> Result<String> {
    let text = read_launcher(path)?;
    let (rbf, setname) = elements(&text, path)?;
    let setname = setname.ok_or_else(|| {
        DegaussError::malformed("RA launcher", path, "missing setname".to_string())
    })?;
    let identity = setname.value.strip_prefix("RA_").ok_or_else(|| {
        DegaussError::malformed(
            "RA launcher",
            path,
            "setname must begin with RA_".to_string(),
        )
    })?;
    let reference = Path::new(&rbf.value);
    let parent = reference.parent().and_then(Path::to_str).unwrap_or("");
    let core = reference
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let launcher = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if !parent.eq_ignore_ascii_case("_RA_Cores/Cores")
        || !same_core_identity(core, identity)
        || !(launcher.eq_ignore_ascii_case(identity)
            || launcher.eq_ignore_ascii_case(&format!("RA_{identity}")))
    {
        return Err(DegaussError::malformed(
            "RA launcher",
            path,
            format!("launcher identity does not match core {core} and setname RA_{identity}"),
        ));
    }
    Ok(crate::systems::core_name(core))
}

/// Preserve the released core-presence comparison, including dated references
/// and punctuation aliases. The original configured reference is still emitted.
pub(crate) fn same_core_identity(left: &str, right: &str) -> bool {
    let normalize = |value: &str| {
        crate::systems::undated_core_stem(value)
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect::<String>()
    };
    normalize(left) == normalize(right)
}

/// The December 2026 overclocked build dropped the underscore. Neither
/// alias includes a date: a pinned MGL still refers to that exact build.
pub(crate) fn mac_ppc_oc(reference: &str) -> bool {
    reference.eq_ignore_ascii_case("_Computer/MacPPC7300_OC")
        || reference.eq_ignore_ascii_case("_Computer/MacPPC7300OC")
}

/// The undated 70 MHz reference can also match the old _OC build in Main.
pub(crate) fn mac_ppc_regular(reference: &str) -> bool {
    reference.eq_ignore_ascii_case("_Computer/MacPPC7300")
}

const ACORN_MEDIA_CORES: [(&str, &str); 2] = [
    ("AcornAtom", "AcornAtom_DualSDRAM"),
    ("AcornElectron", "AcornElectron_DualSDRAM"),
];
const SHARP_MZ_2500: (&str, &str) = ("SharpMZ2500", "SharpMZ2500_DualSDRAM");
const VIDEO_BRAIN: (&str, &str) = ("VideoBrain", "VideoBrain_DualSDRAM");
const ODYSSEY2_MEDIA_BUILD: &str = "20261202";

/// Resolve these undated families before checking their media build dates.
/// An explicitly dated reference stays fixed.
pub(crate) fn undated_media_core(stem: &str) -> bool {
    ["Svi328", "Laser310", "Lynx48", "PC8001", "MSX", "Odyssey2"]
        .iter()
        .any(|name| stem.eq_ignore_ascii_case(name))
        || ACORN_MEDIA_CORES
            .into_iter()
            .chain([SHARP_MZ_2500, VIDEO_BRAIN])
            .any(|(standard, dual)| {
                stem.eq_ignore_ascii_case(standard) || stem.eq_ignore_ascii_case(dual)
            })
}

fn acorn_media_family(stem: &str) -> Option<&'static str> {
    ACORN_MEDIA_CORES.into_iter().find_map(|(standard, dual)| {
        (crate::core_choices::nightly_matches(stem, standard)
            || crate::core_choices::nightly_matches(stem, dual))
        .then_some(standard)
    })
}

pub(crate) fn core_present(root: &Path, rbf: &str) -> Result<bool> {
    let reference = Path::new(rbf);
    if reference
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("rbf"))
    {
        return Err(DegaussError::unsupported("MGL core reference", "MiSTer Main requires an extensionless RBF reference; remove the trailing .rbf from the configured core"));
    }
    let folder = root.join(reference.parent().unwrap_or(Path::new("")));
    let wanted = reference.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let listing = match std::fs::read_dir(&folder) {
        Ok(listing) => listing,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(DegaussError::io("core directory", &folder, e)),
    };
    for entry in listing {
        let entry = entry.map_err(|e| DegaussError::io("core directory", &folder, e))?;
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("rbf"))
        {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if same_core_identity(stem, wanted) {
            let metadata =
                std::fs::metadata(&path).map_err(|e| DegaussError::io("core file", &path, e))?;
            if metadata.is_file() {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub(crate) fn standard(system: &SystemConfig) -> EffectiveCore {
    EffectiveCore {
        rbf: system.rbf.clone(),
        setname_xml: system.setname.as_ref().filter(|s| !s.is_empty()).map(|s| {
            format!(
                "<setname{}>{}</setname>",
                if system.same_dir {
                    " same_dir=\"1\""
                } else {
                    ""
                },
                quick_xml::escape::escape(s)
            )
        }),
    }
}

/// Resolve a standard family only when its declared build requirement is met.
pub(crate) fn installed_standard(
    system: &SystemConfig,
    root: &Path,
) -> Result<Option<EffectiveCore>> {
    if !core_present(root, &system.rbf)? {
        return Ok(None);
    }
    let mut core = standard(system);
    if let Some(minimum) = system.minimum_build.as_deref() {
        let Some(reference) =
            crate::core_choices::standard_reference_after(&system.rbf, root, Some(minimum))?
        else {
            return Ok(None);
        };
        core.rbf = reference;
    }
    Ok(Some(core))
}

/// Resolve the installer launcher for the configured RBF. Shared systems keep
/// their existing file index and extension rules, which select the hardware
/// mode. RA's attributed setname selects the Main profile and retains the
/// original core's game directory; it must not be synthesized from a system ID.
pub fn resolve(system: &SystemConfig, root: &Path, ra_first: bool) -> Result<EffectiveCore> {
    for family in system.core_family_configs() {
        if !ra_first {
            if let Some(core) = installed_standard(&family, root)? {
                return Ok(core);
            }
        }
        if let Some(core) = installed_ra(&family, root)? {
            return Ok(core);
        }
        if ra_first {
            if let Some(core) = installed_standard(&family, root)? {
                return Ok(core);
            }
        }
    }
    Err(DegaussError::unsupported(
        "core",
        format!(
            "no compatible Standard or RetroAchievements core is installed for {}",
            system.name
        ),
    ))
}

pub(crate) fn installed_ra(system: &SystemConfig, root: &Path) -> Result<Option<EffectiveCore>> {
    if crate::systems::dual_sdram_folder(&system.rbf) || system.minimum_build.is_some() {
        return Ok(None);
    }
    let basename = Path::new(&system.rbf)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let basename = crate::systems::undated_core_stem(basename);
    let identity = basename;
    let folder = root.join("_RA_Cores");
    let mut matches = Vec::new();
    match std::fs::read_dir(&folder) {
        Ok(listing) => {
            for entry in listing {
                let entry =
                    entry.map_err(|e| DegaussError::io("RA launcher directory", &folder, e))?;
                let path = entry.path();
                if path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("mgl"))
                    && path.file_stem().and_then(|s| s.to_str()).is_some_and(|s| {
                        s.eq_ignore_ascii_case(identity)
                            || s.eq_ignore_ascii_case(&format!("RA_{identity}"))
                    })
                {
                    matches.push(path);
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(DegaussError::io("RA launcher directory", &folder, e)),
    }
    if matches.len() > 1 {
        return Err(DegaussError::unsupported(
            "RA core",
            format!("multiple launchers match {identity}"),
        ));
    }
    if let Some(path) = matches.first() {
        let text = read_launcher(path)?;
        let (rbf, setname) = elements(&text, path)?;
        let expected_rbf = format!("_RA_Cores/Cores/{basename}");
        let set = setname
            .ok_or_else(|| DegaussError::malformed("RA launcher", path, "missing setname"))?;
        if !rbf.value.eq_ignore_ascii_case(&expected_rbf)
            || !set.value.eq_ignore_ascii_case(&format!("RA_{identity}"))
        {
            return Err(DegaussError::malformed(
                "RA launcher",
                path,
                format!("expected core {expected_rbf} and setname RA_{identity}"),
            ));
        }
        if !core_present(root, &rbf.value)? {
            return Err(DegaussError::unsupported(
                "RA core",
                format!(
                    "launcher {} names missing core {}",
                    path.display(),
                    rbf.value
                ),
            ));
        }
        return Ok(Some(EffectiveCore {
            rbf: rbf.value,
            setname_xml: Some(text[set.range].to_owned()),
        }));
    }
    if core_present(root, &format!("_RA_Cores/Cores/{basename}"))? {
        return Err(DegaussError::unsupported(
            "RA launcher",
            format!(
                "RA core {basename} is installed but its launcher is missing from {}",
                folder.display()
            ),
        ));
    }
    Ok(None)
}

fn preserve_setname_attributes(old: &str, new: &str, path: &Path) -> Result<String> {
    let bad = |e: String| DegaussError::malformed("core launcher", path, e);
    let mut new_reader = Reader::from_str(new);
    let Event::Start(new_tag) = new_reader.read_event().map_err(|e| bad(e.to_string()))? else {
        return Err(bad("invalid replacement setname".into()));
    };
    let keys: Vec<_> = new_tag
        .attributes()
        .map(|a| a.map(|a| a.key.as_ref().to_ascii_lowercase()))
        .collect::<std::result::Result<_, _>>()
        .map_err(|e| bad(e.to_string()))?;
    let mut old_reader = Reader::from_str(old);
    let Event::Start(old_tag) = old_reader.read_event().map_err(|e| bad(e.to_string()))? else {
        return Err(bad("invalid original setname".into()));
    };
    let mut additional = String::new();
    for attribute in old_tag.attributes() {
        let attribute = attribute.map_err(|e| bad(e.to_string()))?;
        let key = attribute.key.as_ref();
        if key.eq_ignore_ascii_case("same_dir") || keys.iter().any(|k| k.eq_ignore_ascii_case(key))
        {
            continue;
        }
        let start = key.as_ptr() as usize - old.as_ptr() as usize;
        let end =
            attribute.value.as_ptr() as usize - old.as_ptr() as usize + attribute.value.len() + 1;
        additional.push(' ');
        additional.push_str(&old[start..end]);
    }
    let mut result = new.to_owned();
    result.insert_str(1 + new_tag.name().as_ref().len(), &additional);
    Ok(result)
}

/// Adapt verified build- and variant-specific media slots.
/// Explicit secondary drives and all unrelated file actions stay untouched.
fn core_file_slot_patches(
    text: &str,
    path: &Path,
    core: &EffectiveCore,
    source_rbf: &str,
    target_reference: &str,
) -> Result<Vec<(Range<usize>, String)>> {
    let stem = Path::new(&core.rbf)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let (kind, from, wanted, extensions): (&str, &str, &str, &[&str]) =
        if core.rbf.eq_ignore_ascii_case("_RA_Cores/Cores/NES") {
            ("f", "1", "0", &["nes", "fds", "nsf"])
        } else if source_rbf.eq_ignore_ascii_case("_RA_Cores/Cores/NES")
            && (same_core_identity(stem, "NES")
                || crate::core_choices::nightly_matches(stem, "_Console/NES"))
        {
            ("f", "0", "1", &["nes", "fds", "nsf"])
        } else if same_core_identity(stem, "SharpMZ")
            || crate::core_choices::nightly_matches(stem, "_Computer/SharpMZ")
        {
            let lower = stem.to_ascii_lowercase();
            let date = crate::systems::core_build_date(stem).or_else(|| {
                lower
                    .rfind("_unstable_")
                    .and_then(|at| stem.get(at + 10..at + 18))
            });
            if date.is_some_and(|date| date >= "20261015") {
                ("f", "1", "2", &["mzf"])
            } else {
                // Undated custom builds retain the original direct-load profile.
                ("f", "2", "1", &["mzf"])
            }
        } else if same_core_identity(stem, "MSX")
            || crate::core_choices::nightly_matches(stem, "_Computer/MSX")
        {
            if crate::core_choices::nightly_meets_minimum(stem, Some("20261118")) {
                ("s", "1", "0", &["vhd"])
            } else {
                ("s", "0", "1", &["vhd"])
            }
        } else if same_core_identity(stem, "Odyssey2")
            || crate::core_choices::nightly_matches(stem, "_Console/Odyssey2")
        {
            // Generated XROM entries declare legacy F2 in the catalogue.
            // With the undated reference, Main uses F2 on the old core and
            // the only cartridge slot, FS1, on the unified core.
            let unified =
                crate::core_choices::nightly_meets_minimum(stem, Some(ODYSSEY2_MEDIA_BUILD));
            let source = Path::new(source_rbf)
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if unified && !target_reference.eq_ignore_ascii_case("_Console/Odyssey2") {
                ("f", "2", "1", &["rom"])
            } else if !unified
                && crate::core_choices::nightly_matches(source, "_Console/Odyssey2")
                && crate::core_choices::nightly_meets_minimum(source, Some(ODYSSEY2_MEDIA_BUILD))
            {
                // The newer core's BINROM selector treats ROM as XROM.
                // Translate only from a known unified build; an old or
                // undated explicit F1 still means normal cartridge mode.
                ("f", "1", "2", &["rom"])
            } else {
                return Ok(Vec::new());
            }
        } else if acorn_media_family(stem) == Some("AcornAtom") {
            ("s", "1", "0", &["vhd"])
        } else {
            return Ok(Vec::new());
        };
    let mut reader = Reader::from_str(text);
    let mut patches = Vec::new();
    let mut depth = 0usize;
    loop {
        let event = reader
            .read_event()
            .map_err(|error| DegaussError::malformed("core launcher", path, error.to_string()))?;
        let starts = matches!(&event, Event::Start(_));
        match event {
            Event::Start(tag) | Event::Empty(tag)
                if depth == 1 && tag.name().as_ref().eq_ignore_ascii_case("file") =>
            {
                let attributes = tag
                    .attributes()
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|error| {
                        DegaussError::malformed("core launcher", path, error.to_string())
                    })?;
                let get = |key: &str| {
                    attributes
                        .iter()
                        .find(|attribute| attribute.key.as_ref().eq_ignore_ascii_case(key))
                };
                let matches_media = get("path")
                    .map(|attribute| {
                        crate::favorites::main_path_value(attribute, path, "core launcher")
                    })
                    .transpose()?
                    .is_some_and(|value| {
                        Path::new(value.as_str())
                            .extension()
                            .is_some_and(|extension| {
                                extensions
                                    .iter()
                                    .any(|expected| extension.eq_ignore_ascii_case(expected))
                            })
                    });
                if matches_media
                    && get("type").is_some_and(|attribute| attribute.value.as_ref() == kind)
                {
                    if let Some(index) =
                        get("index").filter(|attribute| attribute.value.as_ref() == from)
                    {
                        let start = index.value.as_ptr() as usize - text.as_ptr() as usize;
                        patches.push((start..start + index.value.len(), wanted.into()));
                    }
                }
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::Eof => break,
            _ => {}
        }
        if starts {
            depth += 1;
        }
    }
    Ok(patches)
}

/// Replace the selected core/setname and its variant-specific media slots;
/// all unrelated XML remains byte-for-byte.
pub fn apply(text: &str, path: &Path, core: &EffectiveCore) -> Result<String> {
    apply_with_reference(text, path, core, &core.rbf)
}

/// A durable favourite keeps its core prefix while using the installed build's
/// loading profile. Ordinary handoffs use that build's exact reference too.
pub(crate) fn apply_with_reference(
    text: &str,
    path: &Path,
    core: &EffectiveCore,
    reference: &str,
) -> Result<String> {
    check_media_build(text, path, core)?;
    let (rbf, setname) = elements(text, path)?;
    let mut patches = vec![(
        rbf.inner.clone(),
        quick_xml::escape::escape(reference).into_owned(),
    )];
    match (setname, &core.setname_xml) {
        (Some(old), replacement) => {
            let replacement = match replacement {
                Some(new) => preserve_setname_attributes(&text[old.range.clone()], new, path)?,
                None => String::new(),
            };
            patches.push((old.range, replacement));
        }
        (None, Some(new)) => patches.push((rbf.range.end..rbf.range.end, format!("\n\t{new}"))),
        _ => {}
    }
    patches.extend(core_file_slot_patches(
        text, path, core, &rbf.value, reference,
    )?);
    patches.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut result = text.to_owned();
    for (range, replacement) in patches {
        result.replace_range(range, &replacement);
    }
    Ok(result)
}

/// Main ignores this optional attribute. Degauss uses it for generated
/// favourites that must name an exact file to avoid a native collision.
pub(crate) fn follow_media_build(text: &mut String, path: &Path) -> Result<()> {
    let (rbf, _) = elements(text, path)?;
    text.insert_str(
        rbf.inner.start - 1,
        &format!(r#" {FOLLOW_MEDIA_BUILD}="1""#),
    );
    Ok(())
}

/// Only known standard/RA references are eligible for conversion. Custom MGLs
/// remain direct launches, including launchers for unrelated cores or sets.
#[cfg(test)]
pub fn recognized_favorite(path: &Path, system: &SystemConfig) -> Result<bool> {
    Ok(favorite_family(path, system)?.is_some())
}

/// The declared source family supplies the media-slot meaning of a favourite.
pub(crate) fn favorite_family(path: &Path, system: &SystemConfig) -> Result<Option<SystemConfig>> {
    let text = read_launcher(path)?;
    let (rbf, setname) = elements(&text, path)?;
    let descriptor = crate::favorites::descriptor_reference(path, "favourite MGL")?;
    let game = descriptor.files.last().map(Path::new);
    Ok(system
        .core_family_configs()
        .into_iter()
        .find(|family| recognized_family(&rbf, setname.as_ref(), family, game)))
}

fn recognized_family(
    rbf: &Element,
    setname: Option<&Element>,
    system: &SystemConfig,
    game: Option<&Path>,
) -> bool {
    let configured_stem = Path::new(&system.rbf)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let base = crate::systems::undated_core_stem(configured_stem);
    let identity = base;
    let rule_match = game
        .and_then(|game| system.rule_for(game))
        .and_then(|rule| rule.rbf.as_deref())
        .is_some_and(|configured| {
            let configured = Path::new(configured)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            let actual = Path::new(&rbf.value)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            same_core_identity(configured, actual)
        });
    let generated_dated_media_core = rbf.follows_media_build
        && (undated_media_core(configured_stem) || mac_ppc_regular(&system.rbf))
        && Path::new(&rbf.value)
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|actual| {
                crate::systems::core_build_date(actual).is_some()
                    && crate::systems::undated_core_stem(actual).eq_ignore_ascii_case(base)
            })
        && Path::new(&rbf.value).parent() == Path::new(&system.rbf).parent();
    let standard_match = (rbf.value.eq_ignore_ascii_case(&system.rbf)
        || (mac_ppc_oc(&system.rbf) && mac_ppc_oc(&rbf.value))
        || generated_dated_media_core
        || rule_match
        || crate::core_choices::is_unstable_reference(system, &rbf.value))
        && match (
            &setname,
            system.setname.as_deref().filter(|s| !s.is_empty()),
        ) {
            (None, None) => true,
            (Some(actual), Some(expected)) => actual.value.eq_ignore_ascii_case(expected),
            _ => false,
        };
    let ra_match = rbf
        .value
        .eq_ignore_ascii_case(&format!("_RA_Cores/Cores/{base}"))
        && setname.is_some_and(|s| s.value.eq_ignore_ascii_case(&format!("RA_{identity}")));
    standard_match || ra_match
}

/// Avoid generating a temporary shortcut when its effective core is unchanged.
pub fn needs_conversion(path: &Path, core: &EffectiveCore) -> Result<bool> {
    let text = read_launcher(path)?;
    check_media_build(&text, path, core)?;
    let (rbf, setname) = elements(&text, path)?;
    if !rbf.value.eq_ignore_ascii_case(&core.rbf) {
        return Ok(true);
    }
    Ok(
        !core_file_slot_patches(&text, path, core, &rbf.value, &core.rbf)?.is_empty()
            || match (setname, &core.setname_xml) {
                (None, None) => false,
                (Some(old), Some(new)) => text[old.range] != *new,
                _ => true,
            },
    )
}

/// Check the selected build only for media added after a core's first release.
/// The same check applies to direct launches and persistent favourites.
pub(crate) fn check_computer_media_launcher(
    path: &Path,
    reference: &str,
    root: &Path,
) -> Result<()> {
    let stem = Path::new(reference)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if !["Svi328", "Laser310", "Lynx48", "PC8001", "MSX"]
        .iter()
        .any(|name| {
            same_core_identity(stem, name) || crate::core_choices::nightly_matches(stem, name)
        })
    {
        return Ok(());
    }
    let resolved = crate::core_choices::standard_reference_after(reference, root, None)?
        .ok_or_else(|| {
            DegaussError::unsupported("launcher core", format!("{reference} is not installed"))
        })?;
    check_media_build(
        &read_launcher(path)?,
        path,
        &EffectiveCore {
            rbf: resolved,
            setname_xml: None,
        },
    )
}

fn check_media_build(text: &str, path: &Path, core: &EffectiveCore) -> Result<()> {
    let stem = Path::new(&core.rbf)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let matches = |family| {
        same_core_identity(stem, family) || crate::core_choices::nightly_matches(stem, family)
    };
    let (name, requirements): (&str, &[(&str, &[&str])]) = if matches("TK2000") {
        ("TK2000", &[("20261107", &["ct2"])])
    } else if matches("Svi328") {
        ("SV-328", &[("20261117", &["dsk"])])
    } else if matches("Laser310") {
        ("Laser 310", &[("20261118", &["dsk", "cas", "wav"])])
    } else if matches("PC8001") {
        ("PC-8001", &[("20261118", &["cas"])])
    } else if matches("MSX") {
        ("unified MSX", &[("20261118", &["dsk", "rom", "cas"])])
    } else if matches("Odyssey2") {
        ("Odyssey2", &[(ODYSSEY2_MEDIA_BUILD, &["bas", "wav"])])
    } else if matches("Lynx48") {
        ("Camputers Lynx", &[("20261118", &["ldf", "tzx", "wav"])])
    } else if matches(SHARP_MZ_2500.0) || matches(SHARP_MZ_2500.1) {
        ("Sharp MZ-2500 / MZ-2520", &[("20261113", &["hdm"])])
    } else if matches(VIDEO_BRAIN.0) || matches(VIDEO_BRAIN.1) {
        ("VideoBrain", &[("20261113", &["vbc"])])
    } else {
        match acorn_media_family(stem) {
            Some("AcornAtom") => ("Acorn Atom", &[("20261111", &["uef", "csw"])]),
            Some("AcornElectron") => (
                "Acorn Electron",
                &[
                    ("20220211", &["uef"]),
                    ("20261111", &["cas", "rom", "adf", "adl"]),
                    ("20261114", &["adm", "ssd", "dsd"]),
                ],
            ),
            _ => return Ok(()),
        }
    };
    let too_old = |minimum| !crate::core_choices::nightly_meets_minimum(stem, Some(minimum));
    let before_second_svi_drive = name == "SV-328" && too_old("20261118");
    if !before_second_svi_drive && !requirements.iter().any(|&(minimum, _)| too_old(minimum)) {
        return Ok(());
    }
    let mut reader = Reader::from_str(text);
    loop {
        match reader
            .read_event()
            .map_err(|e| DegaussError::malformed("core launcher", path, e.to_string()))?
        {
            Event::Start(tag) | Event::Empty(tag)
                if tag.name().as_ref().eq_ignore_ascii_case("file") =>
            {
                let mut file = None;
                let mut file_transfer = false;
                let mut mount = false;
                let mut slot = None;
                for attr in tag.attributes() {
                    let attr = attr.map_err(|e| {
                        DegaussError::malformed("core launcher", path, e.to_string())
                    })?;
                    let key = attr.key.as_ref();
                    if key.eq_ignore_ascii_case("path") {
                        file = Some(attr);
                    } else if key.eq_ignore_ascii_case("type") {
                        file_transfer = attr.value.eq_ignore_ascii_case("f");
                        mount = attr.value.eq_ignore_ascii_case("s");
                    } else if key.eq_ignore_ascii_case("index") {
                        slot = attr.value.trim().parse::<u8>().ok();
                    }
                }
                let Some(file) = file else { continue };
                let value = crate::favorites::main_path_value(&file, path, "core launcher")?;
                let Some(extension) = Path::new(&value).extension().and_then(|ext| ext.to_str())
                else {
                    continue;
                };
                // Electron's .rom rule is for Plus 1 cartridges, not F0
                // firmware in an explicit launcher for an older build.
                if name == "Acorn Electron"
                    && extension.eq_ignore_ascii_case("rom")
                    && !(file_transfer && matches!(slot, Some(3 | 4)))
                {
                    continue;
                }
                for &(minimum, extensions) in requirements {
                    let minimum = if before_second_svi_drive && mount && slot == Some(1) {
                        "20261118"
                    } else {
                        minimum
                    };
                    if too_old(minimum)
                        && extensions
                            .iter()
                            .any(|ext| ext.eq_ignore_ascii_case(extension))
                    {
                        return Err(DegaussError::unsupported(
                            "core media",
                            format!(".{extension} requires a dated {name} build from {minimum} or later. Update the core."),
                        ));
                    }
                }
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

pub fn convert_favorite(path: &Path, core: &EffectiveCore) -> Result<String> {
    apply(&read_launcher(path)?, path, core)
}

#[cfg(test)]
mod tests {
    #[test]
    fn legacy_msx_rom_guard_does_not_inherit_the_electron_firmware_exception() {
        let check = |rbf: &str, file: &str, slot: u8| {
            super::check_media_build(
                &format!(
                    r#"<mistergamedescription><file type="f" index="{slot}" path="{file}"/></mistergamedescription>"#
                ),
                std::path::Path::new("Game.mgl"),
                &super::EffectiveCore {
                    rbf: rbf.into(),
                    setname_xml: None,
                },
            )
        };
        for old in [
            "_Computer/MSX_20260603",
            "_Unstable/MSX_unstable_20260603_abcd",
        ] {
            for slot in [0, 3, 4] {
                assert!(check(old, "Game.rom", slot)
                    .unwrap_err()
                    .to_string()
                    .contains("20261118"));
            }
        }
        assert!(check("_Computer/MSX_20261118", "Game.rom", 3).is_ok());
        assert!(check("_Computer/AcornElectron_20241111", "Firmware.rom", 0).is_ok());
        assert!(check("_Computer/AcornElectron_20241111", "Game.rom", 3).is_err());
    }
    #[test]
    fn sharp_mz_profiles_recognise_standard_and_unstable_build_dates() {
        let text = "<mistergamedescription><rbf>_Computer/SharpMZ</rbf><file type=\"f\" index=\"1\" path=\"Game &amp; One.mzf\"/><file type=\"f\" index=\"1\" path=\"Game & Two.mzf\"/><file type=\"s\" index=\"3\" path=\"Game.mzf\"/></mistergamedescription>";
        for (stem, index) in [
            ("SharpMZ_20261015", 2),
            ("SharpMZ_unstable_20261015_abcd", 2),
            ("SharpMZ_unstable_20261015_2315_a1b2c3d_DB9", 2),
            ("SharpMZ_unstable_20261012_abcd", 1),
            ("SharpMZ", 1),
        ] {
            let core = super::EffectiveCore {
                rbf: format!("_Unstable/{stem}"),
                setname_xml: None,
            };
            let changed = super::apply(text, std::path::Path::new("Game.mgl"), &core).unwrap();
            assert!(
                changed.contains(&format!("type=\"f\" index=\"{index}\"")),
                "{stem}: {changed}"
            );
            assert!(changed.contains("type=\"s\" index=\"3\""));
            assert_eq!(
                changed
                    .matches(&format!("type=\"f\" index=\"{index}\""))
                    .count(),
                2
            );
            assert!(changed.contains("path=\"Game & Two.mzf\""));
        }
    }

    #[test]
    fn sharp_mz_undated_core_restores_the_old_slot_for_a_newer_favourite() {
        let text = "<mistergamedescription><rbf>_Computer/SharpMZ</rbf><file type=\"f\" index=\"2\" path=\"Game.mzf\"/><file type=\"s\" index=\"2\" path=\"Disk.dsk\"/></mistergamedescription>";
        let core = super::EffectiveCore {
            rbf: "_Computer/SharpMZ".into(),
            setname_xml: None,
        };
        let changed = super::apply(text, std::path::Path::new("Game.mgl"), &core).unwrap();
        assert!(changed.contains("type=\"f\" index=\"1\" path=\"Game.mzf\""));
        assert!(changed.contains("type=\"s\" index=\"2\" path=\"Disk.dsk\""));
    }

    use super::*;
    use std::path::PathBuf;
    fn setup(name: &str) -> (PathBuf, SystemConfig) {
        let root = std::env::temp_dir().join(format!("degauss-ra-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(root.join("_Console")).unwrap();
        std::fs::create_dir_all(root.join("_RA_Cores/Cores")).unwrap();
        std::fs::create_dir_all(root.join("games/NES")).unwrap();
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "NES".into(),
            path: root.join("games/NES").to_string_lossy().into_owned(),
            extra_paths: vec![],
            extensions: vec!["nes".into()],
            rbf: "_Console/NES".into(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            skip_folders: vec![],
            launch: vec![crate::config::LaunchRule {
                extensions: vec!["nes".into()],
                rbf: None,
                delay: 1,
                kind: "f".into(),
                index: 1,
                companion_extensions: vec![],
                companion_index: None,
                reset_delay: None,
                reset_hold: None,
            }],
        };
        (root, system)
    }
    fn install_ra(root: &Path) {
        std::fs::write(root.join("_RA_Cores/Cores/NES.rbf"), b"test discovery only").unwrap();
        std::fs::write(root.join("_RA_Cores/NES.mgl"), "<mistergamedescription><rbf>_RA_Cores/Cores/NES</rbf><setname same_dir=\"1\">RA_NES</setname></mistergamedescription>").unwrap();
    }

    #[test]
    fn shipped_nes_media_use_the_selected_variants_rom_slot_without_rewriting_favourites() {
        let (root, _) = setup("nes-media-slots");
        install_ra(&root);
        std::fs::write(root.join("_Console/NES.rbf"), b"discovery fixture").unwrap();
        std::fs::create_dir_all(root.join("_Unstable")).unwrap();
        let nightly = "_Unstable/NES_unstable_20260810_137d52.rbf";
        std::fs::write(root.join(nightly), b"discovery fixture").unwrap();
        let variants = [("standard", "1"), ("ra", "0"), (nightly, "1")];

        // These are the real shipped profiles, not a synthetic NES slot-0 rule.
        // NES RA's observed FS,NESFDSNSF selector handles all three extensions.
        for (id, extension) in [("NES", "nes"), ("FDS", "fds"), ("NESMusic", "nsf")] {
            let def = crate::systems::load_table(Path::new("assets/systems.toml"))
                .unwrap()
                .into_iter()
                .find(|system| system.id == id)
                .unwrap();
            let system = crate::systems::FoundSystem {
                def,
                paths: vec![root.join("games/NES")],
                logo_dir: None,
                menu_folder: None,
            }
            .to_config();
            let game = root.join(format!("games/NES/Game.{extension}"));
            std::fs::write(&game, b"path fixture").unwrap();
            assert_eq!(system.rule_for(&game).unwrap().index, 1);

            for (source_number, (version, index)) in variants.iter().enumerate() {
                let plan = crate::launch::plan_with_choice(
                    &system,
                    &game,
                    &root.join("launch.mgl"),
                    &root,
                    false,
                    Some(version),
                )
                .unwrap();
                let selector = format!("type=\"f\" index=\"{index}\"");
                assert!(plan.mgl.contains(&selector), "{id}/{version}: {}", plan.mgl);
                let favourite = crate::launch::favorite_mgl_with_choice(
                    &system,
                    &game,
                    &root,
                    false,
                    Some(version),
                )
                .unwrap()
                .unwrap();
                assert!(favourite.contains(&selector));
                let path = root.join(format!("{id}-{source_number}.mgl"));
                std::fs::write(&path, &favourite).unwrap();
                for (target, target_index) in variants {
                    let converted = crate::launch::plan_with_choice(
                        &system,
                        &path,
                        &root.join("converted.mgl"),
                        &root,
                        false,
                        Some(target),
                    )
                    .unwrap();
                    let actual = if converted.mgl.is_empty() {
                        &favourite
                    } else {
                        &converted.mgl
                    };
                    assert!(
                        actual.contains(&format!("type=\"f\" index=\"{target_index}\"")),
                        "{id}/{version} -> {target}: {actual}"
                    );
                    assert_eq!(std::fs::read_to_string(&path).unwrap(), favourite);
                }
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn existing_nes_ra_favourites_repair_the_old_slot_even_without_a_core_change() {
        let (root, system) = setup("old-nes-ra-slot");
        install_ra(&root);
        let core = resolve(&system, &root, true).unwrap();
        let original = "<mistergamedescription><rbf>_RA_Cores/Cores/NES</rbf><setname same_dir=\"1\">RA_NES</setname><!-- keep --><file delay='2' type='f' index='1' path='Game &amp; One.NES' custom='keep'/><reset delay='3' hold='4'/></mistergamedescription>";
        let path = root.join("Old.mgl");
        std::fs::write(&path, original).unwrap();
        assert!(needs_conversion(&path, &core).unwrap());
        let repaired = convert_favorite(&path, &core).unwrap();
        assert_eq!(repaired, original.replace("index='1'", "index='0'"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        assert_eq!(apply(&repaired, &path, &core).unwrap(), repaired);
        let valid = root.join("Valid.mgl");
        std::fs::write(&valid, &repaired).unwrap();
        assert!(!needs_conversion(&valid, &core).unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nes_ra_slot_conversion_preserves_explicit_other_actions_and_standard_profiles() {
        let (root, system) = setup("nes-slot-boundary");
        install_ra(&root);
        let core = resolve(&system, &root, true).unwrap();
        let text = "<mistergamedescription><rbf>_Console/NES</rbf><file type='f' index='1' path='Game.nes'/><file type='f' index='2' path='Other.nes'/><file type='s' index='1' path='Disk.fds'/><file type='f' index='1' path='Other.bin'/><reset delay='3' hold='4'/></mistergamedescription>";
        let changed = apply(text, Path::new("Game.mgl"), &core).unwrap();
        assert!(changed.contains("type='f' index='0' path='Game.nes'"));
        let unchanged_actions = "<file type='f' index='2' path='Other.nes'/><file type='s' index='1' path='Disk.fds'/><file type='f' index='1' path='Other.bin'/><reset delay='3' hold='4'/>";
        assert!(changed.contains(unchanged_actions));
        let standard = super::standard(&system);
        assert_eq!(apply(text, Path::new("Game.mgl"), &standard).unwrap(), text);
        let custom = text.replace("index='1' path='Game.nes'", "index='0' path='Game.nes'");
        assert_eq!(
            apply(&custom, Path::new("Game.mgl"), &standard).unwrap(),
            custom,
            "An existing Standard/custom selector is not an RA-to-Standard conversion"
        );
        let other_core = EffectiveCore {
            rbf: "_RA_Cores/Cores/SNES".into(),
            setname_xml: None,
        };
        assert!(apply(text, Path::new("Game.mgl"), &other_core)
            .unwrap()
            .contains("type='f' index='1' path='Game.nes'"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn preference_and_missing_variant_matrix() {
        let (root, system) = setup("matrix");
        for ra_first in [false, true] {
            assert!(resolve(&system, &root, ra_first).is_err());
        }
        std::fs::write(
            root.join("_Console/NES_20260907.rbf"),
            b"test discovery only",
        )
        .unwrap();
        for ra_first in [false, true] {
            assert_eq!(resolve(&system, &root, ra_first).unwrap().rbf, system.rbf);
        }
        install_ra(&root);
        let favorite = crate::launch::favorite_mgl_with_preference(
            &system,
            &root.join("games/NES/Game.nes"),
            &root,
            true,
        )
        .unwrap()
        .unwrap();
        assert!(favorite.contains("<setname same_dir=\"1\">RA_NES</setname>"));
        assert_eq!(resolve(&system, &root, false).unwrap().rbf, system.rbf);
        assert_eq!(
            resolve(&system, &root, true)
                .unwrap()
                .setname_xml
                .as_deref(),
            Some("<setname same_dir=\"1\">RA_NES</setname>")
        );
        std::fs::remove_file(root.join("_Console/NES_20260907.rbf")).unwrap();
        for ra_first in [false, true] {
            assert_eq!(
                resolve(&system, &root, ra_first).unwrap().rbf,
                "_RA_Cores/Cores/NES"
            );
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn malformed_preferred_launcher_is_not_silently_replaced_with_standard() {
        let (root, system) = setup("malformed");
        install_ra(&root);
        std::fs::write(root.join("_Console/NES.rbf"), b"test discovery only").unwrap();
        std::fs::write(
            root.join("_RA_Cores/NES.mgl"),
            "<mistergamedescription><rbf>wrong</rbf></mistergamedescription>",
        )
        .unwrap();
        assert!(resolve(&system, &root, true).is_err());
        assert_eq!(resolve(&system, &root, false).unwrap().rbf, system.rbf);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn temporary_conversion_preserves_actions_and_original_favorite() {
        let (root, system) = setup("favorite");
        install_ra(&root);
        std::fs::write(root.join("games/NES/Game.nes"), b"test path only").unwrap();
        let original = "<mistergamedescription custom='yes'><rbf>_Console/NES</rbf><!-- keep --><file delay='2' type='f' index='1' path='Game.nes' custom='unchanged'/><reset delay='3' hold='4'/><unknown x='y'/></mistergamedescription>";
        let path = root.join("Favorite.mgl");
        std::fs::write(&path, original).unwrap();
        let plan = crate::launch::plan_with_preference(
            &system,
            &path,
            &root.join("temp.mgl"),
            &root,
            true,
        )
        .unwrap();
        assert!(plan
            .mgl
            .contains("<setname same_dir=\"1\">RA_NES</setname>"));
        assert!(plan.mgl.contains("<!-- keep -->"));
        assert!(plan
            .mgl
            .contains("custom='unchanged'/><reset delay='3' hold='4'/><unknown x='y'/>"));
        assert!(plan.mgl.contains(&format!(
            "path='{}'",
            root.join("games/NES/Game.nes").display()
        )));
        assert_eq!(std::fs::read_to_string(path).unwrap(), original);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn shared_core_uses_installer_identity_and_preserves_system_file_rules() {
        let (root, mut system) = setup("shared");
        install_ra(&root);
        system.setname = Some("FDS".into());
        assert_eq!(
            resolve(&system, &root, true)
                .unwrap()
                .setname_xml
                .as_deref(),
            Some("<setname same_dir=\"1\">RA_NES</setname>")
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_nightly_favorite_can_switch_back_without_rewriting_the_saved_file() {
        let (root, system) = setup("nightly-favorite");
        std::fs::write(root.join("_Console/NES.rbf"), b"discovery fixture").unwrap();
        std::fs::create_dir_all(root.join("_Unstable")).unwrap();
        let chosen = "_Unstable/NES_unstable_20260810_137d52.rbf";
        std::fs::write(root.join(chosen), b"discovery fixture").unwrap();
        let game = root.join("games/NES/Game.nes");
        std::fs::write(&game, b"path fixture").unwrap();
        let original =
            crate::launch::favorite_mgl_with_choice(&system, &game, &root, false, Some(chosen))
                .unwrap()
                .unwrap();
        let expected_rbf = "<rbf>_Unstable/NES_unstable_20260810_137d52</rbf>";
        assert!(original.contains(expected_rbf));
        assert!(!original.contains("137d52.rbf</rbf>"));
        let ordinary = crate::launch::plan_with_choice(
            &system,
            &game,
            &root.join("ordinary.mgl"),
            &root,
            false,
            Some(chosen),
        )
        .unwrap();
        assert!(ordinary.mgl.contains(expected_rbf));
        let definitions = crate::systems::parse_table(
            r#"
[[systems]]
name = "NES"
id = "NES"
folders = ["NES"]
rbf = "_Console/NES"
extensions = ["nes", "mgl"]
"#,
            Path::new("nightly Favorite fixture"),
        )
        .unwrap();
        let owners: Vec<_> = definitions
            .into_iter()
            .map(|def| crate::systems::FoundSystem {
                def,
                paths: vec![root.join("games/NES")],
                logo_dir: None,
                menu_folder: None,
            })
            .collect();
        let favorite = root.join("Nightly.mgl");
        std::fs::write(&favorite, &original).unwrap();
        let homes = crate::mgl::Homes::new(&[], &owners);
        let owner = || {
            let reference = crate::favorites::reference_of(&favorite, &homes).unwrap();
            crate::app::owner_of_favorite(&owners, &reference)
        };
        assert!(recognized_favorite(&favorite, &system).unwrap());
        assert_eq!(owner().as_deref(), Some("NES"));
        std::fs::remove_file(root.join(chosen)).unwrap();
        assert!(recognized_favorite(&favorite, &system).unwrap());
        assert_eq!(owner().as_deref(), Some("NES"));
        let plan = crate::launch::plan_with_choice(
            &system,
            &favorite,
            &root.join("temp.mgl"),
            &root,
            false,
            Some("standard"),
        )
        .unwrap();
        assert!(plan.mgl.contains("<rbf>_Console/NES</rbf>"));
        assert_eq!(std::fs::read_to_string(favorite).unwrap(), original);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn configured_dated_stems_and_released_punctuation_aliases_remain_present() {
        let (root, mut system) = setup("dated-config");
        std::fs::write(root.join("_Console/NES_20260823.rbf"), b"discovery fixture").unwrap();
        system.rbf = "_Console/NES_20260823".into();
        assert!(core_present(&root, &system.rbf).unwrap());
        assert_eq!(resolve(&system, &root, false).unwrap().rbf, system.rbf);
        install_ra(&root);
        assert_eq!(
            resolve(&system, &root, true).unwrap().rbf,
            "_RA_Cores/Cores/NES"
        );
        std::fs::write(
            root.join("_Console/NeoGeoPocket-Color.rbf"),
            b"discovery fixture",
        )
        .unwrap();
        assert!(core_present(&root, "_Console/NeoGeoPocketColor").unwrap());
        let invalid = core_present(&root, "_Console/NES_20260823.rbf")
            .unwrap_err()
            .to_string();
        assert!(invalid.contains("extensionless RBF reference"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_stable_db9_build_satisfies_the_plain_main_reference() {
        let (root, system) = setup("db9-standard");
        std::fs::write(
            root.join("_Console/NES_20260928_a1b2c3d_DB9.rbf"),
            b"discovery fixture",
        )
        .unwrap();
        assert!(core_present(&root, &system.rbf).unwrap());
        assert_eq!(resolve(&system, &root, false).unwrap().rbf, "_Console/NES");
        std::fs::write(root.join("_Console/NES.rbf"), b"stock fixture").unwrap();
        assert_eq!(
            resolve(&system, &root, false).unwrap().rbf,
            "_Console/NES",
            "Degauss leaves stock-versus-DB9 selection to MiSTer Main"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn native_doctype_mgl_keeps_direct_launch_and_declaration_during_conversion() {
        let (root, system) = setup("doctype");
        std::fs::write(root.join("_Console/NES.rbf"), b"discovery fixture").unwrap();
        let game = root.join("games/NES/Game.nes");
        std::fs::write(&game, b"path fixture").unwrap();
        let original = format!("<!DOCTYPE mistergamedescription>\n<mistergamedescription><rbf>_Console/NES</rbf><file delay=\"1\" type=\"f\" index=\"1\" path=\"{}\"/></mistergamedescription>", game.display());
        let favorite = root.join("Custom.mgl");
        std::fs::write(&favorite, &original).unwrap();
        let output = root.join("temp.mgl");
        let direct = crate::launch::plan_with_choice(
            &system,
            &favorite,
            &output,
            &root,
            false,
            Some("standard"),
        )
        .unwrap();
        assert!(direct.mgl.is_empty());
        assert_eq!(
            direct.command,
            format!("load_core {}\n", favorite.display())
        );
        install_ra(&root);
        let converted =
            crate::launch::plan_with_choice(&system, &favorite, &output, &root, false, Some("ra"))
                .unwrap();
        assert!(converted
            .mgl
            .starts_with("<!DOCTYPE mistergamedescription>\n"));
        assert!(converted.mgl.contains("<rbf>_RA_Cores/Cores/NES</rbf>"));
        assert_eq!(std::fs::read_to_string(favorite).unwrap(), original);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicate_or_unclosed_descriptors_are_rejected() {
        let path = Path::new("test.mgl");
        for text in [
            "<mistergamedescription><rbf>x</rbf><rbf>x</rbf></mistergamedescription>",
            "<mistergamedescription><rbf>x</rbf>",
        ] {
            assert!(elements(text, path).is_err());
        }
    }

    #[test]
    fn tk2000_tape_date_recognises_the_same_case_insensitive_nightlies_as_core_selection() {
        let tape = "<mistergamedescription><file type=\"f\" index=\"2\" path=\"Game.CT2\"/></mistergamedescription>";
        let disk = "<mistergamedescription><file type=\"s\" index=\"0\" path=\"Disk.dsk\"/></mistergamedescription>";
        for marker in ["unstable", "UNSTABLE", "Unstable"] {
            for date in ["20261106", "20261107", "20261108"] {
                let core = EffectiveCore {
                    rbf: format!("_Unstable/TK2000_{marker}_{date}_abcdef"),
                    setname_xml: None,
                };
                assert_eq!(
                    check_media_build(tape, Path::new("tape.mgl"), &core).is_ok(),
                    date >= "20261107",
                    "{}",
                    core.rbf
                );
                assert!(check_media_build(disk, Path::new("disk.mgl"), &core).is_ok());
            }
        }
    }
}
