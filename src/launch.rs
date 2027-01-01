//! Launching a game, the way MiSTer itself does it.
//!
//! There is no bespoke mechanism here. MiSTer's Main process polls a FIFO at
//! `/dev/MiSTer_cmd` and accepts `load_core <path>`; a path ending in `.mgl`
//! is parsed as a tiny XML "game description" naming the core and the file
//! to feed it. The community MGL packs all
//! launch exactly this way, which is why Degauss does too: no new
//! convention, no per-game files on disk.
//!
//! One MGL is written per launch and overwritten next time. It goes in the
//! system temp directory (tmpfs on a MiSTer) because Main re-executes itself
//! when a core loads and only needs the file to survive that moment.
//!
//! Facts encoded below, all read from MiSTer's own parser rather than
//! assumed:
//!
//! * `<file>` needs ALL of delay, type, index, path: an item missing any
//!   one of them is discarded silently, so a typo means "nothing happens"
//!   rather than an error. The builder therefore cannot construct a partial
//!   item.
//! * `type` is only `s` (mount as a drive/slot) or `f` (send as a file);
//!   anything else kills the item.
//! * `delay` is in whole seconds.
//! * `index` selects the core's own menu slot; the extension sub-index is
//!   computed by Main from the file extension and must not be encoded here.
//! * A path is passed through unchanged when it is absolute, but both
//!   production implementations prefix `../../../../..` to an absolute path,
//!   which resolves identically from any core home directory. Degauss
//!   matches the proven form.
//! * Every other path, `./x` and `../x` included, is joined to the core's
//!   home directory (`games/<setname>` or `games/<core>`), never to the
//!   folder the MGL sits in. Degauss reads such paths the same way, in
//!   `crate::mgl`, when it has to interpret an MGL rather than hand it over.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use sha1::{Digest, Sha1};

use crate::config::{LaunchRule, SystemConfig};
use crate::error::{DegaussError, Result};

/// Where Main listens for commands.
pub const CMD_FIFO: &str = "/dev/MiSTer_cmd";

/// Ask Degauss Main to use a native MiSTer mask for the Menu framebuffer.
pub fn set_display_mask(name: Option<&str>, fifo: &Path) -> Result<()> {
    let command = match name {
        Some(name) if crate::display_mask::valid_name(name) => format!("fb_mask {name}\n"),
        Some(_) => {
            return Err(DegaussError::unsupported(
                "display mask name",
                "use a plain mask file name".to_string(),
            ));
        }
        None => "fb_mask off\n".to_string(),
    };
    std::fs::write(fifo, command)
        .map_err(|error| DegaussError::io("setting display mask", fifo, error))
}

/// Shared game-launch signal read by Zaparoo Core.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const ACTIVE_GAME_FILE: &str = "/tmp/ACTIVEGAME";

const AMIGAVISION_2026_04_GAMES_BYTES: usize = 38_497;
const AMIGAVISION_2026_04_GAMES_SHA1: [u8; 20] = [
    0x7a, 0x84, 0x4c, 0x5b, 0xca, 0x31, 0xa6, 0xf6, 0xc4, 0x9f, 0x16, 0x2a, 0xd5, 0xe3, 0xdd, 0x5f,
    0x6b, 0x62, 0x01, 0xf6,
];
const AMIGAVISION_2026_04_LAUNCHES: &[u8] =
    include_bytes!("../assets/amigavision-2026-04-launches.txt");

/// One action inside an MGL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MglItem {
    pub delay: u8,
    /// 's' to mount, 'f' to load. Constrained at construction.
    pub kind: char,
    pub index: u8,
    /// Absolute path to the game file.
    pub path: String,
    /// A reset to perform after the file, for cores that need one before
    /// the game will start.
    pub reset: Option<(u8, Option<u8>)>,
}

impl MglItem {
    pub fn new(rule: &LaunchRule, absolute_path: &str) -> Result<Self> {
        let kind = match rule.kind.to_ascii_lowercase().as_str() {
            "s" => 's',
            "f" => 'f',
            other => {
                return Err(DegaussError::unsupported(
                    "MGL type",
                    format!(
                        "{other:?} is not one of \"s\" or \"f\"; MiSTer would discard the item"
                    ),
                ))
            }
        };
        if !absolute_path.starts_with('/') {
            return Err(DegaussError::unsupported(
                "MGL path",
                format!("{absolute_path:?} is not absolute"),
            ));
        }
        Ok(MglItem {
            delay: rule.delay,
            kind,
            index: rule.index,
            path: absolute_path.to_string(),
            reset: rule.reset_delay.map(|delay| (delay, rule.reset_hold)),
        })
    }
}

/// Escape a value for an XML attribute in double quotes.
fn escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Start an AmigaVision title.
///
/// AmigaVision keeps its whole library inside one hard disk image and picks
/// a game by NAME at boot: the name goes in a file the image reads on the
/// way up, and the core is then started against that image. So the MGL
/// carries no file at all, only the set name.
///
/// The boot file is the one thing Degauss writes outside its own folder,
/// and it is what AmigaVision itself expects to be written.
pub fn plan_amiga_vision(
    system: &SystemConfig,
    install: &Path,
    title: &str,
    mgl_path: &Path,
) -> Result<LaunchPlan> {
    // AmigaVision names the title in a boot file rather than passing a
    // path, so the MGL carries only the core and the set.
    let mgl = format!(
        "<mistergamedescription>\n\t<rbf>{}</rbf>\n\t<setname>{}</setname>\n</mistergamedescription>\n",
        escape_attr(&system.rbf),
        escape_attr(system.setname.as_deref().unwrap_or("Amiga"))
    );
    let mgl_path_str = mgl_path.to_str().ok_or_else(|| {
        DegaussError::unsupported(
            "mgl path",
            format!("{} is not valid UTF-8", mgl_path.display()),
        )
    })?;

    Ok(LaunchPlan {
        mgl,
        mgl_path: mgl_path.to_path_buf(),
        command: format!("load_core {mgl_path_str}\n"),
        boot_file: Some((
            install.join("shared").join("ags_boot"),
            amiga_vision_boot_title(install, title)?,
        )),
    })
}

/// Start an AmigaVision title after applying the same family and version
/// selections used by ordinary file launches.
#[allow(clippy::too_many_arguments)]
pub fn plan_amiga_vision_with_selections(
    system: &SystemConfig,
    install: &Path,
    title: &str,
    mgl_path: &Path,
    menu_root: &Path,
    ra_first: bool,
    selected_version: Option<&str>,
    selected_family: Option<&str>,
) -> Result<LaunchPlan> {
    let mut family = crate::launch_cores::resolve_for_version(
        system,
        menu_root,
        selected_family,
        selected_version,
        ra_first,
    )?;
    family.setname.get_or_insert_with(|| "Amiga".into());
    let mut plan = plan_amiga_vision(&family, install, title, mgl_path)?;
    let core = crate::core_choices::resolve(&family, menu_root, selected_version, ra_first)?;
    plan.mgl = crate::core_variants::apply(&plan.mgl, mgl_path, &core)?;
    Ok(plan)
}

/// A second file to mount beside this one, if the rule asks for one and the
/// folder holds it.
///
/// The first match in the folder wins, which is what MiSTer's own tooling
/// does. A game with two CDs needs its own shortcut either way.
fn companion_for(rule: &LaunchRule, game: &Path) -> Result<Option<PathBuf>> {
    if rule.companion_extensions.is_empty() {
        return Ok(None);
    }
    let accepts = |path: &Path| {
        path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            rule.companion_extensions
                .iter()
                .any(|x| x.eq_ignore_ascii_case(e))
        })
    };
    if let Some((archive, member)) = crate::zip::split_member_path(game) {
        let parent = Path::new(&member).parent().unwrap_or(Path::new(""));
        let mut found: Vec<_> = crate::zip::entries(&archive)?
            .into_iter()
            .filter(|entry| entry.name != member)
            .filter(|entry| Path::new(&entry.name).parent().unwrap_or(Path::new("")) == parent)
            .filter(|entry| accepts(Path::new(&entry.name)))
            .map(|entry| archive.join(entry.name))
            .collect();
        found.sort();
        return Ok(found.into_iter().next());
    }
    let Some(dir) = game.parent() else {
        return Ok(None);
    };
    // Preserve the established ordinary-folder behavior. Archive read errors
    // must propagate because a failed listing cannot establish no companion.
    let Ok(listing) = std::fs::read_dir(dir) else {
        return Ok(None);
    };
    let mut found: Vec<PathBuf> = listing
        .flatten()
        .map(|item| item.path())
        .filter(|path| path != game)
        .filter(|path| accepts(path))
        .collect();
    found.sort();
    Ok(found.into_iter().next())
}

fn media_companion(
    system: &SystemConfig,
    rule: &LaunchRule,
    game: &Path,
) -> Result<Option<PathBuf>> {
    if system.is_sc3000()
        && rule.index == 2
        && game
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("bit"))
    {
        let mut roots: Vec<_> = std::iter::once(&system.path)
            .chain(&system.extra_paths)
            .map(Path::new)
            .collect();
        roots.sort_by_key(|root| !game.starts_with(root));
        for root in roots {
            let basic = root.join("BASIC.rom");
            match std::fs::metadata(&basic) {
                Ok(meta) if meta.is_file() => return Ok(Some(basic)),
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    return Err(DegaussError::io(
                        "reading SC-3000 BASIC cartridge",
                        &basic,
                        e,
                    ))
                }
            }
        }
        return Err(DegaussError::unsupported("SC-3000 tape", "Put your BASIC cartridge in games/SC3000 as BASIC.rom, or use an MGL that mounts both the cartridge and tape."));
    }
    companion_for(rule, game)
}

/// Encode text back to ISO-8859-1, the way AmigaVision wrote it.
///
/// The listings are Latin-1 and are read by mapping each byte to the code
/// point of the same value, so this is the exact inverse. A character that
/// does not fit in a byte cannot have come from such a listing, and is an
/// error rather than something to mangle quietly: a title written wrong is
/// a game that will not start, with nothing on screen to say why.
fn latin1(text: &str) -> Result<Vec<u8>> {
    text.chars()
        .map(|c| {
            u8::try_from(c as u32).map_err(|_| {
                DegaussError::unsupported(
                    "AmigaVision title",
                    format!("{c:?} in {text:?} is not ISO-8859-1"),
                )
            })
        })
        .collect()
}

fn amiga_vision_lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split(|byte| *byte == b'\n').filter_map(|line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        (!line.is_empty()).then_some(line)
    })
}

fn amiga_vision_boot_title(install: &Path, title: &str) -> Result<Vec<u8>> {
    let mut original = latin1(title)?;
    let games_path = install.join("listings").join("games.txt");
    let Ok(metadata) = std::fs::metadata(&games_path) else {
        original.push(b'\n');
        return Ok(original);
    };
    if metadata.len() != AMIGAVISION_2026_04_GAMES_BYTES as u64 {
        original.push(b'\n');
        return Ok(original);
    }
    let Ok(games) = std::fs::read(&games_path) else {
        original.push(b'\n');
        return Ok(original);
    };
    if Sha1::digest(&games).as_slice() != AMIGAVISION_2026_04_GAMES_SHA1 {
        original.push(b'\n');
        return Ok(original);
    }

    let Some(index) = amiga_vision_lines(&games).position(|line| line == original) else {
        original.push(b'\n');
        return Ok(original);
    };
    let Some(mapped) = amiga_vision_lines(AMIGAVISION_2026_04_LAUNCHES).nth(index) else {
        return Err(DegaussError::malformed(
            "AmigaVision launch map",
            games_path,
            format!("missing entry {} for {title:?}", index + 1),
        ));
    };
    let Some((&kind, canonical)) = mapped.split_first() else {
        return Err(DegaussError::malformed(
            "AmigaVision launch map",
            games_path,
            format!("empty entry {} for {title:?}", index + 1),
        ));
    };
    let Some(canonical) = canonical.strip_prefix(b"\t") else {
        return Err(DegaussError::malformed(
            "AmigaVision launch map",
            games_path,
            format!("invalid entry {} for {title:?}", index + 1),
        ));
    };
    if kind == b'I' {
        return Err(DegaussError::unsupported(
            "AmigaVision direct launch",
            format!(
                "{title:?} is listed by AmigaVision under known issues and must be opened from the AmigaVision menu"
            ),
        ));
    }
    if kind != b'G' || canonical.is_empty() {
        return Err(DegaussError::malformed(
            "AmigaVision launch map",
            games_path,
            format!("invalid entry {} for {title:?}", index + 1),
        ));
    }

    let mut boot_title = canonical.to_vec();
    boot_title.push(b'\n');
    Ok(boot_title)
}

/// Build the MGL document. `rbf` is MiSTer's own core reference, e.g.
/// `_Computer/C64`, without extension or datecode: Main resolves it by
/// prefix so it survives core updates.
pub fn build_mgl(rbf: &str, setname: Option<&str>, items: &[MglItem]) -> Result<String> {
    // Main resolves a relative path against the MGL's own folder, and ours
    // sits in /tmp. Five steps up reaches the root from anywhere it could
    // be written.
    build_mgl_with(rbf, setname, items, "../../../../..")
}

/// As [`build_mgl`], choosing what a path is written relative to.
///
/// A favourite is written where MiSTer's own favourites script writes one,
/// several folders down the card, and that script writes absolute paths.
/// Ours are relative because they live in `/tmp`.
pub fn build_mgl_with(
    rbf: &str,
    setname: Option<&str>,
    items: &[MglItem],
    prefix: &str,
) -> Result<String> {
    if items.is_empty() {
        return Err(DegaussError::unsupported(
            "MGL",
            "no items to launch".to_string(),
        ));
    }
    // Main keeps at most six actions and drops the rest without a word.
    if items.len() > 6 {
        return Err(DegaussError::unsupported(
            "MGL",
            format!("{} items; MiSTer keeps only the first 6", items.len()),
        ));
    }

    let mut out = String::from("<mistergamedescription>\n");
    out.push_str(&format!("\t<rbf>{}</rbf>\n", escape_attr(rbf)));
    // One core can present itself as several systems, and the set name is
    // how it is told which. The Atari 7800 core runs 2600 games, the NES
    // core runs the Famicom Disk System, the Master System core runs the
    // Game Gear. Without this the core starts, and starts as the wrong
    // machine.
    if let Some(setname) = setname.filter(|name| !name.is_empty()) {
        out.push_str(&format!("\t<setname>{}</setname>\n", escape_attr(setname)));
    }
    for item in items {
        out.push_str(&format!(
            "\t<file delay=\"{}\" type=\"{}\" index=\"{}\" path=\"{}{}\"/>\n",
            item.delay,
            item.kind,
            item.index,
            prefix,
            escape_attr(&item.path)
        ));
        // MiSTer only keeps a reset action when it carries a delay; hold is
        // optional and defaults to a brief pulse.
        if let Some((delay, hold)) = item.reset {
            match hold {
                Some(hold) => {
                    out.push_str(&format!("\t<reset delay=\"{delay}\" hold=\"{hold}\"/>\n"))
                }
                None => out.push_str(&format!("\t<reset delay=\"{delay}\"/>\n")),
            }
        }
    }
    out.push_str("</mistergamedescription>\n");
    Ok(out)
}

/// What a launch would do, without doing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    pub mgl: String,
    pub mgl_path: std::path::PathBuf,
    pub command: String,
    /// A file that must be written before the core starts, and what goes in
    /// it. Used by AmigaVision, which chooses a game by name at boot.
    /// A file to write before the core starts, as BYTES rather than text.
    ///
    /// The encoding belongs to whoever is going to read it back, not to
    /// Rust. AmigaVision's boot file is ISO-8859-1 because its listings are,
    /// and writing UTF-8 there turns every accented title into one the
    /// Amiga side cannot match.
    pub boot_file: Option<(PathBuf, Vec<u8>)>,
}

/// Start one explicit launcher from the cached Cores catalogue.
///
/// The catalogue is populated only by the shallow menu-root discovery, but
/// the file is checked again at the final hand-over boundary: it can have
/// been removed after discovery, and an arbitrary path must never become a
/// core command merely because stale cache bytes named it.
pub fn plan_core(core: &Path, menu_root: &Path) -> Result<LaunchPlan> {
    plan_direct_launcher(core, menu_root, &["RBF", "MGL"])
}

/// Launch a locally installed item selected from Core Updates. Standard and
/// Unstable rows use RBFs, while RetroAchievements rows use their MGL
/// launchers. MRA remains accepted for settings written by the earlier
/// catalogue implementation.
pub fn plan_misterzine(item: &Path, menu_root: &Path) -> Result<LaunchPlan> {
    plan_direct_launcher(item, menu_root, &["RBF", "MGL", "MRA"])
}

fn plan_direct_launcher(core: &Path, menu_root: &Path, kinds: &[&str]) -> Result<LaunchPlan> {
    if !core.is_file() {
        return Err(DegaussError::unsupported(
            "core launch",
            format!("{} is no longer installed", core.display()),
        ));
    }
    let canonical_root = menu_root.canonicalize().map_err(|error| {
        DegaussError::io("checking the configured MiSTer menu", menu_root, error)
    })?;
    let canonical_core = core
        .canonicalize()
        .map_err(|error| DegaussError::io("checking the installed launcher", core, error))?;
    let relative = canonical_core.strip_prefix(&canonical_root).map_err(|_| {
        DegaussError::unsupported(
            "core launch",
            format!("{} is outside the configured MiSTer menu", core.display()),
        )
    })?;
    if relative.components().any(|component| {
        matches!(
            component,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    }) {
        return Err(DegaussError::unsupported(
            "core launch",
            format!("{} is outside the configured MiSTer menu", core.display()),
        ));
    }
    let supported = canonical_core
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            kinds
                .iter()
                .any(|kind| extension.eq_ignore_ascii_case(kind))
        });
    if !supported {
        return Err(DegaussError::unsupported(
            "core launch",
            format!(
                "{} is not an {} launcher",
                core.display(),
                kinds.join(" or ")
            ),
        ));
    }
    check_descriptor_core(&canonical_core, menu_root)?;
    let path = canonical_core.to_str().ok_or_else(|| {
        DegaussError::unsupported(
            "core launch",
            format!("{} is not valid UTF-8", canonical_core.display()),
        )
    })?;
    Ok(LaunchPlan {
        mgl: String::new(),
        mgl_path: PathBuf::new(),
        command: format!("load_core {path}\n"),
        boot_file: None,
    })
}

/// An MRA or MGL names its own core. Check that Main can find that core
/// before handing over the display and input devices.
fn check_descriptor_core(launcher: &Path, menu_root: &Path) -> Result<()> {
    let Some(extension) = launcher
        .extension()
        .and_then(|extension| extension.to_str())
    else {
        return Ok(());
    };
    let rbf = if extension.eq_ignore_ascii_case("mra") {
        crate::artwork_pack::xml_text(launcher, "rbf", &AtomicBool::new(false))?
    } else if extension.eq_ignore_ascii_case("mgl") {
        crate::favorites::descriptor_reference(launcher, "MGL launcher")?.rbf
    } else {
        None
    };
    if let Some(rbf) = rbf {
        let installed = if extension.eq_ignore_ascii_case("mra") {
            arcade_core_present(launcher, menu_root, &rbf)?
        } else {
            crate::core_variants::core_present(menu_root, &rbf)?
        };
        if !installed {
            return Err(DegaussError::unsupported(
                "launcher core",
                format!(
                    "{} requires {rbf}, which is not installed",
                    launcher.display()
                ),
            ));
        }
        if extension.eq_ignore_ascii_case("mgl") {
            crate::core_variants::check_computer_media_launcher(launcher, &rbf, menu_root)?;
        }
    }
    Ok(())
}

/// Main resolves an MRA's bare RBF name in its menu folder's cores directory,
/// accepting both the bare name and Arcade- prefixed versioned filenames.
fn arcade_core_present(launcher: &Path, menu_root: &Path, rbf: &str) -> Result<bool> {
    if Path::new(rbf).components().count() != 1 {
        return Ok(false);
    }
    let arcade_root = launcher
        .ancestors()
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with('_'))
        })
        .last()
        .unwrap_or(menu_root);
    let cores = arcade_root.join("cores");
    let entries = match std::fs::read_dir(&cores) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(DegaussError::io("Arcade cores directory", &cores, error)),
    };
    let prefixed = format!("Arcade-{rbf}");
    for entry in entries {
        let entry = entry.map_err(|error| DegaussError::io("Arcade core entry", &cores, error))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".rbf") {
            continue;
        }
        let matches = [rbf, prefixed.as_str()].iter().any(|wanted| {
            name.get(..wanted.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(wanted))
                && matches!(name.as_bytes().get(wanted.len()), Some(b'.' | b'_'))
        });
        if matches && entry.path().is_file() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn plan_self_describing(
    system: &SystemConfig,
    game: &Path,
    mgl_path: &Path,
    menu_root: &Path,
) -> Result<LaunchPlan> {
    check_descriptor_core(game, menu_root)?;
    plan(system, game, mgl_path)
}

/// The element a favourite carries when the thing it points at is not a
/// file.
///
/// AmigaVision keeps its library inside one disk image and chooses a title
/// by writing its name into a boot file before the core starts. An MGL has
/// no way to say "write this first", so a favourite for one cannot be an
/// ordinary MGL naming a path: there is no path.
///
/// What it can be is an ordinary MGL that starts AmigaVision, carrying the
/// title in an element Main does not know. Main's MGL parser walks tags it
/// recognises and ignores the rest, so this is a valid MGL everywhere: the
/// stock menu starts AmigaVision at its own menu, and Degauss starts it at
/// the title. Nothing else in the favourites folder needs this, and
/// nothing else uses it.
pub const DEGAUSS_TAG: &str = "degauss";

/// Build the favourite for an AmigaVision title.
pub fn favorite_mgl_amiga(system: &SystemConfig, install: &Path, title: &str) -> Result<String> {
    let install = install.to_str().ok_or_else(|| {
        DegaussError::unsupported(
            "install path",
            format!("{} is not valid UTF-8", install.display()),
        )
    })?;
    Ok(format!(
        "<mistergamedescription>\n\t<rbf>{}</rbf>\n\t<setname>{}</setname>\n\t\
         <{DEGAUSS_TAG} kind=\"amigavision\" install=\"{}\" title=\"{}\"/>\n\
         </mistergamedescription>\n",
        escape_attr(&system.rbf),
        escape_attr(system.setname.as_deref().unwrap_or("Amiga")),
        escape_attr(install),
        escape_attr(title)
    ))
}

/// Build an AmigaVision favourite with the effective family and version
/// embedded for MiSTer's native Favourites menu.
pub fn favorite_mgl_amiga_with_selections(
    system: &SystemConfig,
    install: &Path,
    title: &str,
    menu_root: &Path,
    ra_first: bool,
    selected_version: Option<&str>,
    selected_family: Option<&str>,
) -> Result<String> {
    let mut family = crate::launch_cores::resolve_for_version(
        system,
        menu_root,
        selected_family,
        selected_version,
        ra_first,
    )?;
    family.setname.get_or_insert_with(|| "Amiga".into());
    let text = favorite_mgl_amiga(&family, install, title)?;
    let core = crate::core_choices::resolve(&family, menu_root, selected_version, ra_first)?;
    crate::core_variants::apply(&text, install, &core)
}

/// The AmigaVision title an MGL carries, where it carries one.
pub fn amiga_marker(mgl: &Path) -> Option<(PathBuf, String)> {
    let text = crate::favorites::read_mgl_text(mgl, "AmigaVision MGL marker").ok()?;
    let at = text.find(&format!("<{DEGAUSS_TAG} "))?;
    let rest = &text[at..];
    let install = attribute(rest, "install")?;
    let title = attribute(rest, "title")?;
    Some((PathBuf::from(install), title))
}

/// One attribute out of an element, with the escapes it was written with
/// put back.
fn attribute(text: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let at = text.find(&needle)? + needle.len();
    let end = text[at..].find('"')? + at;
    Some(unescape_attr(&text[at..end]))
}

fn unescape_attr(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The MGL a favourite carries, in the form MiSTer's own favourites script
/// writes: an absolute path rather than one relative to `/tmp`.
///
/// [`None`] where a favourite is a link rather than a file: an `.mra`
/// already names its core and its set, so the script links to it and so do
/// we, and a copy would go stale the day the original is updated.
pub fn favorite_mgl(system: &SystemConfig, game: &Path) -> Result<Option<String>> {
    if let Some(extension) = game.extension().and_then(|e| e.to_str()) {
        if matches!(
            extension.to_ascii_lowercase().as_str(),
            "mra" | "mgl" | "rbf"
        ) {
            return Ok(None);
        }
    }
    validate_svi_disk(system, game)?;
    let rule = rule_for(system, game)?;
    let absolute = game.to_str().ok_or_else(|| {
        DegaussError::unsupported(
            "game path",
            format!("{} is not valid UTF-8", game.display()),
        )
    })?;
    let mut items = Vec::new();
    if let Some(companion) = media_companion(system, rule, game)? {
        if let Some(path) = companion.to_str() {
            let mut extra = MglItem::new(rule, path)?;
            extra.index = rule.companion_index.unwrap_or(rule.index);
            extra.reset = None;
            items.push(extra);
        }
    }
    items.push(MglItem::new(rule, absolute)?);
    build_mgl_with(
        rule.rbf.as_deref().unwrap_or(&system.rbf),
        system.setname.as_deref(),
        &items,
        "",
    )
    .map(Some)
}

/// The rule that starts this file: the one the system declares for its
/// extension, or, in a Neo Geo ROM-set system, the `.neo` rule for any
/// file no rule covers, since Main hands whatever fills the Neo Geo file
/// slot to its ROM-set loader. In every other system a file without a
/// rule is refused rather than guessed at.
fn mac_img_roles<'a>(
    system: &'a SystemConfig,
    game: &Path,
) -> Option<(&'a LaunchRule, &'a LaunchRule)> {
    let core = crate::systems::undated_core_stem(&system.rbf);
    if (core.eq_ignore_ascii_case("_Computer/MacIIci")
        || core.eq_ignore_ascii_case("_Computer/MacSE30"))
        && game
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("img"))
    {
        let floppy = system.rule_for(game)?;
        if floppy.index != 0 || !floppy.kind.eq_ignore_ascii_case("s") || floppy.rbf.is_some() {
            return None;
        }
        let scsi = system.launch.iter().find(|r| {
            r.index == 2
                && r.kind.eq_ignore_ascii_case("s")
                && r.rbf.is_none()
                && r.extensions.iter().any(|e| e.eq_ignore_ascii_case("img"))
        })?;
        return Some((floppy, scsi));
    }
    None
}
fn rule_for<'a>(system: &'a SystemConfig, game: &Path) -> Result<&'a LaunchRule> {
    if let Some((floppy, scsi)) = mac_img_roles(system, game) {
        return Ok(if mac_floppy_image(game)? {
            floppy
        } else {
            scsi
        });
    }
    if let Some(ext) = apple_disk_extension(system, game) {
        return apple_disk_rule(system, game, ext, false);
    }
    system
        .rule_for(game)
        .or_else(|| crate::neogeo::romset_rule(system))
        .ok_or_else(|| {
            DegaussError::unsupported(
                "launch rule",
                format!(
                    "no [[systems.launch]] rule covers {:?} in system {}",
                    game.extension().and_then(|e| e.to_str()).unwrap_or(""),
                    system.name
                ),
            )
        })
}

pub(crate) fn msx1_extra_rule<'a>(
    system: &'a SystemConfig,
    game: &Path,
) -> Option<&'a crate::config::LaunchRule> {
    let ext = game.extension()?.to_str()?;
    if !crate::systems::undated_core_stem(&system.rbf).eq_ignore_ascii_case("_Computer/MSX1")
        || !(ext.eq_ignore_ascii_case("cas") || ext.eq_ignore_ascii_case("vhd"))
        || system.rule_for(game).is_some()
    {
        return None;
    }
    system
        .compatible_cores
        .iter()
        .find(|p| p.id == "unified-msx")?
        .launch
        .iter()
        .find(|r| r.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext)))
}

fn msx1_extra_family(
    system: &SystemConfig,
    game: &Path,
    root: &Path,
    choice: Option<&str>,
    version: Option<&str>,
    ra: bool,
) -> Result<Option<SystemConfig>> {
    if msx1_extra_rule(system, game).is_none() {
        return Ok(None);
    }
    if choice.is_some_and(|c| c != "unified-msx") {
        return Err(DegaussError::unsupported(
            "MSX1 media",
            "This format needs the unified MSX profile.",
        ));
    }
    let family =
        crate::launch_cores::resolve_for_version(system, root, Some("unified-msx"), version, ra)?;
    if family.rule_for(game).is_none() {
        return Err(DegaussError::unsupported(
            "MSX1 media",
            "No unified profile rule for this format.",
        ));
    }
    Ok(Some(family))
}

