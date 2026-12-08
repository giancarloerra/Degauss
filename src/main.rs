//! Degauss: a fast game browser for MiSTer FPGA.
//!
//! Draws straight to the Linux framebuffer with a software renderer, reads
//! what is on the card, and launches games the way MiSTer itself does. It
//! runs no service and duplicates nothing the main menu already provides.
//! Its optional, user-started scraper can add artwork and metadata to the
//! existing EmulationStation gamelists on the card.

slint::include_modules!();

mod ai_guides;
mod app;
mod arcade_roms;
mod artwork_pack;
mod artwork_source;
mod browse;
mod cache;
mod catalogue_update;
mod category_images;
mod config;
mod controller;
mod core_changes;
mod core_choices;
mod core_variants;
mod covers;
mod custom_view;
mod display_mask;
mod error;
mod explore;
mod favorites;
mod font;
#[cfg(test)]
#[path = "../build/font_data.rs"]
mod font_data_tests;
mod font_packs;
mod frontend_session;
mod game_filter;
mod game_launch_cores;
mod gamelist;
mod history;
mod home;
mod index_job;
mod information_job;
mod ini_profile;
mod input;
mod launch;
mod launch_cores;
mod list_state;
mod metrics;
mod mgl;
mod misterzine;
mod name_display;
mod name_keyboard;
mod neogeo;
mod network_wait;
mod options;
mod pack_health;
mod physical_disc;
mod provider_job;
mod render;
mod scraper;
mod script_handover;
mod scripts;
mod settings;
mod source_cache;
mod state;
mod status;
mod storage;
mod surface;
mod systems;
mod theme;
mod theme_editor;
mod video_preset;
mod web;
mod zip;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use slint::platform::software_renderer::RepaintBufferType;
use slint::{ComponentHandle, PhysicalSize};

#[cfg(target_os = "linux")]
use crate::app::Outcome;
use crate::app::{App, Layout, Loaded, Screen};
use crate::config::Config;
use crate::error::{DegaussError, Result};
use crate::metrics::StartupTimings;
use crate::render::{PresentMode, Presenter};
use crate::settings::{ScreenRotation, Settings};
use crate::surface::{MemorySurface, PixelFormat, Surface};
use crate::systems::FoundSystem;

/// Long enough to be stable, short enough to finish on a slow machine.
const DEFAULT_SELFTEST_FRAMES: u32 = 600;

const USAGE: &str = "\
degauss - a fast game browser for MiSTer FPGA

  --config <path>     configuration file (default: degauss.toml beside the binary)
  --systems <path>    systems table (default: systems.toml beside the binary)
  --system <id>       open this system directly, e.g. C64
  --list-systems      print the systems found on this machine and exit
  --validate-catalogue <file>  check a catalogue for publication without loading a library
  --report            read one system, print what was found, and exit
  --audit             read every system and print a table of games and
                      artwork, so nothing has to be checked by hand
  --check-install     look over the installation itself and report what is
                      present, missing or half-migrated, then exit
  --dry-run-launch    print the MGL that would launch the first game, and exit
  --import-favorites <file>
                      write a favourite for each line of a list, in the
                      form MiSTer's own favourites script writes them.
                      Each line is folder, path, title, separated by tabs;
                      a title is only for AmigaVision, which has no file
  --render <file.bmp> draw one frame to an image instead of the screen
  --bench <frames>    scroll for N frames into memory and report the cost
  --selftest          compare both drawing paths against the real framebuffer
  --frames <n>        frames per run for --bench and --selftest
  --layout <name>     details (default), tiled, list, carousel, multi-list
                      or gallery
  --screen <name>     browse (default), menu, scripts, options, advanced, theme-editor,
                      help, about, splash, find, context, information, category-image,
                      screensaver, scraper, scraper-keyboard,
                      scraper-progress, game-data-source,
                      artwork-pack-location, artwork-pack-directory or
                      source-progress, for --render
  --select <n>        which entry to highlight in --render
  --options-page <p>  navigation, shortcuts, appearance, library, display, developer,
                      web-access
  --find <text>       a search already typed, with --screen find
  --geometry <WxH>    geometry for --render and --bench
  --format <fmt>      rgb565 or xrgb8888, for --render and --bench
  --device <path>     framebuffer device (default /dev/fb0)
  --present <mode>    direct or staged (default depends on framebuffer mapping)
  --rotation <mode>   off, cw or ccw; temporary override for this run
  --version, -V       print the Degauss version and exit
  --clear-frontend-input  discard pending stdin terminal input (launcher cleanup)
  --help              this text

With no flags it takes over the framebuffer and browses.

  up / down     move
  left / right  scroll speed, 0.5x to 12x
  enter         open a system, or launch a game
  escape        back
  tab           this folder: random, favourites, letter, search, view
  space         menu: options, help, about, exit
  hold A/B/X/Y  optional browsing actions configured in Options > Shortcuts
";

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn default_present_mode(mapping_source: &str) -> PresentMode {
    if mapping_source == "/dev/mem fallback" {
        PresentMode::Staged
    } else {
        PresentMode::Direct
    }
}

fn main() -> ExitCode {
    // The release build aborts on panic, which skips destructors, so the
    // console is restored here as well as in the guards. Leaving a terminal
    // unusable would be worse than failing.
    let previous = std::panic::take_hook();
    crate::input::install_signal_handlers();
    std::panic::set_hook(Box::new(move |info| {
        crate::input::restore_terminal();
        crate::input::restore_console();
        previous(info);
    }));

    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            crate::input::restore_terminal();
            crate::input::restore_console();
            eprintln!("degauss: {e}");
            let mut source = std::error::Error::source(&e);
            while let Some(inner) = source {
                eprintln!("  caused by: {inner}");
                source = inner.source();
            }
            ExitCode::FAILURE
        }
    }
}

struct Args {
    version: bool,
    clear_frontend_input: bool,
    validate_catalogue: Option<PathBuf>,
    config: Option<PathBuf>,
    systems: Option<PathBuf>,
    system: Option<String>,
    list_systems: bool,
    report: bool,
    audit: bool,
    check_install: bool,
    dry_run_launch: bool,
    render: Option<PathBuf>,
    bench: Option<u32>,
    selftest: Option<u32>,
    geometry: (u32, u32),
    format: PixelFormat,
    device: PathBuf,
    /// Only set by `--present`. Absent means the saved setting stands.
    present: Option<PresentMode>,
    /// Temporary renderer orientation. Absent uses the saved setting.
    rotation: Option<ScreenRotation>,
    /// A list of favourites to write, one per line.
    import_favorites: Option<PathBuf>,
    /// Only set by `--layout`. Absent means the user's saved view stands.
    layout: Option<Layout>,
    screen: Screen,
    options_page: Option<crate::options::OptionsPage>,
    select: usize,
    /// A search to have already typed, for `--render`.
    find: Option<String>,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            version: false,
            clear_frontend_input: false,
            validate_catalogue: None,
            config: None,
            systems: None,
            system: None,
            list_systems: false,
            report: false,
            audit: false,
            check_install: false,
            dry_run_launch: false,
            render: None,
            bench: None,
            selftest: None,
            geometry: (640, 240),
            format: PixelFormat::Rgb565,
            device: PathBuf::from("/dev/fb0"),
            present: None,
            rotation: None,
            import_favorites: None,
            layout: None,
            screen: Screen::Browse,
            options_page: None,
            select: 0,
            find: None,
        }
    }
}

impl Args {
    /// Only the interactive launcher waits for boot mounts or tracks browse
    /// storage. Diagnostic, render and import commands keep their existing
    /// snapshot and never take over the screen to ask a question.
    fn interactive_startup(&self) -> bool {
        !self.version
            && !self.clear_frontend_input
            && self.validate_catalogue.is_none()
            && !self.check_install
            && !self.list_systems
            && !self.report
            && !self.audit
            && !self.dry_run_launch
            && self.render.is_none()
            && self.bench.is_none()
            && self.selftest.is_none()
            && self.import_favorites.is_none()
    }
}

fn parse_args() -> std::result::Result<Option<Args>, String> {
    parse_from(std::env::args().skip(1))
}