/// Read disk headers only for the shipped drive combinations, in declared
/// order. Custom slots, alternate cores and single-drive rules take priority.
fn apple_disk_extension<'a>(system: &SystemConfig, path: &'a Path) -> Option<&'a str> {
    let core = crate::systems::undated_core_stem(&system.rbf);
    let ext = path.extension()?.to_str()?;
    let slots: &[u8] = if core.eq_ignore_ascii_case("_Computer/Apple-Lisa")
        && (ext.eq_ignore_ascii_case("img") || ext.eq_ignore_ascii_case("image"))
    {
        &[0, 1]
    } else if core.eq_ignore_ascii_case("_Computer/Apple-IIgs") {
        if ext.eq_ignore_ascii_case("po") || ext.eq_ignore_ascii_case("2mg") {
            &[0, 2, 3]
        } else if ext.eq_ignore_ascii_case("dsk") {
            &[3, 2]
        } else if ext.eq_ignore_ascii_case("woz") {
            &[2, 3]
        } else {
            return None;
        }
    } else {
        return None;
    };
    let mut candidates = system
        .launch
        .iter()
        .filter(|r| r.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext)));
    for &slot in slots {
        let rule = candidates.next()?;
        if rule.index != slot || !rule.kind.eq_ignore_ascii_case("s") || rule.rbf.is_some() {
            return None;
        }
    }
    candidates.next().is_none().then_some(ext)
}

// Only the selected profile can decide what fits its drives. The shipped
// Apple combinations above have no per-format core to take precedence.
fn apple_disk_needs_profile(system: &SystemConfig, game: &Path) -> bool {
    !system.compatible_cores.is_empty() && apple_disk_extension(system, game).is_some()
}

fn apple_disk_rule<'a>(
    system: &'a SystemConfig,
    path: &Path,
    ext: &str,
    keep_smartport: bool,
) -> Result<&'a LaunchRule> {
    let (size, head) = disk_header::<128>(path)?;
    let slot = if crate::systems::undated_core_stem(&system.rbf)
        .eq_ignore_ascii_case("_Computer/Apple-Lisa")
    {
        // Raw, untagged and tagged Disk Copy 4.2 sizes, including padded Twiggy.
        match size {
            409600 | 409684 | 419284 | 819200 | 819284 | 838484 | 871424 | 871508 | 891932
            | 892928 => 1,
            _ if size > 0 && size % 532 == 0 && size / 532 <= 16_777_214 => 0,
            _ => {
                return Err(DegaussError::unsupported(
                    "Lisa image",
                    "expected a Sony or Twiggy floppy or a 532-byte-block ProFile disk",
                ))
            }
        }
    } else {
        iigs_slot(&head, size, ext, keep_smartport)?
    };
    system
        .launch
        .iter()
        .find(|rule| {
            rule.index == slot
                && rule.rbf.is_none()
                && rule.kind.eq_ignore_ascii_case("s")
                && rule.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext))
        })
        .ok_or_else(|| {
            DegaussError::unsupported("Apple disk", format!("no S{slot} rule for .{ext}"))
        })
}

// Match Main’s 128-byte IIgs format probe, including 2IMG lengths given as blocks.
fn iigs_slot(head: &[u8; 128], size: u64, ext: &str, keep_smartport: bool) -> Result<u8> {
    let le = |i: usize| u32::from_le_bytes(head[i..i + 4].try_into().unwrap()) as u64;
    let bad = || {
        DegaussError::unsupported(
            "Apple IIGS image",
            "unrecognised disk layout for this drive",
        )
    };
    if head.starts_with(b"WOZ1") || head.starts_with(b"WOZ2") {
        let mut at = 12;
        while at + 8 <= head.len() && (at + 8) as u64 <= size {
            let len = le(at + 4);
            if len > size - (at + 8) as u64 {
                return Err(bad());
            }
            if &head[at..at + 4] == b"INFO" && len >= 2 {
                return match head.get(at + 9) {
                    Some(1) => Ok(3),
                    Some(2) => Ok(2),
                    _ => Err(bad()),
                };
            }
            if len > head.len() as u64 {
                break;
            }
            at += 8 + len as usize;
        }
        return Err(bad());
    }
    if ext.eq_ignore_ascii_case("woz") {
        return Err(bad());
    }
    let data = if head.starts_with(b"2IMG") {
        let bytes = if le(28) == 0 { le(20) * 512 } else { le(28) };
        if head[8..10] != [64, 0] || le(24) < 64 || le(24) + bytes > size {
            return Err(bad());
        }
        match (le(12), bytes) {
            (2, 232960) | (0, 143360) => return Ok(3),
            // Main exposes the declared payload, even for a partial last
            // SmartPort block. Never count trailing 2MG metadata as disk data.
            (1, length) if !length.is_multiple_of(512) && !ext.eq_ignore_ascii_case("dsk") => {
                return Ok(0)
            }
            (1, length) => length,
            _ => return Err(bad()),
        }
    } else {
        let dc_len = u32::from_be_bytes(head[64..68].try_into().unwrap()) as u64;
        let tags = u32::from_be_bytes(head[68..72].try_into().unwrap()) as u64;
        if head[0] <= 63
            && head[82..84] == [1, 0]
            && dc_len != 0
            && dc_len.is_multiple_of(512)
            && tags.is_multiple_of(12)
            && dc_len + tags + 84 == size
        {
            dc_len
        } else {
            size
        }
    };
    match data {
        // Raw ProDOS and format-1 2MG disks can also be explicitly mounted
        // on SmartPort. WOZ, DOS-order and NIB containers returned above.
        143360 | 819200 if keep_smartport => Ok(0),
        819200 => Ok(2),
        143360 => Ok(3),
        // 455 ProDOS blocks have the same length as a NIB floppy. NIB
        // files use their own rule; 2MG format 2 was handled above.
        232960 if ext.eq_ignore_ascii_case("dsk") => Ok(3),
        length if length > 0 && length % 512 == 0 && !ext.eq_ignore_ascii_case("dsk") => Ok(0),
        _ => Err(bad()),
    }
}

/// Read only the drive-identification bytes. Keep the same ZIP handling as Mac IIci.
fn disk_header<const N: usize>(path: &Path) -> Result<(u64, [u8; N])> {
    use std::io::Read;
    let mut h = [0u8; N];
    let size = if let Some((archive, _)) = crate::zip::split_member_path(path) {
        let entry = crate::zip::validate_member_for_launch(path)?;
        // A partitioned hard disk can have exactly the size of a raw floppy.
        // Read the same small header as an unpacked file, never extract the disk.
        use std::process::{Command, Stdio};
        let mut child = Command::new("unzip")
            .arg("-p")
            .arg(&archive)
            .arg(crate::misterzine::literal_unzip_member_pattern(&entry.name))
            .env_remove("UNZIP")
            .env_remove("UNZIPOPT")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| DegaussError::io("opening zipped disk header", path, e))?;
        let read = child
            .stdout
            .take()
            .expect("piped stdout")
            .read_exact(&mut h);
        let _ = child.kill();
        child
            .wait()
            .map_err(|e| DegaussError::io("closing zipped disk header", path, e))?;
        read.map_err(|e| DegaussError::io("reading zipped disk header", path, e))?;
        entry.size
    } else {
        let mut f = std::fs::File::open(path)
            .map_err(|e| DegaussError::io("opening disk image", path, e))?;
        let size = f
            .metadata()
            .map_err(|e| DegaussError::io("reading disk image size", path, e))?
            .len();
        if size >= N as u64 {
            f.read_exact(&mut h)
                .map_err(|e| DegaussError::io("reading disk image header", path, e))?;
        }
        size
    };
    Ok((size, h))
}

fn mac_floppy_image(path: &Path) -> Result<bool> {
    // se30_flp_loader supports four raw sizes and an 84-byte DiskCopy 4.2
    // header. Plain hard-disk images may share the .img extension.
    const RAW: [u64; 4] = [409600, 819200, 737280, 1474560];
    let (size, h) = disk_header::<84>(path)?;
    if size < 84 {
        return Err(DegaussError::unsupported(
            "Macintosh disk image",
            "too short for a floppy or hard disk",
        ));
    }
    if h.starts_with(b"ER") {
        return Ok(false);
    }
    if (1..=63).contains(&h[0]) && h[82..84] == [1, 0] {
        let data = u32::from_be_bytes(h[64..68].try_into().unwrap()) as u64;
        return Ok(matches!(
            (data, h[80]),
            (409600 | 819200, 0 | 1) | (737280 | 1474560, 2 | 3)
        ) && size >= 84 + data);
    }
    Ok(RAW.contains(&size))
}

/// MiSTer Main reads status from the setname's CFG, while same_dir keeps
/// the FM-7 ROM directory. Do not write the FM-7/FM77AV configuration.
fn fm8_profile_file(root: &Path) -> Result<Option<(PathBuf, Vec<u8>)>> {
    let dest = root.join("config/DegaussFM8_v4.CFG");
    let original = root.join("config/FM-7_v4.CFG");
    match std::fs::symlink_metadata(&dest) {
        Ok(m) if !m.is_file() => {
            return Err(DegaussError::unsupported(
                "FM-8 machine profile",
                "the private profile must be a regular file; no settings were changed",
            ));
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(DegaussError::io("checking FM-8 machine profile", &dest, e));
        }
        _ => {}
    }
    let read_status = |path: &Path| -> std::io::Result<Vec<u8>> {
        use std::io::Read;
        let mut open = std::fs::OpenOptions::new();
        open.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            open.custom_flags(libc::O_NONBLOCK | if path == dest { libc::O_NOFOLLOW } else { 0 });
        }
        let f = open.open(path)?;
        if !f.metadata()?.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "expected a regular 16-byte machine profile",
            ));
        }
        let mut bytes = Vec::with_capacity(17);
        f.take(17).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let mut bytes = match read_status(&dest) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match read_status(&original) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![0; 16],
            Err(e) => return Err(DegaussError::io("reading base FM-7 profile", &original, e)),
        },
        Err(e) => return Err(DegaussError::io("reading FM-8 profile", &dest, e)),
    };
    if bytes.len() != 16 {
        return Err(DegaussError::unsupported(
            "FM-8 machine profile",
            "unrecognised status file; existing settings were not changed",
        ));
    }
    if bytes[2] & 0x80 == 0 && bytes[3] & 1 != 0 && dest.is_file() {
        return Ok(None);
    }
    bytes[2] &= 0x7f;
    bytes[3] |= 1;
    Ok(Some((dest, bytes)))
}

fn uses_fm8_profile(family: &SystemConfig) -> bool {
    family.setname.as_deref() == Some("DegaussFM8")
        && crate::systems::undated_core_stem(&family.rbf).eq_ignore_ascii_case("_Computer/FM-7")
}

/// A native favourite must work from stock MiSTer even before Degauss has
/// launched the FM-8 once. The MGL itself cannot select the machine's switches.
pub fn save_library_favorite(
    menu_root: &Path,
    system: &SystemConfig,
    folder: &Path,
    name: &str,
    mgl: &str,
) -> Result<PathBuf> {
    if crate::systems::undated_core_stem(&system.rbf).eq_ignore_ascii_case("_Computer/FM-7")
        && mgl.contains("<setname same_dir=\"1\">DegaussFM8</setname>")
        && !folder.join(format!("{name}.mgl")).exists()
    {
        if let Some((path, status)) = fm8_profile_file(menu_root)? {
            crate::scraper::atomic_write(&path, &status, "FM-8 machine profile")
                .map_err(|e| DegaussError::unsupported("saving FM-8 machine profile", e.detail))?;
        }
    }
    crate::favorites::add_game(folder, name, mgl)
}

/// Re-check stale game references at launch; ordinary media require no extra I/O.
fn validate_svi_disk(system: &SystemConfig, game: &Path) -> Result<()> {
    if !system.is_svi_disk(game) {
        return Ok(());
    }
    let size = if crate::zip::split_member_path(game).is_some() {
        crate::zip::validate_member_for_launch(game)?.size
    } else {
        std::fs::metadata(game)
            .map_err(|e| DegaussError::io("SV-328 disk size", game, e))?
            .len()
    };
    if !SystemConfig::svi_disk_size(size) {
        return Err(DegaussError::unsupported(
            "SV-328 disk",
            format!(
                "{} has {size} bytes; expected a raw 172032 or 346112 byte disk.",
                game.display()
            ),
        ));
    }
    Ok(())
}

/// The format rule represented by an existing Degauss-compatible favourite.
/// The final file is the selected game; any earlier files are companions.
fn favorite_rule<'a>(system: &'a SystemConfig, favorite: &Path) -> Result<Option<&'a LaunchRule>> {
    let descriptor = crate::favorites::descriptor_reference(favorite, "favourite MGL")?;
    Ok(descriptor
        .files
        .last()
        .and_then(|path| system.rule_for(Path::new(path))))
}

/// Keep a favourite's payload and explicit XML while translating declared
/// primary media slots between families with different loading contracts.
fn favorite_profile_slots(
    text: &str,
    path: &Path,
    source: &SystemConfig,
    target: &SystemConfig,
    owner: &SystemConfig,
) -> Result<String> {
    if source.launch == target.launch {
        return Ok(text.to_string());
    }
    let mut reader = quick_xml::Reader::from_str(text);
    let mut patches = Vec::new();
    let apple_profile = [source, target].iter().any(|system| {
        let core = crate::systems::undated_core_stem(&system.rbf);
        core.eq_ignore_ascii_case("_Computer/Apple-IIgs")
            || core.eq_ignore_ascii_case("_Computer/Apple-Lisa")
    });
    let same_iigs = source.rbf == target.rbf
        && source.setname == target.setname
        && crate::systems::undated_core_stem(&source.rbf)
            .eq_ignore_ascii_case("_Computer/Apple-IIgs");
    let mut drives = Vec::new();
    loop {
        match reader
            .read_event()
            .map_err(|error| DegaussError::malformed("favourite MGL", path, error.to_string()))?
        {
            quick_xml::events::Event::Start(tag) | quick_xml::events::Event::Empty(tag)
                if tag.name().as_ref().eq_ignore_ascii_case("file") =>
            {
                let attributes = tag
                    .attributes()
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|error| {
                        DegaussError::malformed("favourite MGL", path, error.to_string())
                    })?;
                let get = |key: &str| {
                    attributes
                        .iter()
                        .find(|a| a.key.as_ref().eq_ignore_ascii_case(key))
                };
                let Some(file) = get("path") else { continue };
                let file = crate::favorites::main_path_value(file, path, "favourite MGL")?;
                // Record explicit companions too, even when they have no catalogue rule.
                if apple_profile {
                    let old = get("type")
                        .filter(|a| a.value.eq_ignore_ascii_case("s"))
                        .and_then(|_| get("index"))
                        .and_then(|a| a.value.parse::<u8>().ok());
                    drives.push((old, old, false));
                }
                let input = Path::new(&file);
                let Some(declared) = source.rule_for(input) else {
                    continue;
                };
                let source_disk = apple_disk_extension(source, input);
                let detect_source = source_disk.is_some();
                let target_disk = apple_disk_extension(target, input);
                let detect_target = target_disk.is_some();
                // Only probe possible primary slots. A same-core MGL may explicitly
                // mount a .dsk on SmartPort, outside the catalogue's floppy rules.
                if same_iigs && (detect_source || detect_target) {
                    if let Some(&(Some(slot), _, _)) = drives.last() {
                        let possible_primary = source_disk.is_some_and(|ext| {
                            source.launch.iter().any(|rule| {
                                rule.index == slot
                                    && rule.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext))
                            })
                        });
                        if slot != declared.index && !possible_primary {
                            continue;
                        }
                    }
                }
                let resolved;
                let input = if !input.is_absolute()
                    && (detect_source || mac_img_roles(target, input).is_some() || detect_target)
                {
                    resolved = crate::favorites::resolve_mgl_file(
                        &file,
                        path,
                        owner,
                        &crate::favorites::mgl_game_folders(owner),
                    )?;
                    resolved.as_path()
                } else {
                    input
                };
                let new = if let Some(ext) = target_disk {
                    let keep_smartport = declared.index == 0
                        && declared.kind.eq_ignore_ascii_case("s")
                        && matches!(drives.last(), Some((Some(0), _, _)))
                        && (ext.eq_ignore_ascii_case("po") || ext.eq_ignore_ascii_case("2mg"));
                    apple_disk_rule(target, input, ext, keep_smartport)?
                } else {
                    rule_for(target, input)?
                };
                let kind = get("type").ok_or_else(|| {
                    DegaussError::malformed("favourite MGL", path, "missing file type".to_string())
                })?;
                let index = get("index").ok_or_else(|| {
                    DegaussError::malformed("favourite MGL", path, "missing file index".to_string())
                })?;
                // Older favourites used the first declared slot. Apple disks
                // can also have a primary slot inferred from the image.
                let matches_slot = |rule: &LaunchRule| {
                    let same_kind = if detect_source || detect_target {
                        kind.value.as_ref().eq_ignore_ascii_case(&rule.kind)
                    } else {
                        kind.value.as_ref() == rule.kind
                    };
                    same_kind && index.value.as_ref() == rule.index.to_string()
                };
                if !(matches_slot(declared)
                    || (detect_source && matches_slot(rule_for(source, input)?)))
                {
                    // An explicit secondary drive/cartridge is not the primary
                    // slot declared by this profile, so it cannot be guessed.
                    if source.rbf != target.rbf || source.setname != target.setname {
                        return Err(DegaussError::unsupported("selected launch core", "this explicit MGL uses a media slot that the selected family does not declare; launch it with its original core"));
                    }
                    continue;
                }
                if let Some((_, mapped, inferred)) = drives.last_mut() {
                    *mapped = new.kind.eq_ignore_ascii_case("s").then_some(new.index);
                    *inferred = detect_source || detect_target;
                }
                for (attribute, replacement) in
                    [(kind, new.kind.clone()), (index, new.index.to_string())]
                {
                    if attribute.value.as_ref() != replacement {
                        let start = attribute.value.as_ptr() as usize - text.as_ptr() as usize;
                        patches.push((start..start + attribute.value.len(), replacement));
                    }
                }
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    // Apple disk inference must preserve which files replace each other.
    for &(old, new, apple) in &drives {
        if !apple || new.is_none() {
            continue;
        }
        if drives
            .iter()
            .any(|&(other, slot, _)| slot == new && other != old)
        {
            return Err(DegaussError::unsupported(
                "selected launch core",
                "two disks would use the same drive; launch this favourite with its original core",
            ));
        }
        if old.is_some()
            && drives
                .iter()
                .any(|&(other, slot, _)| old == other && slot.is_some() && slot != new)
        {
            return Err(DegaussError::unsupported(
                "selected launch core",
                "one drive would become two; launch this favourite with its original core",
            ));
        }
    }
    let mut result = text.to_string();
    patches.sort_by_key(|(range, _)| range.start);
    for (range, replacement) in patches.into_iter().rev() {
        result.replace_range(range, &replacement);
    }
    Ok(result)
}

/// The fixed core named by a format-specific rule, after confirming MiSTer
/// can actually load it from the menu root.
fn rule_core(
    system: &SystemConfig,
    rule: &LaunchRule,
    menu_root: &Path,
) -> Result<Option<crate::core_variants::EffectiveCore>> {
    let Some(rbf) = rule.rbf.as_ref() else {
        return Ok(None);
    };
    if !crate::core_variants::core_present(menu_root, rbf)? {
        return Err(DegaussError::unsupported(
            "launch core",
            format!("{rbf} required by {} is not installed", system.name),
        ));
    }
    Ok(Some(crate::core_variants::EffectiveCore {
        rbf: rbf.clone(),
        setname_xml: crate::core_variants::standard(system).setname_xml,
    }))
}

/// The standalone AmigaVision CD32 package keeps its title launchers beside
/// MiSTer's menu, not beside the CHDs they describe. Prefer a launcher on the
/// CHD's own storage, then try the configured MiSTer menu root.
fn amiga_vision_cd32_mgl(
    system: &SystemConfig,
    game: &Path,
    menu_root: &Path,
) -> Result<Option<PathBuf>> {
    if !game
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("chd"))
        || crate::zip::split_member_path(game).is_some()
    {
        return Ok(None);
    }
    let home = std::iter::once(&system.path)
        .chain(system.extra_paths.iter())
        .map(Path::new)
        .filter(|home| {
            home.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("AmigaCD32"))
                && game.starts_with(home)
        })
        .max_by_key(|home| home.components().count());
    let Some(home) = home else {
        return Ok(None);
    };
    let Some(stem) = game.file_stem() else {
        return Ok(None);
    };

    let relative = Path::new("_Console/_Amiga CD32 Games")
        .join(stem)
        .with_extension("mgl");
    let mut launchers = Vec::with_capacity(2);
    if let Some(storage) = home
        .parent()
        .filter(|games| {
            games
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("games"))
        })
        .and_then(Path::parent)
    {
        launchers.push(storage.join(&relative));
    }
    let menu_launcher = menu_root.join(relative);
    if launchers.last() != Some(&menu_launcher) {
        launchers.push(menu_launcher);
    }

    for launcher in launchers {
        match std::fs::metadata(&launcher) {
            Ok(metadata) if metadata.is_file() => return Ok(Some(launcher)),
            Ok(_) => (),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => {
                return Err(DegaussError::io(
                    "checking the AmigaVision CD32 launcher",
                    launcher,
                    error,
                ));
            }
        }
    }
    Ok(None)
}

/// Whether starting this file relies on the system's own core.
///
/// A self-describing file names its own core: an `.mra` carries it, a
/// ready-made `.mgl` names it inside, and a bare `.rbf` is one. Only an MGL
/// built here writes `system.rbf` into what MiSTer is asked to load, so
/// only those launches can fail on a core the card does not have.
///
/// The exception among `.mgl` files is an AmigaVision favourite: it holds
/// a title marker rather than a playable shortcut, and `plan` rewrites it
/// into a fresh MGL naming the system's core, so it needs that core after
/// all.
pub fn needs_system_core(game: &Path) -> bool {
    let Some(extension) = game
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
    else {
        return true;
    };
    match extension.as_str() {
        "mra" | "rbf" => false,
        "mgl" => amiga_marker(game).is_some(),
        _ => true,
    }
}

/// Whether a game's core is selected by Degauss rather than fixed by the
/// launch format itself. Unsupported files simply do not offer the action.
pub fn game_core_selectable(system: &SystemConfig, launch: &crate::browse::Launch) -> bool {
    match launch {
        crate::browse::Launch::AmigaVision { .. } => true,
        crate::browse::Launch::File(game) if apple_disk_needs_profile(system, game) => true,
        crate::browse::Launch::File(game) if needs_system_core(game) => rule_for(system, game)
            .ok()
            .or_else(|| msx1_extra_rule(system, game))
            .is_some_and(|rule| rule.rbf.is_none()),
        crate::browse::Launch::File(_) => false,
    }
}

/// Build a launch using the current preference without persisting variant data.
/// Self-describing custom launchers remain untouched. Recognized Favorites are
/// converted only into the temporary output, preserving the saved Favorite.
#[cfg(test)]
pub fn plan_with_preference(
    system: &SystemConfig,
    game: &Path,
    mgl_path: &Path,
    menu_root: &Path,
    ra_first: bool,
) -> Result<LaunchPlan> {
    plan_with_choice(system, game, mgl_path, menu_root, ra_first, None)
}

#[cfg(test)]
pub fn favorite_mgl_with_preference(
    system: &SystemConfig,
    game: &Path,
    menu_root: &Path,
    ra_first: bool,
) -> Result<Option<String>> {
    favorite_mgl_with_choice(system, game, menu_root, ra_first, None)
}

/// Plan a launch under the chosen core.
///
/// An existing `.mgl` is handed to MiSTer as it is, whatever it names: a
/// custom or arcade descriptor is Main's to read. Only a favourite for one
/// of this system's own cores is rewritten, and only when the chosen core
/// differs or the favourite carries paths Main would join to the home
/// directory: those are placed in the system's folders as Main would place
/// them under `games/<core>`, so the temporary copy names the same file.
#[cfg(test)]
pub fn plan_with_choice(
    system: &SystemConfig,
    game: &Path,
    mgl_path: &Path,
    menu_root: &Path,
    ra_first: bool,
    selected: Option<&str>,
) -> Result<LaunchPlan> {
    plan_with_selections(system, game, mgl_path, menu_root, ra_first, selected, None)
}

/// Plan a launch after selecting the compatible core family, then the core
/// version within it. The original system remains the identity used to
/// recognise existing favourites made with any declared family.
pub fn plan_with_selections(
    system: &SystemConfig,
    game: &Path,
    mgl_path: &Path,
    menu_root: &Path,
    ra_first: bool,
    selected_version: Option<&str>,
    selected_family: Option<&str>,
) -> Result<LaunchPlan> {
    if let Some(family) = msx1_extra_family(
        system,
        game,
        menu_root,
        selected_family,
        selected_version,
        ra_first,
    )? {
        return plan_with_selections(
            &family,
            game,
            mgl_path,
            menu_root,
            ra_first,
            selected_version,
            None,
        );
    }
    if let Some(launcher) = amiga_vision_cd32_mgl(system, game, menu_root)? {
        return plan_self_describing(system, &launcher, mgl_path, menu_root);
    }
    if let Some((install, title)) = amiga_marker(game) {
        return plan_amiga_vision_with_selections(
            system,
            &install,
            &title,
            mgl_path,
            menu_root,
            ra_first,
            selected_version,
            selected_family,
        );
    }
    if game
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("mgl"))
        && amiga_marker(game).is_none()
    {
        let Some(source_family) = crate::core_variants::favorite_family(game, system)? else {
            return plan_self_describing(system, game, mgl_path, menu_root);
        };
        let descriptor = crate::favorites::descriptor_reference(game, "favourite MGL")?;
        if system.is_svi328() {
            let folders = crate::favorites::mgl_game_folders(system);
            for raw in &descriptor.files {
                if system.is_svi_disk(Path::new(raw)) {
                    let target = crate::favorites::resolve_mgl_file(raw, game, system, &folders)?;
                    validate_svi_disk(system, &target)?;
                }
            }
        }
        let referenced = descriptor
            .files
            .last()
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        if let Some(launcher) = referenced
            .as_deref()
            .map(|path| amiga_vision_cd32_mgl(system, path, menu_root))
            .transpose()?
            .flatten()
        {
            return plan_self_describing(system, &launcher, mgl_path, menu_root);
        }
        let fixed = match favorite_rule(system, game)? {
            Some(rule) => rule_core(system, rule, menu_root)?,
            None => None,
        };
        let (mut core, family) = match fixed {
            Some(core) => (core, source_family.clone()),
            None => {
                // Preserve the descriptor's slots, FM-8 identity and 70 MHz Mac
                // unless another family or incompatible version was requested.
                let family = if selected_family.is_none()
                    && (source_family.launch != system.launch
                        || uses_fm8_profile(&source_family)
                        || crate::core_variants::mac_ppc_regular(&source_family.rbf))
                    && match selected_version {
                        None | Some("standard") => true,
                        Some("ra") => {
                            crate::core_variants::installed_ra(&source_family, menu_root)?.is_some()
                        }
                        Some(version) => {
                            crate::core_choices::is_unstable_reference(&source_family, version)
                        }
                    } {
                    crate::launch_cores::resolve_for_version(
                        &source_family,
                        menu_root,
                        Some(crate::launch_cores::PRIMARY_PROFILE_ID),
                        selected_version,
                        ra_first,
                    )?
                } else {
                    crate::launch_cores::resolve_for_version(
                        system,
                        menu_root,
                        selected_family,
                        selected_version,
                        ra_first,
                    )?
                };
                (
                    crate::core_choices::resolve(&family, menu_root, selected_version, ra_first)?,
                    family,
                )
            }
        };
        if let (None, Some(reference)) = (selected_family, descriptor.rbf.as_deref()) {
            crate::core_choices::preserve_mac_ppc_mgl(menu_root, reference, &mut core)?;
        }
        if !crate::core_variants::needs_conversion(game, &core)?
            && !crate::favorites::has_home_relative_paths(game)?
            && source_family.launch == family.launch
        {
            let mut result = plan_self_describing(system, game, mgl_path, menu_root)?;
            if uses_fm8_profile(&family) {
                result.boot_file = fm8_profile_file(menu_root)?;
            }
            return Ok(result);
        }
        let text = if source_family.launch == family.launch {
            crate::core_variants::convert_favorite(game, &core)?
        } else {
            let text = crate::favorites::read_mgl_text(game, "favourite MGL")?;
            let text = favorite_profile_slots(&text, game, &source_family, &family, system)?;
            crate::core_variants::apply(&text, game, &core)?
        };
        let mgl = crate::favorites::relocate_mgl(&text, game, system)?;
        return Ok(LaunchPlan {
            mgl,
            mgl_path: mgl_path.to_path_buf(),
            command: format!("load_core {}\n", mgl_path.display()),
            boot_file: if uses_fm8_profile(&family) {
                fm8_profile_file(menu_root)?
            } else {
                None
            },
        });
    }
    if !needs_system_core(game) {
        return plan_self_describing(system, game, mgl_path, menu_root);
    }
    if !apple_disk_needs_profile(system, game) {
        let rule = rule_for(system, game)?;
        if rule.rbf.is_some() {
            rule_core(system, rule, menu_root)?;
            return plan(system, game, mgl_path);
        }
    }
    let family = crate::launch_cores::resolve_for_version(
        system,
        menu_root,
        selected_family,
        selected_version,
        ra_first,
    )?;
    let mut result = plan(&family, game, mgl_path)?;
    let core = crate::core_choices::resolve(&family, menu_root, selected_version, ra_first)?;
    result.mgl = crate::core_variants::apply(&result.mgl, mgl_path, &core)?;
    if uses_fm8_profile(&family) {
        result.boot_file = fm8_profile_file(menu_root)?;
    }
    Ok(result)
}

#[cfg(test)]
pub fn favorite_mgl_with_choice(
    system: &SystemConfig,
    game: &Path,
    menu_root: &Path,
    ra_first: bool,
    selected: Option<&str>,
) -> Result<Option<String>> {
    favorite_mgl_with_selections(system, game, menu_root, ra_first, selected, None)
}

pub fn favorite_mgl_with_selections(
    system: &SystemConfig,
    game: &Path,
    menu_root: &Path,
    ra_first: bool,
    selected_version: Option<&str>,
    selected_family: Option<&str>,
) -> Result<Option<String>> {
    if let Some(family) = msx1_extra_family(
        system,
        game,
        menu_root,
        selected_family,
        selected_version,
        ra_first,
    )? {
        return favorite_mgl_with_selections(
            &family,
            game,
            menu_root,
            ra_first,
            selected_version,
            None,
        );
    }
    if !apple_disk_needs_profile(system, game) {
        let Some(text) = favorite_mgl(system, game)? else {
            return Ok(None);
        };
        if rule_for(system, game)?.rbf.is_some() {
            return Ok(Some(text));
        }
    }
    let family = crate::launch_cores::resolve_for_version(
        system,
        menu_root,
        selected_family,
        selected_version,
        ra_first,
    )?;
    let Some(text) = favorite_mgl(&family, game)? else {
        return Ok(None);
    };
    let core = crate::core_choices::resolve(&family, menu_root, selected_version, ra_first)?;
    let build_sensitive = Path::new(&family.rbf)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(crate::core_variants::undated_media_core)
        || crate::core_variants::mac_ppc_regular(&family.rbf);
    // Prefer an undated reference so a durable favourite survives core
    // updates. For build-gated media, only drop the date if native Main
    // would select the same build used to validate the media.
    let dated_standard = core
        .rbf
        .get(..family.rbf.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(&family.rbf))
        && core.rbf.as_bytes().get(family.rbf.len()) == Some(&b'_');
    let needs_exact = build_sensitive
        && dated_standard
        && !crate::core_choices::native_reference_selects(menu_root, &family.rbf, &core.rbf)?;
    let use_family_reference = (build_sensitive
        || family.minimum_build.is_some()
        || Path::new(&family.rbf).file_name().is_some_and(|name| {
            name.eq_ignore_ascii_case("N64")
                || name.eq_ignore_ascii_case("SharpMZ")
                || name.eq_ignore_ascii_case("TK2000")
        }))
        && dated_standard
        && !needs_exact;
    let reference = if use_family_reference {
        &family.rbf
    } else {
        &core.rbf
    };
    let mut text = crate::core_variants::apply_with_reference(&text, game, &core, reference)?;
    if needs_exact {
        crate::core_variants::follow_media_build(&mut text, game)?;
    }
    Ok(Some(text))
}

/// Work out how to start one entry.
///
/// Arcade is the exception that needs no MGL: an `.mra` already names its
/// core and its ROM set, and MiSTer loads one directly. The same is true of
/// an `.mgl` someone has already written and of a bare `.rbf`.
pub fn plan(system: &SystemConfig, game: &Path, mgl_path: &Path) -> Result<LaunchPlan> {
    validate_svi_disk(system, game)?;
    if let Some(extension) = game.extension().and_then(|e| e.to_str()) {
        // A favourite that carries a title rather than a path: start
        // AmigaVision the way choosing the title in its own folder would,
        // rather than handing MiSTer an MGL that only opens its menu.
        if extension.eq_ignore_ascii_case("mgl") {
            if let Some((install, title)) = amiga_marker(game) {
                return plan_amiga_vision(system, &install, &title, mgl_path);
            }
        }
        if matches!(
            extension.to_ascii_lowercase().as_str(),
            "mra" | "mgl" | "rbf"
        ) {
            let path = game.to_str().ok_or_else(|| {
                DegaussError::unsupported(
                    "game path",
                    format!("{} is not valid UTF-8", game.display()),
                )
            })?;
            return Ok(LaunchPlan {
                mgl: String::new(),
                mgl_path: PathBuf::new(),
                command: format!("load_core {path}\n"),
                boot_file: None,
            });
        }
    }

    let rule = rule_for(system, game)?;

    let absolute = game.to_str().ok_or_else(|| {
        DegaussError::unsupported(
            "game path",
            format!("{} is not valid UTF-8", game.display()),
        )
    })?;
    let mut items = Vec::new();
    // The companion is mounted first, so the disk the game boots from is
    // the last thing handed over.
    if let Some(companion) = media_companion(system, rule, game)? {
        let path = companion.to_str().ok_or_else(|| {
            DegaussError::unsupported(
                "companion path",
                format!("{} is not valid UTF-8", companion.display()),
            )
        })?;
        let mut extra = MglItem::new(rule, path)?;
        extra.index = rule.companion_index.unwrap_or(rule.index);
        extra.reset = None;
        items.push(extra);
    }
    items.push(MglItem::new(rule, absolute)?);
    let mut mgl = build_mgl(
        rule.rbf.as_deref().unwrap_or(&system.rbf),
        system.setname.as_deref(),
        &items,
    )?;
    if system.same_dir && system.setname.as_ref().is_some_and(|name| !name.is_empty()) {
        mgl = mgl.replacen("<setname>", "<setname same_dir=\"1\">", 1);
    }

    let mgl_path_str = mgl_path.to_str().ok_or_else(|| {
        DegaussError::unsupported(
            "mgl path",
            format!("{} is not valid UTF-8", mgl_path.display()),
        )
    })?;

    Ok(LaunchPlan {
        mgl,
        mgl_path: mgl_path.to_path_buf(),
        // One command, one newline: Main reads the FIFO once per wakeup and
        // treats the whole buffer as a single command.
        command: format!("load_core {mgl_path_str}\n"),
        boot_file: None,
    })
}

/// Write the MGL and hand it to MiSTer. After this returns, Main reloads the
/// FPGA and re-executes itself; Degauss is on its way out. Device path
/// only, hence the off-target allowance.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn execute(plan: &LaunchPlan, fifo: &Path) -> Result<()> {
    // Whatever the game needs in place before the core comes up.
    if let Some((path, contents)) = &plan.boot_file {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| DegaussError::io("creating boot folder", parent, e))?;
        }
        if path.ends_with("config/DegaussFM8_v4.CFG") {
            crate::scraper::atomic_write(path, contents, "FM-8 machine profile")
                .map_err(|e| DegaussError::unsupported("saving FM-8 machine profile", e.detail))?;
        } else {
            std::fs::write(path, contents)
                .map_err(|e| DegaussError::io("writing boot file", path, e))?;
        }
    }

    // A self-describing file needs no MGL written for it.
    if !plan.mgl.is_empty() {
        std::fs::write(&plan.mgl_path, plan.mgl.as_bytes())
            .map_err(|e| DegaussError::io("writing mgl", &plan.mgl_path, e))?;
    }

    // Opened write-only: Main holds the read end open permanently, so this
    // does not block, and a missing FIFO is a real error worth seeing.
    std::fs::write(fifo, plan.command.as_bytes())
        .map_err(|e| DegaussError::io("writing to MiSTer command fifo", fifo, e))?;
    Ok(())
}