/// The argument parser proper, over any sequence of words, so the rules it
/// encodes can be tested without a process to hand them to.
fn parse_from<I: Iterator<Item = String>>(argv: I) -> std::result::Result<Option<Args>, String> {
    let mut args = Args::default();
    let mut argv = argv;
    while let Some(arg) = argv.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(None),
            "--version" | "-V" => args.version = true,
            "--clear-frontend-input" => args.clear_frontend_input = true,
            "--validate-catalogue" => {
                args.validate_catalogue =
                    Some(PathBuf::from(next(&mut argv, "--validate-catalogue")?))
            }
            "--report" => args.report = true,
            "--audit" => args.audit = true,
            "--check-install" => args.check_install = true,
            "--list-systems" => args.list_systems = true,
            "--dry-run-launch" => args.dry_run_launch = true,
            "--selftest" => args.selftest = Some(DEFAULT_SELFTEST_FRAMES),
            "--config" => args.config = Some(PathBuf::from(next(&mut argv, "--config")?)),
            "--systems" => args.systems = Some(PathBuf::from(next(&mut argv, "--systems")?)),
            "--system" => args.system = Some(next(&mut argv, "--system")?),
            "--import-favorites" => {
                args.import_favorites = Some(PathBuf::from(next(&mut argv, "--import-favorites")?))
            }
            "--render" => args.render = Some(PathBuf::from(next(&mut argv, "--render")?)),
            "--device" => args.device = PathBuf::from(next(&mut argv, "--device")?),
            "--bench" => {
                let value = next(&mut argv, "--bench")?;
                args.bench = Some(
                    value
                        .parse()
                        .map_err(|_| format!("bad frame count {value:?}"))?,
                );
            }
            "--frames" => {
                let value = next(&mut argv, "--frames")?;
                let frames = value
                    .parse()
                    .map_err(|_| format!("bad frame count {value:?}"))?;
                if args.selftest.is_some() {
                    args.selftest = Some(frames);
                } else if args.bench.is_some() {
                    args.bench = Some(frames);
                } else {
                    return Err("--frames needs --bench or --selftest before it".to_string());
                }
            }
            "--find" => {
                args.find = Some(next(&mut argv, "--find")?);
            }
            "--select" => {
                let value = next(&mut argv, "--select")?;
                args.select = value.parse().map_err(|_| format!("bad index {value:?}"))?;
            }
            "--screen" => {
                args.screen = match next(&mut argv, "--screen")?.as_str() {
                    "browse" => Screen::Browse,
                    "menu" => Screen::Menu,
                    "scripts" => Screen::Scripts,
                    "options" => Screen::OptionsRoot,
                    "advanced" => Screen::Advanced,
                    "theme-editor" => Screen::ThemeEditor,
                    "help" => Screen::Help,
                    "about" => Screen::About,
                    "find" => Screen::Find,
                    "context" => Screen::Context,
                    "actions" => Screen::Context,
                    "information" => Screen::Information,
                    "category-image" => Screen::CategoryImage,
                    "splash" => Screen::Splash,
                    "screensaver" => Screen::Screensaver,
                    "scraper" => Screen::Scraper,
                    "scraper-keyboard" => Screen::ScraperKeyboard,
                    "scraper-progress" => Screen::ScraperProgress,
                    "game-data-source" => Screen::GameDataSource,
                    "artwork-pack-location" => Screen::ArtworkPackLocation,
                    "artwork-pack-directory" => Screen::ArtworkPackDirectory,
                    "source-progress" => Screen::SourceProgress,
                    other => return Err(format!("unknown screen {other:?}")),
                }
            }
            "--layout" => {
                let value = next(&mut argv, "--layout")?;
                args.layout =
                    Some(Layout::parse(&value).ok_or_else(|| format!("unknown layout {value:?}"))?);
            }
            "--options-page" => {
                let value = next(&mut argv, "--options-page")?;
                args.options_page = Some(
                    crate::options::OptionsPage::parse(&value)
                        .ok_or_else(|| format!("unknown Options page {value:?}"))?,
                );
            }
            "--present" => {
                args.present = match next(&mut argv, "--present")?.as_str() {
                    "direct" => Some(PresentMode::Direct),
                    "staged" => Some(PresentMode::Staged),
                    other => return Err(format!("unknown drawing path {other:?}")),
                }
            }
            "--rotation" => {
                let value = next(&mut argv, "--rotation")?;
                args.rotation = Some(
                    ScreenRotation::parse_cli(&value)
                        .ok_or_else(|| format!("unknown screen rotation {value:?}"))?,
                );
            }
            "--geometry" => {
                let value = next(&mut argv, "--geometry")?;
                let (w, h) = value
                    .split_once('x')
                    .ok_or_else(|| format!("--geometry wants WxH, got {value:?}"))?;
                args.geometry = (
                    w.parse().map_err(|_| format!("bad width in {value:?}"))?,
                    h.parse().map_err(|_| format!("bad height in {value:?}"))?,
                );
            }
            "--format" => {
                args.format = match next(&mut argv, "--format")?.as_str() {
                    "rgb565" => PixelFormat::Rgb565,
                    "xrgb8888" => PixelFormat::Xrgb8888,
                    other => return Err(format!("unknown format {other:?}")),
                }
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(Some(args))
}

fn next(
    argv: &mut impl Iterator<Item = String>,
    flag: &str,
) -> std::result::Result<String, String> {
    argv.next().ok_or_else(|| format!("{flag} needs a value"))
}

/// Configuration sits beside the binary, so the whole program is one folder
/// that can be copied to a card and deleted again.
fn beside_binary(name: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

/// Which machine this binary was built for, for the first line of the log.
fn build_description() -> &'static str {
    if cfg!(target_arch = "arm") {
        "MiSTer ARM"
    } else {
        "development host"
    }
}

fn load_everything(args: &Args) -> Result<Loaded> {
    let config_path = args
        .config
        .clone()
        .unwrap_or_else(|| beside_binary("degauss.toml"));
    let systems_path = args
        .systems
        .clone()
        .unwrap_or_else(|| beside_binary("systems.toml"));
    let mut catalogue_location = catalogue_update::Location::new(&systems_path, &config_path);
    let table = catalogue_location.open()?;
    let config = Config::load_for_systems(&config_path, &table)?;

    let settings_path = config_path
        .parent()
        .map(|dir| dir.join("settings.toml"))
        .unwrap_or_else(|| PathBuf::from("settings.toml"));
    let settings = Settings::load(&settings_path)?;

    // User declarations have already passed load_for_systems validation.
    // Invalid declarations reaching these steps belong to the base file.
    let table = if config.core_overrides.is_empty() {
        table
    } else {
        systems::with_core_overrides(&table, &config.core_overrides, &config_path)?
    };
    let table = systems::prepare_table(table, Path::new(&config.menu_root))?;
    let table = if config.library_folders.is_empty() {
        table
    } else {
        systems::with_library_folders(
            &table,
            &config.library_folders,
            Path::new(&config.menu_root),
            &config_path,
        )?
    };

    let roots: Vec<PathBuf> = config.game_roots.iter().map(PathBuf::from).collect();
    // Logos live beside the configuration, named after the system.
    let logo_dir = config_path.parent().map(|dir| dir.join("logos"));
    // Themes too, so wherever the configuration goes, its themes follow.
    let themes_dir = config_path
        .parent()
        .map(|dir| dir.join("themes"))
        .unwrap_or_else(|| PathBuf::from("themes"));
    let themes = theme::load_available(&themes_dir);
    // Which group each system belongs to comes from where its core
    // actually is on this card, not from what the table guessed.
    let cores = std::sync::Arc::new(systems::CoreIndex::read(Path::new(&config.menu_root)));
    let core_cache_dir = cache::dir_for(&settings_path);
    let cached_catalogue = cache::load_core_catalogue(&core_cache_dir);
    let dual_catalogue = cores.has_dual_sdram()
        || cached_catalogue.as_ref().is_some_and(|catalogue| {
            catalogue
                .entries
                .iter()
                .any(|entry| entry.name.contains(" (Dual SDRAM"))
        });
    let core_catalogue = if dual_catalogue {
        if settings.show_cores.unwrap_or(false) || settings.show_misterzine.unwrap_or(false) {
            cores.catalogue(&table)
        } else {
            // Leave stale optional catalogues to the existing lazy-on-enable refresh.
            systems::CoreCatalogue::default()
        }
    } else {
        cached_catalogue.unwrap_or_else(|| {
            if settings.show_cores.unwrap_or(false) || settings.show_misterzine.unwrap_or(false) {
                cores.catalogue(&table)
            } else {
                systems::CoreCatalogue::default()
            }
        })
    };
    let network_boot = if args.interactive_startup() {
        network_wait::detect(&config.wait_for_mounts)?
    } else {
        None
    };
    let systems = if network_boot.is_some() {
        Vec::new()
    } else {
        systems::discover_checked(&table, &roots, logo_dir.as_deref(), &cores)?
    };
    #[cfg(target_os = "linux")]
    let storage = if args.interactive_startup() {
        Some(storage::State::new(
            cores,
            "/proc/self/mountinfo".into(),
            &systems,
        )?)
    } else {
        None
    };
    #[cfg(not(target_os = "linux"))]
    let storage = None;
    // The names the stock menu shows for cores, arcade boards and
    // shortcuts, when the card carries the file that defines them.
    let names = browse::DisplayNames::read(&Path::new(&config.menu_root).join("names.txt"));

    Ok(Loaded {
        catalogue_location: Some(catalogue_location),
        config,
        settings,
        settings_path,
        systems,
        core_catalogue,
        names,
        table,
        logo_dir,
        themes_dir,
        themes,
        network_boot,
        storage,
    })
}

/// Look over the installation itself: what is present, what is missing,
/// what a half-finished upgrade left behind. Reads everything, loads
/// nothing into a UI, refuses nothing: the whole point is to keep working
/// on the installation that does not come up.
fn select_system(systems: &[FoundSystem], name: &str) -> Result<usize> {
    if let Some(index) = systems.iter().position(|system| {
        system.def.id.eq_ignore_ascii_case(name) || system.name().eq_ignore_ascii_case(name)
    }) {
        return Ok(index);
    }
    let aliases: Vec<usize> = systems
        .iter()
        .enumerate()
        .filter_map(|(index, system)| {
            system
                .def
                .folders
                .iter()
                .any(|folder| {
                    Path::new(folder)
                        .file_name()
                        .is_some_and(|part| part.eq_ignore_ascii_case(name))
                })
                .then_some(index)
        })
        .collect();
    match aliases.as_slice() {
        [index] => Ok(*index),
        [] => Err(DegaussError::unsupported(
            "system",
            format!("{name:?} is not on this machine"),
        )),
        _ => Err(DegaussError::unsupported(
            "system",
            format!(
                "{name:?} is ambiguous; use {}",
                aliases
                    .iter()
                    .map(|&i| systems[i].def.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

/// Diagnostic launches share ownership and current virtual-target checks with
/// the interactive path so their reported core choice is the one users select.
fn diagnostic_launch_plan(
    loaded: &Loaded,
    system: &FoundSystem,
    path: &Path,
    mgl: &Path,
) -> Result<launch::LaunchPlan> {
    if zip::split_member_path(path).is_some() {
        zip::validate_member_for_launch(path)?;
    }
    let reference = if systems::is_favorites(system.category()) {
        favorites::reference_of(path, &homes_of(loaded))
    } else {
        None
    };
    if let Some(reference) = &reference {
        // As the interactive launch refuses it: MiSTer would start one of
        // the files found, and this run cannot say which.
        if let Some(mgl::Diagnostic::Ambiguous(text)) = &reference.diagnostic {
            return Err(DegaussError::unsupported("favourite launch", text.clone()));
        }
        if zip::split_member_path(&reference.owner_target).is_some() {
            zip::validate_member_for_launch(&reference.owner_target)?;
        }
    }
    let owner = if systems::is_favorites(system.category()) {
        reference
            .as_ref()
            .and_then(|reference| app::owner_of_favorite(&loaded.systems, reference))
            .and_then(|id| {
                loaded
                    .systems
                    .iter()
                    .find(|candidate| candidate.def.id == id)
            })
            .unwrap_or(system)
    } else {
        system
    };
    let identity = crate::launch::amiga_marker(path)
        .map(|(install, title)| browse::Launch::AmigaVision { install, title })
        .or_else(|| {
            reference
                .as_ref()
                .map(|reference| browse::Launch::File(reference.owner_target.clone()))
        })
        .unwrap_or_else(|| browse::Launch::File(path.to_path_buf()));
    let config = owner.to_config();
    launch::plan_with_selections(
        &config,
        path,
        mgl,
        Path::new(&loaded.config.menu_root),
        loaded.settings.core_preference.unwrap_or_default()
            == settings::CorePreference::RetroAchievementsFirst,
        crate::game_launch_cores::inherited_version_for_media(
            &loaded.settings,
            &owner.def.id,
            &identity,
            &config,
        ),
        crate::game_launch_cores::effective_for_media(
            &loaded.settings,
            &owner.def.id,
            &identity,
            &config,
        ),
    )
}

fn check_install(config_path: &Path, selected_systems: Option<&Path>) -> Result<()> {
    let dir = config_path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let mut problems: Vec<String> = Vec::new();
    let mut checked_config = None;

    println!("build        {}", build_description());
    println!("folder       {}", dir.display());

    let binary = dir.join("degauss");
    match std::fs::metadata(&binary) {
        Ok(meta) => {
            #[cfg(unix)]
            let runnable = {
                use std::os::unix::fs::PermissionsExt;
                meta.permissions().mode() & 0o111 != 0
            };
            #[cfg(not(unix))]
            let runnable = true;
            if runnable {
                println!("binary       present, {} bytes", meta.len());
            } else {
                println!("binary       PRESENT BUT NOT EXECUTABLE");
                problems.push("the binary is not executable: chmod +x it".into());
            }
        }
        Err(_) => {
            println!("binary       MISSING");
            problems.push("no binary in the folder: the install did not finish".into());
        }
    }

    match std::fs::read_to_string(config_path) {
        Ok(text) => match Config::parse(&text, config_path) {
            Ok(config) => {
                println!("degauss.toml present, parses");
                checked_config = Some((config, config_path.to_path_buf()));
                let user_path = dir.join("degauss-user.toml");
                match std::fs::read_to_string(&user_path) {
                    Ok(user_text) => match Config::with_overrides(&text, &user_text, &user_path) {
                        Ok(config) => {
                            println!("degauss-user.toml present, parses");
                            checked_config = Some((config, user_path.clone()));
                        }
                        Err(error) => {
                            println!("degauss-user.toml PRESENT BUT BROKEN");
                            problems.push(format!("degauss-user.toml does not parse: {error}"));
                        }
                    },
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => {
                        println!("degauss-user.toml CANNOT BE READ");
                        problems.push(format!("degauss-user.toml cannot be read: {error}"));
                    }
                }
            }
            Err(e) => {
                println!("degauss.toml PRESENT BUT BROKEN");
                problems.push(format!("degauss.toml does not parse: {e}"));
            }
        },
        Err(_) => {
            println!("degauss.toml MISSING");
            problems.push("degauss.toml is missing: Degauss will not start without it".into());
        }
    }

    let systems_path = selected_systems
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dir.join("systems.toml"));
    match std::fs::metadata(&systems_path) {
        Ok(_) => match catalogue_update::Location::new(&systems_path, config_path).open_reporting(
            |reason| problems.push(format!("installed catalogue rejected: {reason}")),
        ) {
            Ok(table) => {
                println!("systems.toml present, parses, {} systems", table.len());
                if let Some((config, origin)) = &checked_config {
                    match systems::with_core_overrides(&table, &config.core_overrides, origin) {
                        Ok(table) if !config.library_folders.is_empty() => {
                            let folders =
                                systems::prepare_table(table, Path::new(&config.menu_root))
                                    .and_then(|table| {
                                        systems::with_library_folders(
                                            &table,
                                            &config.library_folders,
                                            Path::new(&config.menu_root),
                                            origin,
                                        )
                                    });
                            if let Err(error) = folders {
                                println!("library folders INVALID");
                                problems.push(error.to_string());
                            }
                        }
                        Ok(_) => {}
                        Err(error) => {
                            println!("core overrides INVALID");
                            problems.push(error.to_string());
                        }
                    }
                }
            }
            Err(e) => {
                println!("systems.toml PRESENT BUT BROKEN");
                problems.push(format!("systems.toml does not parse: {e}"));
            }
        },
        Err(_) => {
            println!("systems.toml MISSING");
            problems.push("systems.toml is missing: Degauss will not start without it".into());
        }
    }

    let settings_path = dir.join("settings.toml");
    let loaded_settings = match Settings::load(&settings_path) {
        Ok(settings) => {
            if settings_path.exists() {
                println!("settings     present, parses");
            } else {
                println!("settings     none yet (fresh defaults)");
            }
            Some(settings)
        }
        Err(e) => {
            println!("settings     PRESENT BUT BROKEN");
            problems.push(format!("settings.toml does not parse: {e}"));
            None
        }
    };

    if let Some(settings) = loaded_settings.as_ref() {
        if settings.artwork_pack_roots.is_empty() {
            println!("artwork pack no explicit roots; Automatic may use installed SD/USB packs");
        } else {
            for (group, root) in &settings.artwork_pack_roots {
                let provider = artwork_pack::Provider::load_for_type(
                    group,
                    Path::new(root),
                    None,
                    artwork_pack::selected_picture_type(settings, group),
                );
                println!(
                    "artwork pack {group}: {} at {root}",
                    provider.health.label()
                );
                if !provider.health.usable() {
                    problems.push(format!("Artwork Pack {group}: {}", provider.status_line()));
                }
            }
        }
        for group in &settings.gamelist_sources {
            if !settings.artwork_pack_roots.contains_key(group) {
                println!("game source  {group}: explicit Gamelist");
            }
        }
        // What was written down beside each Pack cache, one line per
        // state file, read as the frontend reads them: without opening a
        // Pack, and under the source the settings choose for the system
        // now.
        match pack_source_states(&cache::dir_for(&settings_path)) {
            Ok(states) => {
                for (id, state) in states {
                    let state = match state {
                        Ok(Some(state)) => state,
                        Ok(None) => {
                            println!(
                                "artwork pack {id}: state file written under another version, read as no state"
                            );
                            continue;
                        }
                        Err(error) => {
                            println!("artwork pack {id}: STATE NOT READ");
                            problems.push(error.to_string());
                            continue;
                        }
                    };
                    if let Some(line) = pack_state_line(settings, &id, &state) {
                        println!("artwork pack {id}: {line}");
                    }
                }
            }
            Err(error) => {
                println!("artwork pack CACHE NOT LISTED");
                problems.push(error.to_string());
            }
        }
    }

    // State cannot fail by design: a broken file reads as a fresh one.
    let state_path = dir.join("state.toml");
    println!(
        "state        {}",
        if state_path.exists() {
            "present"
        } else {
            "none yet"
        }
    );

    let cache_dir = cache::dir_for(&settings_path);
    match cache::load_index(&cache_dir) {
        Some(index) => println!(
            "cache        index present, {} systems written down",
            index.systems.len()
        ),
        None => println!("cache        none yet (built on the first run, or after Rebuild)"),
    }

    let count_files = |sub: &str| -> Option<usize> {
        std::fs::read_dir(dir.join(sub))
            .ok()
            .map(|entries| entries.filter_map(|e| e.ok()).count())
    };
    match count_files("logos") {
        Some(n) => println!("logos        {n} files"),
        None => println!("logos        no folder (names are drawn instead)"),
    }
    let themes = theme::load_available(&dir.join("themes"));
    println!("themes       {} loaded", themes.themes.len());
    for problem in &themes.problems {
        println!("             {problem}");
        problems.push(format!("a theme did not load: {problem}"));
    }

    let mut missing_licences: Vec<&str> = Vec::new();
    for lic in [
        "LICENSE",
        "DejaVuSans-LICENSE.txt",
        "Px437-LICENSE.txt",
        "RobotoCondensed-LICENSE.txt",
        "Tamzen-LICENSE.txt",
    ] {
        if !dir.join(lic).exists() {
            missing_licences.push(lic);
        }
    }
    if missing_licences.is_empty() {
        println!("licences     all 5 present");
    } else {
        println!("licences     missing: {}", missing_licences.join(" "));
    }

    // The folder releases before this one installed to. Present means the
    // migration in degauss.sh has not finished, and the files in it are
    // the user's answers about what went wrong.
    let old = dir
        .parent()
        .and_then(Path::parent)
        .map(|scripts| scripts.join(".degauss"));
    match old {
        Some(old) if old.is_dir() => {
            let names: Vec<String> = std::fs::read_dir(&old)
                .map(|entries| {
                    entries
                        .filter_map(|e| e.ok())
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            println!(
                "old folder   {} STILL PRESENT: {}",
                old.display(),
                names.join(" ")
            );
            problems.push(
                "the old folder has not migrated: start Degauss once from the Scripts menu and read its console line"
                    .into(),
            );
        }
        Some(old) => println!(
            "old folder   {} gone (migrated or never there)",
            old.display()
        ),
        None => println!("old folder   not applicable here"),
    }

    if problems.is_empty() {
        println!(
            "
verdict      ok"
        );
        Ok(())
    } else {
        println!(
            "
verdict      {} problem(s):",
            problems.len()
        );
        for problem in &problems {
            println!("  - {problem}");
        }
        Err(DegaussError::unsupported(
            "check-install",
            format!("{} problem(s) found", problems.len()),
        ))
    }
}

fn run() -> Result<()> {
    let mut args = match parse_args() {
        Ok(Some(args)) => args,
        Ok(None) => {
            print!("{USAGE}");
            return Ok(());
        }
        Err(message) => {
            eprintln!("degauss: {message}\n\n{USAGE}");
            return Err(DegaussError::unsupported("arguments", message));
        }
    };

    if args.clear_frontend_input {
        args.clear_frontend_input = false;
        if !args.interactive_startup() {
            return Err(DegaussError::unsupported(
                "arguments",
                "--clear-frontend-input cannot be combined with another operation",
            ));
        }
        input::clear_frontend_terminal_input()
            .map_err(|e| DegaussError::io("clearing frontend terminal input", "/dev/stdin", e))?;
        return Ok(());
    }
    if args.version {
        println!("degauss {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    if let Some(path) = &args.validate_catalogue {
        return catalogue_update::validate_file(path)
            .map_err(|e| DegaussError::malformed("system catalogue", path, e));
    }
    if args.check_install {
        // Deliberately before anything is loaded: this flag exists for
        // the installation that does NOT come up, so it must not depend
        // on a config that parses or a table that reads.
        let config_path = args
            .config
            .clone()
            .unwrap_or_else(|| beside_binary("degauss.toml"));
        return check_install(&config_path, args.systems.as_deref());
    }

    let started = Instant::now();
    #[cfg(target_os = "linux")]
    let session = if args.interactive_startup() {
        let Some(session) = frontend_session::UiSession::acquire(&args.device)? else {
            return Ok(());
        };
        // Configuration can report rejected user overrides. Start this run's
        // log before loading them, once this process owns the frontend.
        log_start();
        Some(session)
    } else {
        None
    };
    let loaded = load_everything(&args)?;

    if loaded.systems.is_empty() && loaded.network_boot.is_none() && loaded.storage.is_none() {
        return Err(DegaussError::unsupported(
            "systems",
            format!(
                "no game folders found under {}",
                loaded.config.game_roots.join(", ")
            ),
        ));
    }

    if let Some(list) = args.import_favorites.clone() {
        return import_favorites(&loaded, &list);
    }

    if args.list_systems {
        println!("build        {}", build_description());
        println!("{} systems found", loaded.systems.len());
        for system in &loaded.systems {
            println!("  {:<28} {}", system.name(), system.path().display());
        }
        return Ok(());
    }

    // Which system was asked for, if any. `None` is not the same as the
    // first one: without the flag the browser opens where it always would.
    let chosen: Option<usize> = match (&args.system, loaded.network_boot.is_some()) {
        (Some(_), true) => None,
        (Some(id), false) => Some(select_system(&loaded.systems, id)?),
        (None, _) => None,
    };

    if args.audit {
        return audit_everything(&loaded);
    }

    if args.report || args.dry_run_launch {
        let system = &loaded.systems[chosen.unwrap_or(0)];
        println!("build        {}", build_description());
        println!("reading      {} ...", system.path().display());
        let effective = effective_library(&loaded, system)?;
        let audit = effective.audit(false);
        print_report(system, &effective, &audit);

        if args.dry_run_launch {
            let entry = audit.first_game.as_ref().ok_or_else(|| {
                DegaussError::unsupported("dry run", "this system has no games".to_string())
            })?;
            let mgl = Path::new("/tmp/degauss.mgl");
            let plan = match &entry.kind {
                browse::Kind::Play(browse::Launch::File(path)) => {
                    diagnostic_launch_plan(&loaded, system, path, mgl)?
                }
                browse::Kind::Play(browse::Launch::AmigaVision { install, title }) => {
                    launch::plan_amiga_vision_with_selections(
                        &system.to_config(),
                        install,
                        title,
                        mgl,
                        Path::new(&loaded.config.menu_root),
                        loaded.settings.core_preference.unwrap_or_default()
                            == settings::CorePreference::RetroAchievementsFirst,
                        loaded
                            .settings
                            .core_choices
                            .get(&system.def.id)
                            .map(String::as_str),
                        crate::game_launch_cores::effective(
                            &loaded.settings,
                            &system.def.id,
                            &browse::Launch::AmigaVision {
                                install: install.clone(),
                                title: title.clone(),
                            },
                        ),
                    )?
                }
                browse::Kind::Enter(_) => {
                    return Err(DegaussError::unsupported(
                        "dry run",
                        "the first entry is a folder".to_string(),
                    ))
                }
                browse::Kind::Up => {
                    return Err(DegaussError::unsupported(
                        "dry run",
                        "a navigation entry cannot launch",
                    ))
                }
            };
            if let Some((boot, contents)) = &plan.boot_file {
                println!(
                    "\n--- would write {} ---\n{}",
                    boot.display(),
                    String::from_utf8_lossy(contents)
                );
            }
            println!("--- would write /tmp/degauss.mgl ---\n{}", plan.mgl);
            println!(
                "--- would write to {} ---\n{}",
                launch::CMD_FIFO,
                plan.command
            );
        }
        return Ok(());
    }

    if let Some(frames) = args.selftest {
        return selftest(loaded, args, chosen.unwrap_or(0), frames);
    }
    if let Some(path) = args.render.clone() {
        return render_once(loaded, args, chosen.unwrap_or(0), &path);
    }
    if let Some(frames) = args.bench {
        return bench(loaded, args, chosen.unwrap_or(0), frames);
    }

    run_on_framebuffer(
        loaded,
        args,
        chosen,
        started,
        #[cfg(target_os = "linux")]
        session.expect("interactive startup acquired the frontend session"),
    )
}

fn build_app(
    loaded: Loaded,
    width: u32,
    height: u32,
    repaint: RepaintBufferType,
    rotation_override: Option<ScreenRotation>,
) -> Result<App> {
    let window = render::install_platform(repaint)?;
    font_packs::register()
        .map_err(|e| DegaussError::unsupported("registering embedded text sizes", e.to_string()))?;
    let ui = DegaussWindow::new()
        .map_err(|e| DegaussError::unsupported("building the interface", e.to_string()))?;
    let rotation = rotation_override
        .or(loaded.settings.screen_rotation)
        .unwrap_or_default();
    let (logical_width, logical_height) = rotation.logical_size(width, height);
    window.set_size(PhysicalSize::new(logical_width, logical_height));
    ui.show()
        .map_err(|e| DegaussError::unsupported("showing the window", e.to_string()))?;

    Ok(App::new(
        loaded,
        window,
        ui,
        StartupTimings::default(),
        width,
        height,
        rotation_override,
    ))
}

/// Where a run says what it did.
///
/// Not the console. The console is behind the picture: anything printed
/// there is either never seen or a flash of text before the first frame,
/// which is not what a program that has taken over the television should be
/// doing. In /tmp because it is tmpfs, so this costs the card nothing and
/// clears itself on a power cycle.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const LOG_PATH: &str = "/tmp/degauss.log";

/// Allow diagnostic child processes to keep their log separate from a running frontend.
fn log_path() -> PathBuf {
    std::env::var_os("DEGAUSS_LOG_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(LOG_PATH))
}

/// Begin a fresh log for this run.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn log_start() {
    let _ = std::fs::write(log_path(), b"");
}

/// Add one line to it. Failing to log is never a reason to stop. The line
/// and its newline go in one write: `writeln!` on a file writes its pieces
/// separately, and the index worker and the interface both log, so two
/// lines written at the same moment would otherwise cut into each other.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn note(line: &str) {
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = file.write_all(format!("{line}\n").as_bytes());
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
/// Write a favourite for every line of a list.
///
/// Reads what to favourite from a file rather than from a database,
/// because the database it came from is another program's and this one has
/// no business linking against SQLite to read it. What each line becomes
/// is decided here, by the same rules that launch the game: the table
/// knows which core a file belongs to and which slot it goes in, and a
/// favourite that guessed differently would start the wrong machine.
fn import_favorites(loaded: &Loaded, list: &Path) -> Result<()> {
    let text = std::fs::read_to_string(list)
        .map_err(|e| error::DegaussError::io("reading the list", list, e))?;
    let root = PathBuf::from(&loaded.config.menu_root).join(favorites::FAVORITES_DIR);
    let homes = homes_of(loaded);
    let already = favorites::Favorites::read_with(&root, &homes);

    let (mut written, mut skipped, mut missing, mut failed) = (0, 0, 0, 0);
    for line in text.lines() {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(folder), Some(path)) = (parts.next(), parts.next()) else {
            println!("skipped      malformed line: {line}");
            failed += 1;
            continue;
        };
        let title = parts.next().unwrap_or("").trim();
        // One plain name, never a path. Joining an absolute folder replaces
        // the root outright and `..` walks out of it, so a list file could
        // otherwise write anywhere this process can reach.
        let folder = folder.trim();
        let is_plain = std::path::Path::new(folder).components().count() == 1
            && !folder.contains('/')
            && !folder.contains('\\')
            && folder != "."
            && folder != "..";
        if !is_plain || !favorites::name_is_usable(folder) {
            println!("skipped      unusable folder name: {folder:?}");
            failed += 1;
            continue;
        }
        let path = PathBuf::from(path);
        let into = root.join(folder);

        if title.is_empty() {
            if zip::split_member_path(&path).is_some() {
                if let Err(error) = zip::validate_member_for_launch(&path) {
                    println!("failed       {}: {error}", path.display());
                    failed += 1;
                    continue;
                }
            } else if !path.exists() {
                println!("gone         {}", path.display());
                missing += 1;
                continue;
            }
        }
        let reference = if title.is_empty() {
            favorites::reference_of(&path, &homes)
        } else {
            None
        };
        if let Some(reference) = &reference {
            if zip::split_member_path(&reference.owner_target).is_some() {
                if let Err(error) = zip::validate_member_for_launch(&reference.owner_target) {
                    println!("failed       {}: {error}", path.display());
                    failed += 1;
                    continue;
                }
            }
        }
        let owner_id = if title.is_empty() {
            reference
                .as_ref()
                .and_then(|reference| app::owner_of_favorite(&loaded.systems, reference))
                .or_else(|| app::owner_of_path(&loaded.systems, &path))
        } else {
            app::owner_of_path(&loaded.systems, &favorites::amiga_key(&path, title))
        };
        let owner =
            owner_id.and_then(|id| loaded.systems.iter().find(|system| system.def.id == id));
        let Some(owner) = owner else {
            println!("skipped      no system owns {}", path.display());
            failed += 1;
            continue;
        };
        let config = owner.to_config();
        let identity = if title.is_empty() {
            crate::launch::amiga_marker(&path)
                .map(|(install, title)| browse::Launch::AmigaVision { install, title })
                .or_else(|| {
                    reference
                        .as_ref()
                        .map(|reference| browse::Launch::File(reference.owner_target.clone()))
                })
                .unwrap_or_else(|| browse::Launch::File(path.clone()))
        } else {
            browse::Launch::AmigaVision {
                install: path.clone(),
                title: title.to_string(),
            }
        };
        let selected_family = crate::game_launch_cores::effective_for_media(
            &loaded.settings,
            &owner.def.id,
            &identity,
            &config,
        );
        let selected_core = crate::game_launch_cores::inherited_version_for_media(
            &loaded.settings,
            &owner.def.id,
            &identity,
            &config,
        );
        let ra_first = loaded.settings.core_preference.unwrap_or_default()
            == settings::CorePreference::RetroAchievementsFirst;

        if title.is_empty() {
            if already.holds(&path) {
                skipped += 1;
                continue;
            }
            let outcome = match launch::favorite_mgl_with_selections(
                &config,
                &path,
                Path::new(&loaded.config.menu_root),
                ra_first,
                selected_core,
                selected_family,
            ) {
                Ok(Some(mgl)) => {
                    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                    launch::save_library_favorite(
                        Path::new(&loaded.config.menu_root),
                        &config,
                        &into,
                        &stem,
                        &mgl,
                    )
                }
                // A core file is linked to, not described.
                Ok(None) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    favorites::add_core(&into, &name, &path)
                }
                Err(e) => Err(e),
            };
            match outcome {
                Ok(_) => written += 1,
                Err(e) => {
                    println!("failed       {}: {e}", path.display());
                    failed += 1;
                }
            }
            continue;
        }

        // A title rather than a file: AmigaVision, whose games live inside
        // one image. `path` is the install rather than a game.
        if already.holds(&favorites::amiga_key(&path, title)) {
            skipped += 1;
            continue;
        }
        let safe: String = title
            .chars()
            .map(|c| {
                if favorites::BAD_CHARS.contains(&c) {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        match launch::favorite_mgl_amiga_with_selections(
            &config,
            &path,
            title,
            Path::new(&loaded.config.menu_root),
            ra_first,
            selected_core,
            selected_family,
        )
        .and_then(|mgl| favorites::add_game(&into, &safe, &mgl))
        {
            Ok(_) => written += 1,
            Err(e) => {
                println!("failed       {title}: {e}");
                failed += 1;
            }
        }
    }

    println!(
        "favourites   {written} written, {skipped} already there, {missing} gone, {failed} failed"
    );
    Ok(())
}

/// Where the paths inside an MGL point on this card, for every headless
/// command that reads a favourite or matches a Pack.
fn homes_of(loaded: &Loaded) -> mgl::Homes {
    mgl::Homes::new(&loaded.config.game_roots, &loaded.systems)
}

/// Every `<id>.source.bin` under the cache, by system id, in name order,
/// each read as the frontend reads it: the state, nothing for a file
/// written under another version, or the error of one that cannot be
/// read. No Pack folder yet is the ordinary case and lists nothing; a
/// folder that cannot be listed is an error.
type PackSourceStates = Vec<(String, Result<Option<cache::PackSourceState>>)>;

fn pack_source_states(cache_dir: &Path) -> Result<PackSourceStates> {
    let store = cache_dir.join("artwork-pack");
    let entries = match std::fs::read_dir(&store) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(DegaussError::io(
                "listing the Artwork Pack cache",
                &store,
                error,
            ))
        }
    };
    let mut ids = Vec::new();
    for entry in entries {
        let entry = entry
            .map_err(|error| DegaussError::io("listing the Artwork Pack cache", &store, error))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(id) = name.strip_suffix(".source.bin") {
            ids.push(id.to_string());
        }
    }
    ids.sort();
    Ok(ids
        .into_iter()
        .map(|id| {
            let state = cache::load_pack_source_state(cache_dir, &id);
            (id, state)
        })
        .collect())
}

/// What an Automatic system's Pack decision stands at, for `--report`:
/// prepared and current, prepared and changed, declined, or a candidate
/// nobody has been asked about. Nothing here reads a Pack table.
fn automatic_source_notes(loaded: &Loaded, system: &FoundSystem) -> Vec<String> {
    let id = &system.def.id;
    if artwork_source::mode(&loaded.settings, id) != artwork_source::Mode::Automatic
        || !artwork_pack::supports(id)
    {
        return Vec::new();
    }
    let cache_dir = cache::dir_for(&loaded.settings_path);
    let picture_type = artwork_pack::selected_picture_type(&loaded.settings, id);
    let state = match cache::load_pack_source_state(&cache_dir, id) {
        Ok(state) => state.unwrap_or_default(),
        Err(error) => return vec![format!("Automatic: Artwork Pack state not read: {error}")],
    };
    if let Some(accepted) = &state.accepted {
        let root = Path::new(&accepted.docs_root);
        // Seen through the tables of the language the rows were prepared
        // for: the frontend's own check compares the language separately.
        let language = accepted.language.as_deref();
        let status = match &accepted.signature {
            Some(signature) => match artwork_pack::snapshot_status_for_type(
                id,
                signature,
                root,
                language,
                picture_type,
            )
            .0
            {
                artwork_pack::SnapshotStatus::Current => "current",
                artwork_pack::SnapshotStatus::ImagesOnly => "images changed",
                artwork_pack::SnapshotStatus::Changed => "changed",
                artwork_pack::SnapshotStatus::Unavailable => "unavailable",
            },
            None => "changed",
        };
        let kept = if state.declined.is_some() {
            ", a later change kept"
        } else {
            ""
        };
        return vec![format!(
            "Automatic: Artwork Pack prepared at {}, state {status}{kept}, {} left without Pack data at preparation",
            accepted.docs_root,
            games_count(accepted.skipped_entries)
        )];
    }
    if let Some(declined) = &state.declined {
        let root = Path::new(&declined.docs_root);
        let current = declined.signature.as_ref().is_some_and(|signature| {
            artwork_pack::snapshot_status_for_type(
                id,
                signature,
                root,
                declined.language.as_deref(),
                picture_type,
            )
            .0 == artwork_pack::SnapshotStatus::Current
        });
        return vec![if current {
            format!(
                "Automatic: Artwork Pack at {} declined for the current signature",
                declined.docs_root
            )
        } else {
            format!(
                "Automatic: Artwork Pack at {} declined for an earlier signature; asks on the next entry",
                declined.docs_root
            )
        }];
    }
    match artwork_source::candidate_root_for_type(
        id,
        &artwork_source::production_bases(),
        picture_type,
    ) {
        Ok(Some(root)) => vec![format!(
            "Automatic: Artwork Pack candidate at {}, not prepared (asks on first entry)",
            root.display()
        )],
        Ok(None) => Vec::new(),
        Err(error) => vec![format!(
            "Automatic: candidate location not checked: {error}"
        )],
    }
}

/// One state file as `--check-install` lists it: what was written down,
/// under the source the settings choose for the system now. A state is
/// written for an explicit Artwork Pack choice as it is for an Automatic
/// acceptance, and it stays beside the cache when Gamelist is chosen
/// afterwards, so the line says which of the three it stands for.
fn pack_state_line(
    settings: &Settings,
    id: &str,
    state: &cache::PackSourceState,
) -> Option<String> {
    let mode = artwork_source::mode(settings, id);
    if let Some(accepted) = &state.accepted {
        let decision = match mode {
            artwork_source::Mode::ArtworkPack => "explicit Artwork Pack, prepared",
            artwork_source::Mode::Automatic => "Automatic accepted",
            artwork_source::Mode::Gamelist => "Gamelist chosen; prepared state kept",
        };
        return Some(format!(
            "{decision} at {}, {} without Pack data",
            accepted.docs_root,
            games_count(accepted.skipped_entries)
        ));
    }
    let declined = state.declined.as_ref()?;
    Some(match mode {
        artwork_source::Mode::Gamelist => {
            format!("Gamelist chosen; decline kept at {}", declined.docs_root)
        }
        _ => format!("declined at {}", declined.docs_root),
    })
}

/// "1 game" or "n games", as the preparation report counts them.
fn games_count(count: u32) -> String {
    format!("{count} game{}", if count == 1 { "" } else { "s" })
}

/// Beside the settings, which is beside the configuration.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn state_path_for(settings: &Path) -> PathBuf {
    settings
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("state.toml")
}

fn render_once(loaded: Loaded, args: Args, chosen: usize, path: &Path) -> Result<()> {
    let (width, height) = args.geometry;
    // MemorySurface retains the previous frame, exactly like the framebuffer.
    // ReusedBuffer lets the second pass update chrome without discarding the
    // complete first pass from the image that is written below.
    let mut app = build_app(
        loaded,
        width,
        height,
        RepaintBufferType::ReusedBuffer,
        args.rotation,
    )?;
    app.set_layout(args.layout.unwrap_or(Layout::Details));
    if args.system.is_some() {
        app.open_system_by_index(chosen);
    }
    // Browsing first, so the cursor moves in the folder rather than in
    // whatever list the screen it starts on happens to use; then the
    // choice; then the screen that was asked for, because what a menu
    // offers depends on what the cursor is on.
    app.set_screen(Screen::Browse);
    app.select(args.select);
    // A search is its own door into the same grid, so it goes last: asking
    // for the find screen afterwards would open it as a letter jump and
    // throw the query away.
    match args.find.as_deref() {
        Some(text) => app.search_for(text),
        None => {
            app.set_screen(args.screen);
            if let Some(page) = args.options_page {
                app.open_options_page(page);
            }
            // The choice above moved the cursor in the folder, which is
            // what a context menu needs. The screens carrying lists of
            // their own take the choice themselves, or --select could
            // never reach past their first visible rows.
            if matches!(
                args.screen,
                Screen::Context
                    | Screen::Scripts
                    | Screen::OptionsRoot
                    | Screen::Options
                    | Screen::Advanced
                    | Screen::ThemeEditor
                    | Screen::Help
                    | Screen::CategoryImage
                    | Screen::Scraper
                    | Screen::ScraperKeyboard
                    | Screen::ScraperProgress
                    | Screen::GameDataSource
                    | Screen::ArtworkPackLocation
                    | Screen::ArtworkPackDirectory
                    | Screen::SourceProgress
            ) || args.options_page.is_some()
            {
                app.select(args.select);
            }
        }
    }

    let mut surface = MemorySurface::new(width, height, args.format);
    let mut presenter = Presenter::with_rotation(
        surface.geometry(),
        args.present.unwrap_or(PresentMode::Direct),
        app.screen_rotation(),
    );
    app.render_once(&mut surface, &mut presenter)?;
    surface.write_bmp(path)?;
    println!("wrote {} ({width}x{height})", path.display());
    Ok(())
}

fn bench(loaded: Loaded, args: Args, chosen: usize, frames: u32) -> Result<()> {
    let (width, height) = args.geometry;
    let mut app = build_app(
        loaded,
        width,
        height,
        RepaintBufferType::ReusedBuffer,
        args.rotation,
    )?;
    app.set_layout(args.layout.unwrap_or(Layout::Details));
    app.open_system_by_index(chosen);

    for mode in [PresentMode::Direct, PresentMode::Staged] {
        let mut surface = MemorySurface::new(width, height, args.format);
        let mut presenter =
            Presenter::with_rotation(surface.geometry(), mode, app.screen_rotation());
        let report = app.bench(&mut surface, &mut presenter, frames)?;
        report.print(&format!(
            "{} / {} {}x{} {:?}",
            args.layout.unwrap_or(Layout::Details).label(),
            mode.label(),
            width,
            height,
            args.format
        ));
    }
    Ok(())
}

/// Average milliseconds per frame for one phase of the work.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn per_frame_ms(total: std::time::Duration, frames: u32) -> f32 {
    if frames == 0 {
        return 0.0;
    }
    total.as_micros() as f32 / 1000.0 / frames as f32
}

#[cfg(not(target_os = "linux"))]
fn selftest(_loaded: Loaded, _args: Args, _chosen: usize, _frames: u32) -> Result<()> {
    Err(DegaussError::unsupported(
        "selftest",
        "needs a real framebuffer; run it on the device".to_string(),
    ))
}

/// Run the same scroll twice, once per drawing path, against the real
/// framebuffer, and write the numbers to a log.
///
/// This cannot be done on a memory surface: the two paths differ only in
/// where the renderer writes, and the question is whether the framebuffer's
/// write-combined mapping makes blending expensive. Ordinary RAM behaves the
/// same either way.
#[cfg(target_os = "linux")]
fn selftest(loaded: Loaded, args: Args, chosen: usize, frames: u32) -> Result<()> {
    use std::fmt::Write as _;

    let mut framebuffer = surface::Framebuffer::open(&args.device)?;
    let geometry = framebuffer.geometry();
    let vsync = framebuffer.wait_for_vsync()?;

    let mut app = build_app(
        loaded,
        geometry.width,
        geometry.height,
        RepaintBufferType::ReusedBuffer,
        args.rotation,
    )?;
    app.set_layout(args.layout.unwrap_or(Layout::Details));
    app.open_system_by_index(chosen);

    let mut log = String::new();
    let _ = writeln!(log, "mapping      {}", framebuffer.mapping_source());
    let _ = writeln!(
        log,
        "framebuffer  {} {}x{} {:?} stride {}",
        args.device.display(),
        geometry.width,
        geometry.height,
        geometry.format,
        geometry.line_length
    );
    let _ = writeln!(
        log,
        "vsync        {}",
        if vsync { "answered" } else { "not answered" }
    );
    let _ = writeln!(log, "build        {}", build_description());
    let _ = writeln!(
        log,
        "layout       {}  frames per run {}",
        args.layout.unwrap_or(Layout::Details).label(),
        frames
    );

    let mut totals = Vec::new();
    for mode in [PresentMode::Staged, PresentMode::Direct] {
        let mut presenter = Presenter::with_rotation(geometry, mode, app.screen_rotation());
        let report = app.bench(&mut framebuffer, &mut presenter, frames)?;
        let draw = per_frame_ms(report.render_total, report.frames_drawn);
        let copy = per_frame_ms(report.blit_total, report.frames_drawn);
        let _ = writeln!(
            log,
            "\n{} path\n  frames {} in {:.2}s\n  frame avg {:.2} ms  p95 {:.2} ms  max {:.2} ms\n  per frame: art+rows {:.2} ms, draw {:.2} ms, copy {:.2} ms",
            mode.label(),
            report.frames_drawn,
            report.wall.as_secs_f32(),
            report.summary.avg_us as f32 / 1000.0,
            report.summary.p95_us as f32 / 1000.0,
            report.summary.max_us as f32 / 1000.0,
            per_frame_ms(report.build_total, report.frames_drawn),
            draw,
            copy,
        );
        totals.push((mode.label(), draw + copy));
    }

    if let [(a_name, a), (b_name, b)] = totals.as_slice() {
        let (faster, fast, slow) = if a <= b {
            (a_name, a, b)
        } else {
            (b_name, b, a)
        };
        let _ = writeln!(
            log,
            "\nverdict      {faster} is faster: {fast:.2} ms vs {slow:.2} ms per frame"
        );
        if (slow - fast).abs() < 0.2 {
            let _ = writeln!(
                log,
                "             under 0.2 ms apart, which is not worth choosing between"
            );
        }
    }

    let path = Path::new("/tmp/degauss-selftest.log");
    std::fs::write(path, log.as_bytes())
        .map_err(|e| DegaussError::io("writing selftest log", path, e))?;
    print!("{log}");
    println!("\nlog written to {}", path.display());
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn run_on_framebuffer(
    _loaded: Loaded,
    _args: Args,
    _chosen: Option<usize>,
    _started: Instant,
) -> Result<()> {
    Err(DegaussError::unsupported(
        "framebuffer",
        "this build has no framebuffer; use --render to draw to an image".to_string(),
    ))
}

#[cfg(target_os = "linux")]
struct DisplayMaskCleanup<'a> {
    fifo: &'a Path,
    armed: bool,
    preset_armed: bool,
}

#[cfg(target_os = "linux")]
impl DisplayMaskCleanup<'_> {
    fn finish_reset(&mut self, result: &Result<()>) {
        self.armed = result.is_err();
    }

    fn finish_preset_reset(&mut self, result: &Result<()>) {
        self.preset_armed = result.is_err();
    }
}

#[cfg(target_os = "linux")]
fn prepare_display_mask_handoff(
    outcome: &Result<Outcome>,
    mask_active: bool,
    preset_active: bool,
    paired_script_cleanup: bool,
    cleanup: &mut DisplayMaskCleanup<'_>,
) -> Result<()> {
    // Resetting a full preset can restore the mask that was active before it.
    // Clear that restored mask too, even though the preset took precedence in
    // the current Degauss settings.
    cleanup.armed = mask_active || preset_active;
    cleanup.preset_armed = preset_active;
    // Main clears this temporary mask when loading a core. Sending Off here
    // would put two commands in its unframed FIFO before it reads either one.
    // Paired script handovers reset effects inside their acknowledged command.
    if matches!(outcome, Ok(Outcome::Launch { .. } | Outcome::SwitchIni(_)))
        || (paired_script_cleanup && matches!(outcome, Ok(Outcome::Script(_))))
    {
        return Ok(());
    }
    let preset_reset = if preset_active {
        video_preset::apply(None, cleanup.fifo)
    } else {
        Ok(())
    };
    cleanup.finish_preset_reset(&preset_reset);
    preset_reset?;
    let reset = if mask_active || preset_active {
        launch::set_display_mask(None, cleanup.fifo)
    } else {
        Ok(())
    };
    cleanup.finish_reset(&reset);
    reset
}

#[cfg(target_os = "linux")]
impl Drop for DisplayMaskCleanup<'_> {
    fn drop(&mut self) {
        if self.preset_armed {
            if let Err(error) = video_preset::apply(None, self.fifo) {
                note(&format!("video preset could not be switched off: {error}"));
            }
        }
        if self.armed {
            if let Err(error) = launch::set_display_mask(None, self.fifo) {
                note(&format!("display mask could not be switched off: {error}"));
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn run_on_framebuffer(
    loaded: Loaded,
    args: Args,
    chosen: Option<usize>,
    started: Instant,
    session: frontend_session::UiSession,
) -> Result<()> {
    let deferred_system = loaded
        .network_boot
        .as_ref()
        .and_then(|_| args.system.clone());
    if !session.owner_alive()? {
        return Ok(());
    }
    let system_count = loaded.systems.len();
    let state_path = state_path_for(&loaded.settings_path);
    let resuming = state::is_resuming();
    let script_return = match std::env::var_os(scripts::RETURN_ENV) {
        Some(path) => Some(PathBuf::from(path)),
        None => state::resuming_script()?,
    };
    let native_scripts = scripts::native_handover_supported();
    if native_scripts && script_return.is_some() {
        match std::fs::remove_file(scripts::NATIVE_RETURN_PATH) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(DegaussError::io(
                    "remove native script return launcher",
                    scripts::NATIVE_RETURN_PATH,
                    error,
                ))
            }
        }
    }
    let normal_boot = std::env::var_os(state::BOOT_START_ENV).as_deref()
        == Some(std::ffi::OsStr::new("1"))
        && !resuming
        && script_return.is_none()
        && chosen.is_none()
        && deferred_system.is_none();
    std::env::remove_var(state::BOOT_START_ENV);
    std::env::remove_var(scripts::RETURN_ENV);
    let script_handover = script_handover::supported();
    if script_handover {
        script_handover::request(
            Path::new(launch::CMD_FIFO),
            Path::new("/tmp"),
            script_handover::Mode::Frontend,
        )?;
    }
    let mut framebuffer = surface::Framebuffer::open(&args.device)?;
    let geometry = framebuffer.geometry();
    let vsync = framebuffer.wait_for_vsync()?;

    note(&format!("degauss      {}", build_description()));
    note(&format!("mapping      {}", framebuffer.mapping_source()));
    note(&format!(
        "framebuffer  {} {}x{} {:?} stride {}",
        args.device.display(),
        geometry.width,
        geometry.height,
        geometry.format,
        geometry.line_length
    ));
    note(&format!(
        "vsync        {}",
        if vsync { "answered" } else { "not answered" }
    ));
    note(&format!("systems      {system_count} found"));

    // MiSTer exposes one buffer, so the previous frame is still in it and
    // only what changed needs repainting.
    let mut app = build_app(
        loaded,
        geometry.width,
        geometry.height,
        RepaintBufferType::ReusedBuffer,
        args.rotation,
    )?;
    app.apply_saved_video_preset();
    // The preset request is acknowledged by Main before the separate mask
    // command is written. MiSTer_cmd has no message framing between writes.
    let mask_selected_at_start = app.display_mask().is_some();
    app.apply_saved_display_mask();
    // A later startup error must not leave the Menu mask active. The normal
    // post-run reset below handles successful startup and disarms this guard.
    let mut mask_cleanup = DisplayMaskCleanup {
        fifo: Path::new(launch::CMD_FIFO),
        armed: mask_selected_at_start || app.video_preset_active(),
        preset_armed: app.video_preset_active(),
    };
    // Only when asked: without the flag the view saved in settings.toml,
    // which App::new already chose, is the one the user wants.
    if let Some(layout) = args.layout {
        app.set_layout(layout);
    }

    // Coming back from a game, go straight to where the user was: the
    // wordmark and the top of the tree are both wrong answers after they
    // walked four folders into a collection to pick that game.
    // Where the user was is worth going back to after a game and worth
    // nothing after a power cycle. The marker in /tmp is the difference,
    // and /tmp does not survive a restart.
    if resuming {
        state::clear_resuming();
        app.skip_splash();
    }
    let saved_position = state::take_position(resuming, &state_path);
    match saved_position.as_ref() {
        Some(saved) => {
            let at = Instant::now();
            app.restore_position(saved);
            note(&format!(
                "resumed      {} in {} ms",
                saved.system,
                at.elapsed().as_millis()
            ));
        }
        None if !resuming => note("position     cold start, beginning at the top"),
        None => {}
    }

    // Asked for explicitly, so it wins over both the top of the tree and
    // whatever position was restored.
    if let Some(index) = chosen {
        app.open_system_by_index(index);
        app.skip_splash();
        note("system       opened from the command line");
    } else if let Some(system) = deferred_system {
        app.defer_system_until_network_startup(system);
        app.skip_splash();
        note("system       waiting for network discovery");
    }

    if let Some(script) = script_return {
        app.skip_splash();
        app.resume_scripts(
            &script,
            saved_position
                .as_ref()
                .and_then(|saved| saved.home.as_ref()),
        );
    }

    app.prepare_boot_launch(normal_boot, Path::new(state::BOOT_ATTEMPT_MARKER));

    let mut input = input::InputReader::open()?;
    // Worth printing: when a controller does nothing, the first question is
    // always whether Degauss can see any input device at all.
    note(&format!("input        {} devices", input.devices().len()));
    for device in input.devices() {
        note(&format!(
            "             {} {}{}",
            device.path.display(),
            device.name,
            if device.is_mister_virtual {
                "   <- the gamepad arrives here"
            } else {
                ""
            }
        ));
    }
    if !input.has_mister_virtual() {
        note("input        MiSTer's virtual device is absent, so a gamepad will not");
        note("             reach Degauss. The keyboard still works.");
    }

    // Stop the virtual terminal drawing its cursor over the picture. Not
    // fatal if it fails, but worth saying out loud.
    let mut console = match input::ConsoleGuard::acquire() {
        Ok(guard) => Some(guard),
        Err(message) => {
            note(&format!("console      {message}"));
            None
        }
    };
    let mut terminal = input::TerminalGuard::acquire()?;

    // Physical framebuffer memory favours staged rendering. Explicit choices
    // still win, and this runtime default never changes the saved settings.
    let default = default_present_mode(framebuffer.mapping_source());
    let mode = app.initialize_presentation(default, args.present);
    let mut presenter = Presenter::with_rotation(geometry, mode, app.screen_rotation());
    let outcome = app.run(
        &mut framebuffer,
        || (input.poll(), input.take_device_loss()),
        &mut presenter,
        || session.owner_alive(),
    );
    app.stop_web();
    let mask_reset = prepare_display_mask_handoff(
        &outcome,
        app.display_mask().is_some(),
        app.video_preset_active(),
        script_handover || native_scripts,
        &mut mask_cleanup,
    );

    terminal.restore();
    if let Some(console) = console.as_mut() {
        console.restore();
    }
    let outcome = outcome?;
    mask_reset?;
    app.acknowledge_core_changes()?;

    let summary = app.frame_summary();
    note(&format!(
        "ran for      {:.1} s",
        started.elapsed().as_secs_f32()
    ));
    note(&format!(
        "frame time   avg {:.2} ms   p95 {:.2} ms   max {:.2} ms   {:.0} fps",
        summary.avg_us as f32 / 1000.0,
        summary.p95_us as f32 / 1000.0,
        summary.max_us as f32 / 1000.0,
        summary.fps()
    ));
    let art = app.art_stats();
    let covers = app.covers();
    let thumbnails = app.gallery_covers();
    note(&format!(
        "art          {} loads, {} skipped by scrolling, worst {} us, {} large and {} thumbnails held",
        art.loads,
        art.deferred,
        art.worst_load_us,
        covers.len(),
        thumbnails.len()
    ));
    if let Some(text) = app::report_art_failures(covers, thumbnails, app.saver_covers()) {
        note(&text);
    }

    match outcome {
        Outcome::Quit => note("ended        user quit"),
        Outcome::LauncherReplaced => note("ended        MiSTer launcher was replaced"),
        Outcome::SwitchIni(slot) => {
            note(&format!("ended        switching MiSTer INI slot {slot}"));
            let previous = ini_profile::current_slot()
                .map_err(|e| DegaussError::io("reading active MiSTer INI", "/dev/mem", e))?;
            ini_profile::select_slot_with_rollback(previous, slot)
                .map_err(|e| DegaussError::io("selecting MiSTer INI profile", "/dev/mem", e))?;
            if let Err(error) = ini_profile::reload_menu(Path::new(launch::CMD_FIFO)) {
                if let Err(rollback) = ini_profile::select_slot(previous) {
                    return Err(DegaussError::unsupported(
                        "MiSTer INI switch",
                        format!("Menu reload failed: {error}; restoring the previous INI also failed: {rollback}"),
                    ));
                }
                return Err(DegaussError::io(
                    "reloading MiSTer Menu after INI switch",
                    Path::new(launch::CMD_FIFO),
                    error,
                ));
            }
            mask_cleanup.armed = false;
            mask_cleanup.preset_armed = false;
        }
        Outcome::Script(script) => {
            app.position().save(&state_path)?;
            if native_scripts {
                script.prepare_native_return(Path::new(scripts::NATIVE_RETURN_PATH))?;
            }
            state::mark_script_resuming(script.script())?;
            note(&format!(
                "ended        running {}",
                script.script().display()
            ));
            drop(app);
            drop(input);
            drop(framebuffer);
            let script = script.with_menu_owner(session.owner_token());
            drop(session);
            if native_scripts {
                mask_cleanup.armed = false;
                mask_cleanup.preset_armed = false;
                // Finish the original launcher session. Main now performs its
                // normal cleanup, then launches the selected script natively.
                std::process::exit(scripts::NATIVE_HANDOVER_EXIT);
            }
            if script_handover {
                script_handover::request(
                    Path::new(launch::CMD_FIFO),
                    Path::new("/tmp"),
                    script_handover::Mode::Script,
                )?;
                mask_cleanup.armed = false;
                mask_cleanup.preset_armed = false;
            }
            return script.exec().map(|never| match never {});
        }
        Outcome::Launch {
            plan,
            name,
            history,
            played,
            active_game,
        } => {
            // Preserve the browse position before asking Main to replace us.
            // Last Played deliberately waits until the FIFO write succeeds,
            // so a failed hand-off is never recorded as a played game.
            if let Err(e) = app.position().save(&state_path) {
                note(&format!("state        not saved: {e}"));
            }
            state::mark_resuming();
            note(&format!("ended        launching {name}"));
            launch::execute(&plan, Path::new(launch::CMD_FIFO))?;
            // Main's core-load restart clears the mask. A failed FIFO write
            // leaves the guard armed so it still sends Off on this exit.
            mask_cleanup.armed = false;
            mask_cleanup.preset_armed = false;
            if let Err(error) = launch::publish_active_game(
                active_game.as_deref(),
                Path::new(launch::ACTIVE_GAME_FILE),
            ) {
                note(&format!("active game  signal not updated: {error}"));
            }
            if let Some(update) = played {
                match history::Played::record(&update.path, &update.entry) {
                    Ok(settings::SaveOutcome::Durable) => {}
                    Ok(settings::SaveOutcome::InstalledWithWarning(error)) => {
                        note(&format!("played games saved with warning: {error}"))
                    }
                    Err(error) => note(&format!("played games not saved: {error}")),
                }
            }
            if let Some(update) = history {
                match history::record(&update.path, update.entry) {
                    Ok(settings::SaveOutcome::Durable) => {}
                    Ok(settings::SaveOutcome::InstalledWithWarning(error)) => {
                        note(&format!("last played  saved with warning: {error}"));
                    }
                    Err(error) => note(&format!("last played  not saved: {error}")),
                }
            }
        }
    }
    Ok(())
}

struct EffectiveLibrary {
    library: browse::Library,
    provider: Option<artwork_pack::Provider>,
    fingerprints: cache::ContentFingerprints,
    homes: mgl::Homes,
    notes: Vec<String>,
}

impl EffectiveLibrary {
    fn audit(&self, show_empty: bool) -> browse::Audit {
        match self.provider.as_ref() {
            Some(provider) => self.library.audit_projected(show_empty, &mut |rows| {
                let _ = provider.apply_with_fingerprints(rows, &self.fingerprints, &self.homes);
            }),
            None => self.library.audit(show_empty),
        }
    }
}

fn effective_source_members(systems: &[FoundSystem], id: &str) -> Vec<FoundSystem> {
    let group = artwork_pack::source_group(id);
    systems
        .iter()
        .filter(|member| group.is_some() && artwork_pack::source_group(&member.def.id) == group)
        .cloned()
        .collect()
}

fn effective_library(loaded: &Loaded, system: &FoundSystem) -> Result<EffectiveLibrary> {
    let id = &system.def.id;
    let members = effective_source_members(&loaded.systems, id);
    let resolved = artwork_source::resolve(
        &members,
        &loaded.settings,
        &cache::dir_for(&loaded.settings_path),
        &std::sync::atomic::AtomicBool::new(false),
    )?
    .ok_or_else(|| DegaussError::unsupported("game data source", "source resolution cancelled"))?;
    effective_library_with_sources(loaded, system, &resolved)
}

fn effective_library_with_sources(
    loaded: &Loaded,
    system: &FoundSystem,
    resolved: &artwork_source::Resolution,
) -> Result<EffectiveLibrary> {
    let id = &system.def.id;
    if let Some(error) = artwork_pack::source_group(id).and_then(|group| resolved.errors.get(group))
    {
        return Err(DegaussError::unsupported("game data source", error));
    }
    let Some(root) = artwork_pack::selected_root(&resolved.roots, id) else {
        return Ok(EffectiveLibrary {
            library: browse::Library::open_with_names(&system.to_config(), loaded.names.clone())?,
            provider: None,
            fingerprints: cache::ContentFingerprints::new(),
            homes: homes_of(loaded),
            notes: automatic_source_notes(loaded, system),
        });
    };

    let (language, mut notes) = match scraper::ScraperSettings::load(
        &scraper::ScraperSettings::path_beside(&loaded.settings_path),
    ) {
        Ok(settings) => (settings.language, Vec::new()),
        Err(error) => (
            None,
            vec![format!(
                "ScreenScraper settings could not supply the preferred synopsis language: {error}"
            )],
        ),
    };
    let provider = artwork_pack::Provider::load_for_type(
        id,
        root,
        language.as_deref(),
        artwork_pack::selected_picture_type(&loaded.settings, id),
    );
    let library = browse::Library::open_source_neutral(&system.to_config(), loaded.names.clone())?;
    let homes = homes_of(loaded);
    let cancelled = std::sync::atomic::AtomicBool::new(false);
    let cached = cache::load_artwork_pack_data(&cache::dir_for(&loaded.settings_path), id);
    // A descriptor that cannot be read is reported with the source, the
    // way the interface reports it, and the rest of the system is read.
    let mut skipped = artwork_pack::SkippedEntries::new();
    let cached_is_current = match cached.as_ref() {
        Some(data) => provider
            .cached_fingerprints_are_current(
                &data.cache,
                &data.fingerprints,
                data.fingerprints_complete,
                &homes,
                &cancelled,
                &mut skipped,
            )?
            .unwrap_or(false),
        None => false,
    };
    let fingerprints = if cached_is_current {
        cached.map(|data| data.fingerprints).unwrap_or_default()
    } else if provider.health.usable() {
        let source_cache = match cached {
            Some(data) => data.cache,
            None => {
                // Archives or members the scan left out are reported with
                // the source, the way the interface reports them.
                let mut warnings = Vec::new();
                let cache = cache::build_system_checked(&library, &mut warnings)?;
                notes.extend(warnings);
                cache
            }
        };
        provider
            .fingerprints_for_cache(
                &source_cache,
                &homes,
                &cancelled,
                &mut |_, _| {},
                &mut skipped,
            )?
            .unwrap_or_default()
    } else {
        cache::ContentFingerprints::new()
    };
    notes.extend(artwork_pack::skipped_summary(system.name(), &skipped));
    notes.extend(automatic_source_notes(loaded, system));
    Ok(EffectiveLibrary {
        library,
        provider: Some(provider),
        fingerprints,
        homes,
        notes,
    })
}

/// What the report says about an Artwork Pack: its health, its root and
/// every diagnostic. A dismissed warning never shortens this; the complete
/// diagnostic is what the report is for.
fn pack_report_lines(provider: &artwork_pack::Provider) -> Vec<String> {
    let mut lines = vec![
        format!("source       Artwork Pack ({})", provider.health.label()),
        format!("pack root    {}", provider.docs_root.display()),
    ];
    lines.extend(
        provider
            .diagnostics
            .iter()
            .map(|diagnostic| format!("pack note    {diagnostic}")),
    );
    lines
}

fn print_report(system: &FoundSystem, effective: &EffectiveLibrary, audit: &browse::Audit) {
    let library = &effective.library;
    println!("system       {} ({})", system.name(), system.category());
    match effective.provider.as_ref() {
        Some(provider) => {
            for line in pack_report_lines(provider) {
                println!("{line}");
            }
        }
        None => println!("source       Gamelist"),
    }
    for note in &effective.notes {
        println!("source note  {note}");
    }
    for (folder, has_gamelist) in library.gamelists() {
        println!(
            "folder       {} [{}]",
            folder.display(),
            if has_gamelist && effective.provider.is_some() {
                "gamelist.xml ignored"
            } else if has_gamelist {
                "gamelist.xml"
            } else {
                "no gamelist"
            }
        );
    }
    println!(
        "metadata     gamelist {} ms, catalogue {} ms, artwork index {} ms over {} files",
        library.cost.gamelist_ms,
        library.cost.catalogue_ms,
        library.cost.art_ms,
        library.cost.art_files
    );
    println!(
        "contents     {} games, {} folders, {} places read, deepest {}",
        audit.games, audit.folders, audit.places_read, audit.deepest
    );
    println!(
        "artwork      {} of {} games have a picture ({}%)",
        audit.with_art,
        audit.games,
        percent(audit.with_art, audit.games)
    );
    if audit.stopped_at_limit {
        println!("             INCOMPLETE: the walk hit its limit, totals are a floor");
    }
    for (path, reason) in audit.unreadable.iter().take(5) {
        println!("unreadable   {}: {reason}", path.display());
    }
    if let Some(first) = &audit.first_game {
        println!("first game   {}", first.name);
        if let (Some(provider), browse::Kind::Play(launch)) =
            (effective.provider.as_ref(), &first.kind)
        {
            match provider.presentation_for_launch_with_fingerprints(
                launch,
                &effective.fingerprints,
                &effective.homes,
            ) {
                Ok(Some(presentation)) => {
                    if let Some(diagnostic) = presentation.diagnostic {
                        println!(
                            "pack match   {} / {} by {}{}",
                            diagnostic.pack_folder,
                            diagnostic.key,
                            diagnostic.method.label(),
                            diagnostic
                                .synopsis_language
                                .map(|language| format!(", synopsis {language}"))
                                .unwrap_or_default()
                        );
                    }
                }
                Ok(None) => println!("pack match   none"),
                Err(error) => println!("pack match   FAILED: {error}"),
            }
        }
    }
}

fn percent(part: usize, whole: usize) -> usize {
    part.checked_mul(100)
        .and_then(|scaled| scaled.checked_div(whole))
        .unwrap_or(0)
}

/// Every system on the card, in one table.
///
/// The question this exists to answer is which systems are wrong, without
/// opening each one and looking. A system with games and no artwork, or
/// artwork on the card and a gamelist that binds none of it, shows up as a
/// number out of line with the rest.
fn audit_everything(loaded: &Loaded) -> Result<()> {
    println!("build        {}", build_description());
    println!();
    println!(
        "{:<26} {:<9} {:>7} {:>8} {:>6}  folders",
        "system", "group", "games", "art", "art%"
    );

    let mut total_games = 0usize;
    let mut total_art = 0usize;
    let mut problems: Vec<String> = Vec::new();

    let resolved = artwork_source::resolve(
        &loaded.systems,
        &loaded.settings,
        &cache::dir_for(&loaded.settings_path),
        &std::sync::atomic::AtomicBool::new(false),
    )?
    .ok_or_else(|| DegaussError::unsupported("game data source", "source resolution cancelled"))?;

    for system in &loaded.systems {
        let effective = match effective_library_with_sources(loaded, system, &resolved) {
            Ok(effective) => effective,
            Err(e) => {
                println!("{:<26} FAILED: {e}", system.name());
                problems.push(format!("{}: {e}", system.name()));
                continue;
            }
        };
        let audit = effective.audit(false);
        total_games += audit.games;
        total_art += audit.with_art;

        println!(
            "{:<26} {:<9} {:>7} {:>8} {:>5}%  {}",
            truncate(system.name(), 26),
            truncate(system.category(), 9),
            audit.games,
            audit.with_art,
            percent(audit.with_art, audit.games),
            audit.folders
        );

        let has_gamelist = effective
            .library
            .gamelists()
            .iter()
            .any(|(_, present)| *present);
        if let Some(provider) = effective.provider.as_ref() {
            if provider.health != artwork_pack::ProviderHealth::Ready {
                problems.push(format!(
                    "{}: Artwork Pack {}",
                    system.name(),
                    provider.status_line()
                ));
            }
        }
        if audit.games == 0 {
            problems.push(format!("{}: no games found", system.name()));
        } else if effective
            .provider
            .as_ref()
            .is_some_and(|provider| provider.health.usable())
            && audit.with_art == 0
        {
            problems.push(format!(
                "{}: Artwork Pack resolved no pictures for {} games",
                system.name(),
                audit.games
            ));
        } else if effective.provider.is_none() && has_gamelist && audit.with_art == 0 {
            problems.push(format!(
                "{}: has a gamelist but not one picture bound",
                system.name()
            ));
        }
        if audit.stopped_at_limit {
            problems.push(format!(
                "{}: walk hit its limit, totals are a floor",
                system.name()
            ));
        }
        for (path, reason) in audit.unreadable.iter().take(3) {
            problems.push(format!(
                "{}: {} unreadable: {reason}",
                system.name(),
                path.display()
            ));
        }
    }

    println!();
    println!(
        "total        {} systems, {} games, {} with artwork ({}%)",
        loaded.systems.len(),
        total_games,
        total_art,
        percent(total_art, total_games)
    );
    if problems.is_empty() {
        println!("problems     none");
    } else {
        println!("problems     {}", problems.len());
        for problem in &problems {
            println!("             {problem}");
        }
    }
    Ok(())
}

fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        text.to_string()
    } else {
        text.chars().take(width - 1).chain("~".chars()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_base_library_folders_name_the_base_configuration() {
        let root = std::env::temp_dir().join(format!("degauss-base-origin-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let config_path = root.join("base.toml");
        let systems_path = root.join("systems.toml");
        std::fs::write(
            &config_path,
            "[app]\nart_cache=200\n[library_folders]\nUnknown = ['/extra']\n",
        )
        .unwrap();
        std::fs::write(&systems_path, include_str!("../assets/systems.toml")).unwrap();
        let user_path = root.join("degauss-user.toml");
        for user in [None, Some("[app\n"), Some("[app]\nart_cache=123\n")] {
            if let Some(text) = user {
                std::fs::write(&user_path, text).unwrap();
            }
            let args = Args {
                config: Some(config_path.clone()),
                systems: Some(systems_path.clone()),
                list_systems: true,
                ..Args::default()
            };
            let error = load_everything(&args).err().unwrap().to_string();
            assert!(error.contains("unknown system ID"), "{error}");
            assert!(error.contains(config_path.to_str().unwrap()), "{error}");
            assert!(!error.contains(user_path.to_str().unwrap()), "{error}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn install_check_reports_invalid_user_overrides_without_changing_startup() {
        let root =
            std::env::temp_dir().join(format!("degauss-install-overrides-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let config_path = root.join("degauss.toml");
        let base = "[app]\nart_cache = 200\n";
        std::fs::write(&config_path, base).unwrap();
        std::fs::write(
            root.join("systems.toml"),
            include_str!("../assets/systems.toml"),
        )
        .unwrap();
        let binary = root.join("degauss");
        std::fs::write(&binary, b"install fixture").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert!(check_install(&config_path, None).is_ok());
        for folders in ["Unknown = ['/extra']", "Arcade = ['']"] {
            std::fs::write(
                &config_path,
                format!("{base}[library_folders]\n{folders}\n"),
            )
            .unwrap();
            assert!(
                check_install(&config_path, None).is_err(),
                "invalid base library folders must be reported without a user file"
            );
        }
        std::fs::write(
            &config_path,
            format!("{base}[library_folders]\nArcade = ['/extra']\n"),
        )
        .unwrap();
        assert!(check_install(&config_path, None).is_ok());
        std::fs::write(&config_path, base).unwrap();
        let user_path = root.join("degauss-user.toml");
        let update=format!("{}\n[[systems]]\nname='Added system'\nid='AddedSystem'\nfolders=['AddedSystem']\nrbf='_Computer/AddedSystem'\nextensions=['mgl']\n",include_str!("../assets/systems.toml"));
        let installed = root.join("catalogue-installed.json");
        std::fs::write(&installed,serde_json::to_vec(&serde_json::json!({
            "meta":{"revision":catalogue_update::BUNDLED+1,"format":1,"min_app":"1.3.0","bytes":update.len(),"sha256":catalogue_update::digest(update.as_bytes()),"summary":"New system"},
            "body":update,"rescan":[]
        })).unwrap()).unwrap();
        std::fs::write(
            &user_path,
            "[core_overrides.AddedSystem]\nrbf='_Computer/Alternate'\n",
        )
        .unwrap();
        assert!(
            check_install(&config_path, None).is_ok(),
            "an override of an active catalogued system is valid"
        );
        std::fs::remove_file(installed).unwrap();
        std::fs::remove_file(&user_path).unwrap();
        for invalid in [
            "[app\n",
            "unknown_key = true\n",
            "[app]\nart_cache = \"invalid\"\n",
        ] {
            std::fs::write(&user_path, invalid).unwrap();
            assert!(
                check_install(&config_path, None).is_err(),
                "a broken user override must not receive a healthy installation verdict"
            );
            assert_eq!(Config::load(&config_path).unwrap().app.art_cache, 200);
            assert_eq!(std::fs::read_to_string(&user_path).unwrap(), invalid);
        }
        std::fs::remove_file(&user_path).unwrap();
        std::fs::create_dir(&user_path).unwrap();
        assert!(check_install(&config_path, None).is_err());
        assert_eq!(Config::load(&config_path).unwrap().app.art_cache, 200);
        std::fs::remove_dir(&user_path).unwrap();
        std::fs::write(&user_path, "[app]\nart_cache = 123\n").unwrap();
        assert!(check_install(&config_path, None).is_ok());
        assert_eq!(Config::load(&config_path).unwrap().app.art_cache, 123);
        let selected_table = root.join("custom-systems.toml");
        std::fs::write(
            &selected_table,
            include_str!("../assets/systems.toml").replace("id = \"Arcade\"", "id = \"MyArcade\""),
        )
        .unwrap();
        std::fs::write(&user_path, "[library_folders]\nMyArcade = ['/extra']\n").unwrap();
        assert!(check_install(&config_path, None).is_err());
        assert!(check_install(&config_path, Some(&selected_table)).is_ok());
        let mut legacy: toml::Value =
            toml::from_str(include_str!("../assets/systems.toml")).unwrap();
        legacy["systems"]
            .as_array_mut()
            .unwrap()
            .retain(|system| system["id"].as_str() != Some("UnstableCores"));
        std::fs::write(&selected_table, toml::to_string(&legacy).unwrap()).unwrap();
        std::fs::write(
            &user_path,
            "[app]\nart_cache=123\n[library_folders]\nUnstableCores=['/extra-cores']\n",
        )
        .unwrap();
        let legacy_config = root.join("legacy.toml");
        std::fs::write(
            &legacy_config,
            format!("menu_root = {:?}\n{base}", root.to_str().unwrap()),
        )
        .unwrap();
        assert!(check_install(&legacy_config, Some(&selected_table)).is_ok());
        let args = Args {
            config: Some(legacy_config),
            systems: Some(selected_table),
            report: true,
            ..Args::default()
        };
        let loaded = load_everything(&args).unwrap();
        assert_eq!(loaded.config.app.art_cache, 123);
        assert_eq!(
            loaded.config.library_folders["UnstableCores"],
            ["/extra-cores"]
        );
        assert!(loaded
            .table
            .iter()
            .any(|system| system.id == "UnstableCores"));
        assert_eq!(std::fs::read_to_string(&config_path).unwrap(), base);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn display_mask_cleanup_resets_on_early_return_only() {
        let fifo = std::env::temp_dir().join(format!("degauss-mask-guard-{}", std::process::id()));
        std::fs::write(&fifo, "").unwrap();
        {
            let _cleanup = DisplayMaskCleanup {
                fifo: &fifo,
                armed: true,
                preset_armed: false,
            };
        }
        assert_eq!(std::fs::read_to_string(&fifo).unwrap(), "fb_mask off\n");
        std::fs::write(&fifo, "").unwrap();
        {
            let mut cleanup = DisplayMaskCleanup {
                fifo: &fifo,
                armed: true,
                preset_armed: false,
            };
            cleanup.finish_reset(&Ok(()));
        }
        assert_eq!(std::fs::read_to_string(&fifo).unwrap(), "");
        std::fs::remove_file(&fifo).unwrap();
        std::fs::create_dir(&fifo).unwrap();
        let mut cleanup = DisplayMaskCleanup {
            fifo: &fifo,
            armed: false,
            preset_armed: false,
        };
        let failed_reset = launch::set_display_mask(None, &fifo);
        assert!(failed_reset.is_err());
        cleanup.finish_reset(&failed_reset);
        std::fs::remove_dir(&fifo).unwrap();
        std::fs::write(&fifo, "").unwrap();
        drop(cleanup);
        assert_eq!(std::fs::read_to_string(&fifo).unwrap(), "fb_mask off\n");

        std::fs::write(&fifo, "").unwrap();
        let core_launch: Result<Outcome> = Ok(Outcome::Launch {
            plan: Box::new(launch::LaunchPlan {
                mgl: String::new(),
                mgl_path: PathBuf::new(),
                command: "load_core /tmp/test.mgl\n".into(),
                boot_file: None,
            }),
            name: "Test".into(),
            history: None,
            played: None,
            active_game: None,
        });
        {
            let mut cleanup = DisplayMaskCleanup {
                fifo: &fifo,
                armed: true,
                preset_armed: true,
            };
            prepare_display_mask_handoff(&core_launch, false, true, false, &mut cleanup).unwrap();
            assert!(cleanup.armed, "a preset may restore its previous mask");
            assert_eq!(std::fs::read_to_string(&fifo).unwrap(), "");
            let Ok(Outcome::Launch { plan, .. }) = &core_launch else {
                unreachable!()
            };
            launch::execute(plan, &fifo).unwrap();
            cleanup.armed = false;
            cleanup.preset_armed = false;
        }
        assert_eq!(
            std::fs::read_to_string(&fifo).unwrap(),
            "load_core /tmp/test.mgl\n"
        );
        std::fs::write(&fifo, "").unwrap();
        {
            let mut cleanup = DisplayMaskCleanup {
                fifo: &fifo,
                armed: true,
                preset_armed: true,
            };
            prepare_display_mask_handoff(
                &Ok(Outcome::SwitchIni(1)),
                true,
                true,
                false,
                &mut cleanup,
            )
            .unwrap();
            assert_eq!(std::fs::read_to_string(&fifo).unwrap(), "");
            std::fs::write(&fifo, "load_core menu.rbf\n").unwrap();
            cleanup.armed = false;
            cleanup.preset_armed = false;
        }
        assert_eq!(
            std::fs::read_to_string(&fifo).unwrap(),
            "load_core menu.rbf\n"
        );
        std::fs::write(&fifo, "").unwrap();
        {
            let mut cleanup = DisplayMaskCleanup {
                fifo: &fifo,
                armed: true,
                preset_armed: false,
            };
            prepare_display_mask_handoff(&Ok(Outcome::Quit), true, false, false, &mut cleanup)
                .unwrap();
        }
        assert_eq!(std::fs::read_to_string(&fifo).unwrap(), "fb_mask off\n");
        std::fs::remove_file(fifo).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn paired_script_handover_uses_one_acknowledged_command_for_effect_cleanup() {
        let root = std::env::temp_dir().join(format!(
            "degauss-script-mask-handoff-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("Probe.sh");
        std::fs::write(&file, "exit 0\n").unwrap();
        let script =
            scripts::Launch::prepare(&root, &file, &std::env::current_exe().unwrap(), Vec::new())
                .unwrap();
        let outcome = Ok(Outcome::Script(Box::new(script)));
        let fifo = root.join("commands");
        std::fs::write(&fifo, "").unwrap();
        {
            let mut cleanup = DisplayMaskCleanup {
                fifo: &fifo,
                armed: true,
                preset_armed: true,
            };
            prepare_display_mask_handoff(&outcome, true, true, true, &mut cleanup).unwrap();
            assert_eq!(
                std::fs::read_to_string(&fifo).unwrap(),
                "",
                "no raw mask command may coalesce with the handover request"
            );
            assert!(
                cleanup.armed && cleanup.preset_armed,
                "failure cleanup remains armed until Main acknowledges"
            );
            cleanup.armed = false;
            cleanup.preset_armed = false;
        }
        {
            let mut cleanup = DisplayMaskCleanup {
                fifo: &fifo,
                armed: true,
                preset_armed: false,
            };
            prepare_display_mask_handoff(&outcome, true, false, false, &mut cleanup).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&fifo).unwrap(),
            "fb_mask off\n",
            "stock-Main script cleanup is unchanged"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    fn parse(words: &[&str]) -> Args {
        parse_from(words.iter().map(|w| w.to_string()))
            .expect("parses")
            .expect("not --help")
    }

    #[test]
    fn only_the_interactive_launcher_waits_for_a_boot_network_library() {
        assert!(Args::default().interactive_startup());
        for args in [
            parse(&["--version"]),
            parse(&["--clear-frontend-input"]),
            parse(&["--check-install"]),
            parse(&["--list-systems"]),
            parse(&["--report"]),
            parse(&["--audit"]),
            parse(&["--dry-run-launch"]),
            parse(&["--render", "/tmp/render.png"]),
            parse(&["--bench", "1"]),
            parse(&["--selftest"]),
            parse(&["--import-favorites", "/tmp/favorites.txt"]),
        ] {
            assert!(!args.interactive_startup());
        }
    }

    fn diagnostic_test_systems(root: &Path) -> Vec<FoundSystem> {
        let definitions = systems::parse_table(
            r#"
[[systems]]
name = "Nintendo Entertainment System"
id = "NES"
folders = ["Shared", "Nintendo"]
rbf = "_Console/NES"
extensions = ["nes", "mgl"]
[[systems.launch]]
extensions = ["nes"]
type = "f"
index = 1
delay = 1
[[systems]]
name = "Famicom Disk System"
id = "FDS"
folders = ["Shared", "NES"]
rbf = "_Console/NES"
setname = "FDS"
extensions = ["fds", "mgl"]
[[systems.launch]]
extensions = ["fds"]
type = "f"
index = 1
delay = 2
[[systems]]
name = "Favorites"
id = "Favorites"
folders = ["/media/fat/_@Favorites", "_@Favorites"]
rbf = ""
extensions = ["mgl", "rbf"]
category = "Favorites"
"#,
            Path::new("diagnostic fixture"),
        )
        .unwrap();
        definitions
            .into_iter()
            .map(|def| {
                let folder = if def.id == "Favorites" {
                    "_@Favorites"
                } else {
                    "games/NES"
                };
                FoundSystem {
                    def,
                    paths: vec![root.join(folder)],
                    logo_dir: None,
                    menu_folder: None,
                }
            })
            .collect()
    }

    #[test]
    fn physical_mapping_defaults_to_staged_and_native_keeps_direct() {
        assert_eq!(
            default_present_mode("/dev/mem fallback"),
            PresentMode::Staged
        );
        assert_eq!(default_present_mode("fbdev"), PresentMode::Direct);
    }

    #[test]
    fn diagnostic_ids_and_names_take_precedence_over_folder_aliases() {
        let systems = diagnostic_test_systems(Path::new("/fixture"));
        assert_eq!(select_system(&systems, "nes").unwrap(), 0);
        assert_eq!(select_system(&systems, "FAMICOM DISK SYSTEM").unwrap(), 1);
        assert_eq!(select_system(&systems, "fds").unwrap(), 1);
        assert_eq!(select_system(&systems, "Nintendo").unwrap(), 0);
        // Both configured spellings belong to one system, so this is unique.
        assert_eq!(select_system(&systems, "_@favorites").unwrap(), 2);
    }

    #[test]
    fn diagnostic_ambiguous_alias_lists_owner_ids_and_unknown_alias_errors() {
        let systems = diagnostic_test_systems(Path::new("/fixture"));
        let error = select_system(&systems, "Shared").unwrap_err().to_string();
        assert!(error.contains("ambiguous"));
        assert!(error.contains("NES, FDS"));
        assert!(!error.contains("Favorites"));
        assert!(select_system(&systems, "uninstalled")
            .unwrap_err()
            .to_string()
            .contains("not on this machine"));
    }

    fn diagnostic_fixture(name: &str) -> (PathBuf, Loaded) {
        let root = std::env::temp_dir().join(format!("degauss-cli-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        for folder in ["games/NES", "_@Favorites", "_Console", "_RA_Cores/Cores"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(root.join("_Console/NES.rbf"), b"discovery fixture").unwrap();
        std::fs::write(root.join("_RA_Cores/Cores/NES.rbf"), b"discovery fixture").unwrap();
        std::fs::write(root.join("_RA_Cores/NES.mgl"), "<mistergamedescription><rbf>_RA_Cores/Cores/NES</rbf><setname same_dir=\"1\">RA_NES</setname></mistergamedescription>").unwrap();
        let mut config = Config::parse("[app]\n", Path::new("fixture")).unwrap();
        config.menu_root = root.to_string_lossy().into_owned();
        let loaded = Loaded {
            catalogue_location: None,
            config,
            settings: Settings::default(),
            settings_path: root.join("settings.toml"),
            core_catalogue: Default::default(),
            systems: diagnostic_test_systems(&root),
            names: browse::DisplayNames::default(),
            table: Vec::new(),
            logo_dir: None,
            themes_dir: root.join("themes"),
            themes: theme::ThemeSet::default(),
            network_boot: None,
            storage: None,
        };
        (root, loaded)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn diagnostic_modes_do_not_initialize_browse_storage() {
        let (root, _) = diagnostic_fixture("storage-mode");
        let config = root.join("degauss.toml");
        std::fs::write(
            &config,
            format!(
                "game_roots=[{:?}]\nmenu_root={:?}\n[app]\n",
                root.join("games").to_string_lossy(),
                root.to_string_lossy()
            ),
        )
        .unwrap();
        let table = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/systems.toml");
        let mut modes = Vec::new();
        for words in [
            vec!["--list-systems"],
            vec!["--report"],
            vec!["--audit"],
            vec!["--dry-run-launch"],
            vec!["--render", "unused.bmp"],
            vec!["--bench", "1"],
            vec!["--selftest"],
            vec!["--import-favorites", "unused.tsv"],
        ] {
            let mut args = parse(&words);
            args.config = Some(config.clone());
            args.systems = Some(table.clone());
            modes.push((words[0], load_everything(&args).unwrap().storage.is_some()));
        }
        let interactive = Args {
            config: Some(config),
            systems: Some(table),
            ..Default::default()
        };
        let interactive_storage = load_everything(&interactive).unwrap().storage.is_some();
        std::fs::remove_dir_all(root).unwrap();
        for (mode, has_storage) in modes {
            assert!(!has_storage, "{mode} initialized unused browse storage");
        }
        assert!(interactive_storage);
    }

    #[test]
    fn cli_source_resolution_includes_the_other_shared_group_library_root() {
        let (root, mut loaded) = diagnostic_fixture("shared-source");
        loaded.systems[0].def.id = "NeoGeo".into();
        loaded.systems[1].def.id = "NeoGeoMVS".into();
        let extra = root.join("games/MVS");
        std::fs::create_dir_all(&extra).unwrap();
        std::fs::write(extra.join("gamelist.xml"), "<gameList/>").unwrap();
        loaded.systems[1].paths = vec![extra.clone()];
        let members = effective_source_members(&loaded.systems, "NeoGeo");
        assert_eq!(
            members.len(),
            2,
            "CLI and UI must resolve the complete shared source group"
        );
        assert!(members.iter().any(|system| system.paths.contains(&extra)));
        assert!(effective_library(&loaded, &loaded.systems[0])
            .unwrap()
            .provider
            .is_none());
        assert!(effective_source_members(&loaded.systems, "Favorites").is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// An arcade folder with one healthy and one malformed descriptor,
    /// and a Pack that knows the healthy one, on the diagnostic fixture's
    /// first system.
    fn arcade_diagnostic_fixture(name: &str) -> (PathBuf, Loaded, PathBuf) {
        let (root, mut loaded) = diagnostic_fixture(name);
        let arcade = root.join("_Arcade");
        let docs = root.join("docs");
        let art = docs.join("Arcade/Artwork");
        std::fs::create_dir_all(&arcade).unwrap();
        std::fs::create_dir_all(&art).unwrap();
        std::fs::write(
            art.join("manifest.tsv"),
            "#key\tstyle\tss_system_id\nhealthy\tbox-2D\t75\n",
        )
        .unwrap();
        std::fs::write(
            art.join("index.tsv"),
            "#name\tcrc\tsize\tkey\nhealthy\t\t\thealthy\n",
        )
        .unwrap();
        std::fs::write(
            art.join("gameinfo.tsv"),
            "#key\tname\tyear\tgenre\tdeveloper\tplayers\nhealthy\tPack Healthy\t1990\tShooter\tStudio\t2\n",
        )
        .unwrap();
        std::fs::write(art.join("healthy.jpg"), b"jpeg").unwrap();
        std::fs::write(
            arcade.join("Healthy.mra"),
            "<misterromdescription><setname>healthy</setname></misterromdescription>",
        )
        .unwrap();
        std::fs::write(
            arcade.join("Broken.mra"),
            "<misterromdescription><rom></wrong>",
        )
        .unwrap();
        loaded.systems.truncate(1);
        loaded.systems[0].def.id = "Arcade".into();
        loaded.systems[0].def.name = "Arcade".into();
        loaded.systems[0].def.extensions = vec!["mra".into(), "mgl".into()];
        loaded.systems[0].paths = vec![arcade];
        (root, loaded, docs)
    }

    /// A descriptor the Pack preparation cannot read is reported with the
    /// source, not as the system's failure: the report still audits every
    /// game, the broken one without Pack data.
    #[test]
    fn cli_report_notes_a_broken_descriptor_and_audits_every_game() {
        let (root, mut loaded, docs) = arcade_diagnostic_fixture("broken-descriptor");
        loaded
            .settings
            .artwork_pack_roots
            .insert("Arcade".into(), docs.to_string_lossy().into_owned());
        let effective = effective_library(&loaded, &loaded.systems[0]).unwrap();
        assert!(effective.provider.is_some());
        assert_eq!(
            effective.notes,
            ["Arcade: 1 game left without Pack data: malformed descriptor"]
        );
        let audit = effective.audit(false);
        assert_eq!(audit.games, 2, "the broken descriptor is still a game");
        assert_eq!(audit.with_art, 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// `--check-install` lists what was decided for Automatic systems from
    /// the state files alone, and `--report` says what state the decision
    /// stands at now, without a Pack table being read for either.
    #[test]
    fn cli_lists_automatic_decisions_from_their_state_files() {
        let (root, loaded, docs) = arcade_diagnostic_fixture("automatic-state");
        let cache_dir = cache::dir_for(&loaded.settings_path);
        assert!(pack_source_states(&cache_dir).unwrap().is_empty());
        assert!(automatic_source_notes(&loaded, &loaded.systems[0]).is_empty());

        let provider = artwork_pack::Provider::load("Arcade", &docs, None);
        let signature = artwork_pack::known_tables_signature("Arcade", &docs, None).unwrap();
        cache::save_pack_state(
            &cache_dir,
            "Arcade",
            &cache::PackSourceState {
                accepted: Some(cache::AcceptedSource {
                    picture_type: provider.picture_type,
                    docs_root: docs.to_string_lossy().into_owned(),
                    language: None,
                    signature: Some(signature.clone()),
                    cache_marker: 1,
                    health: provider.health,
                    diagnostics: provider.diagnostics.clone(),
                    skipped_entries: 1,
                }),
                declined: None,
            },
            &cache::PackPreparedMap::new(),
        )
        .unwrap();
        cache::save_pack_source_state(
            &cache_dir,
            "NES",
            &cache::PackSourceState {
                accepted: None,
                declined: Some(cache::DeclinedSource {
                    docs_root: docs.to_string_lossy().into_owned(),
                    language: None,
                    signature: Some(signature),
                    cache_marker: None,
                }),
            },
        )
        .unwrap();
        let listed = pack_source_states(&cache_dir).unwrap();
        assert_eq!(
            listed
                .iter()
                .map(|(id, state)| (
                    id.as_str(),
                    state.as_ref().unwrap().as_ref().unwrap().accepted.is_some()
                ))
                .collect::<Vec<_>>(),
            [("Arcade", true), ("NES", false)]
        );
        // The listing says what the state stands for under the source the
        // settings choose now: the same file is an Automatic acceptance,
        // an explicit choice's preparation, or a leftover behind Gamelist.
        let arcade_state = listed[0].1.as_ref().unwrap().as_ref().unwrap();
        let nes_state = listed[1].1.as_ref().unwrap().as_ref().unwrap();
        let mut settings = Settings::default();
        assert_eq!(
            pack_state_line(&settings, "Arcade", arcade_state).unwrap(),
            format!(
                "Automatic accepted at {}, 1 game without Pack data",
                docs.display()
            )
        );
        assert_eq!(
            pack_state_line(&settings, "NES", nes_state).unwrap(),
            format!("declined at {}", docs.display())
        );
        settings
            .artwork_pack_roots
            .insert("Arcade".into(), docs.to_string_lossy().into_owned());
        assert!(pack_state_line(&settings, "Arcade", arcade_state)
            .unwrap()
            .starts_with("explicit Artwork Pack, prepared at"));
        settings.gamelist_sources.insert("NES".into());
        assert!(pack_state_line(&settings, "NES", nes_state)
            .unwrap()
            .starts_with("Gamelist chosen; decline kept at"));
        settings.artwork_pack_roots.clear();
        settings.gamelist_sources.insert("Arcade".into());
        assert!(pack_state_line(&settings, "Arcade", arcade_state)
            .unwrap()
            .starts_with("Gamelist chosen; prepared state kept at"));
        assert_eq!(
            automatic_source_notes(&loaded, &loaded.systems[0]),
            [format!(
                "Automatic: Artwork Pack prepared at {}, state current, 1 game left without Pack data at preparation",
                docs.display()
            )]
        );
        // A state file that cannot be read is listed by its error, not
        // left out: the listing is where that state is looked for.
        let nes_state = cache::artwork_pack_source_path(&cache_dir, "NES");
        std::fs::remove_file(&nes_state).unwrap();
        std::fs::create_dir(&nes_state).unwrap();
        let listed = pack_source_states(&cache_dir).unwrap();
        assert_eq!(listed[1].0, "NES");
        assert!(
            listed[1]
                .1
                .as_ref()
                .unwrap_err()
                .to_string()
                .contains("reading the Artwork Pack state"),
            "{:?}",
            listed[1].1
        );
        let mut nes = loaded.systems[0].clone();
        nes.def.id = "NES".into();
        assert!(automatic_source_notes(&loaded, &nes)[0].contains("state not read"));
        std::fs::remove_dir(&nes_state).unwrap();
        // Declined as the NES side of the docs stands, with no NES folder
        // installed: current until one appears.
        cache::save_pack_source_state(
            &cache_dir,
            "NES",
            &cache::PackSourceState {
                accepted: None,
                declined: Some(cache::DeclinedSource {
                    docs_root: docs.to_string_lossy().into_owned(),
                    language: None,
                    signature: Some(
                        artwork_pack::known_tables_signature("NES", &docs, None).unwrap(),
                    ),
                    cache_marker: None,
                }),
            },
        )
        .unwrap();
        let mut nes = loaded.systems[0].clone();
        nes.def.id = "NES".into();
        assert!(
            automatic_source_notes(&loaded, &nes)[0].contains("declined for the current signature"),
            "{:?}",
            automatic_source_notes(&loaded, &nes)
        );
        std::fs::write(
            docs.join("Arcade/Artwork/gameinfo.tsv"),
            "#key\tname\tyear\tgenre\tdeveloper\tplayers\nhealthy\tRenamed\t1990\tShooter\tStudio\t2\n",
        )
        .unwrap();
        assert!(automatic_source_notes(&loaded, &loaded.systems[0])[0].contains("state changed"));
        assert!(
            automatic_source_notes(&loaded, &nes)[0].contains("declined for the current signature"),
            "another system's table is not this system's change: {:?}",
            automatic_source_notes(&loaded, &nes)
        );
        std::fs::create_dir_all(docs.join("NES/Artwork")).unwrap();
        std::fs::write(
            docs.join("NES/Artwork/manifest.tsv"),
            "#key\tstyle\tss_system_id\nOne\tbox-2D\t3\n",
        )
        .unwrap();
        assert!(
            automatic_source_notes(&loaded, &nes)[0]
                .contains("declined for an earlier signature; asks on the next entry"),
            "{:?}",
            automatic_source_notes(&loaded, &nes)
        );
        std::fs::remove_dir_all(cache_dir.join("artwork-pack")).unwrap();
        std::fs::write(cache_dir.join("artwork-pack"), b"not a directory").unwrap();
        assert!(pack_source_states(&cache_dir).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cli_audit_reuses_source_snapshot_and_keeps_group_errors_isolated() {
        let (root, mut loaded) = diagnostic_fixture("source-snapshot");
        loaded.systems[0].def.id = "NeoGeo".into();
        loaded.systems[1].def.id = "NeoGeoMVS".into();
        let mut resolved = artwork_source::Resolution::default();
        let group = artwork_pack::source_group("NeoGeo").unwrap();
        resolved
            .errors
            .insert(group.into(), "pack manifest is unreadable".into());
        for system in &loaded.systems[..2] {
            let error = effective_library_with_sources(&loaded, system, &resolved)
                .err()
                .expect("both shared-group systems retain the source error");
            assert!(error.to_string().contains("pack manifest is unreadable"));
        }
        assert!(
            effective_library_with_sources(&loaded, &loaded.systems[2], &resolved)
                .unwrap()
                .provider
                .is_none()
        );
        resolved.errors.clear();
        loaded.settings.artwork_pack_roots.insert(
            group.into(),
            root.join("not-the-resolved-source")
                .to_string_lossy()
                .into_owned(),
        );
        assert!(
            effective_library_with_sources(&loaded, &loaded.systems[0], &resolved)
                .unwrap()
                .provider
                .is_none(),
            "the audit consumes its snapshot without re-resolving settings"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_report_of_an_incomplete_pack_lists_every_diagnostic() {
        // The complete diagnostic is what a person runs `--report` for: a
        // report that printed only the first of several, or none, would
        // send them to the log for what the report is meant to say. A
        // missing image and a missing table are two diagnostics.
        let (root, mut loaded) = diagnostic_fixture("incomplete-report");
        let docs = root.join("docs");
        let artwork = docs.join("NES/Artwork");
        std::fs::create_dir_all(&artwork).unwrap();
        std::fs::write(root.join("games/NES/Known.nes"), b"first rom").unwrap();
        std::fs::write(root.join("games/NES/Second.nes"), b"second rom").unwrap();
        std::fs::write(
            artwork.join("manifest.tsv"),
            "#key\tstyle\tss_system_id\nKnown\tbox-2D\t3\nSecond\tbox-2D\t3\n",
        )
        .unwrap();
        std::fs::write(
            artwork.join("gameinfo.tsv"),
            "#key\tname\tyear\tgenre\tdeveloper\tplayers\nKnown\tPack First\t1990\tAction\tStudio\t1\nSecond\tPack Second\t1991\tPuzzle\tStudio\t2\n",
        )
        .unwrap();
        std::fs::write(artwork.join("Known.jpg"), covers::JPEG_16).unwrap();
        loaded
            .settings
            .artwork_pack_roots
            .insert("NES".into(), docs.to_string_lossy().into_owned());

        let effective = effective_library(&loaded, &loaded.systems[0]).unwrap();
        let provider = effective.provider.as_ref().unwrap();
        assert_eq!(
            provider.health,
            artwork_pack::ProviderHealth::Degraded,
            "{:?}",
            provider.diagnostics
        );
        assert_eq!(
            provider.diagnostics.len(),
            2,
            "one line per diagnostic is only proven with more than one: {:?}",
            provider.diagnostics
        );

        let report = pack_report_lines(provider);
        assert_eq!(report[0], "source       Artwork Pack (Degraded)");
        assert_eq!(
            report
                .iter()
                .filter_map(|line| line.strip_prefix("pack note    "))
                .collect::<Vec<_>>(),
            provider.diagnostics,
            "every diagnostic is a line of the report, in order: {report:?}"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn diagnostic_favorite_uses_the_owning_system_core_choice() {
        let (root, mut loaded) = diagnostic_fixture("favorite-owner");
        std::fs::write(root.join("games/NES/Game.fds"), b"path fixture").unwrap();
        let favorite = root.join("_@Favorites/Game.mgl");
        std::fs::write(&favorite, "<mistergamedescription><rbf>_Console/NES</rbf><setname>FDS</setname><file delay=\"2\" type=\"f\" index=\"1\" path=\"Game.fds\"/></mistergamedescription>").unwrap();
        loaded
            .settings
            .core_choices
            .insert("NES".into(), "standard".into());
        loaded
            .settings
            .core_choices
            .insert("FDS".into(), "ra".into());
        for category in ["Favorites", "favorites", "FAVORITES"] {
            loaded.systems[2].def.category = Some(category.into());
            let plan = diagnostic_launch_plan(
                &loaded,
                &loaded.systems[2],
                &favorite,
                &root.join("temp.mgl"),
            )
            .unwrap();
            assert!(plan.mgl.contains("<rbf>_RA_Cores/Cores/NES</rbf>"));
            assert!(plan
                .mgl
                .contains("<setname same_dir=\"1\">RA_NES</setname>"));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The same name in two of the system's folders is two games. Handing
    /// the favourite to MiSTer would start whichever its folder order
    /// finds first; the dry run says so instead, as the interface does.
    #[test]
    fn diagnostic_favorite_in_two_alias_folders_is_refused_not_started() {
        let (root, mut loaded) = diagnostic_fixture("favorite-ambiguous");
        let other = root.join("games/Nintendo");
        std::fs::create_dir_all(&other).unwrap();
        loaded.systems[0].paths = vec![root.join("games/NES"), other.clone()];
        std::fs::write(root.join("games/NES/Game.nes"), b"one build").unwrap();
        std::fs::write(other.join("Game.nes"), b"another build").unwrap();
        let favorite = root.join("_@Favorites/Game.mgl");
        std::fs::write(&favorite, "<mistergamedescription><rbf>_Console/NES</rbf><file delay=\"1\" type=\"f\" index=\"1\" path=\"Game.nes\"/></mistergamedescription>").unwrap();
        let error = diagnostic_launch_plan(
            &loaded,
            &loaded.systems[2],
            &favorite,
            &root.join("temp.mgl"),
        )
        .unwrap_err();
        assert!(
            matches!(
                &error,
                DegaussError::Unsupported {
                    what: "favourite launch",
                    ..
                }
            ),
            "{error}"
        );
        let text = error.to_string();
        assert!(text.contains(&root.join("games/NES/Game.nes").display().to_string()));
        assert!(text.contains(&other.join("Game.nes").display().to_string()));
        assert_eq!(
            text.matches("MGL component unsupported").count(),
            1,
            "the reason is said once: {text}"
        );

        std::fs::remove_file(other.join("Game.nes")).unwrap();
        let plan = diagnostic_launch_plan(
            &loaded,
            &loaded.systems[2],
            &favorite,
            &root.join("temp.mgl"),
        )
        .unwrap();
        assert!(
            plan.mgl
                .contains(&root.join("games/NES/Game.nes").display().to_string()),
            "one file left is the game: {}",
            plan.mgl
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn favorites_import_accepts_zip_members_and_uses_shared_system_choice() {
        let (root, mut loaded) = diagnostic_fixture("zip-import");
        let archive = root.join("games/NES/library.zip");
        std::fs::write(&archive, zip::tests_archive(&["Game.fds"], false)).unwrap();
        let member = archive.join("Game.fds");
        loaded
            .settings
            .core_choices
            .insert("NES".into(), "standard".into());
        loaded
            .settings
            .core_choices
            .insert("FDS".into(), "ra".into());
        let list = root.join("import.tsv");
        std::fs::write(&list, format!("Test\t{}\n", member.display())).unwrap();
        import_favorites(&loaded, &list).unwrap();
        let result = std::fs::read_to_string(root.join("_@Favorites/Test/Game.mgl")).unwrap();
        assert!(result.contains("<rbf>_RA_Cores/Cores/NES</rbf>"));
        assert!(result.contains("library.zip/Game.fds"));
        std::fs::write(&archive, b"corrupt archive").unwrap();
        assert!(diagnostic_launch_plan(
            &loaded,
            &loaded.systems[1],
            &member,
            &root.join("temp.mgl")
        )
        .is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn screen_help_uses_one_separator_before_the_final_choice() {
        let section = USAGE
            .split("  --screen <name>")
            .nth(1)
            .and_then(|rest| rest.split("  --select <n>").next())
            .expect("screen help section exists");
        assert_eq!(
            section
                .split_whitespace()
                .filter(|word| *word == "or")
                .count(),
            1
        );
        assert!(
            section.contains("artwork-pack-directory or\n                      source-progress")
        );
    }

    #[test]
    fn ui_capture_pages_and_actions_keep_the_legacy_screen_aliases() {
        assert_eq!(parse(&["--screen", "context"]).screen, Screen::Context);
        assert_eq!(parse(&["--screen", "actions"]).screen, Screen::Context);
        assert_eq!(parse(&["--screen", "options"]).screen, Screen::OptionsRoot);
        assert_eq!(parse(&["--screen", "advanced"]).screen, Screen::Advanced);
        assert_eq!(
            parse(&["--screen", "information"]).screen,
            Screen::Information
        );
        for page in crate::options::OptionsPage::ALL {
            assert_eq!(
                parse(&["--options-page", page.key()]).options_page,
                Some(page)
            );
        }
        assert!(parse_from(
            ["--options-page", "unknown"]
                .map(str::to_string)
                .into_iter()
        )
        .is_err());
    }

    #[test]
    fn without_the_flag_no_view_is_forced() {
        // The view is a setting the user changes in Options and expects to
        // still be there next time. If the parser defaulted to a real
        // layout, startup would overwrite that saved choice on every run
        // and the setting would look like it never saved.
        assert_eq!(parse(&[]).layout, None);
    }

    #[test]
    fn startup_refreshes_a_cached_dual_catalogue_after_the_last_build_is_removed() {
        for keep_single in [true, false] {
            let root = std::env::temp_dir().join(format!(
                "degauss-dual-catalogue-{}-{keep_single}",
                std::process::id()
            ));
            std::fs::create_dir(&root).unwrap();
            let config_path = root.join("degauss.toml");
            let table_path = root.join("systems.toml");
            std::fs::write(
                &config_path,
                format!(
                    "game_roots = []\nmenu_root = {:?}\n[app]\n",
                    root.to_str().unwrap()
                ),
            )
            .unwrap();
            std::fs::write(
                &table_path,
                "[[systems]]\nname='PSX'\nid='PSX'\nfolders=['PSX']\nrbf='_Console/PSX'\nextensions=['chd']\n",
            )
            .unwrap();
            let dual = root.join("_Console (Dual SDRAM)/PSX_20260901.rbf");
            std::fs::create_dir_all(dual.parent().unwrap()).unwrap();
            std::fs::write(&dual, b"fixture").unwrap();
            let single = root.join("_Console/PSX_20260901.rbf");
            if keep_single {
                std::fs::create_dir_all(single.parent().unwrap()).unwrap();
                std::fs::write(&single, b"fixture").unwrap();
            }
            Settings {
                show_cores: Some(true),
                ..Default::default()
            }
            .save(&root.join("settings.toml"))
            .unwrap();
            let args = Args {
                config: Some(config_path),
                systems: Some(table_path),
                list_systems: true,
                ..Default::default()
            };
            let original = load_everything(&args).unwrap().core_catalogue;
            assert!(original.entries.iter().any(|entry| entry.path == dual));
            cache::save_core_catalogue(&root.join("cache"), &original).unwrap();
            std::fs::remove_file(&dual).unwrap();
            let refreshed = load_everything(&args).unwrap().core_catalogue;
            assert!(refreshed.entries.iter().all(|entry| entry.path != dual));
            assert_eq!(
                refreshed.entries.iter().any(|entry| entry.path == single),
                keep_single,
                "removing the last dual build keeps any installed single-RAM build"
            );
            assert_eq!(refreshed.format, systems::CoreCatalogue::FORMAT);
            Settings::default()
                .save(&root.join("settings.toml"))
                .unwrap();
            assert!(
                load_everything(&args)
                    .unwrap()
                    .core_catalogue
                    .entries
                    .is_empty(),
                "a stale dual catalogue must allow the existing lazy refresh when enabled later"
            );
            assert_eq!(
                cache::load_core_catalogue(&root.join("cache")).unwrap(),
                original,
                "hidden browsers do not write or rebuild the stored catalogue"
            );
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn version_flag_is_parsed_without_loading_an_installation() {
        assert!(parse(&["--version"]).version);
        assert!(parse(&["-V"]).version);
        assert!(USAGE.contains("--version"));
    }

    #[test]
    fn rotation_override_accepts_only_the_three_documented_values() {
        assert!(USAGE.contains("temporary override for this run"));
        assert_eq!(
            parse(&["--rotation", "off"]).rotation,
            Some(ScreenRotation::Off)
        );
        assert_eq!(
            parse(&["--rotation", "cw"]).rotation,
            Some(ScreenRotation::Clockwise)
        );
        assert_eq!(
            parse(&["--rotation", "ccw"]).rotation,
            Some(ScreenRotation::CounterClockwise)
        );
        assert!(parse_from(["--rotation", "sideways"].map(str::to_string).into_iter()).is_err());
    }

    #[test]
    fn the_flag_forces_exactly_the_view_named() {
        assert_eq!(
            parse(&["--layout", "carousel"]).layout,
            Some(Layout::Carousel)
        );
        assert_eq!(parse(&["--layout", "list"]).layout, Some(Layout::List));
        assert_eq!(
            parse(&["--layout", "multi-list"]).layout,
            Some(Layout::MultiList)
        );
        assert_eq!(
            parse(&["--layout", "gallery"]).layout,
            Some(Layout::Gallery)
        );
    }

    #[test]
    fn the_retired_view_names_still_parse() {
        // Cards written by an older build name these; they must keep working.
        assert_eq!(
            parse(&["--layout", "preview"]).layout,
            Some(Layout::Details)
        );
        assert_eq!(parse(&["--layout", "covers"]).layout, Some(Layout::Tiled));
    }

    #[test]
    fn the_category_image_picker_can_be_rendered_for_visual_checks() {
        assert_eq!(
            parse(&["--screen", "category-image"]).screen,
            Screen::CategoryImage
        );
    }

    #[test]
    fn without_the_flag_no_drawing_path_is_forced() {
        // Advanced > Drawing path is saved when changed. If the parser
        // defaulted to a real mode, startup would override the saved one and
        // the setting would silently revert on every restart.
        assert_eq!(parse(&[]).present, None);
        assert_eq!(
            parse(&["--present", "staged"]).present,
            Some(PresentMode::Staged)
        );
    }

    #[test]
    fn no_system_asked_for_is_not_the_same_as_the_first_one() {
        // Absent means "open wherever browsing would normally start". A
        // default of zero here would silently open whichever system happens
        // to sort first, which is what --system C64 once did.
        assert_eq!(parse(&[]).system, None);
        assert_eq!(parse(&["--system", "C64"]).system, Some("C64".to_string()));
    }

    #[test]
    fn every_scraper_screen_can_be_rendered_for_visual_checks() {
        assert_eq!(parse(&["--screen", "scraper"]).screen, Screen::Scraper);
        assert_eq!(
            parse(&["--screen", "scraper-keyboard"]).screen,
            Screen::ScraperKeyboard
        );
        assert_eq!(
            parse(&["--screen", "scraper-progress"]).screen,
            Screen::ScraperProgress
        );
    }

    #[test]
    fn every_artwork_pack_screen_can_be_rendered_for_visual_checks() {
        assert_eq!(
            parse(&["--screen", "game-data-source"]).screen,
            Screen::GameDataSource
        );
        assert_eq!(
            parse(&["--screen", "artwork-pack-location"]).screen,
            Screen::ArtworkPackLocation
        );
        assert_eq!(
            parse(&["--screen", "artwork-pack-directory"]).screen,
            Screen::ArtworkPackDirectory
        );
        assert_eq!(
            parse(&["--screen", "source-progress"]).screen,
            Screen::SourceProgress
        );
    }

    fn visual_match(id: &str, name: &str, year: &str) -> scraper::Match {
        scraper::Match {
            id: id.to_string(),
            name: name.to_string(),
            names: vec![name.to_string()],
            metadata: scraper::Metadata {
                releasedate: Some(format!("{year}0101T000000")),
                ..Default::default()
            },
            media: None,
            rom_crc32: None,
            rom_md5: None,
            rom_sha1: None,
        }
    }

    fn visual_preview(seed: u8) -> covers::RgbImage {
        let width = 320u32;
        let height = 180u32;
        let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
        for y in 0..height {
            for x in 0..width {
                rgb.extend_from_slice(&[
                    seed.wrapping_add((x * 155 / width) as u8),
                    35u8.wrapping_add((y * 190 / height) as u8),
                    225u8.wrapping_sub((x * 120 / width) as u8),
                ]);
            }
        }
        covers::RgbImage::new(width, height, rgb).expect("visual preview dimensions agree")
    }

    fn write_scraper_visual(
        app: &mut App,
        surface: &mut MemorySurface,
        presenter: &mut Presenter,
        folder: &Path,
        stem: &str,
    ) {
        app.render_once(surface, presenter)
            .expect("visual state renders");
        surface
            .write_bmp(&folder.join(format!(
                "{stem}-{}x{}.bmp",
                surface.geometry().width,
                surface.geometry().height
            )))
            .expect("visual capture writes");
    }

    #[test]
    #[ignore = "writes explicitly requested manual-match visual QA captures"]
    fn render_manual_scraper_match_acceptance_states() {
        let output = std::env::var_os("DEGAUSS_VISUAL_DIR")
            .map(PathBuf::from)
            .expect("DEGAUSS_VISUAL_DIR names the private capture folder");
        std::fs::create_dir_all(&output).expect("capture folder exists");
        let geometry =
            std::env::var("DEGAUSS_VISUAL_GEOMETRY").unwrap_or_else(|_| "352x240".to_string());
        let (width, height) = geometry
            .split_once('x')
            .and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)))
            .expect("DEGAUSS_VISUAL_GEOMETRY is WIDTHxHEIGHT");

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let scratch = output.join(format!(".runtime-{}", std::process::id()));
        std::fs::create_dir(&scratch).expect("private visual runtime folder is new");
        std::fs::copy(root.join("degauss.toml"), scratch.join("degauss.toml"))
            .expect("visual fixture configuration is copied");
        let args = Args {
            config: Some(scratch.join("degauss.toml")),
            systems: Some(root.join("assets/systems.toml")),
            geometry: (width, height),
            ..Default::default()
        };
        let loaded = load_everything(&args).expect("visual fixture configuration loads");
        let mut app = build_app(
            loaded,
            width,
            height,
            RepaintBufferType::ReusedBuffer,
            args.rotation,
        )
        .expect("visual fixture interface builds");
        let mut surface = MemorySurface::new(width, height, PixelFormat::Rgb565);
        let mut presenter = Presenter::with_rotation(
            surface.geometry(),
            PresentMode::Direct,
            app.screen_rotation(),
        );
        let scope = "Adventure Island (USA, Europe) [Rev A]";
        let candidates = vec![
            visual_match("101", "Adventure Island", "1986"),
            visual_match("102", "Adventure Island Classic", "1992"),
            visual_match(
                "103",
                "Adventure Island - The Beginning of an Exceptionally Long Candidate Name",
                "2008",
            ),
            visual_match("104", "Hudson's Adventure Island II", "1991"),
            visual_match("105", "Super Adventure Island", "1992"),
            visual_match("106", "New Adventure Island", "1992"),
        ];

        app.set_scraper_match_visual_fixture(
            scope,
            candidates.clone(),
            0,
            "6 Matches",
            Some(visual_preview(24)),
            "",
        );
        write_scraper_visual(
            &mut app,
            &mut surface,
            &mut presenter,
            &output,
            "scraper-match-first",
        );

        app.set_scraper_match_visual_fixture(
            scope,
            candidates.clone(),
            3,
            "6 Matches",
            Some(visual_preview(96)),
            "",
        );
        write_scraper_visual(
            &mut app,
            &mut surface,
            &mut presenter,
            &output,
            "scraper-match-later",
        );

        app.set_scraper_match_visual_fixture(
            scope,
            candidates.clone(),
            2,
            "6 Matches",
            None,
            "Loading Image...",
        );
        write_scraper_visual(
            &mut app,
            &mut surface,
            &mut presenter,
            &output,
            "scraper-match-loading",
        );

        app.set_scraper_match_visual_fixture(
            scope,
            candidates.clone(),
            4,
            "6 Matches",
            None,
            "No Image",
        );
        write_scraper_visual(
            &mut app,
            &mut surface,
            &mut presenter,
            &output,
            "scraper-match-no-art",
        );

        app.set_scraper_match_visual_fixture(
            scope,
            Vec::new(),
            0,
            "No Matches for Adventure Isles",
            None,
            "No Matches",
        );
        write_scraper_visual(
            &mut app,
            &mut surface,
            &mut presenter,
            &output,
            "scraper-match-no-result",
        );

        app.set_scraper_match_visual_fixture(
            scope,
            candidates.clone(),
            1,
            "ScreenScraper timed out",
            None,
            "Preview Unavailable",
        );
        write_scraper_visual(
            &mut app,
            &mut surface,
            &mut presenter,
            &output,
            "scraper-match-failure",
        );

        app.set_scraper_match_visual_fixture(
            scope,
            candidates.clone(),
            1,
            "6 Matches",
            Some(visual_preview(56)),
            "",
        );
        app.handle(input::Action::Accept);
        write_scraper_visual(
            &mut app,
            &mut surface,
            &mut presenter,
            &output,
            "scraper-match-confirm",
        );

        app.set_scraper_match_visual_fixture(
            scope,
            candidates,
            1,
            "6 Matches",
            Some(visual_preview(56)),
            "",
        );
        app.handle(input::Action::Context);
        write_scraper_visual(
            &mut app,
            &mut surface,
            &mut presenter,
            &output,
            "scraper-match-edit-search",
        );
        drop(app);
        std::fs::remove_dir_all(scratch).expect("private visual runtime folder is removed");
    }

    /// The index worker writes a skipped archive's lines while the
    /// interface writes its own, and the log is where the complete
    /// diagnostic lives: a line cut by another written at the same moment
    /// is a diagnostic lost. Only the lines this test writes are judged, by
    /// their own marker, because the log is shared with every other test
    /// and kept across runs.
    #[test]
    fn lines_logged_at_the_same_moment_stay_whole() {
        let marker = format!("note-race    {}-{}", std::process::id(), line!());
        let suffix = ": member name: reason";
        let writer = |tag: &'static str| {
            let marker = marker.clone();
            std::thread::spawn(move || {
                for i in 0..300 {
                    note(&format!("{marker} {tag}{i}{suffix}"));
                }
            })
        };
        let (a, b) = (writer("a"), writer("b"));
        a.join().unwrap();
        b.join().unwrap();
        let log = std::fs::read_to_string(log_path()).unwrap();
        let whole = log
            .lines()
            .filter(|line| line.starts_with(&marker) && line.ends_with(suffix))
            .count();
        let cut: Vec<_> = log
            .lines()
            .filter(|line| {
                line.contains(&marker) && !(line.starts_with(&marker) && line.ends_with(suffix))
            })
            .collect();
        assert!(cut.is_empty(), "lines cut into each other: {cut:?}");
        assert_eq!(whole, 600, "every line is in the log once");
    }
}