/// Publish a successfully handed-off game, or clear a previous game's signal
/// when launching a core without a selected game. Zaparoo reads the entire
/// file as the absolute path, with no newline or other framing.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn publish_active_game(game: Option<&Path>, target: &Path) -> Result<()> {
    let text = match game {
        Some(path) => path.to_str().ok_or_else(|| {
            DegaussError::unsupported(
                "active game tracking",
                format!("{} is not a UTF-8 path", path.display()),
            )
        })?,
        None => "",
    };
    std::fs::write(target, text).map_err(|e| DegaussError::io("updating active game", target, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn december_catalogue_routes_media_and_preserves_explicit_drives() {
        let root = std::env::temp_dir().join(format!(
            "degauss-december-media-&-{}",
            crate::web::random_token().unwrap()
        ));
        let handoff = root.join("handoff.mgl");
        type Route = (&'static str, &'static str, u8);
        for (id, rbf, date, routes, support, explicit) in [
            (
                "NGage",
                "_Console/NGage",
                "20261216",
                &[
                    ("mmc", "s", 4),
                    ("img", "s", 4),
                    ("bin", "s", 4),
                    ("vhd", "s", 4),
                ][..],
                &[
                    "boot0.rom",
                    "boot1.rom",
                    "BOOT0.VHD",
                    "boot1.vhd",
                    "C.VHD",
                    "pmm.vhd",
                ][..],
                &[(0, "vhd"), (1, "vhd"), (4, "mmc")][..],
            ),
            (
                "PCAT-286",
                "_Computer/PCAT-286",
                "20261117",
                &[
                    ("img", "s", 0),
                    ("ima", "s", 0),
                    ("vfd", "s", 0),
                    ("vhd", "s", 2),
                ],
                &["boot0.rom", "boot3.rom"],
                &[(1, "img"), (3, "vhd")],
            ),
            (
                "EXL100",
                "_Computer/EXL100",
                "20261202",
                &[
                    ("rom", "f", 1),
                    ("bin", "f", 1),
                    ("k7", "f", 3),
                    ("fd", "s", 0),
                ][..],
                &["BOOT.ROM", "boot2.vhd"][..],
                &[(1, "fd")][..],
            ),
            (
                "Osborne",
                "_Computer/Osborne",
                "20261204",
                &[("img", "s", 0), ("dsk", "s", 0)],
                &["boot0.rom", "boot1.rom"],
                &[(1, "dsk")],
            ),
            (
                "P2000T",
                "_Computer/P2000T",
                "20261203",
                &[("cas", "s", 0), ("dsk", "s", 1), ("bin", "f", 2)],
                &[
                    "boot.rom",
                    "boot1.rom",
                    "boot2.rom",
                    "Unsupported.rom",
                    "Blank tape.cas",
                ],
                &[(2, "dsk")],
            ),
            (
                "PCFX",
                "_Console/PCFX",
                "20261124",
                &[("cue", "s", 0), ("chd", "s", 0), ("iso", "s", 0)],
                &["boot.rom"],
                &[],
            ),
            (
                "XL1200",
                "_Computer/XL1200",
                "20261201",
                &[
                    ("dd", "s", 0),
                    ("img", "s", 0),
                    ("vhd", "s", 0),
                    ("iso", "s", 2),
                ],
                &["BOOT0.VHD"],
                &[(1, "vhd"), (2, "iso"), (0, "dd")],
            ),
            (
                "HP9K385",
                "_Computer/HP9K385",
                "20261017",
                &[
                    ("img", "s", 0),
                    ("hdv", "s", 0),
                    ("raw", "s", 0),
                    ("iso", "s", 2),
                    ("cue", "s", 2),
                    ("chd", "s", 2),
                ],
                &["boot0.rom", "boot1.rom", "boot2.rom"],
                &[(1, "img")],
            ),
            (
                "HP9K715",
                "_Computer/HP9K715",
                "20261122",
                &[
                    ("hda", "s", 0),
                    ("img", "s", 0),
                    ("iso", "s", 3),
                    ("cue", "s", 3),
                    ("chd", "s", 3),
                ],
                &["boot.rom", "hp715.eep"],
                &[(2, "hda")],
            ),
            (
                "Pippin",
                "_Console/BandaiPippin",
                "20261024",
                &[
                    ("iso", "s", 4),
                    ("toast", "s", 4),
                    ("cue", "s", 4),
                    ("chd", "s", 4),
                    ("bin", "s", 4),
                ],
                &["boot.rom", "Pippin flash.sav"],
                &[(0, "hda"), (2, "sav")],
            ),
            (
                "DECAlphaStation200",
                "_Computer/DECAlphaStation200",
                "20261113",
                &[
                    ("img", "s", 0),
                    ("hda", "s", 0),
                    ("vhd", "s", 0),
                    ("iso", "s", 2),
                    ("cue", "s", 2),
                    ("chd", "s", 2),
                    ("vfd", "s", 3),
                ],
                &["boot0.rom", "boot1.rom", "AS200.nvr"],
                &[(1, "hda"), (3, "img"), (4, "nvr")],
            ),
            (
                "IBMRS6K7248",
                "_Computer/IBMRS6K7248_90MHz",
                "20261109",
                &[
                    ("img", "s", 0),
                    ("hda", "s", 0),
                    ("vhd", "s", 0),
                    ("iso", "s", 2),
                    ("cue", "s", 2),
                    ("chd", "s", 2),
                    ("bin", "s", 2),
                    ("ima", "s", 4),
                    ("vfd", "s", 4),
                ],
                &["boot.rom", "IBMRS6K7248_default.nvr"],
                &[(1, "hda"), (3, "nvr"), (4, "img")],
            ),
            (
                "MacPPC7300",
                "_Computer/MacPPC7300_OC",
                "20261113",
                &[
                    ("hda", "s", 0),
                    ("vhd", "s", 0),
                    ("iso", "s", 4),
                    ("toast", "s", 4),
                    ("cue", "s", 4),
                    ("chd", "s", 4),
                    ("bin", "s", 4),
                    ("dsk", "s", 6),
                    ("img", "s", 6),
                    ("ima", "s", 6),
                ],
                &["boot0.rom", "PRAM.nvr"],
                &[(1, "hda"), (2, "nvr")],
            ),
            (
                "Amiga",
                "_Computer/Minimig",
                "20261205",
                &[("adf", "f", 0), ("scp", "f", 0), ("ipf", "f", 0)],
                &[],
                &[],
            ),
            (
                "AmigaCD32",
                "_Computer/Minimig",
                "20261205",
                &[("cue", "s", 1), ("chd", "s", 1), ("iso", "s", 1)],
                &[],
                &[],
            ),
        ]
            as [(&str, &str, &str, &[Route], &[&str], &[(u8, &str)]); 15]
        {
            let games = root.join("games").join(id);
            let core = root.join(format!("{rbf}_{date}.rbf"));
            std::fs::create_dir_all(&games).unwrap();
            std::fs::create_dir_all(core.parent().unwrap()).unwrap();
            std::fs::write(core, b"core fixture").unwrap();
            let system = shipped_system(id, vec![games.clone()]);
            assert_eq!(system.rbf, rbf);
            for file in support {
                assert!(!system.accepts(&games.join(file)), "{id}: {file}");
            }
            for &(ext, kind, slot) in routes {
                let game = games.join(format!("Media.{ext}"));
                std::fs::write(&game, b"media fixture").unwrap();
                assert!(system.accepts(&game), "{id}: {ext}");
                let selection =
                    plan_with_selections(&system, &game, &handoff, &root, false, None, None)
                        .unwrap();
                let favorite =
                    favorite_mgl_with_selections(&system, &game, &root, false, None, None)
                        .unwrap()
                        .unwrap();
                let slot = slot.to_string();
                let absolute = game.to_str().unwrap();
                let handoff_path = format!("../../../../..{absolute}");
                for (xml, expected_path) in
                    [(selection.mgl, handoff_path.as_str()), (favorite, absolute)]
                {
                    let doc = roxmltree::Document::parse(&xml).unwrap();
                    if id == "PCAT-286" {
                        // PC/AT stages IDE media until reset. Its floppies mount immediately.
                        let reset = doc
                            .root_element()
                            .children()
                            .find(|n| n.has_tag_name("reset"));
                        if ext == "vhd" {
                            assert_eq!(
                                reset.and_then(|n| n.attribute("delay")),
                                Some("1"),
                                "{xml}"
                            );
                        } else {
                            assert!(reset.is_none(), "{xml}");
                        }
                    }
                    assert!(
                        doc.root_element().children().any(|node| {
                            node.has_tag_name("file")
                                && node.attribute("type") == Some(kind)
                                && node.attribute("index") == Some(slot.as_str())
                                && node.attribute("path") == Some(expected_path)
                        }),
                        "{id}: {xml}"
                    );
                }
            }
            if !explicit.is_empty() {
                let path = games.join("Explicit drives.mgl");
                let mut text = format!("<mistergamedescription><rbf>{rbf}</rbf>");
                for &(index, ext) in explicit {
                    let media = games.join(format!("Media.{ext}"));
                    text.push_str(&format!(
                        r#"<file delay="1" type="s" index="{index}" path="{}"/>"#,
                        escape_attr(media.to_str().unwrap())
                    ));
                }
                text.push_str("</mistergamedescription>");
                std::fs::write(&path, &text).unwrap();
                assert!(system.accepts(&path));
                let selection =
                    plan_with_selections(&system, &path, &handoff, &root, false, None, None)
                        .unwrap();
                assert!(selection.mgl.is_empty(), "{id}: {}", selection.mgl);
                assert_eq!(selection.command, format!("load_core {}\n", path.display()));
                assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn macppc7300_uses_the_installed_spelling_for_launches_and_favourites() {
        let root = std::env::temp_dir().join(format!(
            "degauss-macppc-{}",
            crate::web::random_token().unwrap()
        ));
        let games = root.join("games/MacPPC7300");
        let cores = root.join("_Computer");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::create_dir(&cores).unwrap();
        let disk = games.join("Disk.hda");
        std::fs::write(&disk, b"disk fixture").unwrap();
        let system = shipped_system("MacPPC7300", vec![games.clone()]);
        let handoff = root.join("handoff.mgl");
        let legacy = "MacPPC7300_OC_20261113.rbf";
        let regular = "MacPPC7300_20261220.rbf";
        let current = "MacPPC7300OC_20261220.rbf";
        let check = |source: &SystemConfig, family, expected: &str| {
            let selected =
                plan_with_selections(source, &disk, &handoff, &root, false, None, family).unwrap();
            let favourite =
                favorite_mgl_with_selections(source, &disk, &root, false, Some("standard"), family)
                    .unwrap()
                    .unwrap();
            for xml in [selected.mgl, favourite] {
                let doc = roxmltree::Document::parse(&xml).unwrap();
                let reference = doc
                    .descendants()
                    .find(|n| n.has_tag_name("rbf"))
                    .unwrap()
                    .text()
                    .unwrap();
                let installed = format!("_Computer/{}", expected.strip_suffix(".rbf").unwrap());
                assert!(
                    crate::core_choices::native_reference_selects(&root, reference, &installed)
                        .unwrap(),
                    "{reference} must select {installed}"
                );
            }
        };
        std::fs::write(cores.join(current), b"100 MHz").unwrap();
        check(&system, None, current);
        let mut previous = system.clone();
        previous.rbf = "_Computer/MacPPC7300_OC".into();
        previous.compatible_cores.clear();
        check(&previous, None, current);
        std::fs::write(cores.join(regular), b"70 MHz").unwrap();
        // Existing second-drive shortcuts keep their chosen hardware and
        // drive. Only the obsolete OC spelling needs a new handoff.
        let explicit = games.join("Second.mgl");
        for (rbf, expected, install_legacy) in [
            ("MacPPC7300", "MacPPC7300", false),
            ("MacPPC7300_OC", "MacPPC7300OC", false),
            ("MacPPC7300_OC", "MacPPC7300_OC", true),
        ] {
            if install_legacy {
                std::fs::write(cores.join(legacy), b"previous 100 MHz").unwrap();
            }
            let original = format!(
                r#"<mistergamedescription><rbf>_Computer/{rbf}</rbf><file delay="1" type="s" index="1" path="{}"/></mistergamedescription>"#,
                disk.display()
            );
            std::fs::write(&explicit, &original).unwrap();
            let plan = plan_with_selections(&system, &explicit, &handoff, &root, false, None, None)
                .unwrap();
            let xml = if plan.mgl.is_empty() {
                &original
            } else {
                &plan.mgl
            };
            assert!(
                xml.contains(&format!("<rbf>_Computer/{expected}</rbf>")),
                "{xml}"
            );
            assert!(xml.contains(r#"index="1""#));
            assert_eq!(std::fs::read_to_string(&explicit).unwrap(), original);
        }
        check(&system, None, current);
        check(&system, Some("macppc7300-70"), regular);
        // With the old _OC present Main needs the exact 70 MHz filename.
        // Only generated favourites should follow its next dated build.
        let saved = games.join("Saved.mgl");
        let pinned = games.join("Pinned.mgl");
        let text = favorite_mgl_with_selections(
            &system,
            &disk,
            &root,
            false,
            Some("standard"),
            Some("macppc7300-70"),
        )
        .unwrap()
        .unwrap();
        std::fs::write(&saved, &text).unwrap();
        std::fs::write(&pinned, text.replace(r#" degauss-follow-core="1""#, "")).unwrap();
        let replacement = "MacPPC7300_20261221.rbf";
        std::fs::rename(cores.join(regular), cores.join(replacement)).unwrap();
        let resolve = |path: &Path| {
            plan_with_selections(&system, path, &handoff, &root, false, None, None).unwrap()
        };
        let updated = resolve(&saved);
        assert!(
            updated.mgl.contains(">_Computer/MacPPC7300_20261221</rbf>"),
            "generated 70 MHz favourite must follow the replacement: {updated:?}"
        );
        assert!(updated.mgl.contains(r#"type="s" index="0""#));
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), text);
        assert!(resolve(&pinned).mgl.is_empty());
        std::fs::rename(cores.join(replacement), cores.join(regular)).unwrap();
        // Rolling back the renamed 100 MHz core must not strand a Degauss
        // favourite or rewrite its shared MGL behind the user's back.
        let automatic =
            favorite_mgl_with_selections(&system, &disk, &root, false, Some("standard"), None)
                .unwrap()
                .unwrap();
        assert!(automatic.contains(">_Computer/MacPPC7300OC</rbf>"));
        std::fs::write(&saved, &automatic).unwrap();
        std::fs::remove_file(cores.join(current)).unwrap();
        assert!(resolve(&saved)
            .mgl
            .contains(">_Computer/MacPPC7300_OC</rbf>"));
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), automatic);
        check(&system, None, legacy);
        check(&system, Some("macppc7300-70"), regular);
        std::fs::remove_file(cores.join(legacy)).unwrap();
        check(&system, None, regular);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn pippin_uses_the_original_computer_core_until_the_console_core_is_installed() {
        let root = std::env::temp_dir().join(format!(
            "degauss-pippin-{}",
            crate::web::random_token().unwrap()
        ));
        let games = root.join("games/Pippin");
        std::fs::create_dir_all(&games).unwrap();
        let disc = games.join("Disc.chd");
        std::fs::write(&disc, b"disc fixture").unwrap();
        let system = shipped_system("Pippin", vec![games]);
        for folder in ["_Computer", "_Console"] {
            std::fs::create_dir(root.join(folder)).unwrap();
            let rbf = format!("{folder}/BandaiPippin");
            std::fs::write(root.join(format!("{rbf}_20261024.rbf")), b"core fixture").unwrap();
            let selection = plan_with_selections(
                &system,
                &disc,
                &root.join("handoff.mgl"),
                &root,
                false,
                None,
                None,
            )
            .unwrap();
            assert!(
                selection.mgl.contains(&format!("<rbf>{rbf}</rbf>")),
                "{}",
                selection.mgl
            );
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn december_odyssey2_preserves_legacy_xrom_and_updates_saved_launches() {
        let root = std::env::temp_dir().join(format!(
            "degauss-december-odyssey2-{}",
            crate::web::random_token().unwrap()
        ));
        let games = root.join("games/ODYSSEY2");
        let console = root.join("_Console");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::create_dir_all(&console).unwrap();
        let legacy = console.join("Odyssey2_20250717.rbf");
        let current = console.join("Odyssey2_20261202.rbf");
        std::fs::write(&legacy, b"legacy core fixture").unwrap();
        let system = shipped_system("Odyssey2", vec![games.clone()]);
        let output = root.join("handoff.mgl");
        let xrom = games.join("Cartridge.rom");
        let bin = games.join("Standard.bin");
        let basic = games.join("Program.bas");
        let wave = games.join("Tape.wav");
        let favorite = root.join("Saved.mgl");
        let pinned = games.join("Legacy cart.mgl");
        let manual = games.join("Manual F1 cart.mgl");
        let nightly_favorite = games.join("Nightly XROM.mgl");
        let plan =
            |game: &Path| plan_with_selections(&system, game, &output, &root, false, None, None);
        for game in [&xrom, &bin, &basic, &wave] {
            std::fs::write(game, b"media fixture").unwrap();
            assert!(system.accepts(game));
        }
        assert!(!system.accepts(&games.join("BOOT.ROM")));
        assert!(plan(&xrom).unwrap().mgl.contains("type=\"f\" index=\"2\""));
        assert!(plan(&bin).unwrap().mgl.contains("type=\"f\" index=\"1\""));
        let manual_xml = format!(
            "<mistergamedescription><rbf>_Console/Odyssey2</rbf><file type=\"f\" index=\"1\" path=\"{}\"/></mistergamedescription>",
            xrom.display()
        );
        std::fs::write(&manual, &manual_xml).unwrap();
        let manual_launch = plan(&manual).unwrap();
        assert!(manual_launch.mgl.contains("_Console/Odyssey2_20250717"));
        assert!(manual_launch.mgl.contains("type=\"f\" index=\"1\""));
        assert_eq!(std::fs::read_to_string(&manual).unwrap(), manual_xml);
        assert!(
            favorite_mgl_with_selections(&system, &manual, &root, false, None, None)
                .unwrap()
                .is_none(),
            "favouriting a hand-written MGL keeps a reference to the original"
        );
        for tape in [&basic, &wave] {
            assert!(plan(tape).unwrap_err().to_string().contains("20261202"));
        }
        let saved = favorite_mgl_with_selections(&system, &xrom, &root, false, None, None)
            .unwrap()
            .unwrap();
        assert!(saved.contains("type=\"f\" index=\"2\""));
        let pinned_xml = saved.replace("_Console/Odyssey2", "_Console/Odyssey2_20250717");
        std::fs::write(&favorite, &saved).unwrap();
        std::fs::write(&pinned, &pinned_xml).unwrap();

        std::fs::write(&current, b"current core fixture").unwrap();
        for game in [&xrom, &bin, &favorite, &manual] {
            let plan = plan(game).unwrap();
            assert!(plan.mgl.contains("_Console/Odyssey2_20261202"));
            assert!(plan.mgl.contains("type=\"f\" index=\"1\""), "{}", plan.mgl);
        }
        // The native menu consumes this MGL without Degauss adapting it.
        // Both supported builds must save the same undated XROM entry.
        assert_eq!(
            favorite_mgl_with_selections(&system, &xrom, &root, false, None, None)
                .unwrap()
                .unwrap(),
            saved
        );
        for tape in [&basic, &wave] {
            assert!(plan(tape).unwrap().mgl.contains("type=\"s\" index=\"0\""));
            assert!(
                favorite_mgl_with_selections(&system, tape, &root, false, None, None)
                    .unwrap()
                    .unwrap()
                    .contains("type=\"s\" index=\"0\"")
            );
        }
        assert_eq!(std::fs::read_to_string(&favorite).unwrap(), saved);
        let explicit = plan(&pinned).unwrap();
        assert!(explicit.mgl.is_empty());
        assert_eq!(
            explicit.command,
            format!("load_core {}\n", pinned.display())
        );
        assert_eq!(std::fs::read_to_string(pinned).unwrap(), pinned_xml);
        let nightly = "_Unstable/Odyssey2_unstable_20261205_a1b2.rbf";
        std::fs::create_dir(root.join("_Unstable")).unwrap();
        std::fs::write(root.join(nightly), b"unified nightly core fixture").unwrap();
        let saved_nightly =
            favorite_mgl_with_selections(&system, &xrom, &root, false, Some(nightly), None)
                .unwrap()
                .unwrap();
        assert!(saved_nightly.contains(nightly.trim_end_matches(".rbf")));
        assert!(saved_nightly.contains("type=\"f\" index=\"1\""));
        std::fs::write(&nightly_favorite, &saved_nightly).unwrap();
        std::fs::remove_file(current).unwrap();
        assert!(plan(&favorite)
            .unwrap()
            .mgl
            .contains("type=\"f\" index=\"2\""));
        let standard = plan_with_selections(
            &system,
            &nightly_favorite,
            &output,
            &root,
            false,
            Some("standard"),
            None,
        )
        .unwrap();
        assert!(standard.mgl.contains("_Console/Odyssey2_20250717"));
        assert!(standard.mgl.contains("type=\"f\" index=\"2\""));
        assert_eq!(
            std::fs::read_to_string(nightly_favorite).unwrap(),
            saved_nightly
        );
        assert!(plan(&manual)
            .unwrap()
            .mgl
            .contains("type=\"f\" index=\"1\""));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sc3000_mounts_real_media_types_without_listing_firmware_or_changing_sg1000() {
        let dir = std::env::temp_dir().join(format!(
            "degauss-sc3000-{}",
            crate::web::random_token().unwrap()
        ));
        std::fs::create_dir(&dir).unwrap();
        let system = shipped_system("SC3000", vec![dir.to_owned()]);
        for support in [
            "BOOT0.ROM",
            "boot1.rom",
            "blank_tape_15min.bit",
            "printer.prn",
            "printer.txt",
        ] {
            assert!(!system.accepts(&dir.join(support)), "{support}");
        }
        let mgl = dir.join("launch.mgl");
        for (extension, kind, slot) in [
            ("sg", "f", 1),
            ("sc", "f", 1),
            ("bin", "f", 1),
            ("rom", "f", 1),
            ("sms", "f", 1),
            ("sf7", "s", 0),
        ] {
            let path = dir.join(format!("Program.{extension}"));
            assert!(system.accepts(&path));
            let launch = plan(&system, &path, &mgl).unwrap();
            assert!(
                launch
                    .mgl
                    .contains(&format!("type=\"{kind}\" index=\"{slot}\"")),
                "{}",
                launch.mgl
            );
        }
        let tape = dir.join("Program.wav");
        assert!(plan(&system, &tape, &mgl)
            .unwrap_err()
            .to_string()
            .contains("BASIC.rom"));
        assert!(favorite_mgl(&system, &tape).is_err());
        std::fs::write(dir.join("BASIC.rom"), b"cartridge").unwrap();
        for extension in ["bit", "wav"] {
            let tape = dir.join(format!("Program.{extension}"));
            for xml in [
                plan(&system, &tape, &mgl).unwrap().mgl,
                favorite_mgl(&system, &tape).unwrap().unwrap(),
            ] {
                assert!(
                    xml.find("BASIC.rom").unwrap()
                        < xml.find(&format!("Program.{extension}")).unwrap()
                );
                assert!(
                    xml.contains("type=\"f\" index=\"1\"")
                        && xml.contains("type=\"f\" index=\"2\""),
                    "{xml}"
                );
            }
        }
        let sg = shipped_system("SG1000", vec![dir.to_owned()]);
        assert!(plan(&sg, &dir.join("Game.sg"), &mgl)
            .unwrap()
            .mgl
            .contains("index=\"0\""));
        let explicit = dir.join("Tape.mgl");
        assert!(plan(&system, &explicit, &mgl).unwrap().mgl.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn new_computer_launches_preserve_private_fm8_status_and_correct_media_slots() {
        let root =
            std::env::temp_dir().join(format!("degauss-computer-130-{}", std::process::id()));
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        for name in [
            "Laser500_20261123",
            "MacIIci_20261125",
            "FM-7_20261123",
            "PC8001_20261118",
            "VG5000_20261121",
            "Pasopia7_20261120",
            "MSX_20260603",
            "MSX_20261118",
            "SunSparcStation20_55mhz_20261114",
            "SunSparcStation20_60mhz_20261119",
        ] {
            std::fs::write(root.join(format!("_Computer/{name}.rbf")), b"core").unwrap();
        }
        let cfg = [0xa4u8; 16];
        std::fs::write(root.join("config/FM-7_v4.CFG"), cfg).unwrap();
        let mgl = root.join("launch.mgl");
        for (id, formats) in [
            (
                "LASER500",
                &[
                    ("bin", "f", 1),
                    ("prg", "f", 1),
                    ("nic", "s", 0),
                    ("dsk", "s", 0),
                    ("cas", "s", 2),
                    ("wav", "s", 2),
                ][..],
            ),
            (
                "MACIICI",
                &[
                    ("dsk", "s", 0),
                    ("vhd", "s", 2),
                    ("toast", "s", 4),
                    ("iso", "s", 4),
                ][..],
            ),
            ("VG5000", &[("k7", "f", 1), ("wav", "f", 1)][..]),
            (
                "Pasopia7",
                &[
                    ("d88", "s", 0),
                    ("bin", "s", 3),
                    ("cas", "s", 2),
                    ("wav", "s", 2),
                ][..],
            ),
            ("PC8001", &[("cas", "f", 1)][..]),
            (
                "MSX",
                &[
                    ("vhd", "s", 0),
                    ("rom", "f", 3),
                    ("cas", "f", 5),
                    ("dsk", "s", 1),
                ][..],
            ),
            (
                "MSX1",
                &[
                    ("vhd", "s", 0),
                    ("rom", "f", 3),
                    ("cas", "f", 5),
                    ("dsk", "s", 1),
                ][..],
            ),
            ("SunSparcStation", &[("iso", "s", 2), ("vhd", "s", 0)][..]),
        ] {
            let games = root.join("games").join(id);
            std::fs::create_dir_all(&games).unwrap();
            let system = shipped_system(id, vec![games.clone()]);
            assert!(
                !system.accepts(&games.join("boot.rom"))
                    || id == "MSX"
                    || id == "MSX1"
                    || id == "PC8001"
            );
            for &(ext, kind, index) in formats {
                let path = games.join(format!("Disk.{ext}"));
                std::fs::write(&path, b"media").unwrap();
                assert!(system.accepts(&path), "{id} .{ext}");
                if id == "MSX1" && matches!(ext, "cas" | "vhd") {
                    let mut prefs = crate::settings::Settings::default();
                    prefs.launch_cores.insert("MSX1".into(), "primary".into());
                    let launch = crate::browse::Launch::File(path.clone());
                    let family =
                        crate::game_launch_cores::effective_for_media(&prefs, id, &launch, &system);
                    assert_eq!(family, Some("unified-msx"));
                    let primary_nightly = "_Unstable/MSX1_unstable_20260603_abcd.rbf";
                    let mut pinned = prefs.clone();
                    pinned
                        .core_choices
                        .insert(id.into(), primary_nightly.into());
                    let inherited =
                        crate::game_launch_cores::effective_version(&pinned, id, &launch, &system);
                    let plan =
                        plan_with_selections(&system, &path, &mgl, &root, false, inherited, family)
                            .unwrap();
                    assert!(plan.mgl.contains("MSX_20261118"));
                    assert_eq!(
                        crate::game_launch_cores::effective_version(
                            &pinned,
                            id,
                            &crate::browse::Launch::File(games.join("Game.rom")),
                            &system
                        ),
                        Some(primary_nightly)
                    );
                    let unified_nightly = "_Unstable/MSX_unstable_20261119_abcd.rbf";
                    pinned
                        .core_choices
                        .insert(id.into(), unified_nightly.into());
                    assert_eq!(
                        crate::game_launch_cores::effective_version(&pinned, id, &launch, &system),
                        Some(unified_nightly)
                    );
                    crate::game_launch_cores::set_version(
                        &mut pinned,
                        id,
                        &crate::game_launch_cores::key(&launch),
                        Some(primary_nightly),
                    );
                    assert_eq!(
                        crate::game_launch_cores::effective_version(&pinned, id, &launch, &system),
                        Some(primary_nightly)
                    );
                    assert!(
                        plan_with_selections(&system, &path, &mgl, &root, false, None, family)
                            .is_ok()
                    );
                    assert_eq!(
                        crate::game_launch_cores::effective_for_media(
                            &prefs,
                            id,
                            &crate::browse::Launch::File(games.join("Game.rom")),
                            &system
                        ),
                        Some("primary")
                    );
                    assert!(game_core_selectable(
                        &system,
                        &crate::browse::Launch::File(path.clone())
                    ));
                    assert!(plan_with_selections(
                        &system,
                        &path,
                        &mgl,
                        &root,
                        false,
                        None,
                        Some("primary")
                    )
                    .is_err());
                    assert!(plan_with_selections(
                        &system,
                        &path,
                        &mgl,
                        &root,
                        false,
                        None,
                        Some("unified-msx")
                    )
                    .is_ok());
                    let mut fixed = system.clone();
                    let profile = fixed
                        .compatible_cores
                        .iter_mut()
                        .find(|p| p.id == "unified-msx")
                        .unwrap();
                    profile
                        .launch
                        .iter_mut()
                        .find(|r| r.extensions.iter().any(|e| e == ext))
                        .unwrap()
                        .rbf = Some("_Computer/Fixed".into());
                    assert!(!game_core_selectable(
                        &fixed,
                        &crate::browse::Launch::File(path.clone())
                    ));
                }
                let plan =
                    plan_with_selections(&system, &path, &mgl, &root, false, None, None).unwrap();
                let doc = roxmltree::Document::parse(&plan.mgl).unwrap();
                let slot = doc.descendants().find(|n| n.has_tag_name("file")).unwrap();
                assert_eq!(
                    (slot.attribute("type"), slot.attribute("index")),
                    (Some(kind), Some(index.to_string().as_str())),
                    "{id} .{ext}"
                );
            }
        }
        let oldmsx = shipped_system("MSX", vec![root.join("games/MSX")]);
        let legacy = root.join("legacy-card");
        std::fs::create_dir_all(legacy.join("_Computer")).unwrap();
        std::fs::write(legacy.join("_Computer/MSX_20260603.rbf"), b"core").unwrap();
        let old = plan_with_selections(
            &oldmsx,
            &root.join("games/MSX/Disk.vhd"),
            &mgl,
            &legacy,
            false,
            None,
            None,
        )
        .unwrap();
        assert!(old.mgl.contains("index=\"1\"") && old.mgl.contains("MSX_20260603"));
        assert!(plan_with_selections(
            &oldmsx,
            &root.join("games/MSX/Disk.cas"),
            &mgl,
            &legacy,
            false,
            None,
            None
        )
        .is_err());
        let fm = shipped_system("FM-7", vec![root.join("games/FM-7")]);
        std::fs::create_dir_all(root.join("games/FM-7")).unwrap();
        let tape = root.join("games/FM-7/Cassette.t77");
        std::fs::write(&tape, b"cassette").unwrap();
        let fm8 = plan_with_selections(&fm, &tape, &mgl, &root, false, None, Some("fm8")).unwrap();
        assert!(fm8.mgl.contains("DegaussFM8") && fm8.mgl.contains("same_dir=\"1\""));
        let (dest, status) = fm8.boot_file.unwrap();
        assert_eq!(dest, root.join("config/DegaussFM8_v4.CFG"));
        let mut expected = cfg;
        expected[2] &= 0x7f;
        expected[3] |= 1;
        assert_eq!(status, expected);
        assert_eq!(std::fs::read(root.join("config/FM-7_v4.CFG")).unwrap(), cfg);
        let saved = favorite_mgl_with_selections(&fm, &tape, &root, false, None, Some("fm8"))
            .unwrap()
            .unwrap();
        assert!(
            !dest.exists(),
            "planning alone must not write a machine profile"
        );
        let favorite =
            save_library_favorite(&root, &fm, &root.join("_@Favorites"), "FM8 tape", &saved)
                .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), expected);
        assert_eq!(std::fs::read_to_string(&favorite).unwrap(), saved);
        assert_eq!(std::fs::read(root.join("config/FM-7_v4.CFG")).unwrap(), cfg);
        // A user's equal slot tables do not make the FM-7 and FM-8 the
        // same machine. A copied favourite must recreate its own profile.
        let mut equal_slots = fm.clone();
        equal_slots
            .compatible_cores
            .iter_mut()
            .find(|p| p.id == "fm8")
            .unwrap()
            .launch
            .clone_from(&fm.launch);
        std::fs::remove_file(&dest).unwrap();
        let retained =
            plan_with_selections(&equal_slots, &favorite, &mgl, &root, false, None, None).unwrap();
        assert_eq!(
            retained
                .boot_file
                .as_ref()
                .map(|(path, bytes)| (path, bytes.as_slice())),
            Some((&dest, expected.as_slice()))
        );
        let active = if retained.mgl.is_empty() {
            &saved
        } else {
            &retained.mgl
        };
        assert!(active.contains(">DegaussFM8</setname>"));
        let explicit_primary = plan_with_selections(
            &equal_slots,
            &favorite,
            &mgl,
            &root,
            false,
            None,
            Some("primary"),
        )
        .unwrap();
        assert!(
            explicit_primary.boot_file.is_none() && !explicit_primary.mgl.contains("DegaussFM8")
        );
        std::fs::write(&dest, expected).unwrap();
        assert!(
            plan_with_selections(&fm, &tape, &mgl, &root, false, None, Some("fm8"))
                .unwrap()
                .boot_file
                .is_none()
        );
        #[cfg(unix)]
        {
            std::fs::remove_file(&dest).unwrap();
            std::os::unix::fs::symlink(root.join("config/FM-7_v4.CFG"), &dest).unwrap();
            assert!(fm8_profile_file(&root).is_err());
            assert_eq!(std::fs::read(root.join("config/FM-7_v4.CFG")).unwrap(), cfg);
        }
        assert!(
            plan_with_selections(&fm, &tape, &mgl, &root, false, None, None)
                .unwrap()
                .boot_file
                .is_none()
        );
        let mut pas = shipped_system("Pasopia7", vec![root.join("games/Pasopia7")]);
        let malformed = root.join("bad-base-profile");
        let base_profile = malformed.join("config/FM-7_v4.CFG");
        std::fs::create_dir_all(&base_profile).unwrap();
        assert!(fm8_profile_file(&malformed).is_err());
        std::fs::remove_dir(&base_profile).unwrap();
        std::fs::write(&base_profile, [0; 17]).unwrap();
        assert!(fm8_profile_file(&malformed).is_err());
        assert!(!pas.accepts(Path::new("RAMPAC_blank.bin")));
        pas.rbf = "_Unofficial/Pasopia7_20260401".into();
        assert!(!pas.accepts(Path::new("RAMPAC_blank.bin")) && pas.accepts(Path::new("Game.bin")));
        let laser = shipped_system("LASER500", vec![root.join("games/LASER500")]);
        assert!(laser.accepts(Path::new("RAMPAC_blank.bin")));
        // An index written before the rule changed could legitimately contain both.
        let old_folder = root.join("old-pasopia-index");
        std::fs::create_dir_all(&old_folder).unwrap();
        for name in ["RAMPAC_blank.bin", "Playable.bin"] {
            std::fs::write(old_folder.join(name), [0u8]).unwrap();
        }
        let previous = shipped_system("LASER500", vec![old_folder]);
        let library = crate::browse::Library::open(&previous).unwrap();
        let cached = crate::cache::build_system(&library);
        let listed = |c: &crate::cache::SystemCache| {
            c.get(&library.start())
                .unwrap()
                .rows
                .iter()
                .filter_map(|r| {
                    if let crate::browse::Kind::Play(crate::browse::Launch::File(p)) = &r.kind {
                        p.file_name()?.to_str().map(str::to_owned)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            listed(&cached.clone().without_support_files(&previous)).len(),
            2
        );
        let shown = cached.without_support_files(&pas);
        assert_eq!(listed(&shown), ["Playable.bin"]);
        assert_eq!(shown.summary(&library.start()).games, 1);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn apple_disk_detection_preserves_custom_declarations() {
        for (id, file) in [("AppleIIGS", "override.po"), ("AppleLisa", "override.img")] {
            let path = Path::new(file);
            let system = shipped_system(id, Vec::new());
            let mut priority = system.clone();
            let mut custom = system.launch[0].clone();
            custom.index = 4;
            priority.launch.insert(0, custom);
            // Files can be offline: custom rules do not require a header read.
            assert_eq!(rule_for(&priority, path).unwrap().index, 4);
            let mut other_core = system.clone();
            other_core.launch[1].rbf = Some("_Computer/Custom".into());
            assert_eq!(rule_for(&other_core, path).unwrap().index, 0);
            let mut other_type = system.clone();
            other_type.launch[1].kind = "f".into();
            assert_eq!(rule_for(&other_type, path).unwrap().index, 0);
            let mut reordered = system;
            reordered.launch.swap(0, 1);
            assert_eq!(
                rule_for(&reordered, path).unwrap().index,
                reordered.launch[0].index
            );
        }
    }

    #[test]
    fn apple_favourite_conversion_preserves_disk_replacements() {
        let dir = std::env::temp_dir().join(crate::web::random_token().unwrap());
        std::fs::create_dir(&dir).unwrap();
        let saved = dir.join("Saved.mgl");
        for (id, ext, bytes, drive, other) in [
            ("AppleIIGS", "dsk", 143360, 3, 2),
            ("AppleLisa", "img", 9728 * 532, 0, 1),
        ] {
            let target = shipped_system(id, vec![dir.clone()]);
            let mut single = target.clone();
            single.launch.retain(|rule| rule.index != other);
            let disk = |name: &str, size| {
                let path = dir.join(format!("{name}.{ext}"));
                std::fs::File::create(&path).unwrap().set_len(size).unwrap();
                format!(
                    r#"<file type="s" index="{drive}" path="{}"/>"#,
                    path.display()
                )
            };
            let first = disk("first", bytes);
            let second = disk("second", 819200);
            let next = disk("next", 819200);
            let profile =
                |a: &str, b: &str| format!("<mistergamedescription>{a}{b}</mistergamedescription>");
            for xml in [profile(&first, &second), profile(&second, &first)] {
                assert!(favorite_profile_slots(&xml, &saved, &single, &target, &target).is_err());
                assert_eq!(
                    favorite_profile_slots(&xml, &saved, &single, &single, &target).unwrap(),
                    xml
                );
            }
            let same = profile(&second, &next);
            assert_eq!(
                favorite_profile_slots(&same, &saved, &single, &target, &target).unwrap(),
                same.replace(&format!("index=\"{drive}\""), &format!("index=\"{other}\""))
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn iigs_favourite_keeps_explicit_smartport_disks() {
        let dir = std::env::temp_dir().join(crate::web::random_token().unwrap());
        std::fs::create_dir(&dir).unwrap();
        let saved = dir.join("Saved.mgl");
        let disk = dir.join("Volume.dsk");
        std::fs::File::create(&disk)
            .unwrap()
            .set_len(5 * 1024 * 1024)
            .unwrap();
        let shipped = shipped_system("AppleIIGS", vec![dir.clone()]);
        let mut previous = shipped.clone();
        previous.launch.retain(|rule| rule.index != 2);
        for slot in [0, 1, 7, 8] {
            let xml = format!(
                r#"<mistergamedescription><file type="s" index="{slot}" path="{}"/></mistergamedescription>"#,
                disk.display()
            );
            for (from, to) in [(&previous, &shipped), (&shipped, &previous)] {
                assert_eq!(
                    favorite_profile_slots(&xml, &saved, from, to, &shipped).unwrap(),
                    xml
                );
            }
        }
        // A normal .dsk launch still requires a recognised floppy layout.
        assert!(rule_for(&shipped, &disk).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn relative_apple_favourite_resolves_the_owners_disk_before_selecting_a_slot() {
        let dir = std::env::temp_dir().join(format!(
            "degauss-relative-apple-{}",
            crate::web::random_token().unwrap()
        ));
        std::fs::create_dir(&dir).unwrap();
        for (id, file, slot) in [("AppleIIGS", "Drive.po", 2), ("AppleLisa", "Drive.img", 1)] {
            let target = shipped_system(id, vec![dir.clone()]);
            let mut source = target.clone();
            source.launch.retain(|rule| rule.index == 0);
            let disk = dir.join(file);
            std::fs::File::create(&disk)
                .unwrap()
                .set_len(819200)
                .unwrap();
            let favourite = dir.join("Favourites/Launch.mgl");
            let xml = format!(
                r#"<mistergamedescription><file type="s" index="0" path="{file}"/></mistergamedescription>"#
            );
            let from_single =
                favorite_profile_slots(&xml, &favourite, &source, &target, &target).unwrap();
            let mut upper_source = source.clone();
            for rule in &mut upper_source.launch {
                rule.kind.make_ascii_uppercase();
            }
            let converted_upper =
                favorite_profile_slots(&xml, &favourite, &upper_source, &target, &target).unwrap();
            let converted = xml.replace("index=\"0\"", &format!("index=\"{slot}\""));
            assert_eq!(converted_upper, from_single);
            if id == "AppleIIGS" {
                // 1.3.4 saved the explicit SmartPort slot on these images.
                assert_eq!(from_single, xml);
                let mut custom = source.clone();
                custom.rbf = "_Computer/Custom".into();
                assert_eq!(
                    favorite_profile_slots(&xml, &favourite, &custom, &target, &target).unwrap(),
                    xml
                );
            } else {
                assert_eq!(from_single, converted);
            }
            // A favourite saved with an inferred slot must convert back to
            // the original single-drive profile, in both path forms.
            let relative =
                favorite_profile_slots(&converted, &favourite, &target, &source, &target);
            let absolute = favorite_mgl(&target, &disk).unwrap().unwrap();
            let restored = favorite_profile_slots(&absolute, &favourite, &target, &source, &target);
            // A 1.3.4 favourite still names the declared first slot, even
            // when a current frontend would choose a different drive.
            let mut alternate = source.clone();
            alternate.rbf = "_Computer/Custom".into();
            let legacy = favorite_profile_slots(&xml, &favourite, &target, &alternate, &target);
            // A single-drive alternate cannot keep a floppy and a hard disk
            // mounted together. Refuse either ordering, not just the second.
            let block = if id == "AppleIIGS" {
                "Disk.hdv"
            } else {
                "Disk.vhd"
            };
            let primary = format!(r#"<file type="s" index="0" path="{block}"/>"#);
            let repeated = xml.replace("<file ", &format!("{primary}<file "));
            assert_eq!(
                favorite_profile_slots(&repeated, &favourite, &target, &alternate, &target)
                    .unwrap(),
                repeated
            );
            for two in [
                converted.replace("<file ", &format!("{primary}<file ")),
                converted.replace("</mister", &format!("{primary}</mister")),
            ] {
                assert!(
                    favorite_profile_slots(&two, &favourite, &target, &alternate, &target).is_err()
                );
                assert_eq!(
                    favorite_profile_slots(&two, &favourite, &target, &target, &target).unwrap(),
                    two
                );
            }
            // Saved MGLs use lowercase even when the profile declares S.
            let mut upper = target.clone();
            for rule in &mut upper.launch {
                rule.kind.make_ascii_uppercase();
            }
            for saved in [&converted, &xml] {
                assert_eq!(
                    favorite_profile_slots(saved, &favourite, &upper, &alternate, &target).unwrap(),
                    xml
                );
            }
            if id == "AppleIIGS" {
                let secondary = xml.replace("index=\"0\"", "index=\"5\"");
                assert!(favorite_profile_slots(
                    &secondary, &favourite, &target, &alternate, &target
                )
                .is_err());
            }
            std::fs::remove_file(disk).unwrap();
            assert_eq!(legacy.unwrap(), xml);
            assert_eq!(relative.unwrap(), xml);
            assert_eq!(
                restored.unwrap(),
                absolute.replace(&format!("index=\"{slot}\""), "index=\"0\"")
            );
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn apple_disk_inference_respects_the_selected_compatible_profile() {
        let root = std::env::temp_dir().join(format!(
            "degauss-apple-profile-{}",
            crate::web::random_token().unwrap()
        ));
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        std::fs::write(root.join("_Computer/Apple-IIgs.rbf"), b"primary").unwrap();
        std::fs::write(root.join("_Computer/Alternate.rbf"), b"alternate").unwrap();
        let disk = root.join("Volume.dsk");
        std::fs::File::create(&disk)
            .unwrap()
            .set_len(5242880)
            .unwrap();
        let mut sys = shipped_system("AppleIIGS", vec![root.clone()]);
        let mut volume = sys.launch[0].clone();
        volume.extensions = vec!["dsk".into()];
        sys.compatible_cores.push(crate::config::CoreProfile {
            id: "alternate".into(),
            label: "Alternate".into(),
            rbf: "_Computer/Alternate".into(),
            setname: None,
            same_dir: false,
            launch: vec![volume],
            minimum_build: None,
        });
        let target = crate::browse::Launch::File(disk.clone());
        let path = root.join("send.mgl");
        // The primary accepts DSK floppies only. Its layout probe cannot
        // veto an explicit block-device rule in a different profile.
        assert!(plan(&sys, &disk, &path).is_err());
        assert!(game_core_selectable(&sys, &target));
        let selected = Some("alternate");
        let plan = plan_with_selections(&sys, &disk, &path, &root, false, None, selected).unwrap();
        let favorite = favorite_mgl_with_selections(&sys, &disk, &root, false, None, selected)
            .unwrap()
            .unwrap();
        for xml in [plan.mgl, favorite] {
            assert!(xml.contains("<rbf>_Computer/Alternate</rbf>"));
            assert!(xml.contains("type=\"s\" index=\"0\""));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn iigs_first_matching_rules_keep_legacy_drive_choices() {
        let system = shipped_system("AppleIIGS", Vec::new());
        // The 1.3.4 frontend reads the first rule for each extension.
        for (ext, slot) in [
            ("hdv", 0),
            ("po", 0),
            ("2mg", 0),
            ("woz", 2),
            ("dsk", 3),
            ("do", 3),
            ("nib", 3),
        ] {
            let name = format!("Drive.{ext}");
            assert_eq!(
                system.rule_for(Path::new(&name)).unwrap().index,
                slot,
                "{ext}"
            );
        }
    }

    #[test]
    fn apple_disk_layout_drives_launch_and_favourite_without_overriding_custom_slots() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!(
            "degauss-apple-disks-{}",
            crate::web::random_token().unwrap()
        ));
        std::fs::create_dir(&root).unwrap();
        let iigs = shipped_system("AppleIIGS", vec![root.clone()]);
        let lisa = shipped_system("AppleLisa", vec![root.clone()]);
        let check = |system: &SystemConfig, name: &str, size: u64, data: &[u8], drive: u8| {
            let path = root.join(name);
            let mut file = std::fs::File::create(&path).unwrap();
            file.write_all(data).unwrap();
            file.set_len(size).unwrap();
            assert!(system.accepts(&path), "{name}");
            let launch = plan(system, &path, &root.join("send.mgl")).unwrap();
            for xml in [launch.mgl, favorite_mgl(system, &path).unwrap().unwrap()] {
                assert!(
                    xml.contains(&format!("type=\"s\" index=\"{drive}\"")),
                    "{name}: {xml}"
                );
            }
        };
        for ext in ["img", "image"] {
            let name = format!("Lisa.{ext}");
            check(&lisa, &name, 9728 * 532, &[], 0);
            for size in [
                409600, 409684, 419284, 819200, 819284, 838484, 871424, 871508, 891932, 892928,
            ] {
                check(&lisa, &name, size, &[], 1);
            }
        }
        for ext in ["dc", "dc4", "dc42", "dsk"] {
            check(&lisa, &format!("Lisa.{ext}"), 419284, &[], 1);
        }
        check(&lisa, "Disk.vhd", 9728 * 532, &[], 0);
        for ext in ["po", "dsk"] {
            let name = format!("IIgs.{ext}");
            check(&iigs, &name, 819200, &[], 2);
            check(&iigs, &name, 143360, &[], 3);
        }
        check(&iigs, "Disk.nib", 232960, &[], 3);
        check(&iigs, "Disk.dsk", 232960, &[], 3);
        let mut smartport = iigs.clone();
        smartport.rbf = "_Computer/Custom".into();
        smartport.launch.retain(|r| r.index == 0);
        let saved_drive = |name: &str, slot| {
            let saved = favorite_mgl(&smartport, &root.join(name)).unwrap().unwrap();
            assert!(saved.contains(r#"type="s" index="0""#));
            assert_eq!(
                favorite_profile_slots(&saved, &root.join("Saved.mgl"), &smartport, &iigs, &iigs)
                    .unwrap(),
                saved.replace("index=\"0\"", &format!("index=\"{slot}\""))
            );
        };
        // Both floppy sizes can be explicit SmartPort disks in legacy MGLs.
        for size in [143360, 819200] {
            check(
                &iigs,
                "Saved.po",
                size,
                &[],
                if size == 143360 { 3 } else { 2 },
            );
            saved_drive("Saved.po", 0);
        }
        for ext in ["po", "hdv", "iso", "img"] {
            check(&iigs, &format!("Volume.{ext}"), 5242880, &[], 0);
            check(&iigs, &format!("Small.{ext}"), 455 * 512, &[], 0);
        }
        let mut h = [0u8; 128];
        h[..4].copy_from_slice(b"2IMG");
        h[8] = 64;
        h[24] = 64;
        for (kind, len, slot) in [
            (0, 143360u32, 3),
            (1, 143360, 3),
            (2, 232960, 3),
            (1, 232960, 0),
            (1, 819200, 2),
            (1, 5 * 1024 * 1024, 0),
        ] {
            h[12] = kind;
            h[28..32].copy_from_slice(&len.to_le_bytes());
            check(&iigs, "IIgs.2mg", 64 + u64::from(len), &h, slot);
            saved_drive("IIgs.2mg", if kind == 1 { 0 } else { 3 });
        }
        h[28..32].copy_from_slice(&513u32.to_le_bytes());
        check(&iigs, "Partial.2mg", 64 + 513 + 512, &h, 0);
        assert!(iigs_slot(&h, 64 + 512, "2mg", false).is_err());
        assert!(iigs_slot(&[0; 128], 513, "po", false).is_err());
        h[20..24].copy_from_slice(&1600u32.to_le_bytes());
        h[28..32].fill(0);
        check(&iigs, "IIgs.2mg", 819264, &h, 2);
        saved_drive("IIgs.2mg", 0);
        assert!(iigs_slot(&h, 150, "2mg", false).is_err());
        for (disk_type, index) in [(1, 3), (2, 2)] {
            let mut w = [0u8; 128];
            w[..4].copy_from_slice(b"WOZ2");
            w[12..16].copy_from_slice(b"INFO");
            w[16] = 60;
            w[21] = disk_type;
            check(&iigs, "IIgs.WOZ", 819200, &w, index);
            check(&iigs, "Wrapped.po", 819200, &w, index);
            saved_drive("Wrapped.po", index);
        }
        let mut old = iigs.clone();
        old.launch.retain(|r| r.index == 0);
        check(&old, "custom.po", 819200, &[], 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mac_iici_img_role_uses_native_floppy_geometry_and_scsi_signature() {
        check_mac_img_roles("MACIICI");
    }

    #[test]
    fn mac_se30_img_role_uses_native_floppy_geometry_and_scsi_signature() {
        check_mac_img_roles("MACSE30");
    }

    fn check_mac_img_roles(id: &str) {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("degauss-{id}-img-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sys = shipped_system(id, vec![dir.clone()]);
        let file = dir.join("Disk.img");
        let set = |len: u64, header: &[u8]| {
            let mut f = std::fs::File::create(&file).unwrap();
            f.write_all(header).unwrap();
            f.set_len(len).unwrap();
        };
        for n in [409600, 819200, 737280, 1474560] {
            set(n, &[]);
            assert_eq!(rule_for(&sys, &file).unwrap().index, 0);
            assert!(favorite_mgl(&sys, &file)
                .unwrap()
                .unwrap()
                .contains("index=\"0\""));
        }
        let mut dc = [0u8; 84];
        dc[0] = 4;
        dc[64..68].copy_from_slice(&819200u32.to_be_bytes());
        dc[80] = 1;
        dc[82] = 1;
        set(84 + 819200 + 19200, &dc);
        assert_eq!(rule_for(&sys, &file).unwrap().index, 0);
        set(819200, b"ER");
        let mut upper = sys.clone();
        for r in &mut upper.launch {
            r.kind.make_ascii_uppercase();
        }
        assert_eq!(
            rule_for(&upper, &file).unwrap().index,
            2,
            "MGL mount types are case-insensitive"
        );
        let mut floppy_only = sys.clone();
        floppy_only.launch.retain(|r| r.index == 0);
        let mut custom = sys.clone();
        let mut priority = floppy_only.launch[0].clone();
        priority.index = 4;
        custom.launch.insert(0, priority);
        assert_eq!(
            rule_for(&custom, &file).unwrap().index,
            4,
            "an explicit first custom IMG rule wins"
        );
        assert_eq!(
            rule_for(&floppy_only, &file).unwrap().index,
            0,
            "a custom single IMG slot must not be overridden by the shipped dual-slot detection"
        );
        assert_eq!(
            rule_for(&sys, &file).unwrap().index,
            2,
            "An Apple hard disk must not be mounted as a floppy"
        );
        let favorite = dir.join("Favourites/Launch.mgl");
        let xml = r#"<mistergamedescription><file type="f" index="0" path="Disk.img"/></mistergamedescription>"#;
        let source = floppy_only.rule_for(&file).unwrap();
        let xml = xml.replace("type=\"f\"", &format!("type=\"{}\"", source.kind));
        let converted = favorite_profile_slots(&xml, &favorite, &floppy_only, &sys, &sys).unwrap();
        assert!(
            converted.contains("index=\"2\""),
            "a relative favourite must inspect the disk in its system folder"
        );
        // An archive can contain both kinds of IMG, even with identical
        // uncompressed sizes. The selected member, not a wildcard or size,
        // determines the actual drive.
        let archive = dir.join("Media.zip");
        let built=std::process::Command::new("python3").args(["-c",
            "import sys,zipfile; z=zipfile.ZipFile(sys.argv[1],'w',zipfile.ZIP_DEFLATED); z.writestr('Disk [A].img',b'ER'+bytes(819198)); z.writestr('Disk A.img',bytes(819200)); z.writestr('Short.img',b'ER'); z.close()"])
            .arg(&archive).status().unwrap();
        assert!(built.success());
        assert_eq!(
            rule_for(&sys, &archive.join("Disk [A].img")).unwrap().index,
            2
        );
        assert_eq!(
            rule_for(&sys, &archive.join("Disk A.img")).unwrap().index,
            0
        );
        assert!(matches!(
            rule_for(&sys, &archive.join("Short.img")),
            Err(DegaussError::Io { source, .. }) if source.kind() == std::io::ErrorKind::UnexpectedEof
        ));
        set(12 * 1024 * 1024, b"ER");
        assert_eq!(rule_for(&sys, &file).unwrap().index, 2);
        assert!(favorite_mgl(&sys, &file)
            .unwrap()
            .unwrap()
            .contains("index=\"2\""));
        set(2, b"ER");
        assert!(rule_for(&sys, &file).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn pcjr_core_selection_updates_favourite_slots_without_rewriting_saved_files() {
        let root =
            std::env::temp_dir().join(format!("degauss-pcjr-profiles-{}", std::process::id()));
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        for core in ["PCXT", "PCjr"] {
            std::fs::write(root.join(format!("_Computer/{core}_20261103.rbf")), b"core").unwrap();
        }
        let system = shipped_system("PCjr", vec![root.join("games/PCjr")]);
        let game = root.join("games/PCjr/game.jrc");
        std::fs::create_dir_all(game.parent().unwrap()).unwrap();
        std::fs::write(&game, b"cartridge").unwrap();
        let output = root.join("launch.mgl");
        let generated = plan_with_selections(
            &system,
            &game,
            &output,
            &root,
            false,
            None,
            Some("pcxt-pcjr"),
        )
        .unwrap();
        assert!(generated.mgl.contains("index=\"5\""));
        assert!(generated
            .mgl
            .contains("<setname same_dir=\"1\">PCXT-PCjr</setname>"));
        let saved = root.join("game.mgl");
        let old = favorite_mgl_with_selections(&system, &game, &root, false, None, Some("primary"))
            .unwrap()
            .unwrap();
        assert!(old.contains("index=\"2\""));
        std::fs::write(&saved, &old).unwrap();
        let selected = plan_with_selections(
            &system,
            &saved,
            &output,
            &root,
            false,
            None,
            Some("pcxt-pcjr"),
        )
        .unwrap();
        assert!(selected.mgl.contains("index=\"5\""));
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), old);
        let new =
            favorite_mgl_with_selections(&system, &game, &root, false, None, Some("pcxt-pcjr"))
                .unwrap()
                .unwrap();
        assert!(new.contains("index=\"5\""));
        std::fs::write(&saved, &new).unwrap();
        let selected = plan_with_selections(
            &system,
            &saved,
            &output,
            &root,
            false,
            None,
            Some("primary"),
        )
        .unwrap();
        assert!(selected.mgl.contains("index=\"2\""));
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), new);
        std::fs::create_dir_all(root.join("_RA_Cores/Cores")).unwrap();
        std::fs::write(root.join("_RA_Cores/Cores/PCjr.rbf"), b"core").unwrap();
        std::fs::write(root.join("_RA_Cores/PCjr.mgl"), "<mistergamedescription><rbf>_RA_Cores/Cores/PCjr</rbf><setname same_dir=\"1\">RA_PCjr</setname></mistergamedescription>").unwrap();
        let nightly = "_Unstable/PCjr_unstable_20261104_abcd.rbf";
        std::fs::create_dir_all(root.join("_Unstable")).unwrap();
        std::fs::write(root.join(nightly), b"core").unwrap();
        for (version, reference) in [
            ("ra", "_RA_Cores/Cores/PCjr"),
            (nightly, nightly.trim_end_matches(".rbf")),
        ] {
            let selected =
                plan_with_selections(&system, &saved, &output, &root, false, Some(version), None)
                    .unwrap();
            assert!(selected.mgl.contains(&format!("<rbf>{reference}</rbf>")));
            assert!(selected.mgl.contains("index=\"2\""));
            assert_eq!(std::fs::read_to_string(&saved).unwrap(), new);
        }
        // An explicit two-cartridge PCXT launcher already declares its
        // machine and slots. Automatic must preserve that declaration.
        let explicit = game.parent().unwrap().join("Two cartridges.mgl");
        std::fs::write(
            game.parent().unwrap().join("other.jrc"),
            b"second cartridge",
        )
        .unwrap();
        let explicit_xml = "<mistergamedescription><rbf>_Computer/PCXT</rbf><setname same_dir=\"1\">PCXT-PCjr</setname><file type=\"f\" index=\"5\" path=\"game.jrc\"/><file type=\"f\" index=\"6\" path=\"other.jrc\"/></mistergamedescription>";
        std::fs::write(&explicit, explicit_xml).unwrap();
        let automatic =
            plan_with_selections(&system, &explicit, &output, &root, false, None, None).unwrap();
        let effective = if automatic.mgl.is_empty() {
            explicit_xml
        } else {
            &automatic.mgl
        };
        assert!(effective.contains("_Computer/PCXT"));
        assert!(effective.contains("index=\"5\""));
        assert!(effective.contains("index=\"6\""));
        let standard = plan_with_selections(
            &system,
            &explicit,
            &output,
            &root,
            false,
            Some("standard"),
            None,
        )
        .unwrap();
        let effective = if standard.mgl.is_empty() {
            explicit_xml
        } else {
            &standard.mgl
        };
        assert!(effective.contains("index=\"5\"") && effective.contains("index=\"6\""));
        for version in ["ra", nightly] {
            let error = plan_with_selections(
                &system,
                &explicit,
                &output,
                &root,
                false,
                Some(version),
                None,
            )
            .err()
            .unwrap();
            assert!(error.to_string().contains("media slot"));
        }
        assert_eq!(std::fs::read_to_string(&explicit).unwrap(), explicit_xml);
        std::fs::remove_file(root.join("_Computer/PCXT_20261103.rbf")).unwrap();
        for old in [false, true] {
            if old {
                std::fs::write(root.join("_Computer/PCXT_20261102.rbf"), b"core").unwrap();
            }
            for version in [None, Some("standard")] {
                let error =
                    plan_with_selections(&system, &saved, &output, &root, false, version, None)
                        .err()
                        .unwrap()
                        .to_string();
                assert!(
                    error.contains("PCXT") && error.contains("20261103"),
                    "{error}"
                );
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    use crate::config::LaunchRule;

    const AMIGAVISION_2026_04_GAMES: &[u8] =
        include_bytes!("../tests/fixtures/amigavision-2026-04-games.txt");

    #[test]
    fn active_game_signal_is_exact_path_and_clears_on_core_only_launch() {
        let marker = std::env::temp_dir().join(format!(
            "degauss-activegame-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first = Path::new("/media/fat/games/NES/First Game.nes");
        let second = Path::new("/media/usb0/games/NES/Second Game.nes");
        publish_active_game(Some(first), &marker).unwrap();
        assert_eq!(
            std::fs::read(&marker).unwrap(),
            first.as_os_str().as_encoded_bytes()
        );
        publish_active_game(Some(second), &marker).unwrap();
        assert_eq!(
            std::fs::read(&marker).unwrap(),
            second.as_os_str().as_encoded_bytes()
        );
        publish_active_game(None, &marker).unwrap();
        assert!(std::fs::read(&marker).unwrap().is_empty());
        std::fs::remove_file(&marker).unwrap();

        let error = publish_active_game(Some(first), &std::env::temp_dir()).unwrap_err();
        assert!(matches!(error, DegaussError::Io { .. }));
    }

    fn rule(exts: &[&str], kind: &str, index: u8, delay: u8) -> LaunchRule {
        LaunchRule {
            extensions: exts.iter().map(|s| s.to_string()).collect(),
            rbf: None,
            kind: kind.to_string(),
            index,
            delay,
            reset_delay: None,
            reset_hold: None,
            companion_extensions: Vec::new(),
            companion_index: None,
        }
    }

    #[test]
    fn archive_companions_stay_in_the_selected_virtual_directory() {
        let root = std::env::temp_dir().join(format!("degauss-companion-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let archive = root.join("library.zip");
        std::fs::write(
            &archive,
            crate::zip::tests_archive(&["Game/game.vhd", "Game/disc.chd", "Other/disc.chd"], false),
        )
        .unwrap();
        let mut rule = c64().launch.remove(0);
        rule.companion_extensions = vec!["chd".into()];
        assert_eq!(
            companion_for(&rule, &archive.join("Game/game.vhd")).unwrap(),
            Some(archive.join("Game/disc.chd"))
        );
        std::fs::write(&archive, b"broken archive").unwrap();
        assert!(companion_for(&rule, &archive.join("Game/game.vhd")).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    fn c64() -> SystemConfig {
        SystemConfig {
            preserve_rbf_stem: false,
            name: "C64".into(),
            path: "/media/fat/games/C64".into(),
            extensions: vec!["d64".into(), "prg".into(), "crt".into()],
            rbf: "_Computer/C64".into(),
            launch: vec![
                rule(&["d64", "g64", "t64", "d81"], "s", 0, 1),
                rule(&["prg", "crt", "reu", "tap"], "f", 1, 1),
            ],
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            extra_paths: Vec::new(),
        }
    }

    fn shipped_system(id: &str, paths: Vec<PathBuf>) -> SystemConfig {
        let def = crate::systems::load_table(Path::new("assets/systems.toml"))
            .unwrap()
            .into_iter()
            .find(|system| system.id == id)
            .unwrap_or_else(|| panic!("missing shipped system {id}"));
        crate::systems::FoundSystem {
            def,
            paths,
            logo_dir: None,
            menu_folder: None,
        }
        .to_config()
    }

    #[test]
    fn n64_favourites_keep_a_stable_reference_and_resolve_the_current_regular_build_at_launch() {
        let root =
            std::env::temp_dir().join(format!("degauss-n64-favourite-{}", std::process::id()));
        let games = root.join("games/N64");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::create_dir_all(root.join("_Console")).unwrap();
        let first = root.join("_Console/N64_20260726.rbf");
        std::fs::write(&first, b"standard").unwrap();
        std::fs::write(root.join("_Console/N64_80MHz_20250811.rbf"), b"turbo").unwrap();
        let game = games.join("Game.z64");
        std::fs::write(&game, b"game").unwrap();
        let system = shipped_system("Nintendo64", vec![games]);
        let favorite = favorite_mgl_with_selections(&system, &game, &root, false, None, None)
            .unwrap()
            .unwrap();
        assert!(favorite.contains("<rbf>_Console/N64</rbf>"));
        assert!(!favorite.contains("N64_20260726"));
        let file = root.join("Game.mgl");
        std::fs::write(&file, &favorite).unwrap();
        for date in ["20260726", "20261012"] {
            if date == "20261012" {
                std::fs::remove_file(&first).unwrap();
                std::fs::write(root.join("_Console/N64_20261012.rbf"), b"updated standard")
                    .unwrap();
            }
            let plan = plan_with_selections(
                &system,
                &file,
                &root.join("handoff.mgl"),
                &root,
                false,
                None,
                None,
            )
            .unwrap();
            assert!(plan
                .mgl
                .contains(&format!("<rbf>_Console/N64_{date}</rbf>")));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), favorite);
        }
        let turbo =
            favorite_mgl_with_selections(&system, &game, &root, false, None, Some("n64-turbo"))
                .unwrap()
                .unwrap();
        assert!(turbo.contains("<rbf>_Console/N64_80MHz</rbf>"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn tk2000_tapes_require_the_new_build_without_restricting_existing_disks() {
        let root =
            std::env::temp_dir().join(format!("degauss-tk2000-build-{}", std::process::id()));
        let games = root.join("games/TK2000");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        let system = shipped_system("TK2000", vec![games.clone()]);
        let tape = games.join("Game.CT2");
        let disk = games.join("Disk.dsk");
        let favorite = games.join("Saved.mgl");
        std::fs::write(&tape, b"tape fixture").unwrap();
        std::fs::write(&disk, b"disk fixture").unwrap();
        for date in ["20261108", "20261107", "20261106"] {
            let core = root.join(format!("_Computer/TK2000_{date}.rbf"));
            std::fs::write(&core, b"core").unwrap();
            let handoff = root.join("handoff.mgl");
            let plan = plan_with_selections(&system, &tape, &handoff, &root, false, None, None);
            let disk_plan =
                plan_with_selections(&system, &disk, &handoff, &root, false, None, None).unwrap();
            assert!(disk_plan.mgl.contains("type=\"s\" index=\"0\""));
            if date >= "20261107" {
                assert!(plan.unwrap().mgl.contains("type=\"f\" index=\"2\""));
                let saved = favorite_mgl_with_selections(&system, &tape, &root, false, None, None)
                    .unwrap()
                    .unwrap();
                assert!(saved.contains("<rbf>_Computer/TK2000</rbf>"));
                std::fs::write(&favorite, saved).unwrap();
                assert!(plan_with_selections(
                    &system, &favorite, &handoff, &root, false, None, None
                )
                .unwrap()
                .mgl
                .contains("type=\"f\" index=\"2\""));
            } else {
                assert!(plan.unwrap_err().to_string().contains("20261107"));
                assert!(plan_with_selections(
                    &system, &favorite, &handoff, &root, false, None, None
                )
                .unwrap_err()
                .to_string()
                .contains("20261107"));
            }
            std::fs::remove_file(core).unwrap();
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn acorn_media_uses_the_selected_build_without_changing_existing_launchers() {
        let root = std::env::temp_dir().join(format!("degauss-acorn-build-{}", std::process::id()));
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        let output = root.join("handoff.mgl");
        for (id, dated_builds, media) in [
            (
                "AcornAtom",
                ["20251001", "20261110", "20261111"],
                &[
                    ("vhd", "s", 0, None),
                    ("uef", "f", 1, Some("20261111")),
                    ("csw", "f", 1, Some("20261111")),
                ][..],
            ),
            (
                "AcornElectron",
                ["20220114", "20220211", "20261111"],
                &[
                    ("vhd", "s", 0, None),
                    ("uef", "f", 2, Some("20220211")),
                    ("cas", "f", 2, Some("20261111")),
                    ("adl", "s", 1, Some("20261111")),
                    ("rom", "f", 3, Some("20261111")),
                ][..],
            ),
        ] {
            let games = root.join(format!("games/{id}"));
            std::fs::create_dir_all(&games).unwrap();
            let system = shipped_system(id, vec![games.clone()]);
            let legacy = games.join("Existing MGL.mgl");
            let legacy_index = usize::from(id == "AcornAtom");
            let vhd = games.join("Disk.vhd");
            std::fs::write(&vhd, b"disk fixture").unwrap();
            if id == "AcornElectron" {
                std::fs::write(games.join("boot.ROM"), b"firmware fixture").unwrap();
                std::fs::write(games.join("Game.ROM"), b"cartridge fixture").unwrap();
            }
            let existing = format!(
                "<mistergamedescription><rbf>_Computer/{id}</rbf><file delay=\"1\" type=\"s\" index=\"{legacy_index}\" path=\"{}\"/></mistergamedescription>",
                vhd.display()
            );
            std::fs::write(&legacy, &existing).unwrap();
            for date in dated_builds {
                let reference = format!("_Computer/{id}_{date}");
                let core = root.join(format!("{reference}.rbf"));
                std::fs::write(&core, b"core fixture").unwrap();
                let plan =
                    plan_with_selections(&system, &legacy, &output, &root, false, None, None)
                        .unwrap();
                assert!(plan.mgl.contains("type=\"s\" index=\"0\""));
                assert_eq!(std::fs::read_to_string(&legacy).unwrap(), existing);
                if id == "AcornElectron" {
                    let firmware = games.join("Firmware Setup.mgl");
                    let text = existing.replace(
                        "</mistergamedescription>",
                        "<file delay=\"1\" type=\"f\" index=\"0\" path=\"boot.ROM\"/></mistergamedescription>",
                    );
                    std::fs::write(&firmware, &text).unwrap();
                    let plan =
                        plan_with_selections(&system, &firmware, &output, &root, false, None, None)
                            .unwrap();
                    assert!(plan.mgl.contains("type=\"f\" index=\"0\""));
                    assert_eq!(std::fs::read_to_string(&firmware).unwrap(), text);

                    let cartridge = games.join("Second Cartridge.mgl");
                    std::fs::write(
                        &cartridge,
                        text.replace("index=\"0\" path=\"boot.ROM", "index=\"4\" path=\"Game.ROM"),
                    )
                    .unwrap();
                    let plan = plan_with_selections(
                        &system, &cartridge, &output, &root, false, None, None,
                    );
                    if date < "20261111" {
                        assert!(plan.unwrap_err().to_string().contains("20261111"));
                    } else {
                        assert!(plan.unwrap().mgl.contains("type=\"f\" index=\"4\""));
                    }
                }
                for &(extension, kind, index, minimum) in media {
                    let game = games.join(format!("Test.{}", extension.to_ascii_uppercase()));
                    std::fs::write(&game, b"media fixture").unwrap();
                    let plan =
                        plan_with_selections(&system, &game, &output, &root, false, None, None);
                    let favorite =
                        favorite_mgl_with_selections(&system, &game, &root, false, None, None);
                    if let Some(minimum) = minimum.filter(|minimum| date < *minimum) {
                        assert!(plan.unwrap_err().to_string().contains(minimum));
                        assert!(favorite.unwrap_err().to_string().contains(minimum));
                        continue;
                    }
                    let slot = format!("type=\"{kind}\" index=\"{index}\"");
                    let mgl = plan.unwrap().mgl;
                    assert!(mgl.contains(&slot), "{id}/{date}: {mgl}");
                    assert!(mgl.contains(&format!("<rbf>{reference}</rbf>")));
                    let favorite = favorite.unwrap().unwrap();
                    assert!(
                        favorite.contains(&slot)
                            && favorite.contains(&format!("<rbf>_Computer/{id}</rbf>"))
                    );
                }
                std::fs::remove_file(core).unwrap();
            }

            // A fully dated, explicit MGL is passed to Main as-is, including
            // secondary media and setup elements the catalogue does not own.
            let reference = format!("_Computer/{id}_{}", dated_builds[2]);
            std::fs::write(root.join(format!("{reference}.rbf")), b"core fixture").unwrap();
            let setup = existing.replace(&format!("_Computer/{id}"), &reference);
            std::fs::write(&legacy, &setup).unwrap();
            let plan =
                plan_with_selections(&system, &legacy, &output, &root, false, None, None).unwrap();
            assert!(plan.mgl.is_empty() && plan.command.contains(legacy.to_str().unwrap()));
            assert_eq!(std::fs::read_to_string(&legacy).unwrap(), setup);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn november_computer_media_use_the_shipped_slots_and_keep_legacy_routes() {
        let root =
            std::env::temp_dir().join(format!("degauss-media-20261118-{}", std::process::id()));
        let cores = root.join("_Computer");
        std::fs::create_dir_all(&cores).unwrap();
        let output = root.join("generated.mgl");
        type Route<'a> = (&'a str, &'a str, u8, Option<&'a str>);
        for (id, basename, routes) in [
            (
                "SVI328",
                "Svi328",
                &[
                    ("dsk", "s", 0, Some("20261117")),
                    ("cas", "f", 2, None),
                    ("rom", "f", 1, None),
                    ("bin", "f", 1, None),
                ][..],
            ),
            (
                "Laser",
                "Laser310",
                &[
                    ("dsk", "s", 1, Some("20261118")),
                    ("cas", "s", 0, Some("20261118")),
                    ("wav", "s", 0, Some("20261118")),
                    ("vz", "f", 1, None),
                ],
            ),
            (
                "Lynx48",
                "Lynx48",
                &[
                    ("ldf", "s", 0, Some("20261118")),
                    ("tzx", "f", 1, Some("20261118")),
                    ("wav", "f", 1, Some("20261118")),
                    ("tap", "f", 1, None),
                ],
            ),
        ] as [(&str, &str, &[Route<'_>]); 3]
        {
            let games = root.join("games").join(id);
            std::fs::create_dir_all(&games).unwrap();
            let system = shipped_system(id, vec![games.clone()]);
            for date in ["20250907", "20261117", "20261118"] {
                let core = cores.join(format!("{basename}_{date}.rbf"));
                std::fs::write(&core, b"core").unwrap();
                for &(ext, kind, index, minimum) in routes {
                    let game = games.join(format!("Game.{ext}"));
                    std::fs::File::create(&game)
                        .unwrap()
                        .set_len(if id == "SVI328" && ext == "dsk" {
                            172_032
                        } else {
                            128
                        })
                        .unwrap();
                    let plan =
                        plan_with_selections(&system, &game, &output, &root, false, None, None);
                    let favorite =
                        favorite_mgl_with_selections(&system, &game, &root, false, None, None);
                    if let Some(minimum) = minimum.filter(|min| date < *min) {
                        assert!(
                            plan.unwrap_err().to_string().contains(minimum),
                            "{id} {ext}"
                        );
                        assert!(favorite.unwrap_err().to_string().contains(minimum));
                        continue;
                    }
                    let text = plan.unwrap().mgl;
                    let slot = format!("type=\"{kind}\" index=\"{index}\"");
                    assert!(text.contains(&slot), "{text}");
                    assert!(favorite.unwrap().unwrap().contains(&slot));
                    if id == "SVI328" && ext == "dsk" {
                        assert!(text.find("<file").unwrap() < text.find("<reset").unwrap());
                    }
                }
                if id == "SVI328" || id == "Laser" {
                    let second = if id == "SVI328" { 1 } else { 2 };
                    let explicit = games.join("Two drives.mgl");
                    let text = format!(
                        r#"<mistergamedescription><rbf>_Computer/{basename}_{date}</rbf><file type="s" index="{second}" path="Game.dsk"/></mistergamedescription>"#
                    );
                    std::fs::write(&explicit, &text).unwrap();
                    let plan = plan_with_selections(
                        &system,
                        &explicit,
                        &output,
                        &root,
                        false,
                        Some("ra"),
                        None,
                    );
                    if date < "20261118" {
                        assert!(plan.unwrap_err().to_string().contains("20261118"));
                    } else {
                        assert!(plan.unwrap().mgl.is_empty());
                    }
                    assert_eq!(std::fs::read_to_string(&explicit).unwrap(), text);
                }
                std::fs::remove_file(core).unwrap();
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn svi_floppy_geometry_and_blank_recording_template_only_filter_that_library() {
        let root =
            std::env::temp_dir().join(format!("degauss-svi-geometry-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let svi = shipped_system("SVI328", vec![root.clone()]);
        let laser = shipped_system("Laser", vec![root.clone()]);
        for (name, size) in [
            ("Single.dsk", 172_032),
            ("Double.DSK", 346_112),
            ("Other.dsk", 100),
            ("blank_tape_64k.CAS", 65536),
            ("Recorded.cas", 65536),
        ] {
            std::fs::File::create(root.join(name))
                .unwrap()
                .set_len(size)
                .unwrap();
        }
        let archive = root.join("Inside.zip");
        std::fs::write(
            &archive,
            crate::zip::tests_archive(&["Wrong.dsk", "blank_tape_64k.cas", "Only.cas"], false),
        )
        .unwrap();
        let lib = crate::browse::Library::open(&svi).unwrap();
        let (rows, stats) = lib.list(&lib.start(), false).unwrap();
        assert_eq!(stats.games, 4);
        assert!(rows.iter().any(|r|matches!(&r.kind,crate::browse::Kind::Play(crate::browse::Launch::File(p)) if p==&archive.join("Only.cas"))));
        assert!(
            plan(&svi, &root.join("Other.dsk"), &root.join("launch.mgl"))
                .unwrap_err()
                .to_string()
                .contains("172032")
        );
        assert!(laser.accepts_fs_file(&root.join("Other.dsk")).unwrap());
        assert!(laser.accepts(&root.join("blank_tape_64k.cas")));
        let mut pinned = svi.clone();
        pinned.rbf = "_Computer/Svi328_20261118".into();
        assert!(!pinned.accepts_fs_file(&root.join("Other.dsk")).unwrap());
        assert!(!pinned.accepts_sized(Path::new("Archived.dsk"), 1_024));
        assert!(!pinned.accepts(&root.join("blank_tape_64k.cas")));
        assert!(pinned.accepts_fs_file(&root.join("Double.DSK")).unwrap());
        assert!(plan(&pinned, &root.join("Other.dsk"), &root.join("launch.mgl")).is_err());
        let mut unrelated = svi.clone();
        for reference in ["_Computer/Svi328Other_20261118", "_Other/Svi328_20261118"] {
            unrelated.rbf = reference.into();
            assert!(unrelated.accepts_sized(Path::new("Other.dsk"), 1_024));
            assert!(unrelated.accepts(Path::new("blank_tape_64k.cas")));
        }
        // A favourite represents the same disk even if it was replaced after it was saved.
        let cores = root.join("_Computer");
        std::fs::create_dir(&cores).unwrap();
        std::fs::write(cores.join("Svi328_20261118.rbf"), b"core discovery").unwrap();
        let target = root.join("Single.dsk");
        let favorite = root.join("Saved.mgl");
        let output = root.join("launch.mgl");
        let saved = favorite_mgl_with_selections(&svi, &target, &root, false, None, None)
            .unwrap()
            .unwrap();
        let relative = saved.replace(target.to_str().unwrap(), "Single.dsk");
        assert_ne!(relative, saved);
        for xml in [&saved, &relative] {
            std::fs::write(&favorite, xml).unwrap();
            assert!(
                plan_with_selections(&svi, &favorite, &output, &root, false, None, None).is_ok()
            );
        }
        // The final entry is valid in both cases; the earlier drive must also be checked.
        for (disk, valid) in [("Double.DSK", true), ("Other.dsk", false)] {
            let multi = relative.replacen(
                "<file ",
                &format!("<file delay=\"1\" type=\"s\" index=\"1\" path=\"{disk}\"/>\n<file "),
                1,
            );
            assert_ne!(multi, relative);
            std::fs::write(&favorite, &multi).unwrap();
            let result = plan_with_selections(&svi, &favorite, &output, &root, false, None, None);
            if valid {
                assert!(result.is_ok());
            } else {
                assert!(result.unwrap_err().to_string().contains("172032"));
            }
            assert_eq!(std::fs::read_to_string(&favorite).unwrap(), multi);
        }
        std::fs::write(&target, b"not a raw SV-328 disk").unwrap();
        let archived = saved.replace(target.to_str().unwrap(), "Inside.zip/Wrong.dsk");
        for xml in [saved, relative, archived] {
            std::fs::write(&favorite, &xml).unwrap();
            let result = plan_with_selections(&svi, &favorite, &output, &root, false, None, None);
            assert!(result.unwrap_err().to_string().contains("172032"));
            assert_eq!(std::fs::read_to_string(&favorite).unwrap(), xml);
        }
        #[cfg(unix)]
        {
            let link = root.join("Removed disk.dsk");
            std::os::unix::fs::symlink(root.join("no longer present"), &link).unwrap();
            assert!(!svi.accepts_fs_file(&link).unwrap());
            assert!(
                lib.list(&lib.start(), false).is_ok(),
                "a dangling disk must not abort indexing"
            );
            assert!(
                plan(&svi, &link, &output).is_err(),
                "an explicitly launched missing disk still fails"
            );
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn new_computer_media_require_the_matching_delivered_core_but_keep_legacy_media() {
        let root =
            std::env::temp_dir().join(format!("degauss-media-20261114-{}", std::process::id()));
        let cores = root.join("_Computer");
        std::fs::create_dir_all(&cores).unwrap();
        let output = root.join("launch.mgl");
        for (id, previous, minimum, new_media, legacy) in [
            (
                "AcornElectron",
                "20261111",
                "20261114",
                &["adm", "ssd", "dsd"][..],
                "adl",
            ),
            ("SharpMZ2500", "20261104", "20261113", &["hdm"][..], "d88"),
            ("VideoBrain", "20261027", "20261113", &["vbc"][..], "bin"),
        ] {
            let games = root.join("games").join(id);
            std::fs::create_dir_all(&games).unwrap();
            let system = shipped_system(id, vec![games.clone()]);
            let legacy = games.join(format!("Legacy.{legacy}"));
            std::fs::write(&legacy, b"media fixture").unwrap();
            for date in [previous, minimum] {
                let binary = cores.join(format!("{id}_{date}.rbf"));
                std::fs::write(&binary, b"core fixture").unwrap();
                assert!(
                    plan_with_selections(&system, &legacy, &output, &root, false, None, None)
                        .is_ok()
                );
                for extension in new_media {
                    let game = games.join(format!("New.{}", extension.to_ascii_uppercase()));
                    std::fs::write(&game, b"media fixture").unwrap();
                    let plan =
                        plan_with_selections(&system, &game, &output, &root, false, None, None);
                    let favorite =
                        favorite_mgl_with_selections(&system, &game, &root, false, None, None);
                    if date == previous {
                        assert!(
                            plan.unwrap_err().to_string().contains(minimum),
                            "{id}/{extension}"
                        );
                        assert!(
                            favorite.unwrap_err().to_string().contains(minimum),
                            "{id}/{extension}"
                        );
                    } else {
                        assert!(plan
                            .unwrap()
                            .mgl
                            .contains(&format!("_Computer/{id}_{minimum}")));
                        assert!(favorite
                            .unwrap()
                            .unwrap()
                            .contains(&format!("<rbf>_Computer/{id}</rbf>")));
                    }
                }
                std::fs::remove_file(binary).unwrap();
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dated_sharp_and_videobrain_media_follow_only_compatible_native_builds() {
        let root =
            std::env::temp_dir().join(format!("degauss-media-dual-prefix-{}", std::process::id()));
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        std::fs::create_dir_all(root.join("_Unstable")).unwrap();
        let table = crate::systems::load_table(Path::new("assets/systems.toml")).unwrap();
        let output = root.join("handoff.mgl");
        for (id, extension) in [("SharpMZ2500", "hdm"), ("VideoBrain", "vbc")] {
            let games = root.join("games").join(id);
            std::fs::create_dir_all(&games).unwrap();
            let game = games.join(format!("New.{extension}"));
            std::fs::write(&game, b"media fixture").unwrap();
            let latest = format!("_Computer/{id}_20261113");
            let dual = format!("_Computer/{id}_DualSDRAM");
            let profile = format!("dual-sdram:{dual}");
            let old = root.join(format!("{dual}_20261112.rbf"));
            let nightly =
                format!("_Unstable/{id}_DualSDRAM_unstable_20261112_1234_a1b2c3d_DB9.rbf");
            std::fs::write(root.join(format!("{latest}.rbf")), b"standard").unwrap();
            std::fs::write(&old, b"old dual").unwrap();
            std::fs::write(root.join(&nightly), b"old dual nightly").unwrap();
            let system = crate::systems::discover_checked(
                &table,
                &[root.join("games")],
                None,
                &crate::systems::CoreIndex::read(&root),
            )
            .unwrap()
            .into_iter()
            .find(|system| system.def.id == id)
            .unwrap()
            .to_config();

            for version in [Some("standard"), Some(nightly.as_str())] {
                let err = plan_with_selections(
                    &system,
                    &game,
                    &output,
                    &root,
                    false,
                    version,
                    Some(&profile),
                )
                .unwrap_err();
                assert!(err.to_string().contains("20261113"), "{id}: {err}");
            }

            let favorite =
                favorite_mgl_with_selections(&system, &game, &root, false, Some("standard"), None)
                    .unwrap()
                    .unwrap();
            // The lexically later dual filename wins Main's undated prefix.
            assert!(
                favorite.contains(&format!("<rbf degauss-follow-core=\"1\">{latest}</rbf>")),
                "{favorite}"
            );
            let saved = games.join("Saved.mgl");
            std::fs::write(&saved, favorite).unwrap();
            let replacement = format!("_Computer/{id}_20261114");
            std::fs::rename(
                root.join(format!("{latest}.rbf")),
                root.join(format!("{replacement}.rbf")),
            )
            .unwrap();
            let launched =
                plan_with_selections(&system, &saved, &output, &root, false, None, None).unwrap();
            assert!(launched.mgl.contains(&format!(">{replacement}</rbf>")));

            std::fs::rename(old, root.join(format!("{dual}_20261113.rbf"))).unwrap();
            let plan = plan_with_selections(
                &system,
                &game,
                &output,
                &root,
                false,
                Some("standard"),
                Some(&profile),
            )
            .unwrap();
            assert!(plan.mgl.contains(&format!("<rbf>{dual}_20261113</rbf>")));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn acorn_dual_sdram_uses_the_selected_build_and_preserves_the_favorite_reference() {
        let root = std::env::temp_dir().join(format!("degauss-acorn-dual-{}", std::process::id()));
        let cores = root.join("_Computer");
        let nightlies = root.join("_Unstable");
        std::fs::create_dir_all(&cores).unwrap();
        std::fs::create_dir_all(&nightlies).unwrap();
        let table = crate::systems::load_table(Path::new("assets/systems.toml")).unwrap();
        let output = root.join("launch.mgl");

        for (id, extension, slot) in [("AcornAtom", "uef", 1), ("AcornElectron", "cas", 2)] {
            let games = root.join("games").join(id);
            std::fs::create_dir_all(&games).unwrap();
            let game = games.join(format!("Tape.{extension}"));
            std::fs::write(&game, b"tape fixture").unwrap();
            let reference = format!("_Computer/{id}_DualSDRAM");
            let profile = format!("dual-sdram:{reference}");
            let old = root.join(format!("{reference}_20261110.rbf"));
            let new = root.join(format!("{reference}_20261111.rbf"));
            // A current single-SDRAM core must not mask an old selected dual build.
            std::fs::write(cores.join(format!("{id}_20261113.rbf")), b"fixture").unwrap();
            std::fs::write(&old, b"fixture").unwrap();
            let old_nightly =
                format!("_Unstable/{id}_DualSDRAM_unstable_20261110_1234_a1b2c3d_DB9.rbf");
            std::fs::write(root.join(&old_nightly), b"fixture").unwrap();
            let system = crate::systems::discover_checked(
                &table,
                &[root.join("games")],
                None,
                &crate::systems::CoreIndex::read(&root),
            )
            .unwrap()
            .into_iter()
            .find(|system| system.def.id == id)
            .unwrap()
            .to_config();
            for version in [None, Some(old_nightly.as_str())] {
                let issue = plan_with_selections(
                    &system,
                    &game,
                    &output,
                    &root,
                    false,
                    version,
                    Some(&profile),
                )
                .unwrap_err();
                assert!(issue.to_string().contains("20261111"), "{issue}");
            }
            std::fs::remove_file(old).unwrap();
            std::fs::write(new, b"fixture").unwrap();
            let direct = plan_with_selections(
                &system,
                &game,
                &output,
                &root,
                false,
                Some("standard"),
                Some(&profile),
            )
            .unwrap();
            assert!(direct
                .mgl
                .contains(&format!("<rbf>{reference}_20261111</rbf>")));
            assert!(direct.mgl.contains(&format!("type=\"f\" index=\"{slot}\"")));
            let favorite = favorite_mgl_with_selections(
                &system,
                &game,
                &root,
                false,
                Some("standard"),
                Some(&profile),
            )
            .unwrap()
            .unwrap();
            assert!(favorite.contains(&format!("<rbf>{reference}</rbf>")));
            if id == "AcornAtom" {
                let legacy = games.join("Old Atom favourite.mgl");
                let disk = games.join("Disk.vhd");
                std::fs::write(&disk, b"disk fixture").unwrap();
                let existing = format!(
                    "<mistergamedescription><rbf>{reference}</rbf><file type=\"s\" index=\"1\" path=\"{}\"/></mistergamedescription>",
                    disk.display()
                );
                std::fs::write(&legacy, &existing).unwrap();
                let from_favorite = plan_with_selections(
                    &system,
                    &legacy,
                    &output,
                    &root,
                    false,
                    None,
                    Some(&profile),
                )
                .unwrap();
                assert!(from_favorite
                    .mgl
                    .contains(&format!("<rbf>{reference}_20261111</rbf>")));
                assert!(from_favorite.mgl.contains("type=\"s\" index=\"0\""));
                assert_eq!(std::fs::read_to_string(legacy).unwrap(), existing);
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn acorn_standard_favorite_does_not_use_a_prefix_shadowed_by_dual_sdram() {
        let root = std::env::temp_dir().join(format!(
            "degauss-acorn-favorite-prefix-{}",
            std::process::id()
        ));
        let output = root.join("launch.mgl");
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        for (id, extension, slot) in [("AcornAtom", "uef", 1), ("AcornElectron", "cas", 2)] {
            let games = root.join("games").join(id);
            std::fs::create_dir_all(&games).unwrap();
            let system = shipped_system(id, vec![games.clone()]);
            let game = games.join(format!("Tape.{extension}"));
            std::fs::write(&game, b"tape fixture").unwrap();
            let standard = format!("_Computer/{id}_20261111");
            let dual = format!("_Computer/{id}_DualSDRAM_20261110");
            std::fs::write(root.join(format!("{standard}.rbf")), b"standard").unwrap();
            let save = || {
                favorite_mgl_with_preference(&system, &game, &root, false)
                    .unwrap()
                    .unwrap()
            };
            assert!(save().contains(&format!("<rbf>_Computer/{id}</rbf>")));

            std::fs::write(root.join(format!("{dual}.rbf")), b"dual").unwrap();
            let favorite = save();
            assert!(
                favorite.contains(&format!("<rbf degauss-follow-core=\"1\">{standard}</rbf>")),
                "{favorite}"
            );
            assert!(favorite.contains(&format!("type=\"f\" index=\"{slot}\"")));
            let generated = games.join("Saved favourite.mgl");
            let pinned = games.join("User-pinned.mgl");
            std::fs::write(&generated, &favorite).unwrap();
            std::fs::write(
                &pinned,
                format!(
                    "<mistergamedescription><rbf>{standard}</rbf><file type=\"f\" index=\"{slot}\" path=\"{}\"/></mistergamedescription>",
                    game.display()
                ),
            )
            .unwrap();

            // Update All replaces the dated RBF. A generated favourite still
            // follows that core, while an explicit MGL keeps its pinned name.
            let replacement = format!("_Computer/{id}_20261113");
            std::fs::remove_file(root.join(format!("{standard}.rbf"))).unwrap();
            std::fs::write(root.join(format!("{replacement}.rbf")), b"new standard").unwrap();
            let plan = plan_with_selections(&system, &generated, &output, &root, false, None, None)
                .unwrap();
            assert!(
                plan.mgl.contains(&format!(">{replacement}</rbf>")),
                "a generated favourite must follow the replacement: {plan:?}"
            );
            assert!(plan.mgl.contains(&format!("type=\"f\" index=\"{slot}\"")));
            assert_eq!(std::fs::read_to_string(&generated).unwrap(), favorite);
            let explicit =
                plan_with_selections(&system, &pinned, &output, &root, false, None, None).unwrap();
            assert!(explicit.mgl.is_empty() && explicit.command.contains(pinned.to_str().unwrap()));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sharp_mz_mzf_uses_the_installed_build_and_preserves_saved_favourites() {
        let root =
            std::env::temp_dir().join(format!("degauss-sharpmz-build-{}", std::process::id()));
        let games = root.join("games/SharpMZ");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        let game = games.join("Game.mzf");
        std::fs::write(&game, b"MZF fixture").unwrap();
        let system = shipped_system("SharpMZ", vec![games.clone()]);
        let handoff = root.join("handoff.mgl");
        let legacy = favorite_mgl(&system, &game).unwrap().unwrap();
        let favorite = root.join("Game.mgl");
        std::fs::write(&favorite, &legacy).unwrap();
        for (date, index) in [("20260702", 1), ("20261012", 1), ("20261015", 2)] {
            let core = root.join(format!("_Computer/SharpMZ_{date}.rbf"));
            std::fs::write(&core, b"core fixture").unwrap();
            for path in [&game, &favorite] {
                let planned =
                    plan_with_selections(&system, path, &handoff, &root, false, None, None)
                        .unwrap();
                assert!(
                    planned
                        .mgl
                        .contains(&format!("type=\"f\" index=\"{index}\"")),
                    "{date}: {}",
                    planned.mgl
                );
                assert!(planned.mgl.contains(&format!("SharpMZ_{date}")));
            }
            assert_eq!(std::fs::read_to_string(&favorite).unwrap(), legacy);
            let saved = favorite_mgl_with_selections(&system, &game, &root, false, None, None)
                .unwrap()
                .unwrap();
            assert!(saved.contains("<rbf>_Computer/SharpMZ</rbf>"));
            assert!(saved.contains(&format!("type=\"f\" index=\"{index}\"")));
            // A new favourite must also survive installing an older build.
            std::fs::write(&favorite, saved).unwrap();
            std::fs::remove_file(core).unwrap();
        }
        std::fs::write(root.join("_Computer/SharpMZ_20261012.rbf"), b"older").unwrap();
        let restored =
            plan_with_selections(&system, &favorite, &handoff, &root, false, None, None).unwrap();
        assert!(restored.mgl.contains("type=\"f\" index=\"1\""));
        for (extension, index) in [("mzt", 0), ("d88", 1), ("qdf", 3)] {
            let other = games.join(format!("Game.{extension}"));
            std::fs::write(&other, b"media fixture").unwrap();
            let planned =
                plan_with_selections(&system, &other, &handoff, &root, false, None, None).unwrap();
            assert!(planned
                .mgl
                .contains(&format!("type=\"s\" index=\"{index}\"")));
        }
        // A caller-selected explicit multi-file descriptor is not rewritten.
        let explicit = games.join("Tape.mgl");
        let text = "<mistergamedescription><rbf>_Computer/SharpMZ</rbf><file type=\"s\" index=\"3\" path=\"Game.mzf\"/></mistergamedescription>";
        std::fs::write(&explicit, text).unwrap();
        let planned =
            plan_with_selections(&system, &explicit, &handoff, &root, false, None, None).unwrap();
        assert_eq!(std::fs::read_to_string(explicit).unwrap(), text);
        assert!(!planned.mgl.contains("index=\"2\""));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cray_launcher_mounts_support_media_before_its_boot_file() {
        let text = include_str!("../docs/launchers/Cray-XMP-COS117.mgl");
        let root =
            std::env::temp_dir().join(format!("degauss-cray-launcher-{}", std::process::id()));
        let games = root.join("games/Cray-XMP");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        for name in ["exp_disk.img", "drives.img", "printer.txt", "cos117.ios"] {
            std::fs::write(games.join(name), b"media fixture").unwrap();
        }
        std::fs::write(
            root.join("_Computer/Cray-XMP_20261010.rbf"),
            b"core fixture",
        )
        .unwrap();
        let launcher = games.join("COS117.mgl");
        std::fs::write(&launcher, text).unwrap();
        let system = shipped_system("Cray-XMP", vec![games.clone()]);
        let plan = plan_with_selections(
            &system,
            &launcher,
            &root.join("handoff.mgl"),
            &root,
            false,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            plan.command,
            format!("load_core {}\n", root.join("handoff.mgl").display())
        );
        assert_eq!(std::fs::read_to_string(&launcher).unwrap(), text);
        let handoff = root.join("handoff.mgl");
        std::fs::write(&handoff, &plan.mgl).unwrap();
        let referenced = crate::favorites::descriptor_reference(&handoff, "test handoff")
            .unwrap()
            .files;
        let actions: Vec<_> = plan
            .mgl
            .lines()
            .filter(|line| line.contains("<file "))
            .collect();
        assert_eq!(actions.len(), 4);
        for (at, (action, (kind, index, file))) in actions
            .iter()
            .zip([
                ("s", 0, "exp_disk.img"),
                ("s", 1, "drives.img"),
                ("s", 2, "printer.txt"),
                ("f", 1, "cos117.ios"),
            ])
            .enumerate()
        {
            assert!(action.contains(&format!("type=\"{kind}\" index=\"{index}\"")));
            // Main joins relative paths to the core home, not beside the MGL.
            let actual = crate::favorites::normalize_path(
                Path::new("/media/fat/games/Cray-XMP").join(&referenced[at]),
            );
            assert_eq!(
                actual,
                games.join(file),
                "every mount keeps its exact file and role"
            );
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn current_and_legacy_ngpc_cores_launch_the_same_existing_libraries() {
        let root = std::env::temp_dir().join(format!("degauss-ngpc-{}", std::process::id()));
        let ngp_folder = root.join("games/NGP");
        let ngpc_folder = root.join("games/NGPC");
        std::fs::create_dir_all(&ngp_folder).unwrap();
        std::fs::create_dir_all(&ngpc_folder).unwrap();
        std::fs::create_dir_all(root.join("_Console")).unwrap();
        std::fs::create_dir_all(root.join("_Arcade")).unwrap();
        let monochrome_legacy_folder = ngp_folder.join("Mono.ngp");
        let monochrome_shared_folder = ngpc_folder.join("Mono Shared.ngp");
        let colour_ngc = ngpc_folder.join("Colour.ngc");
        let colour_npc = ngpc_folder.join("Colour Alias.npc");
        for game in [
            &monochrome_legacy_folder,
            &monochrome_shared_folder,
            &colour_ngc,
            &colour_npc,
        ] {
            std::fs::write(game, b"cartridge").unwrap();
        }
        let pocket = shipped_system(
            "NeoGeoPocket",
            vec![ngp_folder.clone(), ngpc_folder.clone()],
        );
        let colour = shipped_system("NeoGeoPocketColor", vec![ngpc_folder.clone()]);
        assert!(pocket.accepts(&monochrome_legacy_folder));
        assert!(pocket.accepts(&monochrome_shared_folder));
        assert!(colour.accepts(&colour_ngc));
        assert!(colour.accepts(&colour_npc));
        for (system, game) in [
            (&pocket, &monochrome_legacy_folder),
            (&pocket, &monochrome_shared_folder),
            (&colour, &colour_ngc),
            (&colour, &colour_npc),
        ] {
            let rule = system.rule_for(game).expect("cartridge launch rule");
            assert_eq!(rule.kind, "f");
            assert_eq!(rule.index, 1);
        }

        std::fs::write(root.join("_Console/NGPC_20260916.rbf"), b"core").unwrap();
        for (system, game) in [
            (&pocket, &monochrome_legacy_folder),
            (&pocket, &monochrome_shared_folder),
            (&colour, &colour_ngc),
            (&colour, &colour_npc),
        ] {
            let planned =
                plan_with_preference(system, game, &root.join("current.mgl"), &root, false)
                    .unwrap();
            assert!(planned.mgl.contains("<rbf>_Console/NGPC</rbf>"));
            assert!(!planned.mgl.contains("<setname>"));
            assert!(planned.mgl.contains("type=\"f\" index=\"1\""));
        }
        let current_favorite =
            favorite_mgl_with_preference(&pocket, &monochrome_legacy_folder, &root, false)
                .unwrap()
                .unwrap();
        assert!(current_favorite.contains("<rbf>_Console/NGPC</rbf>"));
        assert!(!current_favorite.contains("<setname>"));

        std::fs::remove_file(root.join("_Console/NGPC_20260916.rbf")).unwrap();
        std::fs::write(root.join("_Arcade/JTNGP.rbf"), b"core").unwrap();
        std::fs::write(root.join("_Arcade/JTNGPC.rbf"), b"core").unwrap();
        let legacy_ngp = plan_with_preference(
            &pocket,
            &monochrome_legacy_folder,
            &root.join("legacy-ngp.mgl"),
            &root,
            false,
        )
        .unwrap();
        assert!(legacy_ngp.mgl.contains("<rbf>_Arcade/JTNGP</rbf>"));
        assert!(legacy_ngp.mgl.contains("<setname>NeoGeoPocket</setname>"));
        let legacy_colour = plan_with_preference(
            &colour,
            &colour_ngc,
            &root.join("legacy-ngpc.mgl"),
            &root,
            false,
        )
        .unwrap();
        assert!(legacy_colour.mgl.contains("<rbf>_Arcade/JTNGPC</rbf>"));
        assert!(legacy_colour.mgl.contains("<setname>JTNGPC</setname>"));
        let legacy_favorite = root.join("Legacy Pocket.mgl");
        std::fs::write(&legacy_favorite, &legacy_ngp.mgl).unwrap();
        assert!(crate::core_variants::recognized_favorite(&legacy_favorite, &pocket).unwrap());

        std::fs::write(root.join("_Console/NGPC_20260916.rbf"), b"core").unwrap();
        let preferred = plan_with_preference(
            &pocket,
            &monochrome_legacy_folder,
            &root.join("preferred.mgl"),
            &root,
            false,
        )
        .unwrap();
        assert!(preferred.mgl.contains("<rbf>_Console/NGPC</rbf>"));
        assert!(!preferred.mgl.contains("<setname>"));

        let pinned_legacy = plan_with_selections(
            &pocket,
            &monochrome_shared_folder,
            &root.join("pinned-legacy.mgl"),
            &root,
            false,
            Some("standard"),
            Some("jtngp"),
        )
        .unwrap();
        assert!(pinned_legacy.mgl.contains("<rbf>_Arcade/JTNGP</rbf>"));
        assert!(pinned_legacy
            .mgl
            .contains("<setname>NeoGeoPocket</setname>"));

        let current_favorite_path = root.join("Current Pocket.mgl");
        std::fs::write(&current_favorite_path, &current_favorite).unwrap();
        let converted = plan_with_selections(
            &pocket,
            &current_favorite_path,
            &root.join("converted-favorite.mgl"),
            &root,
            false,
            Some("standard"),
            Some("jtngp"),
        )
        .unwrap();
        assert!(converted.mgl.contains("<rbf>_Arcade/JTNGP</rbf>"));
        assert!(converted.mgl.contains("<setname>NeoGeoPocket</setname>"));

        let pinned_favorite = favorite_mgl_with_selections(
            &pocket,
            &monochrome_legacy_folder,
            &root,
            false,
            Some("standard"),
            Some("jtngp"),
        )
        .unwrap()
        .unwrap();
        assert!(pinned_favorite.contains("<rbf>_Arcade/JTNGP</rbf>"));

        std::fs::remove_file(root.join("_Arcade/JTNGP.rbf")).unwrap();
        let unavailable = plan_with_selections(
            &pocket,
            &monochrome_legacy_folder,
            &root.join("missing-pinned.mgl"),
            &root,
            false,
            Some("standard"),
            Some("jtngp"),
        )
        .unwrap_err();
        assert!(unavailable
            .to_string()
            .contains("JTNGP (Legacy) is not installed"));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn game_and_watch_uses_the_core_required_by_each_file_format() {
        let root =
            std::env::temp_dir().join(format!("degauss-game-and-watch-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(root.join("_Console")).unwrap();
        std::fs::write(root.join("_Console/GnW.rbf"), b"core").unwrap();
        std::fs::write(root.join("_Console/GameAndWatch.rbf"), b"core").unwrap();
        std::fs::write(root.join("_Console/Custom.rbf"), b"core").unwrap();
        let system = shipped_system("GameNWatch", vec![root.join("games/GameNWatch")]);
        let legacy = root.join("games/GameNWatch/Legacy.bin");
        let current = root.join("games/GameNWatch/Current.gnw");

        let legacy_plan = plan(&system, &legacy, &root.join("legacy.mgl")).unwrap();
        assert!(legacy_plan.mgl.contains("<rbf>_Console/GnW</rbf>"));
        let current_plan = plan_with_selections(
            &system,
            &current,
            &root.join("current.mgl"),
            &root,
            true,
            Some("ra"),
            Some("not-installed"),
        )
        .unwrap();
        assert!(current_plan
            .mgl
            .contains("<rbf>_Console/GameAndWatch</rbf>"));
        assert!(!current_plan.mgl.contains("<rbf>_Console/GnW</rbf>"));

        let current_favorite = favorite_mgl_with_selections(
            &system,
            &current,
            &root,
            true,
            Some("ra"),
            Some("not-installed"),
        )
        .unwrap()
        .unwrap();
        assert!(current_favorite.contains("<rbf>_Console/GameAndWatch</rbf>"));

        let archive = root.join("watches.zip");
        let zipped_legacy = archive.join("Legacy.bin");
        let zipped_current = archive.join("Current.gnw");
        assert!(
            plan(&system, &zipped_legacy, &root.join("zipped-legacy.mgl"))
                .unwrap()
                .mgl
                .contains("<rbf>_Console/GnW</rbf>")
        );
        assert!(
            plan(&system, &zipped_current, &root.join("zipped-current.mgl"))
                .unwrap()
                .mgl
                .contains("<rbf>_Console/GameAndWatch</rbf>")
        );

        let existing = root.join("Existing Current.mgl");
        let old = build_mgl_with(
            "_Console/GnW",
            None,
            &[MglItem {
                delay: 1,
                kind: 'f',
                index: 1,
                path: current.to_string_lossy().into_owned(),
                reset: None,
            }],
            "",
        )
        .unwrap();
        std::fs::write(&existing, &old).unwrap();
        let converted = plan_with_selections(
            &system,
            &existing,
            &root.join("converted.mgl"),
            &root,
            true,
            Some("ra"),
            Some("not-installed"),
        )
        .unwrap();
        assert!(converted.mgl.contains("<rbf>_Console/GameAndWatch</rbf>"));

        let custom = root.join("Custom.mgl");
        let custom_text = "<mistergamedescription><rbf>_Console/Custom</rbf><file delay=\"1\" type=\"f\" index=\"1\" path=\"Current.gnw\"/></mistergamedescription>";
        std::fs::write(&custom, custom_text).unwrap();
        let custom_plan = plan_with_selections(
            &system,
            &custom,
            &root.join("custom-output.mgl"),
            &root,
            false,
            None,
            None,
        )
        .unwrap();
        assert!(custom_plan.mgl.is_empty());
        assert_eq!(std::fs::read_to_string(&custom).unwrap(), custom_text);

        let mismatched = root.join("Mismatched.mgl");
        let mismatched_text = "<mistergamedescription><rbf>_Console/GameAndWatch</rbf><file delay=\"1\" type=\"f\" index=\"1\" path=\"Legacy.bin\"/></mistergamedescription>";
        std::fs::write(&mismatched, mismatched_text).unwrap();
        assert!(!crate::core_variants::recognized_favorite(&mismatched, &system).unwrap());
        let mismatched_plan = plan_with_selections(
            &system,
            &mismatched,
            &root.join("mismatched-output.mgl"),
            &root,
            false,
            None,
            None,
        )
        .unwrap();
        assert!(mismatched_plan.mgl.is_empty());
        assert_eq!(
            std::fs::read_to_string(&mismatched).unwrap(),
            mismatched_text
        );

        std::fs::remove_file(root.join("_Console/GameAndWatch.rbf")).unwrap();
        for game in [&current, &existing] {
            let error = plan_with_selections(
                &system,
                game,
                &root.join("missing-core.mgl"),
                &root,
                false,
                None,
                None,
            )
            .unwrap_err();
            assert!(error.to_string().contains("GameAndWatch"), "{error}");
            assert!(error.to_string().contains("not installed"), "{error}");
        }

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn cd32_chds_use_matching_amigavision_launchers_across_storage() {
        let root = std::env::temp_dir().join(format!("degauss-cd32-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let sd = root.join("fat");
        let usb = root.join("usb0");
        let sd_games = sd.join("games/AmigaCD32");
        let usb_games = usb.join("games/AmigaCD32");
        for storage in [&sd, &usb] {
            std::fs::create_dir_all(storage.join("_Console/_Amiga CD32 Games")).unwrap();
        }
        std::fs::create_dir_all(sd.join("_Computer")).unwrap();
        std::fs::create_dir_all(sd.join("_Other")).unwrap();
        std::fs::write(sd.join("_Other/Custom.rbf"), b"core").unwrap();
        std::fs::create_dir_all(&sd_games).unwrap();
        std::fs::create_dir_all(&usb_games).unwrap();
        std::fs::write(sd.join("_Computer/Minimig.rbf"), b"core").unwrap();
        let system = shipped_system("AmigaCD32", vec![sd_games.clone(), usb_games.clone()]);

        for (storage, games, title) in [
            (&sd, &sd_games, "Chaos Engine"),
            (&usb, &usb_games, "Alien Breed"),
        ] {
            let game = games.join(format!("{title}.chd"));
            let supplied = storage
                .join("_Console/_Amiga CD32 Games")
                .join(format!("{title}.mgl"));
            std::fs::write(&game, b"chd").unwrap();
            std::fs::write(
                &supplied,
                format!(
                    "<mistergamedescription><setname>{title}</setname></mistergamedescription>"
                ),
            )
            .unwrap();

            let plan =
                plan_with_preference(&system, &game, &root.join("temporary.mgl"), &sd, false)
                    .unwrap();
            assert!(plan.mgl.is_empty(), "the supplied MGL is not rewritten");
            assert_eq!(plan.command, format!("load_core {}\n", supplied.display()));
        }

        let usb_game = usb_games.join("Alien Breed.chd");
        let favourite = sd.join("_@Favorites/Alien Breed.mgl");
        std::fs::create_dir_all(favourite.parent().unwrap()).unwrap();
        let favourite_text = favorite_mgl_with_preference(&system, &usb_game, &sd, false)
            .unwrap()
            .unwrap();
        std::fs::write(&favourite, favourite_text).unwrap();
        let favorite_plan = plan_with_preference(
            &system,
            &favourite,
            &root.join("favorite-output.mgl"),
            &sd,
            false,
        )
        .unwrap();
        assert!(favorite_plan.mgl.is_empty());
        assert_eq!(
            favorite_plan.command,
            format!(
                "load_core {}\n",
                usb.join("_Console/_Amiga CD32 Games/Alien Breed.mgl")
                    .display()
            )
        );

        let same_storage = usb.join("_Console/_Amiga CD32 Games/Alien Breed.mgl");
        let menu_root_launcher = sd.join("_Console/_Amiga CD32 Games/Alien Breed.mgl");
        std::fs::remove_file(&same_storage).unwrap();
        std::fs::write(&menu_root_launcher, b"menu-root supplied").unwrap();
        let cross_storage =
            plan_with_preference(&system, &usb_game, &root.join("cross.mgl"), &sd, false).unwrap();
        assert!(
            cross_storage.mgl.is_empty(),
            "the supplied MGL is not rewritten"
        );
        assert_eq!(
            cross_storage.command,
            format!("load_core {}\n", menu_root_launcher.display())
        );
        let favorite_cross_storage = plan_with_preference(
            &system,
            &favourite,
            &root.join("favorite-cross.mgl"),
            &sd,
            false,
        )
        .unwrap();
        assert_eq!(
            favorite_cross_storage.command,
            format!("load_core {}\n", menu_root_launcher.display())
        );

        std::fs::write(&same_storage, b"same-storage supplied").unwrap();
        let preferred =
            plan_with_preference(&system, &usb_game, &root.join("preferred.mgl"), &sd, false)
                .unwrap();
        assert_eq!(
            preferred.command,
            format!("load_core {}\n", same_storage.display()),
            "the CHD storage keeps precedence when both launchers exist"
        );

        std::fs::remove_file(&same_storage).unwrap();
        std::fs::remove_file(&menu_root_launcher).unwrap();
        let fallback =
            plan_with_preference(&system, &usb_game, &root.join("fallback.mgl"), &sd, false)
                .unwrap();
        assert!(fallback.mgl.contains("<rbf>_Computer/Minimig</rbf>"));
        assert!(fallback.mgl.contains(usb_game.to_string_lossy().as_ref()));

        std::fs::write(&same_storage, b"supplied").unwrap();
        std::fs::write(&menu_root_launcher, b"menu supplied").unwrap();
        let cue = usb_games.join("Alien Breed.cue");
        std::fs::write(&cue, b"cue").unwrap();
        let cue_plan =
            plan_with_preference(&system, &cue, &root.join("cue.mgl"), &sd, false).unwrap();
        assert!(cue_plan.mgl.contains(cue.to_string_lossy().as_ref()));
        assert_ne!(
            cue_plan.command,
            format!("load_core {}\n", same_storage.display())
        );

        let direct_mgl = usb_games.join("Custom.mgl");
        std::fs::write(
            &direct_mgl,
            "<mistergamedescription><rbf>_Other/Custom</rbf></mistergamedescription>",
        )
        .unwrap();
        let direct_plan = plan_with_preference(
            &system,
            &direct_mgl,
            &root.join("direct-output.mgl"),
            &sd,
            false,
        )
        .unwrap();
        assert!(direct_plan.mgl.is_empty());
        assert_eq!(
            direct_plan.command,
            format!("load_core {}\n", direct_mgl.display())
        );

        let other_games = usb.join("games/Other");
        std::fs::create_dir_all(&other_games).unwrap();
        let other_game = other_games.join("Alien Breed.chd");
        std::fs::write(&other_game, b"chd").unwrap();
        let mut other = system.clone();
        other.name = "Other CD system".into();
        other.path = other_games.to_string_lossy().into_owned();
        other.extra_paths.clear();
        let other_plan =
            plan_with_preference(&other, &other_game, &root.join("other.mgl"), &sd, false).unwrap();
        assert!(other_plan
            .mgl
            .contains(other_game.to_string_lossy().as_ref()));
        assert_eq!(
            other_plan.command,
            format!("load_core {}\n", root.join("other.mgl").display())
        );

        std::fs::remove_dir_all(root).ok();
    }

    fn amiga_vision_system(install: &Path) -> SystemConfig {
        SystemConfig {
            preserve_rbf_stem: false,
            name: "Amiga".into(),
            path: install.to_string_lossy().into_owned(),
            extensions: vec![],
            rbf: "_Computer/Minimig".into(),
            launch: Vec::new(),
            skip_folders: Vec::new(),
            setname: Some("Amiga".into()),
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            extra_paths: Vec::new(),
        }
    }

    fn amiga_vision_install(name: &str, games: &[u8]) -> PathBuf {
        let install =
            std::env::temp_dir().join(format!("degauss-amigavision-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&install).ok();
        std::fs::create_dir_all(install.join("listings")).unwrap();
        std::fs::write(install.join("listings/games.txt"), games).unwrap();
        install
    }

    #[test]
    fn amigavision_default_set_survives_core_selection_for_titles_and_favourites() {
        let install = amiga_vision_install("default-set", b"Zool 2\n");
        let root = install.join("card");
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        std::fs::write(root.join("_Computer/Minimig.rbf"), b"primary").unwrap();
        let mut system = amiga_vision_system(&install);
        system.setname = None;
        for version in [None, Some("standard")] {
            let plan = plan_amiga_vision_with_selections(
                &system,
                &install,
                "Zool 2",
                &root.join("degauss.mgl"),
                &root,
                false,
                version,
                None,
            )
            .unwrap();
            assert!(
                plan.mgl.contains("<setname>Amiga</setname>"),
                "AmigaVision must load its configured hard disks after core selection"
            );
            assert_eq!(plan.boot_file.unwrap().1, b"Zool 2\n");
            let favourite = favorite_mgl_amiga_with_selections(
                &system, &install, "Zool 2", &root, false, version, None,
            )
            .unwrap();
            assert!(favourite.contains("<setname>Amiga</setname>"));
            assert!(favourite.contains("kind=\"amigavision\""));
        }
        std::fs::remove_dir_all(install).unwrap();
    }

    #[test]
    fn amigavision_titles_and_new_favourites_apply_the_selected_family() {
        let install = amiga_vision_install("game-core", b"Zool 2\n");
        let root = install
            .parent()
            .unwrap()
            .join(format!("degauss-amigavision-cores-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("_Computer")).unwrap();
        std::fs::write(root.join("_Computer/Minimig.rbf"), b"primary").unwrap();
        std::fs::write(root.join("_Computer/MinimigLegacy.rbf"), b"legacy").unwrap();
        let mut system = amiga_vision_system(&install);
        system.compatible_cores.push(crate::config::CoreProfile {
            id: "legacy".into(),
            label: "Legacy Minimig".into(),
            rbf: "_Computer/MinimigLegacy".into(),
            setname: Some("CustomAmiga".into()),
            same_dir: false,
            launch: Vec::new(),
            minimum_build: None,
        });

        let plan = plan_amiga_vision_with_selections(
            &system,
            &install,
            "Zool 2",
            &root.join("degauss.mgl"),
            &root,
            false,
            None,
            Some("legacy"),
        )
        .unwrap();
        assert!(plan.mgl.contains("<rbf>_Computer/MinimigLegacy</rbf>"));
        assert!(plan.mgl.contains("<setname>CustomAmiga</setname>"));
        assert_eq!(plan.boot_file.unwrap().1, b"Zool 2\n");

        let favorite = favorite_mgl_amiga_with_selections(
            &system,
            &install,
            "Zool 2",
            &root,
            false,
            None,
            Some("legacy"),
        )
        .unwrap();
        assert!(favorite.contains("<rbf>_Computer/MinimigLegacy</rbf>"));
        assert!(favorite.contains("<setname>CustomAmiga</setname>"));
        assert!(favorite.contains("kind=\"amigavision\""));

        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(install).unwrap();
    }

    #[test]
    fn a_prg_produces_the_documented_c64_mgl() {
        let plan = plan(
            &c64(),
            Path::new("/media/fat/games/C64/Boulder.prg"),
            Path::new("/tmp/degauss.mgl"),
        )
        .expect("planned");

        assert_eq!(
            plan.mgl,
            "<mistergamedescription>\n\
             \t<rbf>_Computer/C64</rbf>\n\
             \t<file delay=\"1\" type=\"f\" index=\"1\" path=\"../../../../../media/fat/games/C64/Boulder.prg\"/>\n\
             </mistergamedescription>\n"
        );
        assert_eq!(plan.command, "load_core /tmp/degauss.mgl\n");
    }

    #[test]
    fn a_disk_image_mounts_into_the_drive_slot_instead_of_loading() {
        let plan = plan(
            &c64(),
            Path::new("/media/fat/games/C64/Game.d64"),
            Path::new("/tmp/degauss.mgl"),
        )
        .expect("planned");
        assert!(
            plan.mgl.contains(r#"type="s" index="0""#),
            "got: {}",
            plan.mgl
        );
    }

    #[test]
    fn coleco_adam_formats_use_the_core_documented_slots() {
        let system = shipped_system("ColecoAdam", vec![PathBuf::from("/media/fat/games/Adam")]);
        for (name, kind, index) in [
            ("Cartridge.col", "f", 1),
            ("Disk.dsk", "s", 0),
            ("Data Pack.ddp", "s", 4),
        ] {
            let plan = plan(
                &system,
                &Path::new("/media/fat/games/Adam").join(name),
                Path::new("/tmp/degauss.mgl"),
            )
            .expect("Coleco Adam launch plan");
            assert!(
                plan.mgl.contains("<rbf>_Computer/ColecoAdam</rbf>"),
                "got: {}",
                plan.mgl
            );
            assert!(
                plan.mgl
                    .contains(&format!(r#"type="{kind}" index="{index}""#)),
                "got: {}",
                plan.mgl
            );
        }
    }

    #[test]
    fn an_accented_amiga_title_is_written_back_in_the_encoding_it_came_from() {
        // The listings are ISO-8859-1, and Degauss reads them by mapping
        // each byte to the code point of the same value. Writing the chosen
        // title back as UTF-8 turns every byte above 0x7f into two, and
        // AmigaVision then cannot match the name it wrote itself: the core
        // starts and the game does not.
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "Amiga".into(),
            path: "/media/fat/games/Amiga".into(),
            extensions: vec!["adf".into()],
            rbf: "_Computer/Minimig".into(),
            launch: Vec::new(),
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            extra_paths: Vec::new(),
        };
        let plan = plan_amiga_vision(
            &system,
            Path::new("/media/fat/games/Amiga"),
            "B\u{e9}zier",
            Path::new("/tmp/degauss.mgl"),
        )
        .expect("planned");

        let (_, contents) = plan.boot_file.as_ref().expect("a boot file");
        assert_eq!(
            contents.as_slice(),
            b"B\xe9zier\n",
            "one byte for the accent, not two"
        );
    }

    #[test]
    fn april_2026_amigavision_friendly_names_use_their_exact_launch_names() {
        let install = amiga_vision_install("friendly", AMIGAVISION_2026_04_GAMES);
        let system = amiga_vision_system(&install);

        for (friendly, canonical) in [
            ("1000 Miglia", b"1000 Miglia (OCS)[en]\n".as_slice()),
            ("1869", b"1869 (AGA)[en]\n".as_slice()),
            (
                "Ast\u{e9}rix Operation Getafix",
                b"Ast\xe9rix Operation Getafix (OCS)[en]\n".as_slice(),
            ),
        ] {
            let plan = plan_amiga_vision(&system, &install, friendly, Path::new("/tmp/a.mgl"))
                .expect("planned");
            assert_eq!(plan.boot_file.expect("boot file").1, canonical);
        }

        std::fs::remove_dir_all(install).ok();
    }

    #[test]
    fn april_2026_amigavision_demos_keep_their_existing_launch_names() {
        let install = amiga_vision_install("demo", AMIGAVISION_2026_04_GAMES);
        let system = amiga_vision_system(&install);
        let title = "1001 Stolen Ideas (Airwalk)(AGA)";
        let plan =
            plan_amiga_vision(&system, &install, title, Path::new("/tmp/a.mgl")).expect("planned");

        assert_eq!(
            plan.boot_file.expect("boot file").1,
            b"1001 Stolen Ideas (Airwalk)(AGA)\n"
        );
        std::fs::remove_dir_all(install).ok();
    }

    #[test]
    fn other_amigavision_listings_are_not_remapped() {
        let mut changed = AMIGAVISION_2026_04_GAMES.to_vec();
        changed[0] = b'X';
        let install = amiga_vision_install("changed", &changed);
        let system = amiga_vision_system(&install);
        let plan = plan_amiga_vision(&system, &install, "1000 Miglia", Path::new("/tmp/a.mgl"))
            .expect("planned");

        assert_eq!(plan.boot_file.expect("boot file").1, b"1000 Miglia\n");
        std::fs::remove_dir_all(install).ok();
    }

    #[test]
    fn april_2026_known_issue_titles_report_that_they_cannot_launch_directly() {
        let install = amiga_vision_install("known-issue", AMIGAVISION_2026_04_GAMES);
        let system = amiga_vision_system(&install);
        let error = plan_amiga_vision(
            &system,
            &install,
            "Dynamite D\u{fc}x",
            Path::new("/tmp/a.mgl"),
        )
        .expect_err("known issue titles have no direct launcher");

        assert!(error.to_string().contains("known issues"), "got: {error}");
        std::fs::remove_dir_all(install).ok();
    }

    #[test]
    fn an_existing_short_name_favourite_uses_the_april_2026_launch_name() {
        let install = amiga_vision_install("favourite", AMIGAVISION_2026_04_GAMES);
        let system = amiga_vision_system(&install);
        let favourite_text = favorite_mgl_amiga(&system, &install, "1000 Miglia").unwrap();
        let favourite = install.join("1000 Miglia.mgl");
        std::fs::write(&favourite, favourite_text).unwrap();

        let plan = plan(&system, &favourite, Path::new("/tmp/a.mgl")).expect("planned");
        assert_eq!(
            plan.boot_file.expect("boot file").1,
            b"1000 Miglia (OCS)[en]\n"
        );
        std::fs::remove_dir_all(install).ok();
    }

    #[test]
    fn april_2026_amigavision_launch_map_stays_aligned_with_its_listing() {
        let games: Vec<_> = amiga_vision_lines(AMIGAVISION_2026_04_GAMES).collect();
        let launches: Vec<_> = amiga_vision_lines(AMIGAVISION_2026_04_LAUNCHES).collect();

        assert_eq!(games.len(), 2_670);
        assert_eq!(launches.len(), games.len());
        assert!(launches.iter().all(|entry| {
            matches!(entry.first(), Some(b'G' | b'I'))
                && entry.get(1) == Some(&b'\t')
                && entry.len() > 2
        }));
        let digest: [u8; 20] = Sha1::digest(AMIGAVISION_2026_04_GAMES).into();
        assert_eq!(digest, AMIGAVISION_2026_04_GAMES_SHA1);
    }

    #[test]
    fn a_title_that_is_not_latin1_is_refused_rather_than_mangled() {
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "Amiga".into(),
            path: "/media/fat/games/Amiga".into(),
            extensions: vec!["adf".into()],
            rbf: "_Computer/Minimig".into(),
            launch: Vec::new(),
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            extra_paths: Vec::new(),
        };
        let err = plan_amiga_vision(
            &system,
            Path::new("/media/fat/games/Amiga"),
            "\u{4e2d}",
            Path::new("/tmp/degauss.mgl"),
        )
        .expect_err("must refuse");
        assert!(err.to_string().contains("ISO-8859-1"), "got: {err}");
    }

    #[test]
    fn an_amiga_vision_title_is_named_in_the_boot_file_not_pointed_at() {
        // The library lives inside one disk image, so there is no file to
        // hand over: the game is chosen by name on the way up.
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "Amiga".into(),
            path: "/media/fat/games/Amiga".into(),
            extensions: vec!["adf".into()],
            rbf: "_Computer/Minimig".into(),
            launch: Vec::new(),
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            extra_paths: Vec::new(),
        };
        let plan = plan_amiga_vision(
            &system,
            Path::new("/media/fat/games/Amiga"),
            "Turrican II (AGA)[en]",
            Path::new("/tmp/degauss.mgl"),
        )
        .expect("planned");

        assert!(plan.mgl.contains("<setname>Amiga</setname>"));
        assert!(
            !plan.mgl.contains("<file"),
            "there is no file to load: {}",
            plan.mgl
        );
        let (boot, contents) = plan.boot_file.as_ref().expect("a boot file is required");
        assert_eq!(boot, Path::new("/media/fat/games/Amiga/shared/ags_boot"));
        assert_eq!(contents.as_slice(), b"Turrican II (AGA)[en]\n");
    }

    #[test]
    fn executing_writes_the_boot_file_before_the_command() {
        let dir = std::env::temp_dir().join(format!("degauss-ags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "Amiga".into(),
            path: dir.to_string_lossy().into_owned(),
            extensions: vec!["adf".into()],
            rbf: "_Computer/Minimig".into(),
            launch: Vec::new(),
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            extra_paths: Vec::new(),
        };
        let plan = plan_amiga_vision(&system, &dir, "Lotus II", &dir.join("degauss.mgl")).unwrap();
        execute(&plan, &dir.join("cmd")).expect("executed");

        assert_eq!(
            std::fs::read_to_string(dir.join("shared/ags_boot")).unwrap(),
            "Lotus II\n"
        );
        assert!(std::fs::read_to_string(dir.join("cmd"))
            .unwrap()
            .contains("load_core"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_arcade_mra_is_launched_directly_with_no_mgl() {
        // An .mra already names its core and ROM set. Wrapping one in an
        // MGL would be inventing a step MiSTer does not need.
        let plan = plan(
            &c64(),
            Path::new("/media/fat/_Arcade/Pac-Man.mra"),
            Path::new("/tmp/degauss.mgl"),
        )
        .expect("planned");
        assert!(plan.mgl.is_empty(), "no MGL should be written");
        assert_eq!(plan.command, "load_core /media/fat/_Arcade/Pac-Man.mra\n");
    }

    #[test]
    fn an_existing_mgl_shortcut_is_passed_straight_through() {
        let plan = plan(
            &c64(),
            Path::new("/media/fat/_Console/Thing.mgl"),
            Path::new("/tmp/degauss.mgl"),
        )
        .expect("planned");
        assert!(plan.mgl.is_empty());
        assert!(plan.command.contains("Thing.mgl"));
    }

    /// A card with the NES core, its games folder, and an alias folder
    /// the same system also owns, for favourites that need relocating.
    fn nes_card(name: &str) -> (PathBuf, SystemConfig) {
        let root =
            std::env::temp_dir().join(format!("degauss-launch-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        for folder in [
            "_Console",
            "games/NES",
            "games/Famicom",
            "games/FDS",
            "_@Favorites",
        ] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(root.join("_Console/NES.rbf"), b"core fixture").unwrap();
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "NES".into(),
            path: root.join("games/NES").to_string_lossy().into_owned(),
            extra_paths: vec![root.join("games/Famicom").to_string_lossy().into_owned()],
            extensions: vec!["nes".into(), "fds".into()],
            rbf: "_Console/NES".into(),
            launch: vec![rule(&["nes", "fds"], "f", 1, 1)],
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
        };
        (root, system)
    }

    /// An arcade descriptor names a core outside this system's own, so it
    /// is not a favourite of this system's to rewrite: Main gets the file
    /// itself and reads its bare components under `games/<setname>`.
    /// Rewriting it would be inventing paths Main already knows.
    #[test]
    fn an_arcade_core_mgl_is_handed_to_main_unrewritten() {
        let (root, system) = nes_card("arcade-direct");
        std::fs::create_dir_all(root.join("_Arcade/cores")).unwrap();
        std::fs::write(root.join("_Arcade/cores/Battletoads.rbf"), b"core").unwrap();
        let mgl = root.join("_@Favorites/Battletoads.mgl");
        std::fs::write(
            &mgl,
            "<mistergamedescription>\n\t<rbf>_Arcade/cores/Battletoads</rbf>\n\t<setname>Battletoads</setname>\n\t\
             <file delay=\"1\" type=\"f\" index=\"0\" path=\"btc0-p0.bin\"/>\n\t\
             <file delay=\"1\" type=\"f\" index=\"1\" path=\"btc0-p1.bin\"/>\n\t\
             <file delay=\"1\" type=\"f\" index=\"2\" path=\"btc0-s.bin\"/>\n\
             </mistergamedescription>\n",
        )
        .unwrap();
        let planned = plan_with_choice(
            &system,
            &mgl,
            &root.join("temp.mgl"),
            &root,
            false,
            Some("standard"),
        )
        .unwrap();
        assert!(planned.mgl.is_empty(), "no MGL is written for it");
        assert_eq!(planned.command, format!("load_core {}\n", mgl.display()));
        std::fs::remove_dir_all(root).ok();
    }

    /// A favourite of this system's core with `../x` paths is placed as
    /// Main places it, in the system's own folders, never beside the
    /// favourite: the temporary copy has to name the file Main would load.
    #[test]
    fn relocation_of_parent_relative_components_uses_the_home_dir() {
        let (root, system) = nes_card("relocate-parent");
        std::fs::write(root.join("games/NES/Game.nes"), b"rom").unwrap();
        std::fs::create_dir_all(root.join("_@Favorites/NES")).unwrap();
        std::fs::write(
            root.join("_@Favorites/NES/Game.nes"),
            b"decoy beside the folder",
        )
        .unwrap();
        let mgl = root.join("_@Favorites/Folder/Game.mgl");
        std::fs::create_dir_all(mgl.parent().unwrap()).unwrap();
        std::fs::write(
            &mgl,
            "<mistergamedescription><rbf>_Console/NES</rbf><file delay=\"1\" type=\"f\" index=\"1\" path=\"../NES/Game.nes\"/></mistergamedescription>",
        )
        .unwrap();
        let planned = plan_with_choice(
            &system,
            &mgl,
            &root.join("temp.mgl"),
            &root,
            false,
            Some("standard"),
        )
        .unwrap();
        assert!(
            planned.mgl.contains(&format!(
                "path=\"{}\"",
                root.join("games/NES/Game.nes").display()
            )),
            "{}",
            planned.mgl
        );
        assert!(!planned.mgl.contains("_@Favorites/NES/Game.nes"));
        assert_eq!(
            std::fs::read_to_string(&mgl)
                .unwrap()
                .matches("path=")
                .count(),
            1
        );
        std::fs::remove_dir_all(root).ok();
    }

    /// The same name in two of the system's folders is two files. Main
    /// would take one by its own order; here the launch says so instead
    /// of starting a game the user may not have meant.
    #[test]
    fn relocation_reports_an_ambiguous_component_instead_of_choosing() {
        let (root, system) = nes_card("relocate-ambiguous");
        std::fs::write(root.join("games/NES/Game.nes"), b"one").unwrap();
        std::fs::write(root.join("games/Famicom/Game.nes"), b"another").unwrap();
        let mgl = root.join("_@Favorites/Game.mgl");
        std::fs::write(
            &mgl,
            "<mistergamedescription><rbf>_Console/NES</rbf><file delay=\"1\" type=\"f\" index=\"1\" path=\"Game.nes\"/></mistergamedescription>",
        )
        .unwrap();
        let error = plan_with_choice(
            &system,
            &mgl,
            &root.join("temp.mgl"),
            &root,
            false,
            Some("standard"),
        )
        .unwrap_err();
        assert!(
            matches!(
                &error,
                DegaussError::Unsupported {
                    what: "MGL component",
                    ..
                }
            ),
            "{error}"
        );
        let text = error.to_string();
        assert!(text.contains(&root.join("games/NES/Game.nes").display().to_string()));
        assert!(text.contains(&root.join("games/Famicom/Game.nes").display().to_string()));
        std::fs::remove_file(root.join("games/Famicom/Game.nes")).unwrap();
        let planned = plan_with_choice(
            &system,
            &mgl,
            &root.join("temp.mgl"),
            &root,
            false,
            Some("standard"),
        )
        .unwrap();
        assert!(planned
            .mgl
            .contains(&root.join("games/NES/Game.nes").display().to_string()));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_dos_disk_brings_its_cd_with_it() {
        // A DOS game boots from the hard disk image and then asks for its
        // CD. Mounting only what was selected starts a game that cannot
        // find itself.
        let dir = std::env::temp_dir().join(format!("degauss-dos-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let vhd = dir.join("7th Guest.vhd");
        std::fs::write(&vhd, b"disk").unwrap();
        std::fs::write(dir.join("7th Guest-1.chd"), b"disc").unwrap();

        let mut system = c64();
        system.rbf = "_Computer/ao486".to_string();
        system.extensions = vec!["vhd".to_string()];
        system.launch = vec![LaunchRule {
            extensions: vec!["vhd".to_string()],
            rbf: None,
            kind: "s".to_string(),
            index: 2,
            delay: 0,
            reset_delay: Some(1),
            reset_hold: None,
            companion_extensions: vec!["iso".to_string(), "chd".to_string()],
            companion_index: Some(4),
        }];

        let plan = plan(&system, &vhd, Path::new("/tmp/degauss.mgl")).expect("plans");
        assert!(
            plan.mgl.contains("index=\"4\""),
            "no CD mounted: {}",
            plan.mgl
        );
        assert!(plan.mgl.contains("7th Guest-1.chd"), "{}", plan.mgl);
        assert!(
            plan.mgl.contains("index=\"2\""),
            "no disk mounted: {}",
            plan.mgl
        );
        assert!(plan.mgl.contains("<reset delay=\"1\"/>"), "{}", plan.mgl);
        // One reset, after both files, not one per file.
        assert_eq!(plan.mgl.matches("<reset").count(), 1, "{}", plan.mgl);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_disk_with_no_cd_beside_it_mounts_alone() {
        let dir = std::env::temp_dir().join(format!("degauss-dos-solo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let vhd = dir.join("Solo.vhd");
        std::fs::write(&vhd, b"disk").unwrap();

        let mut system = c64();
        system.rbf = "_Computer/ao486".to_string();
        system.extensions = vec!["vhd".to_string()];
        system.launch = vec![LaunchRule {
            extensions: vec!["vhd".to_string()],
            rbf: None,
            kind: "s".to_string(),
            index: 2,
            delay: 0,
            reset_delay: Some(1),
            reset_hold: None,
            companion_extensions: vec!["iso".to_string(), "chd".to_string()],
            companion_index: Some(4),
        }];

        let plan = plan(&system, &vhd, Path::new("/tmp/degauss.mgl")).expect("plans");
        assert_eq!(plan.mgl.matches("<file").count(), 1, "{}", plan.mgl);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_core_shared_by_several_systems_is_told_which_one_to_be() {
        // The Atari 7800 core also runs 2600 games. Without the set name it
        // starts as a 7800 and the game does not run. Every launcher that
        // works carries the
        // same value for the same reason.
        let mut system = c64();
        system.rbf = "_Console/Atari7800".to_string();
        system.setname = Some("Atari2600".to_string());
        system.extensions = vec!["a26".to_string()];
        system.launch = vec![rule(&["a26"], "f", 1, 1)];

        let plan = plan(
            &system,
            Path::new("/media/fat/games/Atari2600/Pitfall.a26"),
            Path::new("/tmp/degauss.mgl"),
        )
        .expect("plans");
        assert!(
            plan.mgl.contains("<setname>Atari2600</setname>"),
            "got: {}",
            plan.mgl
        );
        // Order matters: the core comes first, then which machine it is.
        let rbf_at = plan.mgl.find("<rbf>").expect("rbf");
        let set_at = plan.mgl.find("<setname>").expect("setname");
        let file_at = plan.mgl.find("<file ").expect("file");
        assert!(rbf_at < set_at && set_at < file_at);
    }

    #[test]
    fn a_system_with_no_set_name_does_not_get_the_tag() {
        let plan = plan(
            &c64(),
            Path::new("/media/fat/games/C64/Uridium.prg"),
            Path::new("/tmp/degauss.mgl"),
        )
        .expect("plans");
        assert!(!plan.mgl.contains("setname"), "got: {}", plan.mgl);
    }

    #[test]
    fn an_extension_with_no_rule_refuses_to_launch_rather_than_guessing() {
        // Guessing an index would silently boot the core with nothing loaded.
        let err = plan(
            &c64(),
            Path::new("/media/fat/games/C64/Game.zip"),
            Path::new("/tmp/degauss.mgl"),
        )
        .expect_err("must refuse");
        assert!(
            err.to_string().contains("no [[systems.launch]] rule"),
            "got: {err}"
        );
    }

    #[test]
    fn an_invalid_type_is_rejected_because_mister_would_discard_the_item() {
        let bad = rule(&["prg"], "x", 1, 1);
        let err = MglItem::new(&bad, "/games/x.prg").expect_err("must reject");
        assert!(err.to_string().contains("discard"), "got: {err}");
    }

    #[test]
    fn a_relative_game_path_is_rejected() {
        let err = MglItem::new(&rule(&["prg"], "f", 1, 1), "games/x.prg").expect_err("must reject");
        assert!(err.to_string().contains("not absolute"), "got: {err}");
    }

    #[test]
    fn a_self_describing_file_does_not_need_the_systems_core() {
        // A favourite or a core file names its own core, so a missing
        // system core must not block it: only a game that would be wrapped
        // in an MGL naming system.rbf depends on that core being there.
        assert!(!needs_system_core(Path::new("/fav/Game.mra")));
        assert!(!needs_system_core(Path::new("/fav/Game.MRA")));
        assert!(!needs_system_core(Path::new("/fav/Game.mgl")));
        assert!(!needs_system_core(Path::new("/fav/Game.MGL")));
        // An AmigaVision favourite is an .mgl in name only: it carries a
        // title marker and plan() rewrites it into a fresh MGL naming
        // system.rbf, so it depends on that core like any plain game.
        let dir = std::env::temp_dir().join(format!("degauss-marker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("Zool 2.mgl");
        std::fs::write(
            &marker,
            "<mistergamedescription>\n\t<rbf>_Computer/Minimig</rbf>\n\t\
             <degauss kind=\"amigavision\" install=\"/games/Amiga/AV.hdf\" title=\"Zool 2\"/>\n\
             </mistergamedescription>\n",
        )
        .unwrap();
        assert!(needs_system_core(&marker));
        std::fs::remove_dir_all(&dir).ok();
        assert!(!needs_system_core(Path::new("/fav/core.rbf")));
        assert!(!needs_system_core(Path::new("/fav/core.RBF")));
        assert!(needs_system_core(Path::new("/games/Game.neo")));
        assert!(needs_system_core(Path::new("/games/Game.bin")));
        assert!(needs_system_core(Path::new("/games/Game")));

        let system = c64();
        assert!(game_core_selectable(
            &system,
            &crate::browse::Launch::File(PathBuf::from("/games/C64/Game.prg"))
        ));
        for path in ["/fav/Game.mra", "/fav/Game.mgl", "/fav/core.rbf"] {
            assert!(!game_core_selectable(
                &system,
                &crate::browse::Launch::File(PathBuf::from(path))
            ));
        }
        let mut fixed = system.clone();
        fixed
            .launch
            .iter_mut()
            .find(|rule| rule.extensions.iter().any(|extension| extension == "prg"))
            .unwrap()
            .rbf = Some("_Computer/Fixed".into());
        assert!(!game_core_selectable(
            &fixed,
            &crate::browse::Launch::File(PathBuf::from("/games/C64/Game.prg"))
        ));
        let mut settings = crate::settings::Settings::default();
        settings
            .core_choices
            .insert("C64".into(), "standard".into());
        for (cfg, path) in [
            (&fixed, "/games/C64/Game.prg"),
            (&system, "/fav/Game.mgl"),
            (&system, "/fav/Game.mra"),
            (&system, "/fav/Core.rbf"),
        ] {
            let game = crate::browse::Launch::File(path.into());
            let key = crate::game_launch_cores::key(&game);
            crate::game_launch_cores::set_version(&mut settings, "C64", &key, Some("ra"));
            assert_eq!(
                crate::game_launch_cores::effective_version(&settings, "C64", &game, cfg),
                Some("standard"),
                "a stale override cannot redirect a fixed launch: {path}"
            );
        }
        assert!(game_core_selectable(
            &system,
            &crate::browse::Launch::AmigaVision {
                install: PathBuf::from("/games/AmigaVision"),
                title: "Zool 2".into(),
            }
        ));
    }

    #[test]
    fn a_core_that_needs_a_reset_gets_one_after_the_file() {
        // Some cores sit there having taken the file until they are reset.
        let mut system = c64();
        system.launch = vec![LaunchRule {
            reset_delay: Some(1),
            reset_hold: Some(2),
            ..rule(&["prg"], "f", 1, 1)
        }];
        let plan = plan(
            &system,
            Path::new("/games/C64/Game.prg"),
            Path::new("/tmp/degauss.mgl"),
        )
        .expect("planned");

        assert!(
            plan.mgl.contains(r#"<reset delay="1" hold="2"/>"#),
            "got: {}",
            plan.mgl
        );
        let file_at = plan.mgl.find("<file").expect("file element");
        let reset_at = plan.mgl.find("<reset").expect("reset element");
        assert!(reset_at > file_at, "the reset must follow the file");
    }

    #[test]
    fn a_reset_without_a_hold_leaves_it_to_mister() {
        let mut system = c64();
        system.launch = vec![LaunchRule {
            reset_delay: Some(3),
            reset_hold: None,
            companion_extensions: Vec::new(),
            companion_index: None,
            ..rule(&["prg"], "f", 1, 1)
        }];
        let plan = plan(
            &system,
            Path::new("/games/C64/Game.prg"),
            Path::new("/tmp/degauss.mgl"),
        )
        .unwrap();
        assert!(
            plan.mgl.contains(r#"<reset delay="3"/>"#),
            "got: {}",
            plan.mgl
        );
    }

    #[test]
    fn xml_special_characters_in_a_filename_are_escaped() {
        // Real libraries contain ampersands; an unescaped one makes the whole
        // MGL unparseable and the launch silently does nothing.
        let plan = plan(
            &c64(),
            Path::new("/media/fat/games/C64/Rock & Roll.prg"),
            Path::new("/tmp/degauss.mgl"),
        )
        .expect("planned");
        assert!(
            plan.mgl.contains("Rock &amp; Roll.prg"),
            "got: {}",
            plan.mgl
        );
        assert!(
            !plan.mgl.contains("Rock & Roll"),
            "raw ampersand must not survive"
        );
    }

    #[test]
    fn more_than_six_actions_is_an_error_not_a_silent_truncation() {
        let item = MglItem::new(&rule(&["prg"], "f", 1, 1), "/games/x.prg").unwrap();
        let items: Vec<MglItem> = std::iter::repeat_n(item, 7).collect();
        let err = build_mgl("_Computer/C64", None, &items).expect_err("must refuse");
        assert!(err.to_string().contains("only the first 6"), "got: {err}");
    }

    #[test]
    fn executing_a_plan_writes_the_mgl_and_the_command() {
        let dir = std::env::temp_dir().join(format!("degauss-launch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mgl_path = dir.join("degauss.mgl");
        let fake_fifo = dir.join("cmd");

        let plan = plan(&c64(), Path::new("/games/C64/A.prg"), &mgl_path).unwrap();
        execute(&plan, &fake_fifo).expect("executed");

        assert_eq!(std::fs::read_to_string(&mgl_path).unwrap(), plan.mgl);
        assert_eq!(
            std::fs::read_to_string(&fake_fifo).unwrap(),
            "load_core ".to_owned() + mgl_path.to_str().unwrap() + "\n"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_missing_command_fifo_reports_the_device_it_could_not_reach() {
        let plan = plan(
            &c64(),
            Path::new("/games/C64/A.prg"),
            &std::env::temp_dir().join("degauss-nofifo.mgl"),
        )
        .unwrap();
        let err = execute(&plan, Path::new("/nonexistent/dir/MiSTer_cmd")).expect_err("must fail");
        assert!(err.to_string().contains("MiSTer_cmd"), "got: {err}");
        std::fs::remove_file(std::env::temp_dir().join("degauss-nofifo.mgl")).ok();
    }

    #[test]
    fn display_mask_commands_switch_preset_and_off_without_changing_launch_commands() {
        let path =
            std::env::temp_dir().join(format!("degauss-scanlines-cmd-{}", std::process::id()));
        set_display_mask(Some("Soft Scanlines"), &path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"fb_mask Soft Scanlines\n");
        set_display_mask(None, &path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"fb_mask off\n");
        std::fs::remove_file(&path).ok();
        let error = set_display_mask(Some("Scanlines"), Path::new("/nonexistent/dir/MiSTer_cmd"))
            .expect_err("missing Main command FIFO must not appear successful");
        assert!(error.to_string().contains("MiSTer_cmd"));
        assert!(set_display_mask(Some("../wrong"), &path).is_err());
    }

    #[test]
    fn an_amigavision_favourite_is_a_valid_mgl_that_also_carries_the_title() {
        // Main's MGL parser walks the tags it knows and ignores the rest,
        // so the extra element costs nothing there: the stock menu starts
        // AmigaVision at its own menu and Degauss starts it at the title.
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "Amiga".into(),
            path: "/media/fat/games/Amiga".into(),
            extensions: vec![],
            rbf: "_Computer/Minimig".into(),
            launch: Vec::new(),
            setname: Some("Amiga".into()),
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            skip_folders: Vec::new(),
            extra_paths: Vec::new(),
        };
        let mgl = favorite_mgl_amiga(
            &system,
            Path::new("/media/fat/games/Amiga"),
            "Zool 2 (AGA)[en]",
        )
        .unwrap();
        assert!(mgl.contains("<rbf>_Computer/Minimig</rbf>"));
        assert!(mgl.contains("<setname>Amiga</setname>"));
        assert!(mgl.starts_with("<mistergamedescription>"));
        assert!(mgl.trim_end().ends_with("</mistergamedescription>"));

        let dir = std::env::temp_dir().join(format!("degauss-amiga-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("fav.mgl");
        std::fs::write(&file, &mgl).unwrap();
        let (install, title) = amiga_marker(&file).expect("the title comes back");
        assert_eq!(install, Path::new("/media/fat/games/Amiga"));
        assert_eq!(title, "Zool 2 (AGA)[en]");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_title_with_characters_xml_cares_about_survives_the_round_trip() {
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "Amiga".into(),
            path: "/media/fat/games/Amiga".into(),
            extensions: vec![],
            rbf: "_Computer/Minimig".into(),
            launch: Vec::new(),
            setname: Some("Amiga".into()),
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            skip_folders: Vec::new(),
            extra_paths: Vec::new(),
        };
        let awkward = "Ghosts 'n Goblins & \"Friends\" <OCS>";
        let mgl =
            favorite_mgl_amiga(&system, Path::new("/media/fat/games/Amiga"), awkward).unwrap();
        let dir = std::env::temp_dir().join(format!("degauss-amiga2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("fav.mgl");
        std::fs::write(&file, &mgl).unwrap();
        let (_, title) = amiga_marker(&file).expect("the title comes back");
        assert_eq!(
            title, awkward,
            "escaped on the way out, put back on the way in"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn launching_an_amigavision_favourite_writes_the_boot_file() {
        // The whole point of the extra element: choosing the favourite has
        // to do what choosing the title in its own folder does, which is
        // write the name where AmigaVision reads it before the core comes
        // up. Without this the favourite would start AmigaVision's menu.
        let system = SystemConfig {
            preserve_rbf_stem: false,
            name: "Amiga".into(),
            path: "/media/fat/games/Amiga".into(),
            extensions: vec!["mgl".into()],
            rbf: "_Computer/Minimig".into(),
            launch: Vec::new(),
            setname: Some("Amiga".into()),
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            skip_folders: Vec::new(),
            extra_paths: Vec::new(),
        };
        let install = Path::new("/media/fat/games/Amiga");
        let mgl = favorite_mgl_amiga(&system, install, "Zool 2 (AGA)[en]").unwrap();

        let dir = std::env::temp_dir().join(format!("degauss-favlaunch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let favourite = dir.join("Zool 2 (AGA)[en].mgl");
        std::fs::write(&favourite, &mgl).unwrap();

        let plan = plan(&system, &favourite, Path::new("/tmp/degauss.mgl")).unwrap();
        let (path, bytes) = plan.boot_file.expect("the title has to be written down");
        assert_eq!(path, install.join("shared").join("ags_boot"));
        assert_eq!(bytes, b"Zool 2 (AGA)[en]\n".to_vec());
        // And the core it starts is AmigaVision, not the favourite file.
        assert!(plan.mgl.contains("<setname>Amiga</setname>"));
        assert!(!plan.mgl.contains("<file "), "there is no file to mount");

        std::fs::remove_dir_all(&dir).ok();
    }

    fn neogeo() -> SystemConfig {
        SystemConfig {
            preserve_rbf_stem: false,
            name: "Neo Geo".into(),
            path: "/media/fat/games/NEOGEO".into(),
            extensions: vec!["neo".into(), "mgl".into()],
            rbf: "_Console/NeoGeo".into(),
            launch: vec![rule(&["neo", "mgl"], "f", 1, 1)],
            skip_folders: Vec::new(),
            setname: None,
            same_dir: false,
            compatible_cores: Vec::new(),
            minimum_build: None,
            extra_paths: Vec::new(),
        }
    }

    #[test]
    fn a_neo_geo_set_launches_through_the_neo_slot_with_its_complete_path() {
        // Main routes any <file> for the Neo Geo core into its ROM-set
        // loader, which takes a .neo, a set ZIP or a set folder by path.
        // So a set is started exactly as a .neo is, with the whole ZIP or
        // folder named: nothing is unpacked, and Main validates the
        // components itself once it has the path.
        for set in ["mslug.zip", "kof98"] {
            let game = Path::new("/media/fat/games/NEOGEO").join(set);
            let plan = plan(&neogeo(), &game, Path::new("/tmp/degauss.mgl")).expect("planned");
            assert_eq!(
                plan.mgl,
                format!(
                    "<mistergamedescription>\n\
                     \t<rbf>_Console/NeoGeo</rbf>\n\
                     \t<file delay=\"1\" type=\"f\" index=\"1\" path=\"../../../../../media/fat/games/NEOGEO/{set}\"/>\n\
                     </mistergamedescription>\n"
                )
            );
            assert_eq!(plan.command, "load_core /tmp/degauss.mgl\n");
        }
        // The same ZIP in a system whose core is not the Neo Geo one is
        // still refused rather than guessed at.
        let err = plan(
            &c64(),
            Path::new("/media/fat/games/C64/mslug.zip"),
            Path::new("/tmp/degauss.mgl"),
        )
        .expect_err("must refuse");
        assert!(
            err.to_string().contains("no [[systems.launch]] rule"),
            "got: {err}"
        );
        // The name is not looked at, exactly as Main routes whatever fills
        // the Neo Geo file slot to its ROM-set loader: a set folder with a
        // dot in its name is a set, and so is anything else no rule covers.
        let system = neogeo();
        for set in ["mslug", "v1.2", "notes.txt"] {
            let rule = rule_for(&system, &Path::new("/media/fat/games/NEOGEO").join(set))
                .unwrap_or_else(|error| panic!("{set}: {error}"));
            assert_eq!((rule.index, rule.kind.as_str()), (1, "f"), "{set}");
        }
        // A rule the system declares is never displaced by the borrowed
        // one: a user's table may route another extension to a second
        // slot, and that file must still go where the table says.
        let mut two_slots = neogeo();
        two_slots.launch.push(rule(&["bin"], "f", 2, 1));
        let declared = rule_for(&two_slots, Path::new("/media/fat/games/NEOGEO/x.bin")).unwrap();
        assert_eq!(declared.index, 2);
        assert_eq!(
            rule_for(&two_slots, Path::new("/media/fat/games/NEOGEO/mslug.zip"))
                .unwrap()
                .index,
            1
        );
    }

    #[test]
    fn neo_geo_turbo_uses_its_published_set_without_changing_the_bios_folder() {
        let root = std::env::temp_dir().join(format!("degauss-neo-turbo-{}", std::process::id()));
        std::fs::create_dir_all(root.join("_Console/console_extra")).unwrap();
        std::fs::write(root.join("_Console/NeoGeo_20261010.rbf"), b"standard").unwrap();
        for (profile, reference) in [
            ("neogeo-turbo-v2", "NeoGeo_TurboV2"),
            ("neogeo-turbo", "NeoGeo_Turbo"),
        ] {
            std::fs::write(
                root.join(format!("_Console/console_extra/{reference}_20261010.rbf")),
                b"turbo",
            )
            .unwrap();
            for id in ["NeoGeo", "NeoGeoMVS"] {
                let system = shipped_system(id, vec![root.join("games/NEOGEO")]);
                let game = Path::new("/media/fat/games/NEOGEO/mslug.neo");
                let plan = plan_with_selections(
                    &system,
                    game,
                    Path::new("/tmp/degauss.mgl"),
                    &root,
                    false,
                    None,
                    Some(profile),
                )
                .unwrap();
                assert!(plan
                    .mgl
                    .contains(&format!("<rbf>_Console/console_extra/{reference}</rbf>")));
                assert!(plan
                    .mgl
                    .contains("<setname same_dir=\"1\">NEOGEO_TURBO</setname>"));
                assert!(plan.mgl.contains("/media/fat/games/NEOGEO/mslug.neo"));
                let favorite =
                    favorite_mgl_with_selections(&system, game, &root, false, None, Some(profile))
                        .unwrap()
                        .unwrap();
                assert!(favorite.contains("<setname same_dir=\"1\">NEOGEO_TURBO</setname>"));
                let standard = plan_with_selections(
                    &system,
                    game,
                    Path::new("/tmp/degauss.mgl"),
                    &root,
                    false,
                    None,
                    None,
                )
                .unwrap();
                assert!(standard.mgl.contains("<rbf>_Console/NeoGeo</rbf>"));
                assert!(!standard.mgl.contains("<setname"));
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_set_favourite_is_an_ordinary_mgl_with_the_absolute_set_path() {
        // What MiSTer's own favourites script would write for a set: an
        // MGL naming the core and the complete path. Read back, it points
        // at the set, so the heart shows on the right row after a restart
        // and choosing the favourite starts the set.
        let dir = std::env::temp_dir().join(format!("degauss-neogeo-fav-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("games/NEOGEO/kof98")).unwrap();
        std::fs::create_dir_all(dir.join("_Console")).unwrap();
        std::fs::write(dir.join("_Console/NeoGeo_20250101.rbf"), b"core").unwrap();
        std::fs::write(dir.join("games/NEOGEO/mslug.zip"), b"zip").unwrap();
        let mut system = neogeo();
        system.path = dir.join("games/NEOGEO").to_string_lossy().into_owned();
        let def = crate::systems::parse_table(
            include_str!("../assets/systems.toml"),
            Path::new("systems.toml"),
        )
        .unwrap()
        .into_iter()
        .find(|candidate| candidate.id == "NeoGeo")
        .expect("the shipped table has Neo Geo");
        let found = crate::systems::FoundSystem {
            def,
            paths: vec![dir.join("games/NEOGEO")],
            logo_dir: None,
            menu_folder: None,
        };
        let homes = crate::mgl::Homes::new(&[], &[found]);

        for set in ["mslug.zip", "kof98"] {
            let game = dir.join("games/NEOGEO").join(set);
            let mgl = favorite_mgl(&system, &game)
                .expect("built")
                .expect("a set is described, not linked");
            assert_eq!(
                mgl,
                format!(
                    "<mistergamedescription>\n\
                     \t<rbf>_Console/NeoGeo</rbf>\n\
                     \t<file delay=\"1\" type=\"f\" index=\"1\" path=\"{}\"/>\n\
                     </mistergamedescription>\n",
                    game.display()
                )
            );
            let favourite = dir.join(format!("{set}.mgl"));
            std::fs::write(&favourite, &mgl).unwrap();
            assert_eq!(
                crate::favorites::reference_of(&favourite, &homes)
                    .map(|reference| reference.cache_target),
                Some(game.clone())
            );
            let favorites = crate::favorites::Favorites::read_with(&dir, &homes);
            assert!(favorites.holds(&game), "{set} is held after a fresh read");
            // Chosen from the shelf, the favourite is passed through as
            // the ordinary MGL it is.
            let plan = plan_with_preference(
                &system,
                &favourite,
                Path::new("/tmp/degauss.mgl"),
                &dir,
                false,
            )
            .expect("planned");
            assert!(plan.mgl.is_empty());
            assert_eq!(plan.command, format!("load_core {}\n", favourite.display()));
            std::fs::remove_file(&favourite).unwrap();
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_explicit_cached_core_is_revalidated_at_the_launch_boundary() {
        let root = std::env::temp_dir().join(format!("degauss-direct-core-{}", std::process::id()));
        let menu = root.join("menu");
        std::fs::create_dir_all(menu.join("_Console")).unwrap();
        let standard = menu.join("_Console/NES_20260916.rbf");
        let ra = menu.join("_Console/RA_NES.mgl");
        let arcade = menu.join("_Arcade/Example.mra");
        let text = menu.join("_Console/readme.txt");
        std::fs::create_dir_all(arcade.parent().unwrap()).unwrap();
        std::fs::write(&standard, b"core").unwrap();
        std::fs::write(&ra, b"<mistergamedescription/>").unwrap();
        std::fs::write(&arcade, b"<misterromdescription/>").unwrap();
        std::fs::write(&text, b"not a core").unwrap();
        std::fs::write(root.join("outside.rbf"), b"outside").unwrap();

        assert_eq!(
            plan_core(&standard, &menu).unwrap().command,
            format!("load_core {}\n", standard.canonicalize().unwrap().display())
        );
        assert_eq!(
            plan_core(&ra, &menu).unwrap().command,
            format!("load_core {}\n", ra.canonicalize().unwrap().display())
        );
        assert_eq!(
            plan_misterzine(&arcade, &menu).unwrap().command,
            format!("load_core {}\n", arcade.canonicalize().unwrap().display())
        );
        assert_eq!(
            plan_misterzine(&ra, &menu).unwrap().command,
            format!("load_core {}\n", ra.canonicalize().unwrap().display())
        );
        assert!(plan_core(&arcade, &menu)
            .unwrap_err()
            .to_string()
            .contains("not an RBF or MGL"));
        assert!(plan_core(&text, &menu)
            .unwrap_err()
            .to_string()
            .contains("not an RBF or MGL"));
        assert!(plan_core(&root.join("outside.rbf"), &menu)
            .unwrap_err()
            .to_string()
            .contains("outside the configured MiSTer menu"));
        assert!(plan_core(&menu.join("../outside.rbf"), &menu)
            .unwrap_err()
            .to_string()
            .contains("outside the configured MiSTer menu"));
        #[cfg(unix)]
        {
            let linked = menu.join("_Console/Linked.rbf");
            std::os::unix::fs::symlink(root.join("outside.rbf"), &linked).unwrap();
            assert!(plan_misterzine(&linked, &menu)
                .unwrap_err()
                .to_string()
                .contains("outside the configured MiSTer menu"));
        }
        std::fs::remove_file(&standard).unwrap();
        assert!(plan_core(&standard, &menu)
            .unwrap_err()
            .to_string()
            .contains("no longer installed"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn self_describing_launches_check_their_own_versioned_core_before_handoff() {
        let root = std::env::temp_dir().join(format!(
            "degauss-descriptor-core-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let menu = root.join("menu");
        let arcade = menu.join("_Arcade/Test.mra");
        let favorite = menu.join("_@Favorites/Other.mgl");
        let core_launcher = menu.join("_Console/Other.mgl");
        for path in [&arcade, &favorite, &core_launcher] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        std::fs::write(
            &arcade,
            "<misterromdescription><rbf>Test</rbf></misterromdescription>",
        )
        .unwrap();
        for path in [&favorite, &core_launcher] {
            std::fs::write(
                path,
                "<mistergamedescription><rbf>_Console/Other</rbf></mistergamedescription>",
            )
            .unwrap();
        }
        let temporary_mgl = root.join("degauss.mgl");
        let missing_arcade =
            plan_with_preference(&c64(), &arcade, &temporary_mgl, &menu, false).unwrap_err();
        assert!(missing_arcade.to_string().contains("requires Test"));
        let missing_favorite =
            plan_with_preference(&c64(), &favorite, &temporary_mgl, &menu, false).unwrap_err();
        assert!(missing_favorite.to_string().contains("_Console/Other"));
        let missing_core = plan_core(&core_launcher, &menu).unwrap_err();
        assert!(missing_core.to_string().contains("_Console/Other"));

        std::fs::create_dir_all(menu.join("_Arcade/cores")).unwrap();
        std::fs::write(menu.join("_Arcade/cores/Arcade-Test_20260924.rbf"), b"core").unwrap();
        std::fs::write(menu.join("_Console/Other_20260924.rbf"), b"core").unwrap();
        for path in [&arcade, &favorite] {
            let planned = plan_with_preference(&c64(), path, &temporary_mgl, &menu, false).unwrap();
            assert_eq!(planned.command, format!("load_core {}\n", path.display()));
        }
        std::fs::remove_file(menu.join("_Arcade/cores/Arcade-Test_20260924.rbf")).unwrap();
        std::fs::write(menu.join("_Arcade/cores/Test_20260924.rbf"), b"core").unwrap();
        assert!(plan_with_preference(&c64(), &arcade, &temporary_mgl, &menu, false).is_ok());

        let usb_arcade = root.join("usb/_Arcade/Test.mra");
        std::fs::create_dir_all(usb_arcade.parent().unwrap()).unwrap();
        std::fs::copy(&arcade, &usb_arcade).unwrap();
        assert!(plan_with_preference(&c64(), &usb_arcade, &temporary_mgl, &menu, false).is_err());
        std::fs::create_dir_all(root.join("usb/_Arcade/cores")).unwrap();
        std::fs::write(root.join("usb/_Arcade/cores/Test_20260924.rbf"), b"core").unwrap();
        assert!(plan_with_preference(&c64(), &usb_arcade, &temporary_mgl, &menu, false).is_ok());
        assert_eq!(
            plan_core(&core_launcher, &menu).unwrap().command,
            format!(
                "load_core {}\n",
                core_launcher.canonicalize().unwrap().display()
            )
        );
        let ordinary = plan(
            &c64(),
            Path::new("/media/fat/games/C64/Game.prg"),
            &temporary_mgl,
        )
        .unwrap();
        assert!(ordinary.mgl.contains("Game.prg"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
