<p align="center">
  <img src="assets/degauss-logo.png" alt="Degauss" width="360">
</p>

<p align="center"><strong>A blazing-fast, lightweight frontend for MiSTer FPGA.</strong></p>

<p align="center"><strong>Official website:</strong> <a href="https://misterdegauss.com">misterdegauss.com</a></p>

<p align="center">
  <a href="https://discord.com/channels/647909397477195803/1547377865983660072"><img src="https://img.shields.io/badge/Discord-Join%20the%20Degauss%20channel-5865F2?logo=discord&amp;logoColor=white" alt="Join the Degauss Discord channel"></a>
</p>

---

Degauss plays nice with the standard MiSTer setup, folders and scripts, instead of trying to replace it all.

1. **Blazing-fast browsing** through large collections, with nothing left running while you play.
2. **Your existing MiSTer library, as it is**, including SD, external storage and ZIP games that do not need unpacking.
3. **Web Access** optionally brings your library, artwork, organisation, settings and launches to a phone or computer, with five independent browser views, HTTP or HTTPS, a password and a documented API.
4. **[Discover with AI](#discover-with-ai-create-and-add-an-api-key)**: ask about your installed games, find something similar to a favourite or try an unexpected pick. Browse the answers with artwork and launch straight from MiSTer or the web.
5. **Six built-in views**, with a different view for each system or folder if you want.
6. **Layouts Designer** lets you choose a template, arrange list, artwork and information panels, and save your own named layouts.
7. **Folder Options** save rotation, folder position and game-name display per library or Favourites folder, with optional custom folder images.
8. **Artwork and full game information** from existing files and artwork packs, with a global pack-type default and per-system choices, or Degauss's built-in scrapers.
9. **Libretro Integration** adds an optional, account-free source for game information, screenshots, box art and title screens alongside ScreenScraper.
10. **Themes** with an on-device editor, font choices and custom system images.
11. **Home Editor** lets you reorder Home entries and choose which ones to show or hide.
12. **Custom Folders & Collections** group games, systems and folders your way, keeping filtered searches as reusable collections, with names and custom images.
13. **Made for CRTs and HDMI**, with smoother CRT artwork, screen-alignment controls and a rotatable interface for vertical displays.
14. **Optional HDMI CRT effects** for the interface, including scanlines and shadow masks.
15. **Games Explorer** searches your library, combines filters and follows metadata links, alongside shared favourites, Last Played and random picks.
16. **Play history** remembers the games you launch through Degauss. Filter Explore Games by Played or Unplayed, or save either search as a collection. No account is needed.
17. **Attract Mode** showcases your collection, optionally with artwork alone. Switch systems or launch the pictured game.
18. **Expanded Core Updates** shows installed cores, available updates and What's New, with latest-first sorting and cached browsing while refreshing.
19. **Core choice per system or game**, including installed RetroAchievements, Unstable and Dual SDRAM builds.
20. **Startup and guest controls** offer optional last-game startup with cancellation and PIN-protected kiosk mode.
21. **Fits into MiSTer**: configured controllers work straight away, with a controller tester, optional Degauss-only mappings and a five-second controller hold to return from games. Run installed scripts through MiSTer's native terminal or use Zaparoo Core launches.

Source available, written in Rust and using Slint, and licensed for non-commercial use.

> ### ⭐ Degauss is free, but you can pay in free stars!
>
> If it’s earned a spot on your MiSTer, [give Degauss a star on GitHub](https://github.com/giancarloerra/Degauss) (top right). It’s a little thank-you that helps the next MiSTer owner find it and helps me develop more features for you all, faster!
>
> Feature request or bug report? [Open an issue](../../issues/new/choose).

## Screenshots

Native screens are captured from MiSTer, mainly using the Blue-Yellow GE theme,
with Standard-theme comparisons labelled separately and CRT presentation applied.
The browser captures show Web Access with its optional CRT Image Effect enabled.
The Web Access setup pictures use an example address; open the address shown on
your own MiSTer.

| | | |
|---|---|---|
| <img src="docs/screenshots/1.0.0/01-home.png" alt="Home" height="200"> | <img src="docs/screenshots/1.0.0/02-explore.png" alt="Explore Games" height="200"> | <img src="docs/screenshots/1.0.0/03-explore-filters.png" alt="Explore Filters" height="200"> |
| Home | Explore Games | Explore Filters |
| <img src="docs/screenshots/1.0.0/04-personal-folder.png" alt="Personal Folders" height="200"> | <img src="docs/screenshots/1.0.0/05-home-editor.png" alt="Home Folder Editor" height="200"> | <img src="docs/screenshots/0.7.0/03-handheld.png" alt="Optional Handheld Category" height="200"> |
| Personal Folders | Home Folder Editor | Optional Handheld Category |
| <img src="docs/screenshots/0.6.0/02-details.png" alt="Details View" height="200"> | <img src="docs/screenshots/0.7.0/01-large-artwork.png" alt="Large Artwork Details" height="200"> | <img src="docs/screenshots/0.6.0/03-list.png" alt="List View" height="200"> |
| Details View | Large Artwork Details | List View |
| <img src="docs/screenshots/0.6.0/04-gallery.png" alt="Gallery View" height="200"> | <img src="docs/screenshots/0.6.0/05-multi-list.png" alt="Multi List View" height="200"> | <img src="docs/screenshots/0.6.0/06-carousel.png" alt="Carousel View" height="200"> |
| Gallery View | Multi List View | Carousel View |
| <img src="docs/screenshots/0.6.0/07-tiled.png" alt="Tiled View" height="200"> | <img src="docs/screenshots/1.0.0/06-custom-view.png" alt="Named Custom View" height="200"> | <img src="docs/screenshots/1.0.0/07-custom-view-editor.png" alt="Custom View Editor" height="200"> |
| Tiled View | Named Custom View | Custom View Editor |
| <img src="docs/screenshots/0.8.0/02-core-selection.png" alt="Per-system Core Selection" height="200"> | <img src="docs/screenshots/1.1.0/01-options.png" alt="Extensive Options" height="200"> | <img src="docs/screenshots/0.7.0/02-shortcuts.png" alt="Configurable Hold Shortcuts" height="200"> |
| Per-system Core Selection | Extensive Options | Configurable Hold Shortcuts |
| <img src="docs/screenshots/1.1.2/01-controller-tester.png" alt="Controller Tester" height="200"> | <img src="docs/screenshots/1.1.2/02-controller-mapping.png" alt="Degauss-only Controls" height="200"> | <img src="docs/screenshots/1.1.0/02-appearance.png" alt="Appearance and Startup" height="200"> |
| Controller Tester | Degauss-only Controls | Appearance and Startup |
| <img src="docs/screenshots/1.1.0/03-library.png" alt="Global Artwork Pack Default" height="200"> | <img src="docs/screenshots/0.9.1/02-screen-rotation.png" alt="90° Screen Rotation" height="200"> | <img src="docs/screenshots/1.0.0/09-core-updates.png" alt="Core Updates" height="200"> |
| Global Artwork Pack Default | 90° Screen Rotation | Core Updates |
| <img src="docs/screenshots/0.8.0/05-cores.png" alt="Installed Cores Browser" height="200"> | <img src="docs/screenshots/0.8.0/06-metadata-filters.png" alt="Metadata Filters" height="200"> | <img src="docs/screenshots/0.6.0/13-developer.png" alt="Drawing and Performance Controls" height="200"> |
| Installed Cores Browser | Metadata Filters | Drawing and Performance Controls |
| <img src="docs/screenshots/0.6.0/14-actions.png" alt="Actions for This Place" height="200"> | <img src="docs/screenshots/0.6.0/15-random-favourite.png" alt="Random Game or Random Favourite" height="200"> | <img src="docs/screenshots/1.1.0/04-folder-options.png" alt="Folder Options" height="200"> |
| Actions for This Place | Random Game or Random Favourite | Folder Options |
| <img src="docs/screenshots/0.6.0/17-information.png" alt="Full Game Information" height="200"> | <img src="docs/screenshots/0.6.0/18-index-progress.png" alt="Indexing Progress" height="200"> | <img src="docs/screenshots/0.6.0/34-index-details.png" alt="Indexing Details" height="200"> |
| Full Game Information | Indexing Progress | Indexing Details |
| <img src="docs/screenshots/0.6.0/19-index-complete.png" alt="Indexing Complete" height="200"> | <img src="docs/screenshots/0.6.0/28-artwork-source.png" alt="Automatic, Gamelist or Artwork Pack" height="200"> | <img src="docs/screenshots/0.6.0/36-artwork-pack-location.png" alt="Choose an Installed Artwork Pack" height="200"> |
| Indexing Complete | Automatic, Gamelist or Artwork Pack | Choose an Installed Artwork Pack |
| <img src="docs/screenshots/1.0.0/10-libretro-settings.png" alt="Libretro Scraping" height="200"> | <img src="docs/screenshots/1.0.0/11-libretro-match.png" alt="Libretro Match Selection" height="200"> | <img src="docs/screenshots/0.6.0/20-manual-search.png" alt="Single-game Scraper Controls" height="200"> |
| Libretro Scraping | Libretro Match Selection | Single-game Scraper Controls |
| <img src="docs/screenshots/0.6.0/33-manual-query.png" alt="Enter a Manual Search" height="200"> | <img src="docs/screenshots/0.6.0/24-manual-match.png" alt="Choose the Matching Game: 1944" height="200"> | <img src="docs/screenshots/0.6.0/21-scraper-progress.png" alt="Scraper Preparation" height="200"> |
| Enter a Manual Search | Choose the Matching Game: 1944 | Scraper Preparation |
| <img src="docs/screenshots/0.6.0/35-scraper-complete.png" alt="Single-game Scrape Complete" height="200"> | <img src="docs/screenshots/0.6.0/26-scripts.png" alt="Browse Installed Scripts" height="200"> | <img src="docs/screenshots/0.6.0/27-script-confirmation.png" alt="Confirm Before Running" height="200"> |
| Single-game Scrape Complete | Browse Installed Scripts | Confirm Before Running |
| <img src="docs/screenshots/0.6.0/32-standard-details.png" alt="Standard Theme: Details" height="200"> | <img src="docs/screenshots/0.4.0/07-custom-theme.png" alt="Custom Theme" height="200"> | <img src="docs/screenshots/0.4.0/08-amber-theme.png" alt="Amber Theme" height="200"> |
| Standard Theme: Details | Custom Theme | Amber Theme |
| <img src="docs/screenshots/0.4.0/09-blue-orange-theme.png" alt="Blue-Orange Theme" height="200"> | <img src="docs/screenshots/0.4.0/10-mono-theme.png" alt="Mono Theme" height="200"> | <img src="docs/screenshots/0.4.0/11-green-mono-theme.png" alt="Green Mono Theme" height="200"> |
| Blue-Orange Theme | Mono Theme | Green Mono Theme |
| <img src="docs/screenshots/0.4.0/12-modern-theme.png" alt="Modern Theme" height="200"> | <img src="docs/screenshots/0.4.0/13-neon-theme.png" alt="Neon Theme" height="200"> | <img src="docs/screenshots/0.4.0/16-theme-editor.png" alt="Theme Editor" height="200"> |
| Modern Theme | Neon Theme | Theme Editor |
| <img src="docs/screenshots/0.4.0/17-category-system-image-picker.png" alt="Category &amp; System Image Picker" height="200"> | <img src="docs/screenshots/0.4.0/18-saved-custom-theme.png" alt="A Saved Custom Theme" height="200"> | <img src="docs/screenshots/0.9.0/01-attract-mode.png" alt="Attract Mode" height="200"> |
| Category & System Image Picker | A Saved Custom Theme | Attract Mode |
| <img src="docs/screenshots/0.9.1/01-video-effects.png" alt="Video Effects" height="200"> | <img src="docs/screenshots/1.1.0/05-kiosk-unlock.png" alt="PIN-protected Kiosk Mode" height="200"> | <img src="docs/screenshots/1.2.0/01-web-access.png" alt="Web Access Options" height="200"> |
| Video Effects | PIN-protected Kiosk Mode | Web Access Options |
| <img src="docs/screenshots/1.2.0/02-web-qr.png" alt="Web Address and QR Code" height="200"> | <img src="docs/screenshots/1.2.0/03-web-explore.jpg" alt="Web Games Explorer" height="200"> | <img src="docs/screenshots/1.2.0/04-web-details.jpg" alt="Web Details View" height="200"> |
| Web Address and QR Code | Web Games Explorer | Web Details View |
| <img src="docs/screenshots/1.2.0/05-web-gallery.jpg" alt="Web Gallery View" height="200"> | <img src="docs/screenshots/1.2.0/06-web-carousel.jpg" alt="Web Carousel View" height="200"> | <img src="docs/screenshots/1.2.0/07-web-home-editor.jpg" alt="Web Home Editor" height="200"> |
| Web Gallery View | Web Carousel View | Web Home Editor |
| <img src="docs/screenshots/1.2.0/08-web-layouts.jpg" alt="Web Layouts Designer" height="200"> |  |  |
| Web Layouts Designer |  |  |
| <img src="docs/screenshots/1.3.0/01-explore-play-history.png" alt="The Explore Games filter offering All games, Played and Unplayed" height="200"> | <img src="docs/screenshots/1.3.0/02-discover-answer.png" alt="Discover with AI recommendations and game artwork on MiSTer" height="200"> | <img src="docs/screenshots/1.3.0/03-web-discover.jpg" alt="Discover with AI in Web Access" height="200"> |
| Explore Games: Played and Unplayed | Discover with AI on MiSTer | Discover with AI on the web |

## Watch Degauss in action

<p align="center">
  <a href="https://www.youtube.com/watch?v=MVgZk7bK3RY">
    <img src="https://img.youtube.com/vi/MVgZk7bK3RY/maxresdefault.jpg"
         alt="Watch Degauss 1.3 and Discover with AI on MiSTer FPGA" width="640">
  </a>
</p>

[Watch the Degauss 1.3 walkthrough on YouTube](https://www.youtube.com/watch?v=MVgZk7bK3RY).

## Table of contents

- [Using it](#using-it)
  - [Explore Games and saved collections](#explore-games-and-saved-collections)
  - [Discover with AI: create and add an API key](#discover-with-ai-create-and-add-an-api-key)
  - [Personal Home](#personal-home)
  - [Running MiSTer scripts](#running-mister-scripts)
  - [Browsing core updates](#browsing-core-updates)
- [Why Degauss](#why-degauss)
- [Installing](#installing)
  - [Installing through Update All (recommended)](#installing-through-update-all-recommended)
  - [Installing through Downloader](#installing-through-downloader)
  - [Installing manually](#installing-manually)
  - [Upgrading from an earlier release](#upgrading-from-an-earlier-release)
  - [Returning to Degauss from a running core](#returning-to-degauss-from-a-running-core)
  - [Optional: starting Degauss from the stock menu on-demand](#optional-starting-degauss-from-the-stock-menu-on-demand)
  - [Using Zaparoo Core with Degauss](#using-zaparoo-core-with-degauss)
  - [External storage support](#external-storage-support)
- [Views](#views)
- [Settings](#settings)
  - [Web Access](#web-access)
  - [Manual configuration overrides](#manual-configuration-overrides)
  - [Themes and colours](#themes-and-colours)
    - [Editing a theme on-device](#editing-a-theme-on-device)
    - [Proposing a theme for an official release](#proposing-a-theme-for-an-official-release)
- [Artwork and metadata](#artwork-and-metadata)
  - [Using MiSTer Game Artwork Databases](#using-mister-game-artwork-databases)
  - [Scraping with ScreenScraper](#scraping-with-screenscraper)
  - [Scraping with Libretro](#scraping-with-libretro)
  - [Where the gamelist goes](#where-the-gamelist-goes)
  - [System and category images](#system-and-category-images)
- [Tips](#tips)
  - [Making the gamelists](#making-the-gamelists)
  - [Working with an agent](#working-with-an-agent)
    - [The one thing that catches everyone](#the-one-thing-that-catches-everyone)
    - [After any change](#after-any-change)
  - [Keeping the card in order (additional bonus!)](#keeping-the-card-in-order-additional-bonus)
- [Troubleshooting and FAQ](#troubleshooting-and-faq)
  - [Why does a core appear in MiSTer's menu but not in Degauss?](#why-does-a-core-appear-in-misters-menu-but-not-in-degauss)
  - [Can I update the list of supported systems between releases?](#can-i-update-the-list-of-supported-systems-between-releases)
  - [How can I rebuild just one system instead of the whole library?](#how-can-i-rebuild-just-one-system-instead-of-the-whole-library)
  - [Can I put a system in a different Home folder?](#can-i-put-a-system-in-a-different-home-folder)
  - [What is the difference between a collection and a personal folder?](#what-is-the-difference-between-a-collection-and-a-personal-folder)
  - [An Artwork Pack assigns the wrong picture to a game. How can I correct it?](#an-artwork-pack-assigns-the-wrong-picture-to-a-game-how-can-i-correct-it)
  - [What MiSTer hardware has Degauss been reported working on?](#what-mister-hardware-has-degauss-been-reported-working-on)
  - [Can an AI coding agent maintain my MiSTer after Update All?](#can-an-ai-coding-agent-maintain-my-mister-after-update-all)
  - [How do I install an Artwork Pack and select it in Degauss?](#how-do-i-install-an-artwork-pack-and-select-it-in-degauss)
  - [I installed an Artwork Pack, but its artwork is not showing](#i-installed-an-artwork-pack-but-its-artwork-is-not-showing)
  - [Degauss stays on “Starting Degauss frontend...”](#degauss-stays-on-starting-degauss-frontend)
  - [Why does Update All warn that Degauss replaces MiSTer firmware with a fork?](#why-does-update-all-warn-that-degauss-replaces-mister-firmware-with-a-fork)
  - [How do I install Degauss on an SS1 currently using Console Mode?](#how-do-i-install-degauss-on-an-ss1-currently-using-console-mode)
  - [Degauss appears over HDMI but not on an analog CRT](#degauss-appears-over-hdmi-but-not-on-an-analog-crt)
  - [Coloured vertical stripes appear over S-Video or composite](#coloured-vertical-stripes-appear-over-s-video-or-composite)
  - [Update All enabled Degauss, but its files are missing](#update-all-enabled-degauss-but-its-files-are-missing)
  - [Can Degauss reuse artwork from Zaparoo Frontend or Console Mode?](#can-degauss-reuse-artwork-from-zaparoo-frontend-or-console-mode)
  - [My problem is not listed here](#my-problem-is-not-listed-here)
- [The command line (CLI)](#the-command-line-cli)
  - [Checking a card](#checking-a-card)
  - [Seeing it without the screen](#seeing-it-without-the-screen)
  - [Measuring it](#measuring-it)
- [Building it yourself](#building-it-yourself)
- [Licence](#licence)

## Using it

| Control | Does |
|---|---|
| **up / down** | move through lists |
| **left / right** | scroll speed, 0.5x to 12x, or what **Left and Right Behaviour** says: letter jumps, page jumps, or plain movement. Inside an Options page, left chooses the previous ordered value and right chooses the next; either direction toggles two-choice values |
| **A** (enter) | open a folder, launch a game; in Options, choose the next value or run an action |
| **B** (escape) | back, out of the folder |
| **X** (tab) | **Actions** for the current selection and location: Game Information, random game, random favourite, keep a favourite in Main Favourites or in a folder, drop a favourite, rename or remove an empty Favourites folder, jump to letter, search or filter games, hide a row, rebuild this system, change view, etc. |
| **Y** (space) | **Menu**: Options, Help, About, Exit to MiSTer. Scripts and optional Attract Mode are on Home |

**Menu → About** shows the MiSTer’s current local IPv4 address even when Web
Access is off. Reopen About after changing networks to refresh the address.

**Controller mappings:** MiSTer's mapping remains the default, including its
**Menu: OK** and **Menu: Back** assignments. **Options → Navigation → Controllers**
lists connected controllers and offers **Test Controller** without changing any
mapping. The tester shows raw buttons, D-pad, sticks and triggers where present,
alongside the latest translated Degauss action from any controller. Actions being tested do not navigate or launch
anything. Hold the displayed Back control for two seconds to leave, or press
Escape on an ordinary keyboard. Ordinary keyboard arrows scroll the tester's rows.

Choose **Remap Degauss Controls** to assign directions, Select, Back, Actions,
Menu and page controls for Degauss only. Let sticks and triggers rest before
selecting a row, then press and release a
button or move an axis. Setting a row replaces its controls. Holding that control
for two seconds cancels capture; ordinary keyboard Escape also cancels. **X Clear**
unassigns an optional action. Directions,
Select and Back are required; conflicting assignments must be corrected before
**Save Degauss Mapping** applies and saves the changes. Back cancels the editor.
The first custom mapping starts as a complete copy of MiSTer's current controls,
including its D-pad, mouse-navigation and stick alternatives. Once saved, its controls and labels
are independent of later MiSTer mapping changes. If a new controller has not been
used yet, press a control first so MiSTer loads the initial mapping. The raw
tester and previously saved Degauss mappings do not need that first press.
If devices change during editing, return to the refreshed controller
list and select the controller again; unsaved edits are not applied.

**Use MiSTer Mapping** restores inherited controls without deleting the saved
Degauss mapping; **Use Saved Degauss Mapping** enables it again. These settings
live in Degauss's `settings.toml`, not MiSTer's controller files. They use the
same controller identity as MiSTer's mapping: identical controllers sharing a
MiSTer identity also share this profile, while input numbers distinguish the
connected instances in the tester. MiSTer's unique-controller configuration
continues to determine separate mapping identities.

For a keyboard configured as a MiSTer joystick, custom mode uses only the saved
controller bindings. MiSTer mode also preserves unmapped keyboard keys while
browsing without duplicating mapped controls. During testing and capture, these
controller keys remain isolated from keyboard shortcuts; ordinary keyboards are
unchanged. If a saved mapping cannot be applied, the error is
shown and the saved mapping is retained. Correct the cause and choose **Use
Saved Degauss Mapping** to retry.

The matching Degauss Main is required for the tester and custom mappings.
Native OSD controls, scripts, game controls, ordinary keyboard input and the configured
keyboard/controller return-to-Degauss shortcuts are unchanged. On-screen hints
use the active controller's effective assignments, including non-face buttons.

**Options → Shortcuts** can assign an optional one-second hold to A, B, X or Y.
A short press keeps the button's normal action. An available hold runs once and
does not also run the short action when released. If the assigned action is not
available at the current browse location, the normal action remains immediate.

**Actions** groups the available controls into **Game**, **Find**, **Library**
and **Appearance**. Groups without applicable actions are omitted. **A** opens
a group; **B** returns to the group list, then to browsing. Each selected
control has an explanation below the list. Home keeps its flat Actions menu
for personal folders, editing, images and views. Explore has its own search,
filter and collection actions.

**Game Information** scrolls automatically until a read or page control is used.
Manual scrolling keeps the reading position for that visit, including at the
bottom. Close and reopen Game Information to restore automatic reading.

**Game** contains Game Information, separate **Random Game** and **Random
Favourite** actions, and adding/removing favourites. Adding one opens a
chooser that lists **Main Favourites** (the `_@Favorites` folder itself)
first, then the folders already inside it, then **New folder...**. Choosing
Main Favourites writes the `.mgl`, or the link for a core file, directly
under `_@Favorites`; no folder of that name is made, and a folder somebody
has really called Main Favourites is listed after it as a folder of its own.
If another favourite already uses the filename, the naming keyboard lets you
choose an unused name. **Save** keeps the same game or core and its file extension;
**Cancel** or **B** leaves both favourites unchanged. The chosen name is the
favourite's filename, not a change to the game's metadata title.
When a real folder is selected in the Favourites shelf, the same Game group
also offers **Rename Favourite Folder** and **Delete Favourite Folder**.
Rename keeps everything inside and never overwrites another entry. Delete
names the folder in its confirmation and works only when it is empty; it never
removes contained favourites, nested folders, hidden entries or other files.
If empty folders are hidden, turn on **Options → Library → Show Systems with No
Games** to make the folder selectable for deletion.
On a card that had no `_@Favorites` when Degauss started, the first
favourite makes it, but the Favourites shelf is only listed after **Rebuild
All System Lists**. Both random choices use the currently open folder and
**Random Game Behaviour**. **Find** contains jump, search, metadata filters and hiding
controls; **Library** contains scraping, core choice, data source and
rebuilding; **Appearance** contains view and image controls.

When Degauss creates an Arcade favourite, it also prepares MiSTer's native menu
link if the Favorites script has not already done so. New favourite folder names
start with `_`: keep it to show the folder in both Degauss and MiSTer's native
OSD, or remove it with **X** to make the folder Degauss-only. The naming grid
starts with lowercase letters; **Y** cycles through lowercase, uppercase and
symbols, **SP** enters a space and **Clear** clears the complete name. Existing
folders remain unchanged unless their Rename action is explicitly used.

With a physical keyboard connected, type directly into native search fields
and other on-screen text keyboards, such as a folder name. Use **Backspace**
to delete the last character. The field accepts the same characters as its
on-screen keyboard, using the Linux console’s printable key bindings. Hold
Shift or AltGr on that keyboard for alternate characters. The numeric
keypad enters digits when Num Lock is active; Degauss text fields
do not enter terminal escape sequences. Arrows and Enter
still select on-screen keys, and the gamepad controls work as before.

A gamepad needs no extra setup and browsing and settings need no keyboard. While Degauss
owns the screen, MiSTer sends the d-pad as arrows and the mapped menu controls as
Enter, Escape, Space and Tab. One physical press counts once even when a
controller or the input stack delivers it as two press and release pairs
within 40 ms; held scrolling and deliberate repeated taps are not affected.
**Options → Navigation → Swap A and B / Swap X and Y** can independently swap
the controller actions inside Degauss. Keyboard controls, MiSTer's controller
mapping and launched games remain unchanged. On-screen control hints follow
the selected swaps. Hold rows name the effective physical controls before those
swaps; their existing saved shortcut assignments are preserved when remapping.

### Explore Games and saved collections

In **Explore Games → X Actions → Filter Games → Play history**, choose **All
games**, **Played** or **Unplayed**. In Web Access the same choices are under
**Explore Games → Filters → Play history**. Save the search as a collection:
as you play, games enter a Played collection and leave an Unplayed one.
Degauss stores one local mark per game, even when Last Played is off. No
account or internet connection is needed for these filters.

**Players** filters by the size of your group, in Explore Games and in library
folders. Choose **4** when there are four of you (including games marked
`1-4` or `2-4`), or **4+** for games that can take
four or more. A `1-3` game matches neither. Original metadata labels such as
`1-4` are also still selectable as exact labels, including in saved collections.
Web Access uses the same rules.

**Explore Games** on Home browses the visible games in already indexed systems.
It does not scan ROM folders, prepare an Artwork Pack or contact a game service.
Unavailable or unindexed sources are reported; **Actions → Indexed Coverage**
shows the complete report. Rebuild an affected system through its ordinary
Library actions before reopening Explore if it has not yet been indexed.
Games missing since indexing are skipped with a warning; healthy entries remain
available, and Indexed Coverage lists the missing paths.

Explore Games and Discover with AI share one list on MiSTer and Web Access.
Whichever you open first prepares it from your existing system indexes and
saves it on the card. After restarting Degauss, the next visit reuses the
saved list. Rebuilding a system or changing which games are visible makes
Degauss refresh the list when you next use it; Home does not wait for this.
Playing a game updates its Played mark without rebuilding the list.
When reusing the list, Degauss checks its indexed MGL shortcuts because editing
a shortcut can change which entries are duplicates. This does not read ROMs or
unpack ZIPs.
When reopening saved Artwork Pack results, Degauss checks that they match the
prepared Pack metadata it is loading. It does not reopen the artwork images to
make this check.
If you go back to an older Degauss or restore system indexes by hand, files
replaced with the same size and timestamp can look unchanged. In that case,
rebuild the affected system list once in Degauss 1.3.1.
If Degauss cannot read the marker that tracks index changes, it ignores the
saved search list and reads the system indexes instead. If the marker is
unreadable or the list cannot be saved (for example, the card is full or
read-only), Degauss reports the reason. Opening Explore or Discover again
retries without a restart.
If the saved list itself is damaged, rebuild one system list to replace it. A
full library rebuild is not needed.

Combine title search, category, system, decade and the existing six metadata
fields. Filters combine together; each value's count respects the other chosen
filters. **Unknown** selects games without that field. Identically named games
retain their owning systems and exact launch targets. Existing views, artwork,
Game Information, favourites and core choices remain available.

**Actions → Save Collection** saves the current criteria under a name.
**Saved Collections** opens, renames or deletes those saved searches without
copying games. To edit a collection, open it there or from a Home shortcut,
change the search or filters, then choose **Actions → Update Collection**.
Its name and Home shortcuts stay the same. Back without updating leaves the
saved criteria unchanged, and **Save Collection** creates a separate collection.
**More by Developer**, **More by Publisher** and **Same Genre** start a
cross-system search using the selected game's existing metadata.
Back returns to the previous query or originating browser location. Returning
from a game restores the query and selection; a fresh start begins unfiltered.
Explore Games is **Off** by default. Enable **Options → Library → Show Explore
Games**, or show it in **Edit Home** and save. Its default position is after
Last Played. Entries with the same full name and launch identity within a
system appear once, even in different folders. Different variant filenames or
core choices remain separate and include their filename when their displayed
titles would otherwise be identical. Explore does not read ROM contents to
compare copies.

### Personal Home

**Actions → Add to Home** saves an exact shortcut to a game, system, library
folder, saved collection, installed core, script or Home category/action.
Choose Home, an existing personal folder or **New Personal Folder**.
The shortcut is saved and appears immediately, without opening Edit Home.
Removing a shortcut is also immediate. This does not copy games or change
MiSTer Favourites.

On Home, **Actions → Edit Home** lists standard and personal rows, including
hidden ones. Select a row to move it up/down or hide/show it on Home.
Inside a personal folder this is **Edit Home Folder**. Moving or hiding a row
returns to the entries list with that row selected and its status updated.
Personal entries can also be renamed, moved to another personal folder or
removed. Folders can contain mixed shortcuts and other personal folders,
up to three folder levels, and use images chosen from the existing logos
folder. **Save Changes** keeps ordering, visibility and other draft edits;
**Cancel Changes** discards those edits. Additions and removals are immediate.

Existing Library visibility switches remain authoritative. Missing or hidden
targets stay saved and visibly unavailable; they are not redirected to a
different game. Removing a personal folder removes only its organisation.
Back from an opened target and return after play restore its originating
personal-folder entry. **Start Folder** continues to use the existing category
identity, independently of Home ordering.

### Running MiSTer scripts

With the current Degauss Main, Degauss finishes and Main launches the selected
script through the same native Scripts terminal and launch path as MiSTer's
OSD, with Degauss's display ownership and video effects released first. No
Degauss-specific script resolution is assigned. Degauss's own display state is
restored before the frontend reopens. The configured video modes, working
directory, script arguments and key-to-return behaviour are preserved; no INI
changes or reboot are needed for the handover.

Open **Scripts** from the main browser to browse the installed scripts and their subfolders.
The browser starts at `Scripts` under the configured `menu_root`, normally
`/media/fat/Scripts`. It lists `.sh` files, with folders first. Hidden files
and folders, and Degauss's own `degauss.sh`, are excluded.

Executable `.sh` files run directly, including compiled MiSTer utilities and
scripts with their own interpreter. Non-executable shell scripts run with Bash.

**A** opens a folder or asks for confirmation before running a script.
**B** goes to its parent folder, or returns to Home at the Scripts root.
Choose **A Run** to execute the selected script or **B Cancel** to leave it
untouched. Only run scripts you trust: they retain their normal access to the
card and may require a keyboard or other interaction.

Degauss exits before the script runs, restoring its terminal rather than
remaining behind it. After completion, failure, or interruption with Ctrl-C,
the terminal keeps the result visible and asks for a key to return. Degauss
then reopens at the same Scripts folder and selection. A script that reboots
or shuts down MiSTer keeps that behaviour.

If a script reloads MiSTer's menu before returning, the new launcher restores
the same script selection. A later Menu reload, after Degauss has already
returned, uses the normal startup screen. Neither path starts a second
frontend. Scripts that load a game core keep that core on screen.

Scripts launched from Degauss receive `LAUNCH_ORIGIN_ID=degauss` while they
run, so they can identify the launcher without inspecting the MiSTer setup.

**Options → Library → Show Scripts Folder** is On by default. Switching it Off
hides the Home entry without changing any script files; the choice is saved
with the other Options settings. Missing or unreadable script folders and
scripts report their underlying error.

### Automatically launching physical discs

**Options → Library → Auto-run Physical Discs** is Off by default. When enabled,
inserting a supported disc launches it through an installed
`MiSTer_Physical-CD` or `MiSTer-disc` provider. PlayStation, Saturn, Mega CD,
PC Engine CD, Neo Geo CD, 3DO, CD-i, MD+ and SNES MSU-1 media are recognised.

Enabling this option does not install physical-disc support. Automatic launch
requires Degauss's bundled `MiSTer_Degauss` Main; script-only use with stock
MiSTer Main does not provide it.

#### Physical-disc setup

1. Keep `main=degauss/MiSTer_Degauss` in the active MiSTer INI's existing
   `[MiSTer]` section, as in the recommended Degauss installation.
2. Install one supported provider, including its executable and MGL launchers:

   - [Physical Disc Support](https://github.com/Anime0t4ku/Main_MiSTer_Physical_Disc#installation):
     `/media/fat/MiSTer_Physical-CD` and `/media/fat/_Physical Disc Cores/`.
     Its documentation covers installation through MiSTer Companion or Update All.
   - [mister-disc](https://github.com/theshaneobrien/mister-disc-drive-support):
     `/media/fat/MiSTer-disc` and `/media/fat/_Disc_Cores/`.
     Use its scoped installation method, not its global Main replacement.

   The corresponding cores and their usual BIOS files must also be installed.
3. Back up the active MiSTer INI, then add or update the section for the
   installed provider. For Physical Disc Support:

   ```ini
   [A0CD-*]
   main=MiSTer_Physical-CD
   ```

   For mister-disc instead:

   ```ini
   [CD-*]
   main=MiSTer-disc
   ```

   Do not add a duplicate section or remove unrelated settings. Keep these
   entries in each INI profile used with physical discs. They select the
   provider's Main only for its physical-disc launchers, leaving Degauss as
   the menu. **Do not change the global or `[Menu]` Main to the provider's
   executable to enable its own menu auto-detection.** Degauss handles that
   detection itself.
4. Confirm that the appropriate MGL in the provider's folder plays the disc
   when selected manually from MiSTer's menu, then enable
   **Options → Library → Auto-run Physical Discs** in Degauss.

Degauss identifies the disc and launches the provider's MGL. The INI section
then selects the provider's Main, which supplies physical-disc playback for
that core. Installing the binary without the INI routing is not sufficient.
If both providers are installed, Degauss prefers a matching Physical Disc
Support launcher when one is available.

**MD+ and SNES MSU-1 require the Physical Disc Support provider in Degauss's
current integration.** These are specially prepared data discs, not ordinary
Mega CD or SNES cartridges. MD+ automatic identification looks for matching
`.md` and `.cue` filenames in the disc's root; SNES MSU-1 identification looks
for a `.sfc` or `.smc` file there. Follow the provider's
[disc-burning guide](https://github.com/Anime0t4ku/Main_MiSTer_Physical_Disc#burning-snes-msu-1--mega-drive--genesis-md-cds).

Degauss uses the provider's existing MGL and the same launch handoff as any
other game. A disc is handled once and is not launched again until it has been
ejected. Unknown and audio-only discs are ignored. If the matching provider or
launcher is missing, Degauss reports that instead of changing the disc or the
MiSTer installation.

### Browsing core updates

Looking for a missing system in your game library? [Update the system
catalogue](#can-i-update-the-list-of-supported-systems-between-releases).
**Core Updates** lists FPGA cores, not the definitions Degauss uses to find games.

**Options → Library → Show Core Updates** adds an optional shelf to the home
screen. It is Off by default. Degauss reads the same databases and filters that
are configured for MiSTer's Downloader in `downloader.ini`, `downloader/*.ini`
and `downloader_*.ini`.

**All Cores** is the initial view, sorted by the latest build date first.
**X Actions → Sort by Name** changes the order; **Sort by Latest Updated**
restores it. **What's New** compares listings with the previous complete check.
**X Actions → Updates Available** shows
installed cores with a newer configured build, and **All Cores** shows the
complete list. In All Cores, every installed core remains visible, including one that has no configured
database source. An uninstalled core appears only when one of this MiSTer's
configured databases selects it, so it is content the next Downloader run can
provide. Degauss does not classify databases as official or unofficial and
does not download, install or execute a remote core. It reads only their
database manifests and the archive summaries needed to find core files.

Each row shows the core type, configured source and local state. Dated core
filenames are compared by build date; undated cores are checked by the MD5
recorded in the database. **X Actions** provides title search,
jump-to-letter, **Filter Core Updates** by type and source, **Refresh** and a
short explanation of the data source. These temporary filters clear when the
shelf is left.

In Details view, the final line shows how many games use the selected core.
**Game Information** lists their titles. When matching game artwork is
available from that system's selected Gamelist or Artwork Pack, the preview
cycles through the images once per second. Game data is read on demand for the
selected core and then reused; Core Updates does not preload another copy of
the library.

Opening uses compatible saved results and rechecks installed cores without
forcing a download. **Refresh** reads the configured databases again while
saved rows remain browsable; **Cancel Refresh** stops
the background check without leaving the saved rows. No check runs while this
browser is unopened. If one source times out or returns unusable data, Degauss
shows the results from the others and names the skipped source at the end;
partial results are not saved as a complete catalogue. If none can be read,
the last valid saved result remains available. **B** cancels and returns Home. A
first-use failure shows a concise cause, while `/tmp/degauss.log` keeps the
technical detail.

What's New compares exact configured listings with the last complete check
you viewed. On the first visit it explains that there is no previous history
and shows current information without marking everything new. Leaving after
a complete fresh check has appeared saves one baseline for the whole catalogue,
including rows hidden by temporary filters. Changes stay visible throughout
that visit, including after Refresh. Cached, partial, failed and cancelled
checks never advance history. New source/filter/precedence settings establish
a comparison for the affected sources without treating their entire contents
as newly released. A changed dated filename is labelled **New or changed
listing**, not a claim that the core has just debuted. Known dates are build
dates, and **Game Information** includes the actual checked time.

The small `cache/core-updates-seen.json` history file is separate from the
existing core catalogue cache. If damaged, What's New explains the failure;
All Cores remains usable. Repairing or removing that history file starts a new
comparison without changing installed cores or the library.

## Why Degauss

- **Three pillars.** Performance (for large libraries and images), Simplicity (vs overengineering), Adherence to the MiSTer way (standards, scripts, folders).
- **Fast.** 0.47 s from launch to first frame. 0.57 s to open a folder of
  12,605 games.
- **Artwork instant browsing.** Artwork is read straight from the card as
  you scroll, with nothing pre-generated. After the selection settles, Degauss
  prepares upcoming images in memory one at a time, spaced 250 ms apart and
  bounded by the existing cache; scrolling through cached images keeps
  preparation moving in that direction. Gallery reduces visible
  images to its cell size in memory only. Nothing is written beside the artwork.
- **Nothing resident.** No service, no daemon, no port, no background
  process, nothing at boot. One program, running only while you are
  looking at it.
- **Self-contained.** One program, with no runtime, toolkit or library to
  install beside it, and small footprint while it runs. Optional online
  features use the `curl` command already included in a normal MiSTer installation.
  The index Degauss builds
  costs about 300 bytes a game, so it stays in the low megabytes for an
  ordinary collection and is the only thing that grows with the size of
  yours.
- **CRT-optimised.** 352×240 with 1:1 pixel mapping to a 15 kHz analog output.
  Overscan margins and screen position are settings. Larger
  framebuffers are laid out from their own size, so HDMI works too. The complete
  interface can rotate 90° clockwise or counterclockwise for a vertical display.
- **The card is the truth.** Reorganise, rename or move files with any
  tool and the browser follows: nothing has to be re-imported or re-tagged.
  The index it keeps is only a copy of what the card already says, and
  **Options → Library → Rebuild All System Lists** updates all systems after an update,
  and **Actions → Library → Rebuild This System List** does one system alone.
- **Full metadata.** Read the complete description and available publisher,
  developer, release date, players, language and genre in Game Information,
  from the system's selected Gamelist or Artwork Pack source.
- **Favourites are MiSTer's favourites**, written directly into
  `_@Favorites` or into one of its folders, in MiSTer's own format. One made
  here works in the stock menu; one made
  anywhere else appears here: the stock script's absolute paths, the
  root-relative paths Degauss writes, and hand-written paths relative to
  the core's games folder are all read the way MiSTer Main reads them. A
  favourite any of whose files sits in two of its system's folders at once
  is kept, reported in `/tmp/degauss.log` and Game Information, and
  refused at launch with the same line, rather than pointed at one of them
  by folder order.
- **Awkward systems handled** without hassle: AmigaVision and its standalone
  Amiga CD32 package, DOS,
  Neo Geo, Arcade, X68000, and cores that are several machines.

Measured on the DE10-Nano's own hardware, with a large multi-system
collection indexed.

## Installing

### Installing through Update All (recommended)

Degauss is available directly in the official
[Update All](https://github.com/theypsilon/Update_All_MiSTer) settings. To
install it and keep it updated:

1. Run **Scripts → update_all** on MiSTer.
2. Press **up** during the opening countdown to enter Settings.
3. Open **Frontends**.
4. Select **Degauss** so it shows **On**.
5. If Update All offers its optional Game Artwork DBs, choose the ones you want
   or select **No**.
6. Return to the main Settings screen, choose **SAVE**, then **EXIT and RUN
   UPDATE ALL**.

<p align="center">
  <img src="docs/screenshots/install/update-all-settings-frontends.png" alt="Update All Settings with Frontends highlighted" width="720">
</p>

<p align="center"><em>Open Frontends in Update All Settings.</em></p>

<p align="center">
  <img src="docs/screenshots/install/update-all-degauss.png" alt="Update All Frontends menu with Degauss enabled" width="720">
</p>

<p align="center"><em>Select Degauss so it shows On.</em></p>

Update All downloads the Degauss files, sets
`main=degauss/MiSTer_Degauss` in `MiSTer.ini`, and keeps the installation
current on later runs. MiSTer can use only one `main=` frontend, so selecting
Degauss switches any other frontend off.

Using an SS1 with Console Mode? Follow the
[SS1 installation steps](#how-do-i-install-degauss-on-an-ss1-currently-using-console-mode)
before rebooting so Degauss uses the **Main** INI profile.

To remove an installation managed by Update All, return to **Settings →
Frontends**, highlight **Degauss**, and choose **Uninstall**.

### Installing through Downloader

If you use MiSTer's Downloader without Update All, add these lines to the
bottom of `/media/fat/downloader.ini`:

```ini
[degauss]
db_url = 'https://github.com/giancarloerra/Degauss/releases/latest/download/degauss.json.zip'
```

Then run `downloader` as usual. Both binaries and the files beside them come
down and stay updated. Add this line to the `[MiSTer]` section of
`/media/fat/MiSTer.ini` once:

```ini
main=degauss/MiSTer_Degauss
```

### Installing manually

Download the archive from the
[latest release](../../releases/latest) and copy its contents onto the card,
so the files land here:

```
/media/fat/degauss/MiSTer_Degauss
/media/fat/degauss/menu.rbf
/media/fat/degauss/Degauss_Menu.SOURCE.txt
/media/fat/Scripts/degauss.sh
/media/fat/Scripts/.config/degauss/degauss
/media/fat/Scripts/.config/degauss/degauss.toml
/media/fat/Scripts/.config/degauss/systems.toml
/media/fat/Scripts/.config/degauss/logos/
/media/fat/Scripts/.config/degauss/themes/
```

Then add one line to the `[MiSTer]` section of `/media/fat/MiSTer.ini`:

```ini
main=degauss/MiSTer_Degauss
```

Reboot. Degauss comes up in place of the stock menu, and leaving a game
returns to it.

To remove Degauss, delete the `main=` line and the files above. If a return
shortcut was configured, also delete
`/media/fat/config/degauss/frontend_shortcut.bin` to remove its saved
assignment. Nothing else on the card is touched.

### Upgrading from an earlier release

You can [update the system catalogue](#can-i-update-the-list-of-supported-systems-between-releases)
between releases to add support for new systems without reinstalling Degauss.

Earlier releases lived in `/media/fat/Scripts/.degauss/`. When updating
over one, `degauss.sh` moves everything into the new folder on its next
start, says `Migrating Degauss data to Scripts/.config/degauss...` on the
console while it does,
and removes the old folder: your settings, resume state and index carry
over, a `degauss.toml`, `systems.toml` or logo you edited stays the
active copy, and any other file you kept in the folder follows the move
untouched. There is nothing to do.

If anything about an install or upgrade looks wrong, the binary can look
itself over:

```bash
/media/fat/Scripts/.config/degauss/degauss --check-install
```

It reports what is present, missing, broken or still waiting in the old
folder, and says ok when there is nothing to say.

### Showing Degauss on an analog CRT

If Degauss 1.3.2 fills only the top half of your CRT, update to 1.3.3 or
later. The fix is in the bundled `degauss/menu.rbf`. Keep your video settings.

Degauss is drawn through MiSTer's Linux framebuffer. Seeing the native OSD on
an analog CRT does not by itself mean that the framebuffer is routed there. If
Degauss appears over HDMI while the CRT shows MiSTer's `vga_scaler` message,
use the native analog route below with Degauss's bundled Main and Menu.

#### CRT and HDMI at the same time

This example shows the same Degauss interface on both displays. HDMI scales up
the CRT image to 1080p60; it does not render a separate interface.

**This requires Degauss's bundled Main and Menu, not the stock-Main script-only
setup.** Back up the active MiSTer INI and first confirm that its existing
`[MiSTer]` section selects Degauss Main:

```ini
main=degauss/MiSTer_Degauss
```

Keep this selection in every INI profile used with Degauss, including SS1's
alternate video profiles. Update All only updates `/media/fat/MiSTer.ini`.
Then update these entries in the active INI's existing `[Menu]` section.
Replace the previous `[Menu]` `video_mode` line rather than adding another one:

```ini
[Menu]
fb_terminal=1
direct_video=0
vga_scaler=0
degauss_native_analog=1
degauss_crt_only=0
video_mode=8
```

Keep the other settings and do not create a second `[Menu]` section. For a
different HDMI mode, replace `8` with the mode supported by that display.

The `[Menu]` section applies these settings to Degauss without changing the
video configuration used by game cores. With Degauss's bundled Menu core,
`degauss_native_analog=1` sends the framebuffer to analog at native 15 kHz
while HDMI keeps its configured `video_mode`. It is off by default, so existing
HDMI-only and shared-scaler setups do not change.

#### HDMI only

With a normal HDMI connection, use the following in the active `[Menu]` block.
Degauss appears over HDMI at 1080p60; the CRT does not show the Degauss
interface. Change `video_mode` if your HDMI display needs a different mode.

```ini
[Menu]
fb_terminal=1
direct_video=0
vga_scaler=0
degauss_native_analog=0
degauss_crt_only=0
video_mode=8
```

#### CRT only

Use a separate working analog CRT connection with Degauss's bundled Main and
Menu. This uses native CRT timing and switches off HDMI only while Degauss owns
the display. HDMI returns to its usual behaviour when you exit or launch a game
or script. This works with either bundled Main choice.

```ini
[Menu]
fb_terminal=1
direct_video=0
vga_scaler=0
degauss_native_analog=1
degauss_crt_only=1
video_mode=8
```

If you already use the shared scaler, keep `vga_scaler=1` and the
known-working CRT `video_mode` instead; just add `degauss_crt_only=1` to that
profile. Leave this setting off with a Direct Video adapter: it needs the HDMI
port to drive the CRT. An invalid route reports an INI error without turning
HDMI off.

#### Optional: keep an existing CRT timing

Start without `degauss_analog_video_mode`. The bundled Menu uses its default
native CRT timing, which may size or position the picture differently from
the previous shared-scaler setup.

To retain a compatible CRT's existing width and position, add this optional
entry in the same `[Menu]` section. Replace the placeholder with the numeric
values from that display's known-working custom CRT `video_mode`, then remove
the leading `#`:

```ini
# degauss_analog_video_mode=<your compatible CRT timing values>
```

Leave `video_mode=8` for HDMI. The optional entry controls only analog timing
and is supported by both bundled Main choices. It requires a progressive
custom timing with nonzero horizontal and vertical sync widths; it does not
accept an HDMI mode number such as `8`.

Some older CRT timings use a zero sync width. They can work with the older
shared-scaler route below, but cannot be copied unchanged into
`degauss_analog_video_mode`. Do not change a timing value at random to
make it accepted. Leave the optional entry out to use the default CRT timing.
An invalid entry reports an INI error; remove it to return to the default.

#### Older shared-scaler setup

To retain the older shared-scaler route, use `vga_scaler=1`. In that mode the
scaler needs a 15 kHz `video_mode` supported by the CRT. A mode already known
to work with MiSTer's Menu on that display is the best choice. If none is
configured, this common MiSTer Menu mode is a reasonable starting point:

```ini
video_mode=640,54,56,106,224,16,0,28,13764
```

That is a custom timing rather than a universal setting, so some displays may
need a different compatible mode. With `vga_scaler=1`, both connected displays
receive the same scaler timing and both must support it. See MiSTer's
[INI settings](https://mister-devel.github.io/MkDocs_MiSTer/advanced/ini/)
for more detail.

The recommended installation also uses Degauss's private
`/media/fat/degauss/menu.rbf` while the frontend is open. This preserves colour
for framebuffer output over an already configured S-Video or composite setup
without replacing MiSTer's `/media/fat/menu.rbf`. The same fix also restores
colour to MiSTer's framebuffer menu wallpapers while this core is active; it is
not limited to Degauss's own interface. The stock-menu on-demand mode does not
use this private core.

Version 1.1.1 also corrects native analog colour when a card's `yc.txt` contains
older Menu clock overrides. Use both Main files supplied with 1.1.1; no change
to `yc.txt`, the settings above or the private Menu core is needed.

### Starting the last game on boot

**Options → Appearance → Start Last Game on Boot** is Off by default. With
Degauss Main installed, enabling it starts the last successfully launched game
after startup storage and library checks finish. A three-second prompt allows
**B Cancel**. Cancellation or a failed launch consumes that boot's attempt.
Returning from a game or script, using the Frontend shortcut, or restarting
Degauss does not start the game again. The current system and per-game core
choices are used. A missing game, core or unreadable history is reported instead
of launching another game. This option records successful game launches even
when Last Played is hidden. Stock-Main on-demand script launches do not auto-start.
Kiosk mode always starts at Home, even when this option is enabled.
With no recorded game, Degauss opens normally without a warning.

### Returning to Degauss from a running core

The recommended installation uses Degauss's `MiSTer_Degauss` Main binary.
While a game core is running, open the OSD and select **System → Frontend**.
Pressing A on **Frontend** keeps the direct route: it closes the current core
and returns to Degauss.

Select **System → Frontend shortcut**, directly below **Frontend**, and press A
to open separate optional **Keyboard** and **Controller** settings. Both default
to **Off**, so an existing installation keeps its input behaviour until configured.

Select **Keyboard** and press A, then press the physical keyboard key to
capture. Press X on the row to disable it. Menu or B cancels capture.

Select **Controller** and capture a button in the same way. Hold it continuously
for **five seconds** to return once, then release before another hold. Ordinary
presses and holds still reach the game immediately; the selected button is not
reserved from the game. Opening the OSD, changing cores or disconnecting the
controller clears an in-progress hold.

A configured shortcut works only while a non-menu core is running, the OSD
is closed and unlocked, and no other framebuffer script owns the screen. The setting is
stored in `/media/fat/config/degauss/frontend_shortcut.bin`. A missing file
means the shortcut is Off. An invalid or unsupported file is identified in the
shortcut screen and can be replaced by selecting **Reset shortcut**. Existing
keyboard assignments remain usable; the new controller choice starts Off.

This screen and shortcut belong to `MiSTer_Degauss`. They are not
available when Degauss is launched on demand from the stock Main binary as
described below.

### Optional: starting Degauss from the stock menu on-demand

The installation above is the recommended way to use Degauss. It opens Degauss automatically on boot, returns to it after leaving a game, and adds a **Frontend** entry to the System menu while a game is running.

If you prefer to keep the stock MiSTer menu as the default, leave the `main=` line as it is in `MiSTer.ini`. You can then start Degauss when wanted by opening the OSD and selecting **Scripts → degauss**.

**Some features may be missing or may not work correctly when using only the script with stock MiSTer Main.** Native CRT output requires the bundled Degauss Main and Menu and is not available in script-only mode with stock Main. For full feature support, use the recommended installation with `main=degauss/MiSTer_Degauss` under `[MiSTer]` in every INI profile used with Degauss. If you encounter a problem in script-only mode, try that setup as the first troubleshooting step.

Script-only use requires MiSTer's framebuffer terminal to be enabled:

```ini
fb_terminal=1
```

It is enabled by default in the standard MiSTer configuration.

Degauss can browse the collection and launch games normally when started this way. However, after leaving a game/core, MiSTer will return to the stock menu instead of reopening Degauss automatically. There's not going to be the Frontend option anymore in the cores menu, and you'll need to re-launch Degauss from the OSD if you want to go back to it.

Doing it in this way, the installed `/media/fat/degauss/MiSTer_Degauss` file is not used.

### Using Zaparoo Core with Degauss

[Zaparoo Core](https://zaparoo.org/docs/platforms/mister/) can run as a separate
background service while Degauss remains the selected frontend in `MiSTer.ini`.
Install and start Core using Zaparoo's MiSTer instructions; its optional
Zaparoo Frontend is not needed.

A valid launch from a Zaparoo reader, App, Web UI or API closes the active
Degauss screen and starts the requested game or core. Returning to Menu opens
Degauss again. Zaparoo's mappings and launch settings apply to Zaparoo
launches; games started inside Degauss keep using Degauss's own launcher.
Degauss does not install or manage Zaparoo Core.

### External storage support

Games on a USB stick, the network share or the CIFS mount are found
without any setup, in the order MiSTer's own loader searches:
`/media/usb0` to `usb5`, then `/media/network`, then `/media/fat/cifs`,
then the card, each under its `games` folder. For each system folder the
first place that has it wins, so a system kept on both the stick and the
card browses from the stick, exactly as the stock menu would load it.
Different folders of one system may resolve in different places. The
files an MGL names by a relative path are looked for in the same order,
under the folder MiSTer Main would use for that core and set name.
When only one configured folder actually contains games for that system,
Degauss opens it directly. The folder chooser appears only when two or more
real locations contribute compatible games.

Degauss checks configured game locations at startup and when opening or
returning to the category or system browser. A previously indexed drive
that arrives later uses its saved lists without rebuilding. New folders or
a newly available higher-priority location prompt **Rebuild affected systems**
or **Not Now**. Only the affected systems are indexed after confirmation.
**Not Now** keeps usable previous sources and their caches unchanged. The offer
can return after browser checks observe the drive disconnected and then
reconnected, or after restarting Degauss. Unplugging and reconnecting entirely
between checks may keep the previous answer. Storage is not continuously monitored
while the browser is idle.

`game_roots` in `degauss-user.toml` controls where to search; an absent optional
root never causes a startup wait. To require a late mount before startup,
add its actual mountpoint to `wait_for_mounts` in that user file:

```toml
# Games are directly mounted here:
wait_for_mounts = ["/media/fat/games"]
```

If the games root is inside a mounted parent, name the parent instead:

```toml
game_roots = ["/media/fat/games", "/media/fat/cifs/games"]
wait_for_mounts = ["/media/fat/cifs"]
```

An existing directory is not enough: the listed path must be mounted. Degauss
starts immediately when every required mountpoint is already mounted; otherwise
it waits up to 180 seconds, then offers **Retry** or continuation with available
local games. The complete library index is not replaced by a partial one.
Installations that relied on the previous automatic wait based on the stock
CIFS script must now explicitly list their required mountpoint. Changes to
game files on an already connected drive still need **Rebuild this system**
or a full rebuild. A layout the defaults do not cover is one `game_roots`
edit in `degauss-user.toml` away. See [Manual configuration overrides](#manual-configuration-overrides).

The first run reads the card and writes an index, about a minute for a
full one of 97k+ games. It reads the ordinary game libraries only: an
installed Artwork Pack is not opened until its system is entered and you say
so. Ordinary folder libraries then reuse their saved lists:
**Options → Library → Rebuild All System Lists** is how you tell Degauss the
card has changed (for example after adding new games). New images and metadata
are read on the fly. A system whose Artwork Pack you chose yourself is
prepared again as part of that rebuild, without a question: the choice is
the consent. A system that said yes to its pack under Automatic is read the
ordinary way, without its pack, and what was prepared for it is left as it
was; the next entry into it asks whether to update the pack data for the
list just read, and **Keep Current** goes on browsing on the previous
mapping. A system that declined its pack, or was never asked, is read the
ordinary way and Rebuild All does not ask it; **Rebuild This System List**
inside that system is what asks again. Automatic Artwork Pack preparation is
described [below](#using-mister-game-artwork-databases).
Adding games to one system does not need the whole card read again:
**X Actions → Library → Rebuild This System List** inside that system reads just its folders.
Running it from a subfolder still rebuilds the complete containing system, not only that subfolder.
A successful rebuild reflects additions and removals. An unreadable folder
reports its error and keeps that system's previous complete list. A malformed
archive, or a member inside one that MiSTer cannot launch, is skipped with a
warning and the rest of the system is published; the rebuild then finishes as
**Finished With Problems**, naming the system, the archive and the reason
(a system prepared from an Artwork Pack names them in its completion message,
as does a change of its game data source), with every skipped member written
to `/tmp/degauss.log`.

Global and single-system rebuilds show a progress dashboard with the active
system and folder, processed systems, folder/game counts and elapsed time.
**A Details** opens the full scrolling text report; **B Overview** returns to the dashboard.
**B Cancel** requests cancellation while the rebuild is active. Progress with
an unknown total is shown without a percentage; it never performs a second
scan just to count the work. Input and repaint stay responsive, and the
screensaver stays off during indexing. Completion, cancellation and errors
keep their report available until **B Back**. These operation controls remain
visible even when Bottom Bar While Browsing is Off.

### ZIP libraries

ZIP archives open as folders, including their internal subfolders, without extracting
the library. Systems that already launch ZIP files as individual games keep that
behaviour. ZIP64 is supported
within the documented bounds. Metadata for a multi-game archive identifies each game
by its full archive/member path; single-game archives retain legacy archive-level
metadata. An archive holding one game with artwork shows that artwork on its row
before it is opened. A damaged archive is skipped whole; a member MiSTer cannot launch (an
inner archive, an encrypted entry or one using an unsupported compression
method, a legacy-encoded or ambiguous name) is skipped on its own while the
other members stay, as is a folder inside an archive that sits deeper than the
folder depth Degauss walks, with everything under it, and each skip is
reported. See [ZIP libraries](docs/zip-libraries.md) for details and launch
limits.
The one exception is a Neo Geo ROM set, described next: a ZIP the Neo Geo
catalogue names is one game and is never opened.

### Neo Geo ROM sets

The Neo Geo core takes three kinds of game, and Degauss lists all three the
way the stock menu does. A `.neo` file and an `.mgl` shortcut are games as
before. A zipped ROM set such as `mslug.zip` and an unzipped one, a folder
such as `mslug/` holding the raw ROM components, are recognised through
`romsets.xml`, the catalogue shipped with the core and placed at the top of
`games/NEOGEO`. A folder carrying its own `romsets.xml` uses that one
instead, exactly as MiSTer Main does; any other folder answers to the
catalogue at the top of the first declared game folder, the one MiSTer Main
treats as the core's home folder. A library declared over more than one
folder (card, USB stick, network share) therefore shares that one catalogue
unless a folder carries its own. This applies to Neo Geo and Neo Geo MVS,
which share the folder and the catalogue.

A ZIP or folder whose name matches a catalogue entry, ignoring case and
including every comma-separated alias the entry lists, is one game. It shows
the catalogue's `altname`; a later alias of a multi-name entry shows as
`Title (alias)`, as Main prints it; an entry with no `altname` keeps the name
on the card. An entry carrying the `hide` attribute is not listed at all, and
a folder holding only hidden sets counts as empty. A folder carrying its own
`romset.xml` is a game titled by that file, whatever the catalogue says. A ZIP
or folder the catalogue does not name keeps the generic behaviour: the ZIP
opens as an archive and the folder as a folder, so organisational folders
stay navigable and a Neo Geo folder can still hold ordinary sub-folders of
`.neo` files.

Nothing inside a set is read to list it. A recognised ZIP is never opened or
extracted, a set folder is never entered, and its components are not counted
or checked: Main validates and loads the selected set at launch, and the MGL
Degauss writes names the complete ZIP or folder path in the same file slot a
`.neo` uses. A favourite made from a set is the ordinary MGL MiSTer's own
favourites script would write, with the absolute set path, so it works from
the stock menu as well for any set the catalogue names. A folder known only
by its own `romset.xml` is the exception: given an absolute path, Main looks
for that file under the card root and, not finding it, falls back to the
catalogue, so such a favourite starts only if the catalogue names the folder
too. A favourite written elsewhere with a bare set name (`mslug` or
`mslug.zip`, no folder) starts the set as well: the MGL is handed to Main
as written, and Main prefixes the core's home folder to a bare path. Degauss
looks such a name up in the system's game folder to mark the favourite on
its row only when one Neo Geo system claims the name; with the shipped
table, where Neo Geo and Neo Geo MVS declare the same folder, the row keeps
no heart for it.
Gamelist entries bind to a set by its path (`./mslug.zip` or `./mslug`),
and an Artwork Pack matches it by set name, an `.mgl` pointing at a set
included.

A catalogue or `romset.xml` that cannot be read, or whose presence cannot
be established, is reported by `--report` and `--audit` as an unreadable
file, in the log, and with the report of the library build or system rebuild
that met it, whether the system uses a Gamelist or an Artwork Pack; each line
of that report names the system, since Neo Geo and Neo Geo MVS share the
folder and a full rebuild meets the file once for each. A folder listed
straight from the card, with no index to report through, says the same line
on screen once. Its scope then holds no recognised sets, so ZIPs and folders
there fall back to archives and folders, while every `.neo` and `.mgl` stays
listed. `--report` also prints the time the catalogues took to read on its
`metadata` line. After
upgrading from a release that listed sets as folders, rebuild the system list
of Neo Geo and of Neo Geo MVS once each (or run one full rebuild) to pick the
sets up: the two keep separate caches even when they share the folder.
Nothing else needs resetting.

### Additional computer and disc libraries

Degauss 1.3.5 adds two libraries and expands two Apple systems. Install the
matching MiSTer cores and update Degauss, including its companion Main files.
The catalogue alone does not provide the new disk handling.

| System | What to put in the game folder |
| --- | --- |
| Nokia N-Gage / QD | MMC card images (`.mmc`, `.img`, `.bin`, `.vhd`) in `games/NGage`. The C: and PMM drives and startup ROMs are not games. [Firmware profiles](https://github.com/MiSTer-devel/NGage_MiSTer/blob/21cc1fa45840eb3191cedd5b925174ea81f286f8/docs/FIRMWARE-PROFILES.md) |
| PC/AT 286 | Put floppies (`.img`, `.ima`, `.vfd`) and IDE disks (`.vhd`) in `games/PCAT-286`. [Set up both the PC/AT and EGA BIOS](https://github.com/MiSTer-devel/PCAT-286_MiSTer/blob/aec63b6275abd45558f191283d34df2b3496f99f/README.md#L66-L90) first. Degauss resets the core after selecting a VHD. For drive B, a second IDE disk or custom BIOS files, use an MGL. In your own MGL, put `<reset delay="1"/>` after the IDE selections. |
| Apple Lisa | ProFile disks and Sony or lower Twiggy floppies in `games/Apple-Lisa` or `games/LISA`. Before mounting an experimental 800K Sony disk, select A8 and the 800K drive in the core and apply the settings. For Twiggy, apply I/O ROM 40 first. [Lisa disk formats](https://github.com/MiSTer-devel/Apple-Lisa_MiSTer/blob/ffbb18a22056543a54e60b53961113c7862a9944/README.md#L44-L94) |
| Apple IIGS | Add SmartPort `.iso` and `.img` files in `games/Apple-IIgs`. Degauss checks the disk layout for `.po`, `.2mg`, `.dsk` and `.woz`. A raw 800 KiB `.po` selects the 3.5-inch drive. For the same image on the first SmartPort drive instead, use an MGL with `type="s" index="0"`. Use an MGL for extra floppy or SmartPort drives on the updated core. Use a different writable disk image for each drive. DiskCopy 4.2 images mount read-only. Standard Main can open a NIB disk as writable, but saves only tracks with exactly 16 valid, distinct sectors. This also applies to NIB data inside 2MG files. RA Main opens these disks read-only. |

Degauss 1.3.3 includes HP 9000 Model 385 and 715/64, Bandai Pippin, DEC AlphaStation 200,
IBM RS/6000 7248 and Power Macintosh 7300. On 1.3.2, [update the system catalogue](#can-i-update-the-list-of-supported-systems-between-releases)
to add these libraries. See the [system tracker](https://github.com/giancarloerra/Degauss/issues/204)
for game folders, supported media and required firmware.

**Power Macintosh 7300:** In 1.3.6, Automatic keeps the 100 MHz core when
installed, including the older `MacPPC7300_OC` build. To use the 70 MHz core,
choose **MacPPC7300 (70 MHz)** under **System Launch Core**.
The [core author recommends 70 MHz if unsure](https://github.com/MiSTer-devel/MacPPC7300_MiSTer/blob/cf287a9306a616cee53ea24ac24bb4d499ad8f47/README.md#L69-L77).
The stock MiSTer menu uses the core name saved in a favourite. If you switch
between the old and new 100 MHz builds, or update the 70 MHz build alongside
the old `MacPPC7300_OC`, re-add the favourite if the stock menu no longer
opens the intended core.
If you chose 70 MHz and plan to go back to Degauss 1.3.5, first set
**System Launch Core** to **Automatic** and any 70 MHz game overrides to
**Use System Setting**. The 1.3.5 catalogue doesn't recognise that choice.

**Sega SC-3000 / SF-7000:** put cartridges (`.sg`, `.sc`, `.bin`, `.rom`,
`.sms`), tapes (`.wav`, `.bit`) and disks (`.sf7`) in `games/SC3000/`.
Use the SC-3000 core from Update All. To open a tape, put your BASIC cartridge
in that folder as `BASIC.rom`; Degauss mounts it before the tape. Type `LOAD`,
then `RUN` when BASIC says it is ready. An explicit MGL can specify a different
cartridge. SF-7000 disks require the core’s `boot0.rom` IPL. The existing
SG-1000 console library is separate. [SC-3000 core instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/796ce7e5f06afab59fab3ff42e8ad37f39dc5f8a/docs/SC3000/README.md)

Version 1.1.3 also adds **Hitachi Basic Master Level 3 / MB-S1**
(`games/BasicMasterL3`) and **Sharp MZ-2500 / MZ-2520**
(`games/SharpMZ2500`). Both mount D88 disks in drive 1 at image slot 0 and
reset; explicit MGLs can also mount drive 2 at slot 1. These are separate
libraries from Basic Master Jr. and the existing Sharp MZ core.

Basic Master Level 3 requires `boot0.rom` built using the
[core's firmware instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/main/docs/BasicMasterL3/README.md).
L3 tapes use image slot 2 without an extra reset. Use `LOADM"",,R` for machine
code or `LOAD` then `RUN` for BASIC. Convert L3B/L3C tapes to native L3 first.
Saved model, S1 SYSTEM and floppy-card settings remain in the core's OSD.

Sharp MZ-2500 requires `boot.rom` containing the IPL and kanji ROMs. MZT tapes
use file-transfer slot 1 and reset: save MZ-2000 or MZ-80B Boot mode, launch
the tape, then press C at the IPL. BIN/DAT RAM snapshots use file-transfer
slot 2 and start immediately in MZ-2000 mode, without a reset that would
return to the IPL. Build 20261113 and later also mount raw 640 KiB HDM
floppies with the same drive and reset settings as D88. Convert DSK/MFI
disks and WAV tapes to D88/MZT first.
For a 15 kHz CRT, select **200 (15 kHz)** under the core's **Lines (reset)**
option; its default is 400 lines at 24 kHz. Follow the
[core's instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/main/docs/SharpMZ2500/README.md)
for firmware, saved models, boot modes and writable program/user disks.
Firmware is excluded from both libraries; existing MGLs remain unchanged.

Version 1.2 adds **AT&T UNIX PC / 3B1 / PC7300** in `games/3B1`: VHD hard
disks use image slot 0, IMG floppies use slot 1, and explicit MGLs can mount
both. The core needs SDRAM and its two 8 KiB ROMs, `boot0.rom` and `boot1.rom`.
Disk geometry must match the image; Degauss does not change it. Follow the
[core's setup instructions](https://github.com/hrvach/unixpc).

**TK2000** also accepts CT2 tapes in `games/TK2000`, using file-transfer slot 2
with a core dated 20261107 or newer. Existing disk formats and MGLs stay supported.
The core still needs `boot0.rom`. For tapes, disable the disk interface and apply
the reset, then use the machine's normal `LOADT` / `RUN` commands. Current builds
can leave Disk Interface on Auto with drive 1 empty. See the
[TK2000 instructions](https://github.com/MiSTer-devel/TK2000_MiSTer).

**NEC PC-6001** (`games/PC6001`) indexes CAS/P6/P6T tapes, ROM/BIN/60
cartridges, D88 disks and MGLs. Tapes use file slot 1, cartridges use file
slot 2 and disks mount in Disk 1 (image slot 0). An explicit MGL can mount
Disk 2 (image slot 1) on the two-drive build. **Tape auto-start** is a core
option. Supply `boot.rom` and the additional `boot1.rom`, `boot2.rom` or
`boot3.rom` for the other models. See the
[PC-6001 instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/95539b6264968d1c69db03642a3289620222d37a/docs/PC6001/Readme.md)
for ROM assembly, disk firmware and model-specific drive requirements.

**NEC PC-8001** (`games/PC8001`) covers the PC-8001, mkII and mkIISR.
D88 disks mount in Drive 1 (image slot 0); an explicit MGL can use Drive 2
(slot 1). CMT/T88 tapes use file slot 1, ROM/BIN expansions use slot 2 and
N80 memory images use slot 3. Load N80 images once the matching BASIC mode
is ready. From build 20261118, CAS tapes also use the tape slot.
D88 needs the disk unit ROM in `boot.rom`. See the
[PC-8001 instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/d05d384f6829a3dde9d2dfd569e8ab64bcc72e72/docs/PC8001/README.md)
for the firmware and model setup. This is separate from the PC-8801 library.

**SV-328** (`games/SVI328`) accepts raw DSK disks of 172,032 or 346,112
bytes. With **SV-801 disk** enabled, Degauss mounts Drive A and resets the
machine (core build 20261117 or newer). An explicit MGL can mount Drive B in
slot 1 from build 20261118. The supplied `blank_tape_64k.cas` is a recording
template, not a game. Existing cassette and cartridge launches are unchanged.

**Laser 310** (`games/Laser`) mounts DSK in Drive 1 (slot 1) and CAS/WAV
tapes in slot 0; an explicit MGL can use Drive 2 (slot 2). **Camputers Lynx**
(`games/Lynx48`) mounts LDF disks in slot 0 on the 96K/128K models and loads
TZX/WAV tapes in file slot 1. These new media need builds dated 20261118 or
newer; older builds keep their VZ and TAP support respectively.

**VTech Laser 350/500/700** uses `games/LASER500`, separate from the Laser
310. PRG/BIN loads a program, NIC/DSK mounts the first disk, and CAS/WAV
mounts a tape. **Philips VG5000µ** (`games/VG5000`) accepts K7/WAV tapes.
**Toshiba Pasopia 7** (`games/Pasopia7`) mounts D88 disks, CAS/WAV tapes and
BIN RAM packs; the supplied blank RAM-pack template is not a game.

**Macintosh IIci** (`games/MACIICI`) and **Macintosh SE/30** (`games/MACSE30`)
mount DSK floppies, VHD disks and ISO/TOAST CDs. Degauss checks each IMG
at launch to select the floppy drive (S0) or the SCSI hard disk (S2).
An explicit MGL keeps its chosen slot. **Fujitsu FM-8** is a compatible-core
choice for FM-7 tapes with builds from 20261123. Its machine settings are
separate from FM-7 settings.

**Memotech MTX500/512** (`games/MTX512`) sends MTX/WAV tapes to **Insert Tape**
(file slot 1) and mounts MFL/DSK images in SDX Disc A (image slot 1).
Use an explicit MGL for Disc B (image slot 2). The writable **Save Tape**
slot is separate. Supply `boot.rom` (OS) and `boot1.rom` (BASIC);
`boot2.rom` is optional. See the
[MTX guide](https://github.com/MiSTer-devel/Memotech_MiSTer/blob/9020c9b05d15f5216c08338983b2753e89b61340/docs/GUIDE.txt)
for the SDX ROM, CP/M boot ROM and writable disc setup.

**Acorn Atom** (`games/AcornAtom`) mounts VHDs in the primary SD slot
(image slot 0). UEF/CSW tapes use file slot 1 with core builds from
20261111. Press **F11** to start without AtoMMC, then follow the tape prompt.
`boot0.rom` is optional firmware, not a game. See the
[Atom tape instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/95539b6264968d1c69db03642a3289620222d37a/docs/AcornAtom/README.md#tape).

**Acorn Electron** (`games/AcornElectron`) retains VHDs in image slot 0.
UEF tapes use file slot 2 from build 20220211; CAS tapes use the same slot
from 20261111. Select **File** tape input and type `*TAPE` then `CHAIN""`.
Build 20261111 adds ROM cartridges (file slot 3) and ADF/ADL Plus 3 floppies
(image slot 1). Build 20261114 also accepts ADM, SSD and DSD floppies.
Enable **Plus 3**, apply the reset and save the
core setting before launching a floppy. An explicit MGL can use the second
cartridge socket (file slot 4) or floppy drive (image slot 2). The current
core does not accept BIN cartridges through Main, despite listing them in
its menu. Use **Shift + Break** to boot a bootable DFS disk. See the
[Electron instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/324f65c00a0ebf9dac1fbe3c755eab0b866e9e46/docs/AcornElectron/Readme.MD).

If an existing Atom or Electron library still shows its old list after
updating, use **Actions → Library → Rebuild This System List** there to pick
up the new formats without reading the whole card.
If regular and Dual SDRAM builds share a folder and MiSTer would pick the
wrong build for an undated shortcut, a new Acorn favourite names the
validated build explicitly. Degauss follows its installed replacement when
you launch the favourite from within Degauss. MiSTer's native menu reads
the exact filename and may need the favourite re-added after an update.
Hand-written launchers that name a specific build keep that choice.

Version 1.1.3 adds **Sharp X1** (`games/SharpX1`) and **Sony SMC-777**
(`games/SonySMC777`). Both use drive A at image slot 0 and accept explicit MGLs
with drive B at slot 1. Sharp X1 accepts D88/2D disks and TAP tapes (slot 2);
Sony SMC-777 accepts D88/1DD/D77 disks and WAV tapes (slot 2). Generated
launchers mount the chosen image and reset the core. BASIC tapes still need
the machine's normal BASIC loading commands.

Keep firmware in the core's game folder. Sharp X1 uses `boot.rom` for its
Turbo IPL and needs `boot1.rom` for tapes. Optional `boot2.rom` supplies the X1
IPL; without it, X1 mode uses the start of the Turbo IPL. Optional `boot3.rom`
adds kanji. Sony SMC-777 uses `boot.rom` containing its IPL, optionally followed
by the kanji ROM; omitting kanji only removes kanji text. Firmware is not listed as games. Follow the distributed
[Sharp X1](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/main/docs/SharpX1/README.md)
and [Sony SMC-777](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/main/docs/SonySMC777/Readme.md)
instructions for firmware, saved model settings and writable disks.

The existing **IBM PCjr** and **Tandy 1000** libraries can also use the current
PCXT core (build 20261103 or newer) through **System Launch Core** or the per-game **Launch Core**
chooser. PCXT uses separate `PCXT-PCjr` and `PCXT-Tandy` settings while keeping
firmware in `games/PCXT`. Configure the machine and BIOS once and save its
settings as described by the [PCXT profile instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/main/docs/PCXT/README.md#profiles-mgl).
PCjr JRC cartridges use slot 5 in PCXT and slot 2 in the standalone PCjr core.
The existing standalone JRT declaration is retained; the PCXT profile does
not support JRT. Explicit multi-file MGLs retain
their selected drive/cartridge slots. The standalone cores remain available.

Version 1.1.2 adds **Hitachi Basic Master Jr.** in `games/BasicMasterJr`.
Its `bmt`, `bin`, `sav` and raw `cmt` tape images use file-transfer slot 1;
explicit MGL launchers remain unchanged. These are demodulated tape bytes, not
WAV audio. Mounting a tape still requires the core's normal LOAD/RUN or monitor
commands; follow its [tape instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/main/docs/BasicMasterJr/Readme.md#loading-tapes).
Recordings use the core's normal `saves/BasicMasterJr/<name>.sav` sidecar.
The editable `boot1.rom` tape-hint list is preserved and is not a game or BIOS.
Version 1.1.3 follows the current Computer build while retaining the previous
Console build as a compatible launch core. The library follows the installed
core's folder and retains its existing ID, tapes and saved data.

Apple III, Macintosh Quadra 800, NeXT Color, Sun-2, Sun-3, Macintosh SE/30,
Macintosh IIcx, FM Towns Marty, UKNC, Sun SPARCstation 20 and Cray X-MP use their normal `games/<core>` folders.
SE/30 uses `games/MACSE30`; IIcx uses `games/MACIICX`.
UKNC uses `games/UKNC`: DSK floppies mount in the first drive (slot 0).
Use an explicit MGL to select the second floppy drive (slot 1) or multiple
floppies. With the distributed UKNC build dated 20261025 or later, VHD hard
disks mount in slot 2. Existing floppy launches remain unchanged.
SPARCstation 20 uses `games/SunSparcStation`: hard disks mount in slot 0,
CDs in slot 2. Use explicit MGLs for secondary disks (slot 1), multiple media
or a session PROM override. Firmware and NVRAM remain managed by the core.
The 60 MHz, 55 MHz and legacy core builds share this existing library;
installed alternatives appear in the compatible-core chooser.

Version 1.1.1 adds these indexed media profiles, using the current distributed
cores and their normal game folders:

| System and folder | Media | Default MGL slot |
| --- | --- | --- |
| IQ 151, `games/IQ151` | DSK floppy | `s`, 1 (Floppy 0/A) |
| VideoBrain, `games/VideoBrain` | BIN or VBC cartridge (VBC needs build 20261113 or later) | `f`, 1 |
| Soyuz-Neon PK-11/16, `games/Neon` | DSK floppy / IMG hard disk | `s`, 0 / `s`, 2 |
| PC-88, `games/PC8801` or `games/PC88` | CMT or T88 tape | `s`, 4 |
| UKNC, `games/UKNC` | VHD hard disk | `s`, 2 |
| Sun-3, `games/Sun-3` | ISO CD, 2048-byte sectors | `s`, 4 |

IQ 151 floppy support requires the 20261028 build or later. Follow its
[Disc 2 instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/main/docs/IQ151/Readme.md#disc2-floppy-module-use):
select the CPM monitor, reset the core, mount drive A, leave BASIC with Esc if
needed, enter `CFFF8`, then `0` to boot. An explicit MGL can select drive B at
slot 0. The separate secondary-SD SD-ROM workflow is unchanged.

VideoBrain needs `boot0.rom`; Expander 1 and tape use also need `boot1.rom`, as
described in its [installation instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/main/docs/VideoBrain/README.md#installing).
Use an explicit MGL for a cartridge plus keyboard input (`f`, 4), playback tape
(`s`, 0), recording tape (`s`, 1) or printer capture (`s`, 2). These auxiliary
files are not listed as standalone games.

Use an explicit MGL for secondary or multiple disks on Neon, PC-88 and UKNC;
their second floppy uses slot 1. Existing MGLs are not rewritten or duplicated.
Sun-3 CD support requires the 20261024 build or later and accepts ISO, not BIN,
CUE or CHD. Preserve its existing PROM and EEPROM files. The newer GX colour
option needs PROM Rev 3.0.1; Update All does not overwrite an existing
`boot0.rom`. See the [Sun-3 instructions](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/main/docs/Sun-3/README.md#the-cd-rom).

Cray X-MP entries are MGL launchers, not separate support files. For the
`20261126` core, use the [matching COS 1.17 bundle](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/796ce7e5f06afab59fab3ff42e8ad37f39dc5f8a/games/Cray-XMP/Cray-XMP_COS-1.17.zip).
An older archive has the same filename, but its `cos117.ios` uses `XMPBOOT1`;
this core requires `XMPBOOT2`. Back up existing writable disks and printer
output before replacing files. Unpack the matching `cos117.ios`, `exp_disk.img`
and `drives.img` together as described in the supplied README, then copy
[this COS 1.17 launcher](docs/launchers/Cray-XMP-COS117.mgl)
into `games/Cray-XMP`. It mounts the expander disk, drives and printer before
loading `cos117.ios` through the core's native boot-file entry. Keep that order;
the two `.img` files have different slots. Existing disks and printer output
are not recreated by Degauss.

Apple II accepts WOZ floppies in its normal first drive; existing disk formats
and explicit second-drive MGLs are unchanged. Sharp MZ MZF files use Load Direct
to RAM (F2) on dated builds from 20261015. Older dated builds retain Load Tape
to CMT (F1), started from the monitor as before. Undated custom builds retain
the existing profile; an explicit MGL can select their load slot.
Generated favourites retain a stable core reference and adapt at Degauss launch
without rewriting the saved file. MZT, disk and Quick Disk slots are unchanged.
Existing MGL launchers are passed through unchanged.
Existing gamelists provide artwork and metadata normally. These new system IDs
do not yet have built-in ScreenScraper platform mappings.

SE/30, IIcx and NeXT Color `.img` files, and Apple III `.po`/`.2mg` files, can
represent different kinds of disk. Use an existing MGL with the correct mount
slot for these images; Degauss does not list them directly or guess the slot.
The MGL remains usable from Degauss, Favourites and Last Played.

Use the Main executable shipped with this version for the newly integrated
core services. A core-specific `main=...` in `MiSTer.ini` still takes
precedence. To use Degauss Main instead of an older separate Main for one of
these cores, set `main=degauss/MiSTer_Degauss` in that core's section, leaving
unrelated sections unchanged. BIOS, PRAM and bootable media remain the core's
normal requirements. On a fresh installation, supply the following boot ROMs
if missing. Keep any working ROMs on an existing installation.

| Core | Required firmware and location |
| --- | --- |
| [Sun-2](https://github.com/MiSTer-devel/Sun-2_MiSTer/blob/d7d3d3bf9c7ecfd01cdb0e085d76701a32bc9ad0/README.md#L42-L46) | The 32 KiB Sun-2 Rev Q PROM at `games/Sun-2/boot0.rom`. If an older installation has the 64 KiB Sun-3 ROM there, replace it with the Sun-2 PROM. |
| [Sun-3](https://github.com/MiSTer-devel/Sun-3_MiSTer/blob/890813539afcd9505610d661825586f99dd3690f/README.md#L55-L71) | The patched Sun-3/60 Rev 3.0.1 PROM for the current core at `games/Sun-3/boot0.rom`. |
| [Macintosh LC](https://github.com/MiSTer-devel/MacLC_MiSTer/blob/0b6db885a8554ba060aeb6a415fd2f8760387682/readme.md#L34-L49) | The 512 KiB Mac LC ROM at `games/MacLC/boot0.rom`. |
| [Macintosh Quadra 800](https://github.com/MiSTer-devel/MacQuadra800_MiSTer/blob/9f3e0b1ce9349c8f1ab2a028ed4edc2a7527911f/BUILD.md#L114-L123) | The 1 MiB Quadra 800 ROM at `games/MacQuadra800/boot.rom`. |
| [SGI Indy](https://github.com/MiSTer-devel/SGIIndy_MiSTer/blob/a12b5e8c6de97045e7e2e9a5d55c464e1ca8b3f7/README.md#L53-L66) | The SGI IP24 PROM at `games/SGIIndy/boot.rom`. |

The released Marty core retains its upstream limitation for floppy tracks
with 32 sectors. This update does not change that core protocol.

Apple III DiskCopy 4.2 images are read-only to preserve their container
checksums. Writable ProDOS and supported 2MG images retain write support.

Sharp MZ keeps its existing library: MZF uses the build-dependent download entry
described above; MZT mounts as a tape; DSK/D88/D77 mount as a floppy; QDF/MZQ as a Quick Disk.
Existing MGLs and older native Sharp MZ tape launches remain supported.

#### December 2026 core and media setup

If newly supported media is missing from a previously indexed library, open
that system and use **Actions → Library → Rebuild This System List**. Existing
gamelists work with the new libraries. They do not yet have built-in
ScreenScraper mappings.

| Library | Media and setup |
| --- | --- |
| [Exelvision EXL 100 / Exeltel](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/f3934e2657aecdb7927f5919bdffb9cdf4f1605b/docs/EXL100/README.md#L15-L46) | In `games/EXL100`, install the combined `boot.rom`. Add `.rom` or `.bin` cartridges, `.k7` tapes, or `.fd` disks. Disks mount in Drive A; use an explicit MGL for Drive B (slot 1). The optional `boot2.vhd` provides Exelmémoire storage. Tapes may need the appropriate ExelBASIC cartridge and tape commands. |
| [Osborne 1](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/f3934e2657aecdb7927f5919bdffb9cdf4f1605b/docs/Osborne/README.md#L47-L76) | In `games/Osborne`, install the 4 KiB BIOS as `boot0.rom` and the 2 KiB character generator as `boot1.rom`. Use raw 100 or 200 KiB `.img` or `.dsk` images. An explicit MGL can mount Drive B (slot 1). |
| [Philips P2000T / P2000M](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/f3934e2657aecdb7927f5919bdffb9cdf4f1605b/docs/P2000T/README.md#L21-L68) | In `games/P2000T`, install the monitor ROM (`boot0.rom` or `boot.rom`), BASIC-NL (`boot1.rom` or included in a combined `boot.rom`) and the P2000M character ROM (`boot2.rom`, P2000M only). Degauss indexes `.cas` tapes, `.bin` cartridges and `.dsk` disks. Set **Disk drives → On** and choose **Apply and reset** in the core before using disks. An explicit MGL can mount Drive 2 (slot 2). |
| [NEC PC-FX](https://github.com/MiSTer-devel/PC-FX_MiSTer/blob/062cfacd5b6c45fd801c825d54a1f7fb41b544a2/Readme.md#L5-L9) | Supply the BIOS as `games/PCFX/boot.rom` and place your `.cue`, `.chd` or `.iso` discs there. Use the bundled Degauss Main for the PC-FX CD service. |
| [Odyssey2 / Videopac+](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/f3934e2657aecdb7927f5919bdffb9cdf4f1605b/docs/ODYSSEY2/README.md#L17-L25) | In `games/ODYSSEY2`, keep `.bin` cartridges and add `.rom` XROM cartridges. Degauss uses the XROM slot for the selected core build. For `.bas` and `.wav` tapes, use core build 20261202 or later, a Videopac+ model and the C7420 module set up as described by the core. The optional `boot.rom` starts with the core and is not listed as a game. |
| [Symbolics XL1200](https://github.com/MiSTer-devel/Distribution_MiSTer/blob/0a91f596ffd141cd826c2f6e582ab260077a99c2/docs/XL1200/Readme.md#L39-L55) | In `games/XL1200`, use raw SCSI2SD `.dd`, `.img` and `.vhd` disk images (1,280-byte blocks in 1,536-byte records) or `.iso` CDs. An explicit MGL can mount Disk 1 (slot 1) as well. Put the Genera boot disk at `games/XL1200/boot0.vhd` and run `Hello`, then `Boot`, at the FEP prompt. Use the bundled Degauss Main. |

**Amiga and Amiga CD32:** Use the MiSTer `Minimig_20261205` core and bundled
Degauss Main. The Amiga library mounts `.adf`, `.scp` and `.ipf` floppies
in DF0. IPF requires [`libcapsimg.so`](https://github.com/MiSTer-devel/Minimig-AGA_MiSTer/blob/6ad3f7a62cd27596d07ae09596e9e1a746b57053/README.md#L31-L37)
at `/media/fat/linux/libcapsimg.so`. CD32 keeps its own disc library in
`games/AmigaCD32` with `.cue`, `.chd` and `.iso` support.

**Killer Instinct and Killer Instinct 2:** Launch the supplied MRA from Arcade
with the bundled Degauss Main. Supply the matching ROM ZIP in `games/mame`
and a raw disk image at `games/kinst/kinst.img` or
`games/kinst2/kinst2.img`. See the [core’s media setup](https://github.com/MiSTer-devel/Arcade-KillerInstinct_MiSTer/blob/36682ec999de8b0524b5f4a0656c16065a5855ce/README.md#L36-L52)
to convert a CHD to a raw disk image.

### Installed core launchers, RetroAchievements and Unstable cores

Installed RetroAchievements and Unstable cores can be browsed even when there is
no standard version of that core. Degauss discovers these installations; it does
not install the cores or configure a RetroAchievements account.

The optional **Cores** browser also lists direct `.mgl` profiles from `_Console`,
such as separate SFC and BSX launchers that share the SNES core. Degauss launches
the original profile unchanged, preserving its MiSTer `setname`. Nested per-game
MGL collections are not added to the Cores browser.

**X Actions → Library → Core Version** chooses
Default, Standard, RetroAchievements, or a matching Unstable build. The choice is
saved for that system and applies to its games and recognized favourites.
**Use Default Core Version** removes that override. Default follows **Options → Library → Core Preference**
and never automatically chooses an Unstable build. A missing explicitly selected
version produces an error; it does not launch another version.

To make an exception for one game, highlight it and open **X Actions → Game →
Core Version**. For example, leave NES on **Standard** and select
**RetroAchievements** for just one title. The chooser lists the installed
versions for that game's compatible core. **Use System Setting** removes only
the game's version override. The same choice follows the game through its library,
Explore Games, recognised Degauss Favourites and Last Played, including after restart.
In Explore Games, select a result and open **X Actions → Core Version**.
In **Web Access → game Actions**, **Core Version** changes the same setting;
**Compatible core** appears only if there is another usable family or a saved
family choice to clear. A game's family and version can be changed independently.

When a system declares more than one compatible core family,
**X Actions → Library → System Launch Core** chooses the family for that system.
On a playable game, **X Actions → Game → Launch Core** can override that family
for only that game. **Use System Setting** removes the game override. The choice
also applies when the same game is opened through Last Played or a Degauss
Favourite; self-describing MGL, MRA and RBF launches and formats with a fixed
core do not offer it.

Installed **Nintendo 64 Turbo (80 MHz)** and **Neo Geo Turbo / Turbo V2**
builds are available through these choosers. Automatic keeps the ordinary core
preferred when it is installed. Regular N64 resolves its complete installed
build name so a Turbo file cannot accidentally replace it. Neo Geo does the
same when Turbo is installed beside it; ordinary native favourites stay unchanged.
The Neo Geo Turbo profiles use the published `console_extra` locations; other
locations can be specified with the manual overrides below. Their
`NEOGEO_TURBO` set name keeps the standard Neo Geo game/BIOS folder through
MiSTer's `same_dir` attribute, matching the published Turbo launcher.

#### Persistent core declarations

In `degauss-user.toml`, use the system ID from `systems.toml` to change only its
preferred core, for example:

```toml
[core_overrides.NeoGeo]
rbf = "_Console/console_extra/NeoGeo_TurboV2"
setname = "NEOGEO_TURBO"
same_dir = true
```

To add an explicitly compatible build, or change an existing profile by its ID:

```toml
[core_overrides.NeoGeo.compatible_cores.my-neogeo]
label = "My Neo Geo Build"
rbf = "_Console/MyNeoGeo"

# If an installed Turbo is in _Console instead of console_extra:
[core_overrides.NeoGeo.compatible_cores.neogeo-turbo]
rbf = "_Console/NeoGeo_Turbo"
```

Use extensionless core references. A new profile needs `label` and `rbf`;
existing profiles retain fields you omit. Optional `setname` follows MiSTer's
normal launch semantics; `setname = ""` removes a previous set name. Only
declare a core that supports the system's existing formats and launch slots.
Optional `same_dir = true` uses the original core's game/BIOS folder while
keeping the selected set's separate configuration. It defaults to false.
Untouched profiles, including ones added by future updates, remain available.
No library rebuild is needed. The user file is preserved by updates and is not
rewritten by Options. Invalid declarations are logged with the user filename
and ignored with the rest of that file for the run; an explicitly selected
missing core remains a launch error rather than silently switching families.

Installed Dual SDRAM builds are labelled **Dual SDRAM** in the Cores browser
and offered in **System Launch Core** and the per-game **Launch Core** chooser.
The supported layouts are `_Console (Dual SDRAM)/Core_YYYYMMDD.rbf` and
`Core_DualSDRAM_YYYYMMDD.rbf` (including the published MiSTer-DB9 suffix).
Existing core choices and custom systems tables are preserved. These builds
require two SDRAM modules; selecting one does not detect or change the hardware.
Core Version stays within the selected family: folder-distributed Dual SDRAM
builds do not borrow a single-RAM RA or Unstable build. Other filenames or
locations can still be declared explicitly through `compatible_cores`.

The **Unstable** group browses installed `_Unstable` cores by their full build names.
MiSTer-DB9 builds ending in `_YYYYMMDD_<hash>_DB9.rbf` are recognized as the
corresponding Standard core; matching unstable DB9 builds are recognized too.
RetroAchievements requires a compatible RA installation, including its Main profile.
Degauss releases include a separate RA Main that retains Frontend and the saved
shortcut without being overwritten by the upstream RA updater. Select it in the
RA Main profile as described in the [RA Main installation instructions](support/ra-main/README.md#installation-and-updates).
If you already use `MiSTer_RA_Degauss`, update Degauss itself to get the new RA Main.
Degauss 1.3.7 includes [RA Main 1.19.0](https://github.com/odelot/Main_MiSTer/releases/tag/v1.19.0).
With the [Saturn core that supports Auto](https://github.com/MiSTer-devel/Saturn_MiSTer/blob/5ac6876e0df827c497c474f0bdd63fd0451ae1ab/Saturn.sv#L135-L145),
set **Cartridge → Auto** for 1 MiB or 4 MiB RAM selection. Degauss RA Main
reads the [Saturn cartridge database](support/ra-main/README.md#saturn-ram-cartridges)
supplied in `docs/Saturn` if it is not in `games/Saturn`.
The separate [RetroAchievements Saturn core v1.0](https://github.com/odelot/Saturn_MiSTer/blob/v1.0/Saturn.sv#L295)
has manual cartridge selection only.
For **Hardcore mode on Saturn, Sega 32X and Mega CD**, update the matching
RetroAchievements cores too. Select the RA version of the core and set
`hardcore=1` in `/media/fat/retroachievements.cfg`.
It uses the same saved Frontend shortcut as normal Degauss Main. Unstable cores
running under Degauss Main already have the Frontend menu and shortcut.

## Views

- **List**: plain text in one column.
- **Details**: the list beside a large picture. **Options → Appearance →
  Details Style** chooses how the two share the screen while browsing games:
  **Information**, the default, keeps the list wider with a compact
  year/players and publisher summary under the picture; **Large Artwork**
  gives the picture most of the width and the whole height of its column,
  with no lines under it; **Compact** gives about one third of the width to
  the picture and shows more game rows on higher-resolution screens. Game
  Information in Actions opens the complete metadata in every style.
- **Tiled**: a grid of pictures with their titles underneath.
- **Carousel**: one large cover with its neighbours either side.
- **Multi list**: two text columns in reading order, showing twice as many entries
  as List. Only the selected long title scrolls.
- **Gallery**: a denser image grid with no permanent captions. The selected
  image has an outline and its title appears above the bottom bar for half a
  second. Entries without artwork remain visible as named text cells.

The Details Style changes only the games level of Details: the Home,
category and system screens and the other views keep their proportions, and
switching it does not rebuild the library or the artwork cache. It is saved
as `details_style` in `settings.toml`; a saved value that is neither
`information`, `large-artwork` nor `compact` draws Information and is left
in the file
for you to correct. That substitution is reported on the first screen,
unless a library read starts at the same time and takes the screen first,
and always in `/tmp/degauss.log`, which is the copy that survives such a
read. Pictures are decoded to `cover_size` under `[app]` in the effective
configuration or half the
longer screen edge, whichever is larger. With the shipped `cover_size` of
320 and the default screen margins, the Large Artwork box outgrows that
decode on landscape screens wider than about 600 pixels (a little sooner
for a portrait picture on a 4:3 or 5:4 screen), so a picture is drawn
slightly enlarged there; on a landscape screen, a `cover_size` of at least
two thirds of the screen width keeps every picture within its decode.

**Options → Appearance → View** is the global default. Every browse place can instead
keep its own custom view: Home, each category's Systems
screen, each system root, and every folder inside a system. Use **X Actions →
Folder Options → Change View** inside a game-library or Favourites folder,
or **Appearance → Change View** on a system-list page, to save its view.
**Use Global View**, in the same group, removes only that place's custom view;
it then follows later global
changes again. A custom view remains custom even when it currently matches
the global setting. At Home these view controls are
directly in its flat Actions menu.

**X Actions → Folder Options → Custom Views** inside a game-library or
Favourites folder creates named views from five
templates: two columns, a left column with two panels on the right, two
panels on the left with a right column, two stacked panels, or **Stacked Split**.
Stacked Split starts with a full-width list above artwork and full game
information, with adjustable row and column dividers. On Home and
in Explore, Custom Views is directly in Actions. Exactly one panel is the
browser list; the others can show artwork, short information or full
information. Choosing a new list panel moves the existing list rather than
creating a second selection.

**Options → Appearance → Custom Views** opens the same manager from the
general menu, immediately below View.

In the editor, Up/Down chooses a panel or divider and Left/Right changes
its content or proportion with a live preview. **X Save** stores the view;
**B Cancel** leaves saved views unchanged. Saved names appear alongside the
six built-in choices in View and Change View. Custom Views also offers
Use Here, Use Globally, Edit, Save As, Rename and Delete. Deleting a named
view removes its assignments; existing built-in assignments are unchanged.
Proportions adapt to the screen and its safe area, including portrait.
Core Updates keeps its dedicated Details presentation.

### Folder Options

Inside a game-library or Favourites folder, **X Actions → Folder Options**
keeps the view controls together with three independent preferences:

- **Screen Rotation**: Use Global, Off, 90° Clockwise or 90° Counterclockwise.
  A keeps the preview; B or the 15-second timeout reverts it.
- **Folder Position**: Use Global, Before Games or After Games.
- **Game Name Display**: Use Global or any of the existing full/shortened-name choices.

Global defaults are **Options → Display → Screen Rotation**,
**Options → Library → Folders Before Games** (On means Before Games;
Off means After Games), and **Options → Appearance → Game Name Display**.

These affect the **folder currently open**, not a highlighted child folder or
game. The open folder is shown as the action's scope. Use Global follows the
corresponding setting in Options, including later changes; an explicit choice
remains local even when it matches the global value. Child and sibling folders
have their own choices, with no parent inheritance. Change a preference back to
Use Global independently of the others. Existing custom-view assignments stay
separate, and Use Global View changes only the view.

Rotation turns the complete frontend image, including menus, on its currently
selected outputs. It does not change video timings, game rotation or the
shared-orientation contract between CRT and HDMI. Saved choices apply on
re-entry and after returning from a game. Name and folder-position changes
do not rename files, change artwork/metadata or launch targets, or require a
library rebuild. **Use MRA Filenames for Arcade Titles** still takes precedence
over shortened names.

An in-app Favourites folder rename preserves its preferences and those of its
subfolders. Successful in-app deletion removes them; unavailable storage does
not. External filesystem renames are not tracked. Home, category, system-list
and special-browser Actions menus retain their existing organisation.

To set an image on a folder, **highlight the folder from its parent**, then
choose **X Actions → Folder Options → Change Image**. Pick a PNG or JPEG
from Degauss's `logos` directory. In Web Access, open the folder's actions
and choose **Choose image** to select or upload one. This works for nested,
browsable ZIP and Favourites folders. The choice belongs to that exact
location, so same-named folders can differ. **Clear Custom Image** (or
**Use default image** on the web) restores the previous automatic artwork
or the Favourites heart. No library rebuild is needed.

Full information is read only for the settled selected game, from its
configured Gamelist or Artwork Pack. Long information scrolls slowly after a
brief pause. **Actions → Game → Focus Information**
gives Up/Down to text scrolling; **B** returns to list navigation. On Home
and Explore this action is directly in Actions. Non-game rows do not show
invented game metadata.

View changes are saved when leaving the Actions page, before returning to
browsing or opening another action. A save error keeps the menu open with the
underlying problem, so the change is not silently lost after a restart.

For a playable game, **Game Information** is the first entry in **X Actions → Game**
from any browsing view. It shows the title, artwork, description, publisher,
developer, full release date, players, language and available genre. Scroll to
inspect long values and the full description; left/right moves by a page.
**B** or **X** returns to Actions / Game, and backing out restores the same game
without launching it or changing the view. Information comes from the system's
selected Gamelist or Artwork Pack source, including for favourites. Missing
fields remain empty. Details in its Information style keeps the compact
summary; Large Artwork and Compact leave it to Game Information, where all
available fields and the complete description can be read.

Complete descriptions are read only when Game Information opens, with a visible
loading or error state. Existing compact caches remain valid; no library rebuild
is required. This does not add description reads to ordinary browsing or indexing.

Folders appear in square brackets with the number of games inside them,
counted through every subfolder, and can sit before the games or after
them. Favourites carry a heart in every view and can be gathered at the
top of their folder.

A folder or ZIP that holds exactly one game with artwork, whatever else
without a picture sits beside it, or several entries that all share one
picture such as a multi-disc game, shows that game's artwork in Details,
Tiled, Carousel and Gallery before it is opened. It is still a folder: it
keeps its own name and count, opens as a folder, and inherits nothing else
from the game. A folder holding two or more games with different pictures,
no artwork at all, or several entries sharing a picture beside one without,
keeps the system logo. List and Multi list stay text.
Hidden entries never contribute their artwork, Favourites shelves keep
their heart, and the picture follows the selected data source of the
system. The picture is answered from the system's saved list, so a system
browsed before its list has been written keeps the system logo on its
folders until it is indexed or rebuilt.

By default, handheld systems remain in the same MiSTer categories their cores
use. **Options → Library → Separate Handheld Category** can instead present
recognised handheld systems in a dedicated **Handheld** category. This changes
only navigation: system discovery, games, artwork, favourites and launching
keep their existing system identity.

**Filter Games**, in **Actions → Find**, temporarily narrows the current folder
by genre, year, players, language, developer or publisher. Values come from the
complete unfiltered folder; **Unknown** means the field is missing and
**Unavailable** means no game supplies it. Selected fields combine with each
other and with Search, while folders remain visible. **B** keeps the selected
filters. **Clear Filters** leaves any title search in place, and **Clear Search**
leaves the metadata filters in place. Random Game and Random Favourite use only
the matching games in the current folder while a metadata filter is active.
Filters are not saved and clear when the folder is entered or left, its system
list is rebuilt, or Degauss restarts.

**Hide This**, in **Actions → Find**, takes any row out of the list: a
game, a folder, or a whole system while you are looking at the system
list. That is separate from the folders and systems left out because they
hold no games at all, which **Show Systems with No Games** governs. **Show What
You Hid** shows the rows you hid without unhiding them, and **Unhide
Everything** puts them all back. These settings are in **Options → Library**.

The screensaver, after the set time, drifts through game images taken from your own
card. Optional Attract Mode lets **A** launch the pictured game, **Left/Right**
move between systems and **B** return to Degauss. It is off by default, so
any button still just wakes the ordinary screensaver. Separately, **Show Attract
Mode on Home** adds an immediate launcher to the main browser, even when the idle
screensaver and automatic Attract Mode are off.
**Options → Shortcuts** can instead assign **Start Attract Mode** to a one-second
button hold without enabling the Home entry.

In 1.3.6 the screensaver and Attract Mode reuse pictures already on screen
and preload upcoming artwork on higher-resolution displays. No settings need
to change. CRT and HDMI Image Smoothing still control how artwork is scaled.

## Settings

Open **Y Menu → Options**, then choose Navigation, Shortcuts, Appearance,
Library, Display, Developer or Web Access. **A** enters a page; **B** returns to the Options
categories. Left and right do nothing on the category list. Each page keeps
its selected row during the current session. Inside a page, left/right adjust
values and **A** adjusts a value or runs the selected action. Reset actions
require **A** and confirmation, never a sideways press.

| Page | Setting | Does |
|---|---|---|
| Navigation | Scroll Speed | How fast a held direction moves through the list. 3x out of the box |
| Navigation | Skip Artwork Faster Than | Above this speed, pictures wait until the list stops. 6x out of the box |
| Navigation | Left and Right Behaviour | What left and right do while browsing: Scroll Speed Change (the default), Letter, Page or Direction. Letter and Page repeat while held; in Direction, left and right move one entry and up and down move a whole row in Tiled, Multi List and Gallery |
| Navigation | Up a Level Entry | Off by default. Top or Bottom adds a selectable `< UP A LEVEL >` to game and Favourites lists. A/Enter performs the same navigation as B/Esc; it is not counted or treated as a game |
| Navigation | Swap A and B | Off by default. Swap the controller's A and B actions inside Degauss only; keyboard controls and launched software are unchanged |
| Navigation | Controllers | Test connected controllers, save an independent Degauss-only mapping, or switch back to MiSTer's mapping |
| Navigation | Swap X and Y | Off by default. Swap the controller's X and Y actions inside Degauss only; keyboard controls and launched software are unchanged |
| Navigation | Random Game Behaviour | Whether either random action starts the game, or only moves to it so you can look first |
| Shortcuts | Hold A / Hold B / Hold X / Hold Y | Off by default. Assign None, Cycle View, Random Game, Random Favourite, Add/Remove Favourite, Game Information, Search This Folder, Jump to Letter, Actions, Menu or Start Attract Mode to each one-second hold. Assign Actions and Menu to A/B for two-button controllers. Short presses retain their normal action. Holds work only while browsing and only where the chosen command is available; otherwise the normal press is immediate |
| Appearance | Theme | Left and right choose a palette. Press A to open the editor. Standard uses the colours in `degauss.toml`. See [Themes and colours](#themes-and-colours) |
| Appearance | View | The global default for places without a custom view: Details, Tiled, Carousel, List, Multi List or Gallery |
| Appearance | Custom Views | Create, edit or choose a named template-based view |
| Appearance | Reset Views Selections to Global | With A and confirmation, remove every place-specific view selection without changing the global View or deleting named custom views |
| Appearance | Start Folder | Home by default, or any currently available top-level folder. If the saved folder is no longer present, Degauss safely starts at Home without replacing the choice |
| Appearance | Details Style | How Details shares the screen while browsing games. Information (default) keeps the list beside a picture of about 42% of the width, with the summary under it; Large Artwork gives the picture about 62% and the whole column height; Compact uses about 33% for the picture and shows more rows on higher-resolution screens |
| Appearance | Game Name Display | Full (default), remove parenthesised tags, remove square-bracketed tags, remove both, or retain only recognised region and/or disc-index tags. This changes presentation, sorting and search only; names stored in files and caches are unchanged |
| Appearance | Use MRA Filenames for Arcade Titles | Off by default. On shows each Arcade MRA's exact filename without `.mra`, retaining variant tags regardless of Game Name Display. Sorting and search follow the displayed title; artwork, metadata and launch targets stay unchanged |
| Appearance | Folder Brackets | On by default. Turn off only Degauss's outer `[ name ]` marker for folders; square brackets that are part of the underlying name still follow Game Name Display |
| Appearance | Game Total/Position | On by default. Turn off the selected-position and total counter while browsing games |
| Appearance | Scrolling Title Strip | On by default. Off keeps the top title strip still and shortens long names to fit, without changing scrolling in game lists or metadata |
| Appearance | Text Scroll Speed | How fast overflowing text moves sideways on MiSTer, from 1 (Very Slow) to 5 (Very Fast). 3 (Normal) keeps the original pace. This does not change vertical help scrolling or the speed of moving through lists with a held direction |
| Appearance | Text | The typeface: Smooth, Pixel (a DOS font on whole pixels), and the bolder Smooth 2 and Pixel 2 |
| Appearance | Artwork | Turn pictures off entirely |
| Appearance | CRT Image Smoothing | On by default at 240p/288p, including HDMI mirroring a CRT. Smooths artwork and logos in the browsing views and screensaver. Off uses faster scaling. |
| Appearance | HDMI Image Smoothing | Turn on to smooth artwork and logos when shrinking them at higher framebuffer resolutions. Off by default for faster browsing. This does not change the video mode or affect games. |
| Appearance | Artwork Scale Factor | Framebuffer keeps the original square-pixel fit and is the default. 4:3 and 16:9 correct game artwork for that physical display shape in Details, Tiled, Carousel and Gallery, including a folder or Last Played showing a game's artwork. Category logos, system logos and the screensaver are unchanged |
| Appearance | Bottom Bar While Browsing | On by default. Show the time, Ethernet/Wi-Fi/Bluetooth indicators and button hints while browsing. A saved Off choice stays Off after updating or restarting; menus and operation controls remain visible |
| Appearance | Screensaver | How long with nothing pressed before pictures start |
| Appearance | Attract Mode | Off by default. When on, A launches the game pictured at the centre and Left/Right moves between systems |
| Appearance | Attract Mode Cover Only | Hide the game title and control hint in Attract Mode while keeping launch and system switching available |
| Appearance | Show Attract Mode on Home | Off by default. Add an immediate Attract Mode entry to the main browser, independently of idle screensaver settings |
| Appearance | Start Last Game on Boot | Off by default. With Degauss Main, start the last successfully launched game once after power-on. Press B during the three-second prompt to cancel |
| Appearance | Screensaver Speed | Normal (default), 2x or 4x picture movement, independent of the idle time |
| Display | Video Effects | Off by default. Choose a supplied or custom Degauss mask, one of the general MiSTer presets, or a user-created preset in `Presets/Degauss`. Core-specific and incomplete presets are not offered. Off removes both kinds of Degauss effect. Effects apply only while Degauss is open, on HDMI and scaled analog output, not games |
| Library | Favourites First | Show favourites first in each folder, keeping them in alphabetical order |
| Library | Folders Before Games | On, folders lead a system's listing; off, the games come first |
| Library | Core Preference | Standard First (default) or RetroAchievements First. Used by systems whose Core Version is Default; the other version is used only when the preferred version is absent |
| Library | Automatic Data Source | Gamelist First (default) or Artwork Pack First. Applies only to systems whose Game Data Source remains Automatic; explicit per-system choices always win |
| Library | Default Artwork Pack | Box Art (default), Screenshot or Title Screen. Applies when a system has no explicit Artwork Pack choice or uses Use Global; it does not change its Game Data Source |
| Library | Auto-run Physical Discs | Off by default. Launch supported inserted discs through an installed `MiSTer_Physical-CD` or `MiSTer-disc` provider |
| Library | Separate Handheld Category | Off by default. When On, recognised handheld systems appear in a Handheld category after Console. This is a display-only grouping and does not change core or game launching |
| Library | Show Other Folder | Show the Other group, the cores that are not games |
| Library | Show Utility Folder | Show the Utility group, test patterns and measurement cores |
| Library | Show Unstable Folder | Show installed Unstable cores. On by default |
| Library | Show Scripts Folder | On by default. Show Scripts in the main browser to browse and run installed `.sh` files. Turning this Off hides the entry without changing the files |
| Library | Show Core Updates | Off by default. Show every installed core and uninstalled cores selected by this MiSTer's configured Downloader databases |
| Library | Show Explore Games | Off by default. Show Explore after Last Played on Home. Edit Home can also show or hide it |
| Library | Show Systems with No Games | Systems and folders holding nothing are left out on their own; this shows them. Off by default |
| Library | Hide Arcade Games with Missing ROMs | Off by default. Hide top-level Arcade games in Degauss and Web Access when a required ROM ZIP is absent. Embedded ROMs, uncertain entries and subfolders stay visible. An older index is checked the first time you switch this on; to refresh after adding or removing ROMs, open Arcade and use **X → Library → Rebuild This System List**. Switching Off restores the full list. No files are removed or ZIP contents checked. |
| Library | Show What You Hid | Show what you hid yourself with **Hide This** |
| Library | Unhide Everything | Press A and confirm to put back everything you hid yourself, in every folder and every system. Left and right do nothing |
| Library | Rebuild All System Lists | Press A to read the whole card again. Run it after adding games, cores or artwork; **Actions → Library → Rebuild This System List** rebuilds just the containing system. Left and right do nothing |
| Library | Scrape All Systems | Press A to choose ScreenScraper or Libretro for all supported systems. Artwork Pack systems are skipped; the master Favourites system is not a scrape target |
| Library | Check for System Catalogue Updates | [Download new or updated system definitions](#can-i-update-the-list-of-supported-systems-between-releases) between releases. Reopen Degauss after installing. |
| Display | Edge Margin, Sides | Keep this much of each side clear of the bezel |
| Display | Edge Margin, Top and Bottom | The same, vertically |
| Display | Screen Position, Sideways | Nudge the picture, for a screen that sits off centre |
| Display | Screen Position, Up and Down | The same, vertically |
| Display | Screen Rotation | Off by default. Rotate the complete Degauss interface 90° Clockwise or Counterclockwise for a vertical display. A keeps the preview; B or the 15-second timeout reverts it. This does not change MiSTer video modes or game rotation |
| Developer | Switch INI | Choose Main or an available alternate MiSTer INI profile, then confirm. This reloads Menu and uses the selected profile's `main=` frontend. If video is invisible while Degauss remains running, hold B/Back and press Right for Main, Left for the first alternate, Up for the second or Down for the third. Unavailable slots do nothing |
| Developer | Drawing Path | Draw into the screen directly, or into memory first |
| Developer | Performance Readout | Replace the key hints with frame timings |

`degauss.toml` contains shipped defaults. Changes made in Options are written
to `settings.toml` beside it when leaving an Options page.
If saving fails, the page stays open and a message explains the problem.
Changes remain active for the current session; dismiss the message and press
**B** again after resolving the storage problem to retry saving.
Delete `settings.toml` to reset UI preferences. Manual overrides still apply.

### Web Access

**Options → Web Access** enables an optional browser interface on the local
network. Set a Web Password, choose HTTPS or HTTP, then open **Open Address / QR Code** for
the complete address and QR code. HTTPS uses this device's self-signed
certificate; HTTP is explicitly unencrypted. Web Access is Off by default.

The browser uses Degauss's library, artwork, Home folders, collections, layouts,
themes, scrapers, core choices and settings. Drag entries to organise Home, or
use the equivalent buttons. Browser navigation is independent; **Remote Control**
deliberately operates the native screen. **Start Attract Mode** is on that Remote
Control page, not among the web Home libraries. Physical input capture remains on MiSTer.

**View as** selects Grid, List, Details, Gallery or Carousel for the browser
session only. It does not change the native layout. **Change MiSTer layout**
and the Layouts Designer deliberately edit the native layout assignments.
**Random** beside a folder or collection title offers **Random Game** and
**Random Favourite**, keeping its search and filters and opening details without
launching the game.
**Options → Web Access → CRT Image Effect** optionally adds scanlines and a
subtle RGB pattern to browser artwork and logos, without changing text, the
original images or the native display. It defaults to Off and changes live.

The server runs only while Degauss is open. Launching a game or script pauses web
access, and the browser reconnects when Degauss returns. Nothing is left running
during gameplay. This is not a ROM file manager or gameplay-streaming service.

See [Web Access setup and API documentation](docs/web-access.md) for HTTPS trust,
remembered sessions, artwork uploads, editing rules and the versioned API.

The setup screens below use an example address. Open the address shown on your
own MiSTer. Browser screenshots show the optional CRT Image Effect enabled.

| Web Access options | Address and QR code |
| --- | --- |
| ![Web Access options](docs/screenshots/1.2.0/01-web-access.png) | ![Example Web Access address and QR code](docs/screenshots/1.2.0/02-web-qr.png) |
| Explore and filter | Details view |
| ![Explore Games in the browser](docs/screenshots/1.2.0/03-web-explore.jpg) | ![Browser Details view](docs/screenshots/1.2.0/04-web-details.jpg) |
| Gallery view | Carousel view |
| ![Browser Gallery view](docs/screenshots/1.2.0/05-web-gallery.jpg) | ![Browser Carousel view](docs/screenshots/1.2.0/06-web-carousel.jpg) |
| Home editor | Layouts Designer |
| ![Browser Home editor](docs/screenshots/1.2.0/07-web-home-editor.jpg) | ![Browser Layouts Designer](docs/screenshots/1.2.0/08-web-layouts.jpg) |

### Manual configuration overrides

#### Kiosk mode

To let guests browse and launch games without changing Degauss or exiting to
MiSTer, add a root-level six-digit string to `degauss-user.toml`, before any
table headings:

```toml
kiosk_pin = "012345"
```

Each new Degauss process starts locked on Home. Options, Actions, editing,
Scripts, utility/core browsers and pinned non-game shortcuts are hidden and
disabled without changing the saved Home arrangement. The Menu button offers
only **Unlock**. Use the controller or keyboard arrows and Select to enter six
digits on the keypad. B cancels; an incorrect code leaves it locked. A correct
code restores normal access for that Degauss process. Returning after a game
locks it again. The separate in-game MiSTer OSD is unchanged.

On a required-storage error, Menu opens the PIN keypad so the operator can
unlock before exiting. B cancels and returns to the storage error, still locked.

The code is stored in clear text only in the user file. Unlocking does not
remove it or save it in `settings.toml`; updates preserve the user file. For
manual recovery, remove `kiosk_pin` and restart Degauss. Invalid user settings
follow the normal user-file validation contract below.

#### Additional library folders

From 1.1.3, add locations to an existing library in
`/media/fat/Scripts/.config/degauss/degauss-user.toml`:

```toml
[library_folders]
Arcade = ["/media/fat/_Ongo/_Arcade"]
C64 = ["Extra C64"]
```

Keys are the stable `id` values in `systems.toml`, such as `Arcade` and `C64`.
These folders are appended to the selected system table's existing folders;
normal Arcade and future shipped additions remain available. Absolute paths
are used directly. Relative names use the existing `game_roots` order, with
the first matching root winning for each name. This does not add a new system.

Restart Degauss after changing this file, then use **Rebuild This System List**
for each affected existing library to add or remove its cached entries.
**Options → Library → Show Systems with No Games** makes a hidden empty library
available to enter and rebuild. Other libraries need no rebuild. Multiple locations appear as separate folder
rows, each with its own gamelist and artwork. Equal folder names show their
paths so the locations can be distinguished. Keep existing MRA/MGL files in
place, including an isolated collection's support-core directory.

These folder declarations survive updates and are not rewritten by Options. Removing an
entry restores the system table's normal locations after the same restart
and system rebuild. Invalid declarations follow the user-file error handling
below; absent optional directories follow normal folder discovery.

#### Other overrides

Create `degauss-user.toml` beside `degauss.toml`, normally at
`/media/fat/Scripts/.config/degauss/degauss-user.toml`, only when manual
configuration is needed. Updates deliver `degauss.toml`, not your user file.
With `--config`, the user file is looked for beside the selected configuration.

Put only intentionally overridden values in it. Keys omitted at the root or
inside a section retain the shipped defaults. Arrays replace the complete
array and keep the order you supply. For example, to wait for a mounted share:

```toml
wait_for_mounts = ["/media/fat/cifs"]
```

Manual settings include `game_roots` (game search locations and order),
`wait_for_mounts` (required startup mounts), `menu_root` (a custom MiSTer menu
root), and optional artwork tuning `cover_size` and `art_cache` under `[app]`.
Launch declarations use [`core_overrides`](#persistent-core-declarations), keyed
by stable system and compatible-profile IDs.
For example, changing only the decode size requires:

```toml
[app]
cover_size = 400
```

Do not copy all defaults into the user file. UI preferences remain in
`settings.toml`; edit and save colours through **Options → Appearance → Theme
→ press A**. Saving or deleting a [custom AI prompt](#discover-with-ai-create-and-add-an-api-key) edits only
`[ai_prompts]` in the user file. Ordinary Options changes do not rewrite it. An unreadable or
invalid user file is ignored for that run, with its path and underlying cause
in `/tmp/degauss.log`; the base configuration, UI preferences and themes still
apply. No partial overrides are used.
`--check-install` reports an invalid or unreadable user file separately.

Move only custom values you manually edited in degauss.toml into
degauss-user.toml once, keeping any required TOML section headers, so future
updates preserve them. Preferences chosen in Options and saved themes do not
need moving.

### Themes and colours

Edit all ten palette colours through **Options → Appearance → Theme → press
A**, then save a named theme. The colours are roles rather than fixed hues:

| Role | Does |
|---|---|
| `background` | The ground behind everything |
| `panel` | The title strip across the top of menu screens |
| `surface` | Raised surfaces: cards, the artwork plate, modal panels |
| `bar` | The strip along the bottom, darker so its small text reads |
| `text` | Ordinary text |
| `text_dim` | Secondary text: counts, hints, the clock |
| `accent` | The selection bar and focus ring |
| `accent_text` | Text drawn on top of `accent` |
| `state` | Toggles, progress, anything that is "on" |
| `favorite` | The favourite markers |

A theme is one `.toml` file in the `themes/` folder beside `degauss.toml`
(`Scripts/.config/degauss/themes/` on a card), naming any of those ten
roles, and its file stem is its name in the **Theme** row of Options.
The roles go in as bare keys or under a `[colors]` header in a theme file.
Roles it does not name use the shipped palette. One
more key, `logo`, at the top level, draws the wordmark as a flat
silhouette in that colour; leave it out and the wordmark keeps its own
three colours. The optional top-level `logo_opacity` is an integer from
`0` to `100`: `0` keeps the original three-colour artwork, `100` uses only
the selected `logo` colour, and values between them blend the two without
making the wordmark transparent. Leave it out and a named `logo` colour
keeps the fully monochrome result used before this setting existed.

The optional top-level `font` sets the theme's default typeface when that
theme is selected. Its values are `smooth`, `pixel`, `smooth 2` and
`pixel 2`. A theme without `font`, or with an unrecognised font, uses the
system-wide **Text** choice. It never inherits the font of the theme selected
before it. An unrecognised value is also reported. After selecting a theme,
**Text** remains an independent option: changing it overrides the current
theme default and that choice continues across restarts.

The optional top-level `text_size` sets list and menu text to `smaller`,
`small`, `default`, `large` or `larger`. It does not change the number of
rows, artwork, the bottom bar, dialogs or Theme Editor controls. Themes
without this key retain the original Default size. The same setting is
available as **List text size** in the Theme Editor, with a live preview.

A theme can be five lines. `themes/Night.toml`:

```toml
font = "pixel 2"
background = "#101318"
accent = "#33FF33"
logo = "#33FF33"
logo_opacity = 80
```

picks a darker ground, a green selection bar and a wordmark blended 80%
towards green from its original colours, and
every other colour uses the base palette. The on-device editor can save a
complete theme without manually editing configuration files.

Six themes are available as starting points: `Amber`, `Mono`,
`Blue-Orange`, `Green Mono`, `Modern` and `Neon`. `Green Mono` defaults to
Pixel 2, `Neon` to Pixel, and `Modern` to Smooth 2. The three older file-based
themes do not set a font, so they use the system-wide Text choice. None of the six
names `favorite`, so the hearts keep your own favourite colour under every
palette: red unless changed in your saved theme.

The updater manages the `Amber`, `Mono` and `Blue-Orange` files, so edits
to those files are overwritten on the next update. Copy one under a new
file name to keep your version. `Green Mono`, `Modern` and `Neon` are built into the
program, so an update does not write files with those names. A theme file
on the card with the same name takes precedence.

The card-theme folder is read once at startup, so a file added while Degauss
is running appears after the next start. `Green Mono`, `Modern` and `Neon` remain
available without files because they are built into Degauss. The chosen theme
is remembered by name in `settings.toml`. If that name resolves to neither a
built-in theme nor a valid card-theme file, Degauss uses the standard palette
and a message says so on the first screen (unless a library read starts at
the same time and takes the screen first) and in `/tmp/degauss.log`. A
same-name card file takes precedence over a built-in; if that file is broken,
Degauss reports it instead of concealing it with the built-in theme.

#### Editing a theme on-device

Highlight **Theme** in **Options → Appearance** and press A. The editor starts from the
currently selected palette and previews every change immediately.

| Control | Does |
|---|---|
| **up / down** | choose a colour role or control; in the continuous picker, choose the red, green or blue channel; in hexadecimal editing, change the selected digit with an immediate preview |
| **left / right** | choose another starting point, change the theme's Default text or List text size, change the selected RGB channel through its smooth gradient in five-unit steps (hold to repeat), switch logo colour between Original and Selection, change logo colour mix in five-percent steps, or select a hexadecimal digit |
| **A** | open the continuous colour picker, apply the already-live colour, or activate Save changes, Save as and other controls |
| **X** | choose another palette role and swap its exact colour with the selected role; switch between the continuous picker and exact hexadecimal editing; in the name grid, delete one character |
| **Y** | restore the colour that was present when the picker opened; in the name grid, cycle lowercase, uppercase and symbol pages |
| **B** | cancel the current edit or leave the editor; changed themes require explicit discard confirmation |

An editor-created theme has **Save changes**, which updates that theme under
the same name, and **Save as**, which keeps it and creates another theme.
Built-in and hand-written themes remain protected and offer **Save as** only.
Updating is transactional: if the replacement or settings cannot be saved,
the previous theme file remains usable and the error stays on screen.

**Save as** opens a paged controller-operated name grid. **Y** cycles its
lowercase, uppercase and symbol pages, **X** deletes one character, **SP**
enters a space and **Clear** clears the complete name. Its green checkmark
saves and its red X cancels. Saving writes a complete
`.toml` file into `Scripts/.config/degauss/themes/`, selects it, and stores
its name in `settings.toml`; the default text and list-size choices remain part of the theme
file. Names use the characters shown on the grid; `\`, `/`, `:`, `*`, `?`,
`"`, `<`, `>` and `|` are excluded because they cannot be used in these
filenames. An existing theme is never overwritten. A save error remains on
screen and the unsaved draft stays in the editor.

A theme saved by this editor also has a **Delete theme** control. Existing
canonical editor-saved themes are recognised too. Deletion requires
confirmation and removes only that selected custom theme; shipped themes do
not expose this control.

#### Proposing a theme for an official release

Start from the complete [`theme-template.toml`](docs/theme-template.toml),
change all ten colour roles, and test the file in Degauss. Put it in
`/media/fat/Scripts/.config/degauss/themes/` under a new file name and restart
Degauss. The file name without `.toml` is the name shown in **Theme** under
Options. The optional top-level `logo` key can colour the wordmark; leave it
out to keep the original three-colour wordmark.

Open a [Theme proposal](../../issues/new?template=theme.yml), paste the complete
TOML, and attach at least one screenshot showing the theme in Degauss. Do not
include private information in the screenshot.

A proposal becomes eligible for release review when at least three distinct
GitHub accounts other than the submitter each add a comment whose complete
voting line is:

```text
Vote: include
```

Reactions, repeated comments from the same account, the submitter's own comment,
and comments with different voting text do not count. Reaching three eligible
comments does not guarantee inclusion. The theme must still parse, keep every UI
role readable, and pass the project checks.

## Artwork and metadata

Degauss reads `gamelist.xml` in the EmulationStation format, in the same
folder as the games. Paths inside it are relative to that folder. Normal
browsing is read-only. Only the optional scraper described below writes a
gamelist, and only after you explicitly start a scrape.

The minimum useful entry is a path, a name and a picture:

```xml
<gameList>
  <game>
    <path>./Boulder Dash.d64</path>
    <name>Boulder Dash</name>
    <screenshot>./media/screenshot/Boulder Dash.png</screenshot>
  </game>
</gameList>
```

Everything Degauss reads, in one entry:

```xml
<game>
  <path>./Gran Turismo 2 (Arcade Mode).chd</path>
  <name>Gran Turismo 2 (Arcade Mode)</name>
  <desc>Gran Turismo 2 is fundamentally based on the racing game genre.</desc>
  <publisher>Sony Computer Entertainment</publisher>
  <developer>Polyphony Digital</developer>
  <releasedate>19991223T000000</releasedate>
  <players>1-2</players>
  <lang>en</lang>
  <genre>Racing</genre>
  <favorite>false</favorite>
  <image>./media/covers/gt2.png</image>
  <screenshot>./media/screenshot/gt2.png</screenshot>
  <thumbnail>./media/thumbs/gt2.png</thumbnail>
</game>
```

`<image>`, `<screenshot>` and `<thumbnail>` are all read, in that order of
preference. `<releasedate>` is the EmulationStation timestamp form and is
shown as a date; a month or day of zero means only the year is claimed.
Only `<path>` is required.

The same file works for every system, awkward ones included. What changes
is only what `<path>` points at:

```xml
<!-- AmigaVision: a title inside the disk image, not a file on the card -->
<game>
  <path>./Games/Zool 2 (AGA)[en]</path>
  <name>Zool 2 (AGA)[en]</name>
  <image>./media/screenshots/zool2.png</image>
</game>

<!-- Neo Geo: a ROM set is a folder of ROMs, or a ZIP of them -->
<game>
  <path>./mslug</path>
  <name>Metal Slug</name>
  <screenshot>./media/screenshot/mslug.png</screenshot>
</game>
<game>
  <path>./mslug.zip</path>
  <name>Metal Slug</name>
  <screenshot>./media/screenshot/mslug.png</screenshot>
</game>

<!-- Arcade: an .mra names its own core and ROM set -->
<game>
  <path>./DoDonPachi (World, 1997 25 Master Ver.).mra</path>
  <name>DoDonPachi</name>
  <screenshot>./media/screenshot/ddonpach.png</screenshot>
</game>
```

### Using MiSTer Game Artwork Databases

Degauss can also read the local [MiSTer Game Artwork Databases](https://github.com/chipster6502/MiSTer_artwork_pack)
installed by MiSTer's Update All and Downloader tools. **Automatic** is the
default when no per-system source choice has been saved. **Options → Library →
Automatic Data Source** sets its priority:

- **Gamelist First** is the default and preserves existing behaviour. A
  `gamelist.xml` in any library root keeps the system on Gamelist; otherwise
  Degauss looks for an installed pack.
- **Artwork Pack First** offers or reuses an installed pack when available;
  otherwise the system uses Gamelist.

This option never rewrites explicit per-system choices. In either priority,
pack discovery stays lazy: when the relevant Automatic system is entered,
Degauss looks under `docs` on SD, then USB0 through USB7, and asks before
reading an unprepared pack:

```text
Artwork Pack Available

An installed Artwork Pack was found for NES. Prepare its artwork and metadata now?

A Prepare   B Not Now
```

**Prepare** reads the pack and matches that one system's games, with the
same progress, Details and **B Cancel** as a system rebuild; the system
opens with the pack's artwork and metadata once the result is installed.
**Not Now** opens the system with its ordinary data and is remembered for
that pack as it is, so the same unchanged pack is not asked about at every
entry; a pack that has changed since is offered again. Any other press takes
the question down without deciding anything. A system you never enter causes
no pack work at all, however many packs are installed, and installing every
pack through Update All does not make the first run prepare them. With
neither a gamelist nor a pack, the usual filesystem presentation remains
available. A candidate location that cannot be looked at is reported, not
silently skipped to another source; a `docs`, or a mapped Artwork folder
under it, that is a link to somewhere outside its own mount is not offered,
and `degauss.log` says so. Existing
saved Artwork Pack locations retain their meaning.

Older settings did not record an explicit Gamelist choice. An existing settings
file without a saved Pack choice therefore uses Automatic, so an installed pack
is offered according to the global priority when the system is entered.
Choosing **Gamelist** now saves that explicit choice. No migration or reset is
needed. If the new global setting is absent, it resolves to **Gamelist First**, so
existing installations retain their current source behaviour.

Install and update a database through **Update All → Settings → Extra Content
→ Game Artwork DBs**. Update All also chooses its 2D, 3D or mixed artwork
style. Degauss does not download, update, repair, change the style of or
uninstall these databases; it reads whichever complete local style those
tools installed.

Databases can also be downloaded directly from the original
[MiSTer Game Artwork Databases repository](https://github.com/chipster6502/MiSTer_artwork_pack).
Degauss reads the installed database in place rather than importing or copying it.
**Game Data Source** is selected separately for each supported system from its
**X Actions → Library** menu. **Options → Library → Automatic Data Source**
changes only the priority used by systems still set to Automatic.
**Default Artwork Pack** separately chooses Box Art, Screenshot or Title Screen
for systems without an explicit pack choice, including those set to **Use Global**.

To choose a pack manually:

1. Highlight a supported system, or browse inside it, and press **X**.
2. Open **Library → Game Data Source**.
3. Choose **Artwork Pack**, then **Use Global**, **Box Art**, **Screenshot** or
   **Title Screen**. Use Global follows **Options → Library → Default Artwork Pack**.
   Existing explicit choices and legacy saved Box Art locations remain unchanged.
4. Confirm the detected `docs` location for that picture type. If more than one installation is
   present, choose the one Degauss should use.

Degauss checks the normal SD, USB and network mount points and the mounts used
by configured game roots. Each picture type reads its own folder and tables:

| Picture type | Installed folder | Images |
| --- | --- | --- |
| Box Art | `docs/<System>/Artwork` | JPEG, including the installed 2D, 3D or MixRBV2 style |
| Screenshot | `docs/<System>/Screenshots` | PNG gameplay captures |
| Title Screen | `docs/<System>/Titles` | PNG title screens |

A normal Box Art installation is under `docs/<System>/Artwork`, for example
`/media/fat/docs/SuperGrafx/Artwork` or
`/media/usb0/docs/SuperGrafx/Artwork`. Games and artwork do not have to be on
the same device. A directory browser is available for a valid installation in
another permitted MiSTer storage location; it starts at `/media`, above the
normal SD, USB, network and CIFS mount directories. A directory whose mapped
Artwork folder is a link to somewhere outside that permitted storage is not
accepted as a pack, and `degauss.log` names the folder.

Screenshot and Title Screen packs install separately through Update All;
either can be selected without installing Box Art. Degauss shows one selected
picture type in the existing artwork area, together with that pack's metadata.
Switching types prepares only the affected system and keeps the previous
choice if preparation fails or is cancelled. Manual matches are kept
separately for each picture type. Existing Box Art settings, preparation and
manual matches remain usable without a reset or migration.

The choice applies to the complete system, including all of its game folders.
Neo Geo and Neo Geo MVS share one choice because they use the same library and
database; what they share is the saved mode, so under Automatic each of the
two is still asked about, prepared and remembered on its own. Favourites have
no separate choice: each one follows the current source of the system that
owns its game.

The source menu shows both the saved mode and its effective source, for example
**Automatic (Using: Gamelist)**. Under Gamelist First, a root `gamelist.xml`
takes the system back to Gamelist at the next entry and next start. Under
Artwork Pack First, an accepted prepared pack stays in use when a gamelist is
also present. Switching the global priority leaves prepared Pack state intact,
so an unchanged Pack is reused without another scan. A previous **Not Now**
decision remains respected for that same Pack state. Automatic checks only
standard SD/USB locations; the explicit Pack picker continues to support
network and custom locations.

What a preparation remembers is written beside the system's cache: the
system, the pack location, a signature of the pack's tables, the language the
descriptions were prepared for, the version of the matching rules and the
list the mapping was prepared from. Entering the system again, after a game or
a restart, checks that signature against the pack with a handful of file
stats, then opens at once: no table is parsed, no row is walked and no ROM
is checked again. The manifest, whose size grows with the number of images
in the pack, is read and checksummed again only when the Artwork directory
or the manifest's own size or time changed. The stats cover the tables that
were there at preparation and the fixed names, `index.tsv`, `gameinfo.tsv`,
`manifest.tsv` and the synopsis tables of the preferred language and of
English; a synopsis in another language added later is picked up by
**Rebuild This System List**. Images are read from the pack on demand as
before, so an image replaced at its path shows its new picture without any
rebuild: a file renamed into place, added or removed shows, or stops
showing, at the next entry; a file overwritten in place, or copied over its
existing name, at the next start or after **Rebuild This System List**. The
mapping itself is not touched by any of these; only the pack's completeness
warning waits for the next preparation. Favourites and the
screensaver use the same written-down mapping; a system that has not been
prepared contributes its ordinary data to them. A state file beside the
cache that cannot be read is reported when the system is entered, and
nothing is asked or written over it.

When the check finds that a table, the pack location, the language or the
system's own list has changed since the preparation, Degauss asks before doing
the work again:

```text
Artwork Pack Changed

The installed Artwork Pack data for NES has changed. Update its prepared artwork and metadata now?

A Update   B Keep Current
```

**Update** prepares that one system again and replaces the previous result
only once the new one is complete. **Keep Current** keeps browsing on the
previous mapping and is remembered for that change, so it is not asked about
again until the pack, the language or the system's own list changes once
more. When the system's own list changed,
after **Rebuild All System Lists**, the previous mapping is applied to the
new list: games it knows keep their pack data. If only the game list changed,
you can use **Artwork Pack Match** for a new game without preparing the
whole pack again. When the prepared list itself is gone,
there is no previous result to keep, and **Keep Current** opens the system
with its ordinary data. The system's prepared data is never written again
without one of these answers. An image added or removed is not a change to
the mapping and asks nothing: the picture shows, or stops showing, at the
next entry, and the pack's completeness is looked at again at the next
preparation. **Rebuild This System List** is the
deliberate way to prepare the current pack whatever was kept, and on a system
whose pack was declined it asks the question again first. A cancelled or
failed preparation writes nothing: without a previous result the system
opens with its ordinary data, with one the previous result stays in use, and
the next entry asks again. If the storage holding a prepared pack is missing,
the system says so at every entry while it is missing, and opens on its
ordinary rows only behind that message; the prepared result is kept for when
the storage is back, and the favourites and the screensaver use it again as
soon as it is. Two systems that share one database, such as Neo Geo and
Neo Geo MVS, are each asked about and prepared on their own.

Explicit choices need no question: **Artwork Pack** is the consent, and the
pack is prepared as the source is switched; **Gamelist** stops every pack
check and question for that system. Caches prepared by the previous release
keep working: each is tied to its pack the first time its system is entered,
by one worker read with the usual overlay, and reused from then on. Nothing
is reprocessed at startup and nothing needs a reset. A cache that no longer
matches the pack installed now is kept and asked about instead, with the
same **Artwork Pack Changed** question: there is no current result to keep
browsing on, so **Keep Current** keeps the file but opens the system with
its ordinary data; **Rebuild This System List**, and **Update** when it
asks, is the way to use the pack again.

The two effective sources are deliberately exclusive:

- **Gamelist** is an explicit saved choice, even without XML, and uses the
  existing `gamelist.xml` name, artwork and metadata. It disables automatic
  pack selection until Automatic is chosen again.
- **Artwork Pack** uses only the selected local database for game artwork,
  display name, year, genre, developer, players and description.

If an individual game or field is absent from the database, Degauss keeps the
filesystem-derived game name and leaves that artwork or field empty. It never
fills the gap from the gamelist or ScreenScraper. Publisher and game language
also remain empty because the database format does not provide them. A folder
showing its game's artwork takes that picture from the selected source too, and
keeps the system logo while the Pack is unusable or has no picture for the
game. System logos and category images remain independent of this choice.

MRA entries are matched by their `<setname>`, including MGLs that point to an
MRA. Large embedded hexadecimal ROM, patch and cheat payloads do not impose a
whole-file size limit on that lookup. XML identity metadata remains bounded to
1 MiB; this is separate from artwork image limits. A descriptor Degauss cannot
read (missing or a dangling link, unreadable, malformed XML, an MGL chain that
loops or runs past eight files, or one whose game is missing or found in two
of its system's folders) is left out of the pack mapping only: the game stays
listed with its filesystem name and no pack artwork, the preparation finishes
as "prepared with problems" saying how many games and why, each path is
written to `/tmp/degauss.log`, and **Rebuild This System List** after
repairing the file matches it normally. A missing or unreadable database
location, a damaged database, a cache that cannot be written, or a read
error that is the process's or the storage's rather than the file's (out of
file descriptors or memory, a device error) still stops the whole
preparation and keeps the previous complete result.

An MGL is read the way MiSTer Main reads it. A `<file path>` written
absolute is used as written. Any other path, `./` and `../` forms
included, is looked for under the core's home directory, never beside the
MGL: `games/<setname>` when the MGL carries a `<setname>` (without
`same_dir="1"`), otherwise the core's own games folder, found in the same
storage order as the system folders. An MGL for one of the systems in the
table is identified by the game it names, its last `<file>`, as before. An
MGL for a core outside the table, such as an arcade core with its ROM set
spelled out as several files under `_Arcade`, is identified by its own name
and `<setname>`: every file it names by a non-absolute path has to exist
under that home directory, and none of them is hashed. A file present in two of a system's
folders at once is reported in `/tmp/degauss.log` and left unmatched rather
than picked by folder order. A `<setname>` that is not one folder name (a
`/`, `.` or `..` step in it) is looked for nowhere, so a `<setname>` cannot
lead that home directory lookup outside the game roots; a `<file path>`
written absolute is used as written, wherever it points.
Neo Geo ROM sets, zipped
or unzipped, are matched by their set name (the ZIP's stem or the folder's
name), which the Neo Geo database indexes with every catalogue alias; a set is
never opened or hashed for the lookup.

Selecting an Artwork Pack never edits or removes the existing gamelist or its
media. Choose **Gamelist** again to restore them immediately. While Artwork
Pack is selected, that system's scrape entries in Actions are hidden and
**Scrape All Systems** reports it as skipped before checking scraper login or
making a request.

#### Correct a missing or wrong Pack match

While a game uses Artwork Pack data, open **X Actions → Game → Artwork Pack
Match**. Choose from up to eight nearby names with picture previews, or use
**Search Pack...** (X) to enter a title. A applies that entry's artwork and
metadata to the selected game; B leaves without saving.

The choice is saved in Degauss's `settings.toml`, outside the pack. No pack
file is edited and no image is copied. The game's launch target is unchanged,
and the same choice appears in Favourites, Last Played and Attract Mode.
**Automatic Match** removes the choice and restores normal matching.

Choices refer to the pack's index names. When accepting a normal pack update
or rebuilding the system list, they resolve against the updated data, including
corrected pictures. If a saved name disappears, Degauss reports the unavailable
match rather than choosing a different game. Select another entry or Automatic
Match to clear it. Switching to Gamelist keeps saved Pack choices but does not
use them until Pack is selected again.

This matches games to pictures already in the pack. It does not scrape new
pictures or fill Pack gaps from a gamelist. To use scraped pictures for a
system, select **Gamelist** as its Game Data Source.

Degauss rechecks a selected database when the system is entered, with the
lightweight signature described above. After Update All replaces a style or
updates the database, leave and reopen the system: it asks whether to update
the prepared result. A damaged database is reported as incomplete once per
database state: dismissing the warning writes it down in
`artwork-pack-warnings.toml` beside `settings.toml`, so it does not come back
after a game launch or a restart until the selected location, the database
content, its health or its diagnostic changes. A missing or invalid database
is reported again at every start of Degauss; it remains selected and produces
no stale or gamelist fallback data. Reconnect its storage, repair it through
Update All, or choose **Gamelist**. The complete diagnostic is still written
to `/tmp/degauss.log` and printed by `--system <id> --report`; delete
`artwork-pack-warnings.toml` and restart Degauss to see acknowledged warnings
again. Games remain browseable and launchable from their normal filesystem
entries.

Only systems with a reviewed database mapping show **Game Data Source**.
Currently supported systems are 3DO, Amiga CD32, Arcade, Atari 2600, Atari
5200, Atari 7800, Atari Lynx, CD-i, ColecoVision, FDS, Game Boy, Game Boy 2P,
Game Boy Color, Super Game Boy, GBA, GBA 2P, Game Gear, Game Gear 2P, Genesis,
Intellivision, Jaguar, Mega CD, Nintendo 64, Neo Geo, Neo Geo MVS, Neo Geo CD,
Neo Geo Pocket, Neo Geo Pocket Color, NES, Odyssey 2, PlayStation, Sega 32X,
SG-1000, Master System, SNES, Saturn, SuperGrafx, TurboGrafx-16,
TurboGrafx-16 CD, Vectrex, Virtual Boy, WonderSwan and WonderSwan Color.

### Scraping with ScreenScraper

Degauss can create or update these same gamelists from
[ScreenScraper.fr](https://www.screenscraper.fr). A free ScreenScraper account
is required. Open **Y Menu → Options → Library → Scrape All Systems** for the whole card, or press
**X** to open **Actions → Library** and choose **Scrape This System**, **Scrape This Folder**
or **Scrape This Game**. The master Favourites shelf is never a scrape target.

Official Degauss binaries already contain the application authorization needed
to contact ScreenScraper. Users enter only their own ScreenScraper username and
password.

Enter the ScreenScraper account username and password, then choose separate
policies for pictures and metadata:

| Setting | Behaviour |
|---|---|
| **Images: Off** | Never downloads or changes artwork. |
| **Images: Missing only** | Keeps the effective `<image>`, `<screenshot>` or `<thumbnail>` when its file exists, and fetches a picture only when artwork is absent or broken. |
| **Images: Replace existing** | Downloads the selected ScreenScraper media and makes it the entry's `<image>`. The previous media file is not overwritten or deleted. |
| **Metadata: Off** | Never changes metadata. |
| **Metadata: Fill missing** | Fills empty fields and preserves every non-empty local or inherited value. A folder, system or all-systems run treats an entry with any non-empty local or inherited field as complete; **Scrape This Game** and **Search Manually** fill its empty fields one by one. |
| **Metadata: Replace existing** | Replaces only fields ScreenScraper actually returned. A missing upstream value never erases a local one. |

Both settings cannot be Off when a scrape starts. The metadata fields are
name, description, publisher, developer, release date, players, genre and
language.

Pictures and metadata are checked independently before any ScreenScraper
request. Under **Images: Missing only** a picture is requested only when the
effective image is absent or its file does not exist. In a folder, system or
all-systems run, **Metadata: Fill missing** requests metadata only when every
one of the eight fields is empty: a game with an existing picture and at
least one non-empty local or inherited field is skipped without a request, so
a blank language, publisher or other optional field does not send the same
games back on every run. An entry with metadata but no picture receives only
its picture; an entry with a picture but no metadata receives only metadata,
and its picture is not downloaded again. **Scrape This Game** and **Search
Manually** keep filling individual empty fields, because choosing one game is
permission to complete that record field by field; a field ScreenScraper does
not supply remains blank and is retried on the next single-game scrape.
**Replace existing** requests and replaces the selected data as before.

Ordinary ROM files are matched by CRC32, MD5 and SHA-1 when they are no more
than 64 MiB. Larger files, archives, `.mgl`, `.mra` and other wrappers use an
exact normalised-title search instead. A unique exact match is applied
automatically. If **Scrape This Game** finds no exact match or more than one,
Degauss shows the available candidates and previews the highlighted game's
artwork. Press **A** to confirm one, **X** to edit the pre-filled search title
and try again, or **B** to leave the game untouched. A search with no suitable
result stays editable so a shorter or alternative title can be tried.

An exact hash match uses the matched ROM's region for its regional title,
release date and artwork when ScreenScraper supplies them. The configured or
account region remains the fallback and continues to control title searches.
Neither is required: if no region is selected, scraping uses the normal
order of available regional titles and artwork.

For a direct title search without first running automatic matching, open
**Scrape This Game** and select **Search Manually**, immediately below
**Start Scraping**. It searches the selected game's system using its pre-filled
title. The same candidate picker lets you edit the title, preview a match and
confirm its use. **B** returns to the single-game scraper settings. The account,
password-storage confirmation and chosen Metadata policy still apply.
Accepting a manual match replaces its picture even with **Images: Missing only**;
**Images: Off** still downloads no picture. This action
is available only for an individual game, not folder, system or all-system jobs.

With **ScreenScraper**, you can also replace the search title with `id:`
and the game's ScreenScraper number. For example, enter `id:114416` for
**M.U.L.E.** on Commodore 64. The game must match the selected system.
In Arcade, this includes games ScreenScraper groups under MAME, such as
**Batman** (Atari Classics, `id:40160`).
Preview and confirm it as usual. This also works in Web Access.

Use Search Manually when an automatic match was wrong. To correct existing
metadata, set **Metadata: Replace existing** before confirming the replacement
match. Automatic single-game and batch scraping still respect **Images: Missing
only**. These rules also apply to Libretro.

Folder, system and all-systems scrapes never stop for a match choice. Missing
and ambiguous ScreenScraper matches are counted, skipped without changes, and the remaining
games continue. A search ScreenScraper rejects for one game, or a genuine
ScreenScraper answer for one game whose content cannot be read, is counted
as failed for that game and the run continues. If only the picture request
is rejected, any metadata the run was also asked to fill for that game is
still written and the game is listed with the picture error; a game whose
metadata was already complete is only listed. A file whose name leaves
nothing to search for once its extension and dump tags are removed is
counted as missing with the reason "no searchable title" and no title search
is sent, although a hash lookup is still made for a file that can be hashed.
A network failure, a rejected login, a rate limit, a service outage, a
refused client, an exhausted allowance, a request address reported as
incomplete (Degauss sends the same fields for every game) or a response that
is not a ScreenScraper answer at all (an empty body, a body that is neither
text nor XML, or a maintenance or intermediary page) stops the run. The log
names the rejection or page behind each of these. Unsupported systems are
also skipped and counted. If two systems use the same folder but require
different ScreenScraper platform IDs, the all-systems scrape skips that
shared target; a per-system scrape remains available.

Symlinked copies share a single scrape and gamelist update only when they point
to the same physical file and the same existing gamelist entry; extra paths
are counted as **Linked copies**. Conflicting mappings to different files and
ambiguous entries are reported as errors. During **Checking existing data**,
planning shows known totals and can be cancelled.

During a run, the progress dashboard shows current work, game progress,
written, unchanged, unresolved and failed counts. **A Details** opens a
scrollable report with status, scope, current title, completed/total, written,
unchanged, linked copies, unresolved and skipped/error breakdowns, allowance,
throughput and the last problem. After the run, the report continues with
every game the run attempted and could not resolve, one row per game with
its reason: "no match", "no searchable title", the number of matches (for
example "3 matches"), "no image", or the message of a failed lookup,
download or gamelist write. A game whose image failed, or whose match has
no image, is listed even when its metadata was written, so the rows agree
with the "no image" count. Games not reached before a failure or
cancellation are not listed. A missing, ambiguous or rejected
game can then be found and scraped individually. **B Overview** returns
without cancelling.
The report retains
worker counts, account limits reported by ScreenScraper and Degauss's allowance
estimate. Another
program using the same account can change the server's counters while the run
is in progress. The estimate covers API lookups, not the separate media-file
transfers. Media transfers obey the download-speed limit reported for the
account. On the running dashboard, press **B**, then confirm, to cancel. Cancellation stops card
enumeration and new requests, and safely finishes installing results that
already completed.

After results are saved, **Refreshing Lists** rebuilds each affected system's
complete list, including after a single-game scrape. This work runs in a
Degauss-owned worker, with the system/folder and read counts shown while the
interface remains responsive. It is not a targeted one-game refresh. The
dashboard shows safe finishing until that work completes; Details remains
available. An archive or member a refresh skips is shown as the last problem,
named by the system, and is not counted as a failed system. No helper or
background service stays running after Degauss exits.

Connection and server failures remain on the progress screen until they are
dismissed. The on-screen message is kept concise; technical curl and HTTP
details are written to `/tmp/degauss.log`. Degauss never writes its own
request URLs or login data there; a server error text quoted in the log is
cut to one line and has its login and developer credential parameters
replaced by "[redacted]".
Degauss allows 10 seconds to establish each connection and 60 seconds for an
ordinary API request. An image transfer receives 60 to 300 seconds according
to its size and the account's reported speed. Retryable failures receive up
to three attempts, and the whole operation remains cancellable while waiting.

Downloaded pictures go under `media/screenscraper/` beside the gamelist and
use content-based names. Degauss inspects each gamelist once before network
work and performs at most one replacement per scrape run, after validating
the complete proposed XML with its normal reader. Before changing an existing
gamelist it writes one timestamped
`gamelist.xml.degauss-scraper-*.bak` copy beside it. Backups are never
overwritten or removed, so they can be deleted manually after the result has
been checked. Existing comments, attributes, unknown fields and unrelated
entries are preserved. A malformed or ambiguous gamelist is reported and
left byte-for-byte unchanged. After a failed gamelist write, Degauss removes a
picture created by that run only when the current gamelist can be parsed and
proves the file is unreferenced. If that cannot be established safely, the
content-named file is retained for manual review.

The account password is stored as plain text in `screenscraper.toml` beside
`settings.toml`, because FAT and exFAT cards do not provide private Unix file
permissions. Degauss asks for confirmation before saving it, masks it on
screen, never puts it in logs or process arguments, and provides **Clear saved
login**. External USB and network storage need no special scraper setting:
the same resolved system folders used by the browser determine where each
gamelist and media directory are written.

Choose **Default Image** in Scrape All Systems to set the global artwork type:
Screenshot, Box Art (2D), or Box Art (3D). A system, folder or single-game
scraper instead offers **System Image**, which applies to that entire system.
Its default, **Use Global**, follows Default Image. For example, choose 2D
box art globally and Screenshot for Arcade. Scrape All and manual-match
previews respect each system's choice. Favourites display the artwork of
their original games, so they do not need a separate scraper preference.

Changing the image type does not replace existing pictures under Missing
Only. Choose Images: Replace existing when replacing already downloaded
artwork. If the chosen type is unavailable, Degauss reports missing media
instead of silently selecting another type. Artwork Pack systems remain
excluded from scraping.

Advanced settings can be edited directly in the same `screenscraper.toml`.
They are optional; omitting them keeps the defaults shown here:

```toml
# Omit region to use the account's preferred region.
region = "us"
language = "en"
hash_limit_mib = 64
max_media_mib = 32
media_type = "ss"

[system_media_types]
Arcade = "box-2D"

[system_ids]
"ExactDegaussSystemId" = 123
```

`hash_limit_mib` controls the largest ordinary ROM Degauss will hash (1–4096
MiB); larger and wrapper/disc files use title matching. `max_media_mib` limits
one downloaded picture (1–256 MiB). `media_type` is the ScreenScraper media
type, with `ss` meaning gameplay screenshot. The optional `system_media_types`
table overrides it for individual Degauss system IDs, matched
case-insensitively. Removing an entry restores the global type. Existing
custom media types remain supported in the file. A `system_ids` entry maps a
Degauss system ID, matched case-insensitively, to a positive ScreenScraper
platform ID. It is intended only for a missing or deliberately overridden
platform mapping; an invalid or ambiguous override can associate the wrong
game, so verify both IDs before using it.

### Scraping with Libretro

Open the same **Scrape This Game**, **Scrape This Folder**, **Scrape This System**
or **Scrape All Systems** screen and change **Scraping Source** to **Libretro**.
No account is required. ScreenScraper remains the default and its saved login
and artwork choices are kept when switching sources.

Libretro supplies **Screenshot**, **Box Art** and **Title Screen** choices.
The existing Images and Metadata policies, manual match selection, progress,
cancellation, XML backups and list refresh apply to both sources. Artwork Pack
systems remain excluded. Downloaded pictures go into `media/libretro` beside
the system's gamelist; no ROM, Artwork Pack or previously downloaded picture
is overwritten.

The relevant public [Libretro database](https://github.com/libretro/libretro-database)
is downloaded only when an explicit scrape or manual search needs it, then
reused from `cache/libretro` beside Degauss's settings. No database or image
download runs at startup or during normal browsing. An invalid cached database
is reported as an error; it is not silently replaced. To refresh a database,
exit Degauss, remove only its `.rdb` file from that cache and scrape again.

Ordinary ROMs use bounded CRC32, MD5 and SHA-1 matching, including renamed
files. Libretro hashing is limited to 64 MiB or the configured smaller limit.
Disc/container/launcher files use names, not the hash of an MRA, MGL, CHD,
CUE or ZIP wrapper. Uncertain regions/revisions require manual selection.
Supported systems are mapped explicitly to their own database, rather than
guessed from display labels. Unsupported or unmatched games remain playable.
This does not add disc-serial or CHD parsing. Serial-only database records are
not game matches; supported disc games still use their database titles.

Only supplied metadata fields are written. Hash-only database records can
provide their metadata without inventing a title or artwork. Missing artwork is reported
separately from network, timeout, HTTP, database and image errors. Thumbnail
names use the confirmed database title and Libretro's character/URL rules;
short-name artwork is tried only when that name identifies one database entry.
See the [Libretro thumbnail conventions](https://docs.libretro.com/guides/roms-playlists-thumbnails/#custom-thumbnails).

Libretro databases are credited to their contributors and licensed under
[CC BY-SA 4.0](https://github.com/libretro/libretro-database/blob/master/LICENSE).
Artwork has separate rights belonging to its creators; see
[Libretro thumbnail credits](https://github.com/libretro-thumbnails/libretro-thumbnails#credits).
Databases and artwork are fetched on request, not bundled with Degauss.
The independent RDB reader uses MIT-licensed MessagePack crates, not
RetroArch's scanner or thumbnail-downloader code.

### Where the gamelist goes

One `gamelist.xml` at the top of each folder a system uses.

Paths inside it are relative to that folder, and subfolders are covered by
the same file. Most systems use a single folder under `/media/fat/games`:

| System | Gamelist |
|---|---|
| Commodore 64 | `/media/fat/games/C64/gamelist.xml` |
| SNES | `/media/fat/games/SNES/gamelist.xml` |
| PlayStation | `/media/fat/games/PSX/gamelist.xml` |
| Amiga | `/media/fat/games/Amiga/gamelist.xml` |
| Neo Geo | `/media/fat/games/NEOGEO/gamelist.xml` |

Some sit outside that folder, and some are spread over several. Every
folder gets its own gamelist, and the system is still shown as one:

| System | Gamelist |
|---|---|
| Arcade | `/media/fat/_Arcade/gamelist.xml` |
| PC (DOS) | `/media/fat/games/AO486/gamelist.xml`<br>`/media/fat/_DOS Games/gamelist.xml`<br>`/media/fat/_Win 3.1 Games/gamelist.xml`<br>`/media/fat/_Win 95 Games/gamelist.xml`<br>`/media/fat/_W95 Games/gamelist.xml` |
| Genesis | `/media/fat/games/MegaDrive/gamelist.xml`<br>`/media/fat/games/Genesis/gamelist.xml` |
| Neo Geo CD | `/media/fat/games/NeoGeo-CD/gamelist.xml`<br>`/media/fat/games/NEOGEO/gamelist.xml` |
| SG-1000 | `/media/fat/games/SG1000/gamelist.xml`<br>`/media/fat/games/Coleco/gamelist.xml`<br>`/media/fat/games/SMS/gamelist.xml` |

Systems that share a folder share its gamelist: Neo Geo and Neo Geo MVS
both read `/media/fat/games/NEOGEO`.

`/media/fat/Scripts/.config/degauss/degauss --list-systems` prints where every
system resolved on your own card, which is the answer for that card.

<details>
<summary>Every system and the folders it reads</summary>

| System | Folders holding its gamelist |
|---|---|
| 3DO | `/media/fat/games/3DO` |
| Adventure Vision | `/media/fat/games/AVision` |
| Amiga | `/media/fat/games/Amiga` |
| Amiga CD32 | `/media/fat/games/AmigaCD32` |
| Amstrad CPC | `/media/fat/games/Amstrad` |
| Amstrad PCW | `/media/fat/games/Amstrad PCW` |
| Apogee BK-01 | `/media/fat/games/APOGEE` |
| Apple I | `/media/fat/games/Apple-I` |
| Apple IIe | `/media/fat/games/Apple-II` |
| Apple IIGS | `/media/fat/games/Apple-IIgs` |
| Apple Lisa | `/media/fat/games/LISA`<br>`/media/fat/games/Apple-Lisa` |
| Arcade | `/media/fat/_Arcade` |
| Arcadia 2001 | `/media/fat/games/Arcadia` |
| Arduboy | `/media/fat/games/Arduboy` |
| Atari 2600 | `/media/fat/games/ATARI7800`<br>`/media/fat/games/Atari2600` |
| Atari 5200 | `/media/fat/games/ATARI5200` |
| Atari 7800 | `/media/fat/games/ATARI7800` |
| Atari 800XL | `/media/fat/games/ATARI800` |
| Atari Lynx | `/media/fat/games/AtariLynx` |
| Atom | `/media/fat/games/AcornAtom` |
| Audio | `/media/fat/games/MegaVGMDrive` |
| Bally Astrocade | `/media/fat/games/Astrocade` |
| BBC Micro/Master | `/media/fat/games/BBCMicro` |
| BK0011M | `/media/fat/games/BK0011M` |
| Casio PV-1000 | `/media/fat/games/Casio_PV-1000` |
| Casio PV-2000 | `/media/fat/games/Casio_PV-2000` |
| CD-i | `/media/fat/games/CD-i` |
| Channel F | `/media/fat/games/ChannelF` |
| CHIP-8 | `/media/fat/games/Chip8` |
| ColecoVision | `/media/fat/games/Coleco` |
| Commodore 16 | `/media/fat/games/C16` |
| Commodore 64 | `/media/fat/games/C64` |
| Commodore PET 2001 | `/media/fat/games/PET2001` |
| Commodore VIC-20 | `/media/fat/games/VIC20` |
| EDSAC | `/media/fat/games/EDSAC` |
| Electron | `/media/fat/games/AcornElectron` |
| Famicom Disk System | `/media/fat/games/NES`<br>`/media/fat/games/FDS` |
| Fujitsu FM-7 (including FM-8 tapes) | `/media/fat/games/FM-7` |
| Galaksija | `/media/fat/games/Galaksija` |
| Gamate | `/media/fat/games/Gamate` |
| Game & Watch | `/media/fat/games/GameNWatch`<br>`/media/fat/games/Game and Watch` |
| Game Gear | `/media/fat/games/SMS`<br>`/media/fat/games/GameGear` |
| Game Gear (2 Player) | `/media/fat/games/GameGear2P` |
| Gameboy | `/media/fat/games/GAMEBOY` |
| Gameboy (2 Player) | `/media/fat/games/GAMEBOY2P` |
| Gameboy Advance | `/media/fat/games/GBA` |
| Gameboy Advance (2 Player) | `/media/fat/games/GBA2P` |
| Gameboy Color | `/media/fat/games/GAMEBOY`<br>`/media/fat/games/GBC` |
| Genesis | `/media/fat/games/MegaDrive`<br>`/media/fat/games/Genesis` |
| Genesis 32X | `/media/fat/games/S32X` |
| Groovy | `/media/fat/games/Groovy` |
| Intellivision | `/media/fat/games/Intellivision` |
| Interact | `/media/fat/games/Interact` |
| Jaguar | `/media/fat/games/Jaguar` |
| Jaguar CD | `/media/fat/games/Jaguar` |
| Jupiter Ace | `/media/fat/games/Jupiter` |
| Lynx 48/96K | `/media/fat/games/Lynx48` |
| M5 | `/media/fat/games/Sord M5` |
| Macintosh IIci | `/media/fat/games/MACIICI` |
| Macintosh Plus | `/media/fat/games/MACPLUS` |
| Magnavox Odyssey2 | `/media/fat/games/ODYSSEY2` |
| Master System | `/media/fat/games/SMS` |
| Mattel Aquarius | `/media/fat/games/AQUARIUS` |
| Mega Duck | `/media/fat/games/GAMEBOY`<br>`/media/fat/games/MegaDuck` |
| MSX | `/media/fat/games/MSX` |
| MSX1 | `/media/fat/games/MSX1` |
| MultiComp | `/media/fat/games/MultiComp` |
| NEC PC-8001 | `/media/fat/games/PC8001` |
| Sega SC-3000 / SF-7000 | `/media/fat/games/SC3000` |
| Neo Geo | `/media/fat/games/NEOGEO` |
| Neo Geo CD | `/media/fat/games/NeoGeo-CD`<br>`/media/fat/games/NEOGEO` |
| Neo Geo MVS | `/media/fat/games/NEOGEO` |
| Neo Geo Pocket | `/media/fat/games/NGP` |
| Neo Geo Pocket Color | `/media/fat/games/NGPC` |
| NES | `/media/fat/games/NES` |
| NES Music | `/media/fat/games/NES` |
| Nintendo 64 | `/media/fat/games/N64` |
| Nokia N-Gage / QD | `/media/fat/games/NGage` |
| OpenBOR | `/media/fat/games/OpenBOR` |
| Orao | `/media/fat/games/ORAO` |
| Oric | `/media/fat/games/Oric` |
| PC (DOS) | `/media/fat/games/AO486`<br>`/media/fat/_DOS Games`<br>`/media/fat/_Win 3.1 Games`<br>`/media/fat/_Win 95 Games`<br>`/media/fat/_W95 Games` |
| PC/AT 286 | `/media/fat/games/PCAT-286` |
| PC/XT | `/media/fat/games/PCXT` |
| PDP-1 | `/media/fat/games/PDP1` |
| Philips VG5000µ | `/media/fat/games/VG5000` |
| PICO-8 | `/media/fat/games/PICO-8` |
| Playstation | `/media/fat/games/PSX` |
| PMD 85-2A | `/media/fat/games/PMD85` |
| Pocket Challenge V2 | `/media/fat/games/WonderSwan`<br>`/media/fat/games/PocketChallengeV2` |
| Pokemon Mini | `/media/fat/games/PokemonMini` |
| RX-78 Gundam | `/media/fat/games/RX78` |
| SAM Coupe | `/media/fat/games/SAMCOUPE` |
| Saturn | `/media/fat/games/Saturn` |
| Sega CD | `/media/fat/games/MegaCD` |
| SG-1000 | `/media/fat/games/SG1000`<br>`/media/fat/games/Coleco`<br>`/media/fat/games/SMS` |
| Sinclair QL | `/media/fat/games/QL` |
| SNES | `/media/fat/games/SNES` |
| SNES Music | `/media/fat/games/SNES` |
| Specialist/MX | `/media/fat/games/SPMX` |
| Sun SPARCstation 20 | `/media/fat/games/SunSparcStation` |
| Super Gameboy | `/media/fat/games/SGB` |
| SuperGrafx | `/media/fat/games/TGFX16` |
| SuperVision | `/media/fat/games/SuperVision` |
| SV-328 | `/media/fat/games/SVI328` |
| Tandy MC-10 | `/media/fat/games/AliceMC10` |
| Tatung Einstein | `/media/fat/games/TatungEinstein` |
| TI-99/4A | `/media/fat/games/TI-99_4A` |
| Toshiba Pasopia 7 | `/media/fat/games/Pasopia7` |
| TRS-80 | `/media/fat/games/TRS-80` |
| TRS-80 CoCo 2 | `/media/fat/games/CoCo2` |
| TS-1500 | `/media/fat/games/ZX81` |
| TS-Config | `/media/fat/games/TSConf` |
| TurboGrafx-16 | `/media/fat/games/TGFX16` |
| TurboGrafx-16 CD | `/media/fat/games/TGFX16-CD` |
| Tutor | `/media/fat/games/TomyTutor` |
| UK101 | `/media/fat/games/UK101` |
| VC4000 | `/media/fat/games/VC4000` |
| Vector-06C | `/media/fat/games/VECTOR06` |
| Vectrex | `/media/fat/games/VECTREX` |
| Virtual Boy | `/media/fat/games/VirtualBoy` |
| VTech CreatiVision | `/media/fat/games/CreatiVision` |
| VTech Laser 310 | `/media/fat/games/Laser` |
| VTech Laser 350/500/700 | `/media/fat/games/LASER500` |
| WonderSwan | `/media/fat/games/WonderSwan` |
| WonderSwan Color | `/media/fat/games/WonderSwan`<br>`/media/fat/games/WonderSwanColor` |
| X68000 | `/media/fat/games/X68000` |
| ZX Spectrum | `/media/fat/games/Spectrum` |
| ZX Spectrum Next | `/media/fat/games/ZXNext` |

</details>

Atari 2600 `.bin` games belong in `games/Atari2600`. In the shared
`games/ATARI7800` folder, `.bin` remains an Atari 7800 format.

System logos are read from the `logos` folder beside `degauss.toml`,
named after the system. The 89 files in `assets/logos/` are copied from
lehcimcramtrebor/es-theme-forever (`CUSTOMIZE/logos`). The marks themselves 
are the trademarks of their owners, used here only to identify the systems.

### System and category images

Degauss reads system and category images from the `logos` folder beside
`degauss.toml`. In a normal installation this is:

```text
/media/fat/Scripts/.config/degauss/logos/
```

A system image is named after its system ID, for example `C64.png` or
`PSX.jpg`.

To give a category a fixed image, name the file exactly after the category:

```text
Arcade.png
Console.png
Handheld.png
Computer.png
Utility.png
Other.png
Favorites.png
```

If no category image exists, Degauss chooses the logo of one of the systems
in that category at random. Lowercase `.png` and `.jpg` extensions are
supported. Favourites shows its heart when `Favorites.png` or `.jpg` is not
present. Restart Degauss after adding or replacing a directly named image.

You can also put additional PNG, JPG or JPEG images directly in this same `logos`
folder, using any filename. On Home, press **X** and
choose **Change Image** directly. On a system such as **Computer → Amiga**,
press **X** and choose **Appearance → Change Image**. Then select any
shipped or user-added image in the list. Degauss copies the selection into its
managed image storage and leaves the source file untouched. **Clear Custom
Image** appears for a category or system that has such a selection; it removes
only the managed copy. Categories then return to their normal named image,
random system-logo choice, or Favourites heart. Systems return to their normal
image named after the system ID.

A system's custom image applies to the system row and remains the fallback for
a folder that has no unambiguous game picture. A folder holding one game, or
several discs that share one picture, continues to show that game artwork.
**Clear Custom Image** restores the image named after the system ID.

`Arcade.png` is already included as the default fixed image for the Arcade
category.

## Tips

### Making the gamelists

Degauss's built-in scraper can create and update gamelists directly on MiSTer
using ScreenScraper or account-free Libretro. The computer tools
below are alternatives for preparing or curating them while the card is mounted
in a computer, or through a local or network location.

**On a computer, with the card in it.** Any scraper written for
EmulationStation produces exactly the file Degauss reads.

- [Skraper](https://www.skraper.net) is free. It is a .NET application and
  Windows is the only native build; Linux and macOS go through WINE. Set its
  output to RecalBox or RetroPie mode, which is the setting that writes
  `gamelist.xml` rather than a frontend's own database. It already knows
  MiSTer's folder names, so you can point it straight at the card or at a
  share.
- [MiSTer Companion](https://mistercompanion.org/downloads/) includes
  ZapScraper for Windows, Linux and macOS. Select **Recalbox Compatible**, then
  point it at the inserted MiSTer card or a local or network MiSTer location.
  It writes the `gamelist.xml` and media files Degauss reads, with support for
  consoles, handhelds, Arcade and AmigaVision.
- [Skyscraper](https://github.com/Gemba/skyscraper) is a C++ command line
  scraper, Linux first, and the one RetroPie uses. It caches everything it
  fetches and builds the gamelists from that cache, so changing your mind
  about the artwork costs nothing the second time.

**With an AI, over ssh.** This is what I do, and it is far and away the
best for me. Put an ssh key on the MiSTer, point an AI coding agent
at it, and ask. It reads the card as it is, works out which systems are
there, matches names against what it finds, writes a `gamelist.xml` per
folder, finds collections containing the images you need, and comes back with what it could not resolve instead of quietly skipping it (and almost always can have a good guess at it!).

The part AI is best at is also managing it all. A gamelist goes stale
the moment you add a game, and an agent can be told to look at what changed and only touch that, so keeping the lists current after adding games is super quick.

### Working with an agent

Put an ssh key on the MiSTer, point a coding agent at it, get the IP address for the agent, and tell the agent what
you want. There is nothing to install and nothing in Degauss to configure.
Any agent that can hold an ssh session will do. I use Claude Code.

The one rule that makes it safe: it looks, it tells you what it found, you
decide, then it acts. Never let it write to the card on its own initiative.

For the complete review-first workflow, read
[Managing Degauss artwork with an AI coding agent](tools/artwork-agent/DEGAUSS_AI_ARTWORK_FAQ.md),
or [download the complete artwork agent kit](tools/artwork-agent/Degauss-AI-Artwork-Agent-Kit.zip)
with its scripts, tests and requirements.

Everything else your agent can work out or ask you about. To save you both
the first hour, paste this into it at the start:

```
You are working on a MiSTer card for the Degauss frontend, over ssh.

https://github.com/giancarloerra/Degauss is the address to get the original README and code if needed.

Before you change anything on the card, tell me what you found and wait.

- Back up any gamelist.xml before you write it, next to the original.
- After writing one, read it back: check it still parses, and that every
  picture it names is really on the card.
- Re-read the card before telling me anything about it. Whatever you read
  earlier may have changed since.
- If you cannot find the right picture for a game, leave it without one.
  Never use a picture of a different game.
- Before telling me something is missing, search everything rather than the
  name you expected, and tell me what you searched.

Degauss reads gamelist.xml files straight from the card. Its built-in scraper
can write them only when the user explicitly starts a scrape; do not edit
them while that progress screen is active.

Start from Degauss's own audit rather than forming your own view of the card:

  /media/fat/Scripts/degauss.sh --audit

That prints one line per system with how many games it found and how many
have artwork, then lists the problems underneath. Also useful:
--report --system <id> to expand one system, --list-systems when a system
is missing, --dry-run-launch when a game will not start.

Before editing a gamelist:
- Entries are either flat, or a parent holding the details with children
  pointing at it. A child inherits field by field, and its own value wins.
- Artwork is read as image, then screenshot, then thumbnail, and paths are
  relative to the folder the gamelist is in.
- Degauss checks whether each named picture exists when it reads the system
  list. You still have to check that it is artwork for the correct game.
- Degauss caches what it found. Its built-in scraper refreshes every system
  it changed; after an external edit, rebuild from the menu.
```

#### The one thing that catches everyone

Scrapers sometimes file a game under a different game's name. They group by
their own database record, so an arcade original and its clones can end up
sharing one entry, and the title you see is whichever one the scraper chose.
The game is not missing. It is sitting under a name you would never look
for, which is much harder to spot than an empty row.

If you hit it, ask your agent to detach that entry rather than rename it.
Renaming fixes the title and leaves the wrong description, publisher and
year behind it. Detached and left without a name, Degauss simply shows the
filename as it is on the card, which is usually clearer anyway.

It is worth asking your agent to check the whole card for this once.

#### After any change

Rebuild the cache from the Degauss menu, or just the changed system with
**X Actions → Library → Rebuild This System List** while inside it. Artwork is not stored in the
persistent system-list index, so new pictures are read from the card when
their rows are shown. Favourites are shared with
MiSTer's own `_@Favorites` folder, so an agent can add one and the stock
menu will agree with it, and vice versa.

### Keeping the card in order (additional bonus!)

The same thing works for the card itself. After every `update_all` I have an
agent go over it and tell me what it found: cores that arrived or vanished,
games with no artwork, artwork with no game, folders that ended up in the
wrong place, gamelists that no longer match what is on the card, and
anything a core needs that is missing. It reports; I decide; it executes.

## Troubleshooting and FAQ

### Why does a core appear in MiSTer's menu but not in Degauss?

First, open **Options → Library → Check for System Catalogue Updates**.
If an update is available, [install it and rebuild the affected system](#can-i-update-the-list-of-supported-systems-between-releases).
This can help if a system is missing, its games don't appear or they launch
incorrectly. MiSTer's menu lists cores. Degauss also needs a definition for
each system to recognise its game folders, file formats and launch settings.

If the catalogue is up to date, check the [system's folder, media formats
and firmware requirements](https://github.com/giancarloerra/Degauss/issues/204).
If you just added games to a supported system, [rebuild that system's list](#how-can-i-rebuild-just-one-system-instead-of-the-whole-library).

To access the installed core directly:

1. Set **Options → Library → Show Cores → On**.
2. Return to **Home** and open **Cores**.
3. Choose the appropriate category and core.

For example, Atari ST is available through **Cores → Computer → AtariST**.
Load games through the core's usual MiSTer OSD. This provides access without
leaving Degauss, but does not add an indexed game list or artwork section.
Those require a system definition. Rebuilding the library or enabling
**Show Systems with No Games** cannot add a missing definition.

### Can I update the list of supported systems between releases?

Yes. On your MiSTer, you can download the latest system catalogue compatible
with your version of Degauss.

1. Open **Options → Library → Check for System Catalogue Updates**.
2. If an update is available, choose **Install**, then close and reopen Degauss.
3. Go back to **Check for System Catalogue Updates**. Choose **Rebuild** for
   your system if it's listed, even if the screen says **Catalogue is up to date**.
   You don't need to rebuild the whole library.

The check is manual. It updates system definitions, not FPGA cores, games,
MiSTer Main or Degauss itself. If Degauss asks for a newer version, update
Degauss first. A failed or offline check leaves the working catalogue in place.
Degauss won't overwrite a custom `systems.toml`. [How catalogue updates work](docs/catalogue-revisions.md).

### How can I rebuild just one system instead of the whole library?

If the system itself is missing, [check for a catalogue update](#can-i-update-the-list-of-supported-systems-between-releases)
first. A rebuild looks for games using the definitions you already have.

1. Enter the affected system, for example **Console → NES**.
2. Press **X** and open **Actions → Library → Rebuild This System List**.
3. Let indexing finish, then close the completion report.

Only that system's game folders are read. Starting from a subfolder still
rebuilds the containing system, not just that folder. **B Cancel** stops an
active rebuild. Use **Options → Library → Rebuild All System Lists** only
when the whole library needs updating. See [External storage support](#external-storage-support)
for indexing and storage details.

### Can I put a system in a different Home folder?

Yes, organise shortcuts in personal Home folders without moving game files
or changing MiSTer's categories:

1. Highlight the system, game, library folder or saved collection.
2. Press **X** and choose **Add to Home** in Actions.
3. Choose an existing personal folder or **New Personal Folder**, then name it.

The addition appears immediately. **Edit Home** and **Edit Home Folder** let
you change order, visibility, names, images and personal-folder placement;
save those editor changes with **Save Changes**. Personal folders can contain
other personal folders up to three levels. The original system remains in
its standard category unless separately hidden. See [Personal Home](#personal-home)
for all shortcut and editing controls.

### What is the difference between a collection and a personal folder?

**A collection is a saved search.** Its games are whatever currently matches
the search and filters. In **Explore Games**, set the criteria and choose
**Actions → Save Collection**. To edit it, open it, change the criteria, then
choose **Actions → Update Collection**. Existing Home shortcuts still point
to it. See [Explore Games and saved collections](#explore-games-and-saved-collections).

**A personal folder holds shortcuts you pick by hand.** Highlight a game and
choose **X Actions → Add to Home → New Personal Folder**. Name it, then add
further games to the same folder through **Add to Home**. Neither option moves
or copies your games. See [Personal Home](#personal-home).

### An Artwork Pack assigns the wrong picture to a game. How can I correct it?

1. Select the affected game while its system uses **Artwork Pack** data.
2. Open **X Actions → Game → Artwork Pack Match**.
3. Preview the suggested titles, or use **Search Pack...** to find the right one.
4. Press **A** to apply its artwork and metadata, or **B** to leave unchanged.

The choice is saved in Degauss, not the pack, and the launch target stays
unchanged. **Automatic Match** removes your manual choice. See
[Correct a missing or wrong Pack match](#correct-a-missing-or-wrong-pack-match)
for update behaviour and matching details.

### Network games are missing when Degauss starts

Return to the category or system browser to check for storage that mounted
late. Existing lists are reused; new or moved sources ask before indexing.
To require that share before startup instead, add its actual mountpoint to
`wait_for_mounts` in `degauss-user.toml`. See [External storage support](#external-storage-support)
for examples.

### What MiSTer hardware has Degauss been reported working on?

Degauss has been reported working on:

- MiSTer Pi
- the original DE10-Nano
- QMTech
- Multisystem2
- SS1

### Can an AI coding agent manage my Degauss artwork?

Yes. An agent with SSH access can audit the gamelists and artwork already on the MiSTer, identify genuine gaps, and prepare reviewed changes without replacing Degauss's own scraper. It should report what it found and wait for approval before writing to the card.

Read [Managing Degauss artwork with an AI coding agent](tools/artwork-agent/DEGAUSS_AI_ARTWORK_FAQ.md), or [download the complete artwork agent kit](tools/artwork-agent/Degauss-AI-Artwork-Agent-Kit.zip) with its scripts, tests, requirements and licence.

### Can an AI coding agent maintain my MiSTer after Update All?

Yes. Start with the completed run's exact changes, including files delivered inside archives. Check affected cores, launchers, ROM requirements, Linux state and artwork; preserve manual content and perform only approved repairs. The same-run artwork pass is part of completion, not a separate optional follow-up.

Read [Managing MiSTer with AI after Update All](docs/manage-mister-with-ai.md) and copy its [generic management instruction template](docs/mister-maintenance-AGENTS.example.md) into a separate local management folder. The guide links the existing SSH and artwork instructions, explains safe writes and validation, and includes a copyable agent brief. It does not grant permission to run Update All, reboot, download games or rebuild lists.

### How do I install an Artwork Pack and select it in Degauss?

1. **Update All:** open **Settings → Extra Content → Game Artwork DBs**, select the wanted artwork packs and systems, save, then run Update All to install them. Those selected packs are automatically updated whenever you subsequently run Update All.
2. **Degauss global settings:** set **Options → Library → Automatic Data Source → Artwork Pack First**, then choose **Default Artwork Pack → Box Art, Screenshot or Title Screen** to match the packs installed. This selects a picture type, not a download or a different Game Data Source.
3. **Per-system choices:** highlight or enter the system, press **X**, then choose **Library → Game Data Source → Artwork Pack**. Choose **Use Global** to follow the global picture type, or choose **Box Art**, **Screenshot** or **Title Screen** explicitly, then confirm its installed location. Use Global retains a previously selected pack location.

**Box Art remains the default.** A Screenshot-only or Title-Screen-only installation works by selecting that global type or an explicit per-system type. Existing explicit system choices, including Box Art selections saved by older versions, are preserved until changed to Use Global. Packs are prepared per system when needed, not all at startup. If prompted, choose **Prepare** and let preparation finish.

The installed **2D Boxes**, **3D Boxes** or **MixRBV2** style is the Box Art choice. Those three styles share the same installation folder, so switching between them is done in Update All. Screenshot and Title Screen packs install separately and can coexist with Box Art.

### I installed an Artwork Pack, but its artwork is not showing

Degauss checks an installed Artwork Pack when its system is opened, not by scanning every pack at startup.

1. Check that **Options → Appearance → Artwork** is **On**.
2. Enter the affected system. If Degauss finds an unprepared pack, choose **Prepare** when asked.
3. **Options → Library → Automatic Data Source → Artwork Pack First** makes Artwork Packs the global preference for systems still set to **Automatic**. **Gamelist First** is the default and uses a root `gamelist.xml` when one is present.
4. To select a pack for only one system, highlight that system or open it, press **X**, then choose **Library → Game Data Source → Artwork Pack**, its picture type and the detected location.

An explicit per-system **Gamelist** or **Artwork Pack** choice always overrides the global Automatic preference. Packs installed normally through Update All are found below `docs/<System>/Artwork` for Box Art, `docs/<System>/Screenshots` for Screenshot, or `docs/<System>/Titles` for Title Screen on the SD card or USB storage.

### How do I select Screenshot or Title Screen Artwork Packs?

**Degauss 1.0.1 adds Screenshot and Title Screen pack selection.** Highlight the system or open it, press **X**, then choose **Library → Game Data Source → Artwork Pack → Screenshot** or **Title Screen**, followed by the installed location. Install the corresponding pack through Update All first. A Box Art pack is not required.

The packs use their own `docs/<System>/Screenshots` and `docs/<System>/Titles` folders and tables. Do not rename them to `Artwork`. Box Art remains the default; installing another picture type does not replace it or automatically switch the selected type.

The existing 2D, 3D and MixRBV2 box styles share `docs/<System>/Artwork`, so Degauss uses whichever box style Update All installed. Only one picture type is shown at a time. Existing Box Art preparation and manual matches are retained. See [Using MiSTer Game Artwork Databases](#using-mister-game-artwork-databases) for preparation and source priority.

Degauss 1.0.0 supports only the box-art packs, not these separately installed PNG packs. JPEG and PNG images from `gamelist.xml` or scrapers remain supported in either version, including screenshots.

### Degauss stays on “Starting Degauss frontend...”

The first start reads the game library and creates its index, so it can take longer than later starts. If the indexing screen appears, let it finish.

If Degauss never reaches that screen:

1. For the normal automatic installation, check that the active `/media/fat/MiSTer.ini` contains this under `[MiSTer]`:

   ```ini
   main=degauss/MiSTer_Degauss
   ```

2. Run this from a terminal or SSH:

   ```bash
   /media/fat/Scripts/.config/degauss/degauss --check-install
   ```

   It reports missing, incomplete or invalid installation files.

If Degauss is intentionally launched from **Scripts** with stock MiSTer Main, the `main=` line is not required to browse and launch games. That mode requires `fb_terminal=1` under `[Menu]` in `MiSTer.ini`, but some features may be missing or may not work correctly. Native CRT output requires the bundled Degauss Main and Menu. The recommended setup uses `main=degauss/MiSTer_Degauss` under `[MiSTer]`. If you encounter a problem in script-only mode, try that setup as the first troubleshooting step.

### Why does Update All warn that Degauss replaces MiSTer firmware with a fork?

This warning is expected when turning Degauss **On** under **Update All → Settings → Frontends**. A fork here means Degauss's separately maintained build of MiSTer Main. Update All is not asking to create a GitHub fork or account.

The warning's word “replace” refers to which Main binary starts. Select **Yes** if you want Degauss to start automatically. This is the recommended setup for almost all users and enables Degauss's full frontend integration: Degauss starts on boot, returns after leaving a game, and provides the **System → Frontend** command while a game is running. Then choose **SAVE** and **EXIT and RUN UPDATE ALL**. Update All installs `/media/fat/degauss/MiSTer_Degauss`, leaves the official `/media/fat/MiSTer` binary in place, and selects Degauss by adding this to `MiSTer.ini`:

```ini
main=degauss/MiSTer_Degauss
```

To return to the official Main binary, choose **Update All → Settings → Frontends → Stock MiSTer UI** and save the change. Update All removes the Degauss `main=` selection.

### What should I preserve when using custom or alternate INI profiles?

Update All's Degauss option updates `/media/fat/MiSTer.ini`; it does not synchronize custom or alternate INI profiles. If you replace your INI file or switch profiles, keep this setting in the existing `[MiSTer]` section of each profile used with Degauss, including alternate HDMI and analog video profiles:

```ini
main=degauss/MiSTer_Degauss
```

This selects Degauss Main for full frontend integration, including native CRT output; it is not just an automatic-startup option.

With RetroAchievements, also preserve the RA-specific Main selection. Update All's RA option sets `main=MiSTer_RA` under `[RA_*]`. To keep Degauss's Frontend menu and saved shortcut in RA games, select `main=degauss/MiSTer_RA_Degauss` in that existing section instead, following the [RA setup instructions](support/ra-main/README.md#installation-and-updates). Preserve its other settings and any intentional per-core Main overrides.

### How do I install Degauss on an SS1 currently using Console Mode?

Console Mode uses its own `main=` setting in the SS1's main and alternate video profiles. Degauss's Update All option changes `/media/fat/MiSTer.ini`, so use the **Main** profile for Degauss:

1. In Console Mode, open **Settings → System → System Config**, select **Main**, and leave it selected for Degauss. The same selection is available from **OSD → Video / INI → Select INI**.
2. Back up `/media/fat/MiSTer.ini`.
3. If you normally use an SS1 profile such as `MiSTer_RGHV.ini`, `MiSTer_RGsB.ini`, `MiSTer_SVID.ini` or `MiSTer_YPbP.ini`, copy that profile over `/media/fat/MiSTer.ini`. This keeps its output settings while using the Main profile.
4. In Update All, turn **Degauss** **On**, choose **SAVE**, then **EXIT and RUN UPDATE ALL**.
5. Check that `/media/fat/MiSTer.ini` now contains this under `[MiSTer]`:

   ```ini
   main=degauss/MiSTer_Degauss
   ```
6. Before rebooting, confirm **OSD → Video / INI → Select INI** still shows **Main**.

Current Update All replaces Console Mode's existing `main=` value, so it does not need to be removed first. For a manual Degauss installation, replace that value yourself instead of adding a second `main=` line.

### Degauss appears over HDMI but not on an analog CRT

Seeing MiSTer's OSD on a CRT does not necessarily mean that its Linux framebuffer is routed there. This is especially relevant when using an SS1's analog output.

**Native CRT output requires Degauss's bundled Main and Menu.** Back up the active MiSTer INI and first confirm that its existing `[MiSTer]` section selects Degauss Main:

```ini
main=degauss/MiSTer_Degauss
```

Keep this selection in every INI profile used with Degauss, including SS1's alternate video profiles. Update All only updates `/media/fat/MiSTer.ini`. Then update the active INI's existing `[Menu]` section:

```ini
[Menu]
fb_terminal=1
vga_scaler=0
degauss_native_analog=1
video_mode=8
```

With Degauss's bundled Main and Menu, the CRT shows the native interface and HDMI scales up the same image to 1080p60. Replace the old `[Menu]` `video_mode` line and keep the other settings; do not add a second `[Menu]` section. The native analog option is off by default.

The optional `degauss_analog_video_mode` can preserve a compatible progressive CRT timing, but timings with zero sync widths are rejected. Leave it unset initially. See the [complete dual-display example and CRT-timing limitations](#crt-and-hdmi-at-the-same-time).

If you instead use `vga_scaler=1`, both outputs use the scaler. That route needs a 15 kHz `video_mode` supported by the CRT; this common mode can be used as a starting point:

```ini
video_mode=640,54,56,106,224,16,0,28,13764
```

That timing is not universal. With `vga_scaler=1`, both connected displays must support the same scaler timing.

### Coloured vertical stripes appear over S-Video or composite

At a 352-pixel Menu timing, the Y/C encoder does not receive enough samples per
colour-carrier cycle. Use a 13.5 MHz output and double only the framebuffer width:

```ini
[Menu]
fb_terminal=1
vga_scaler=1
video_mode=704,24,62,68,240,4,3,15,13500
fb_hscale=2
```

Degauss still renders at 352×240 while the encoder runs at 13.5 MHz. This is
the validated NTSC setup. A PAL timing is not supplied because it has not yet
been validated on the target display path.

### Update All enabled Degauss, but its files are missing

Turning Degauss **On** and downloading its files are separate steps. In Update All, choose **SAVE**, then **EXIT and RUN UPDATE ALL**, and let the update complete.

Afterwards, run:

```bash
/media/fat/Scripts/.config/degauss/degauss --check-install
```

If that command is missing or reports an incomplete installation, run Update All again. If it still fails, keep `update_all.log` and `/media/fat/Scripts/.config/downloader/downloader.log` for support.

### Can Degauss reuse artwork from Zaparoo Frontend or Console Mode?

Usually, yes. Degauss can reuse the same pictures when each system's game folder contains a `gamelist.xml` that points to them. It reads artwork listed as `<image>`, `<screenshot>` or `<thumbnail>`, so there is no need to download it again.

Leave **Game Data Source** on **Automatic**, or select it manually:

1. Highlight the system and press **X**.
2. Open **Library → Game Data Source**.
3. Choose **Gamelist**.

Artwork stored only inside Zaparoo's database or Console Mode's central image folder is not automatically shared. If there is no usable `gamelist.xml`, keep or restore one beside the games; otherwise use Degauss's scraper or a MiSTer Artwork Pack.

### Can I add or customise Degauss's scanline and shadow-mask effects?

Open **Options → Display → Video Effects** to choose **Off**, an included mask, or a general MiSTer video preset with its required files installed. Core-specific and incomplete presets are not offered. To change a mask, copy its `.txt` file under a new name and edit the copy. You can also use another MiSTer-compatible shadow-mask `.txt` file. Place it in `/media/fat/Scripts/.config/degauss/masks/`, then reopen **Display** and select the new name. MiSTer's [Shadow Mask guide](https://github.com/MiSTer-devel/ShadowMasks_MiSTer) explains the format and links to an editor.

To make a full video preset, create `/media/fat/Presets/Degauss/` if needed, copy an installed MiSTer `.ini` preset there, give the copy your own name, and edit it. Reopen **Display** and it appears as **Custom/Your Name**. A preset can combine MiSTer's horizontal, vertical and scanline filters, gamma and shadow masks. Referenced filter, gamma and mask files must already be installed in MiSTer's `/media/fat/filters/`, `/media/fat/gamma/` and `/media/fat/shadow_masks/` folders. Presets with missing components are not listed; Main reports an error if a selected file is malformed. The standard [MiSTer preset format](https://github.com/MiSTer-devel/Presets_MiSTer#creating-presets) documents the keys and example combinations.

The mask files are not general-purpose shaders. All Video Effects choices affect Degauss on HDMI and scaled analog output while it is open, not games.

### Why aren't physical discs launching automatically?

**Auto-run Physical Discs** does not install disc support. It requires
`MiSTer_Degauss`, an installed physical-disc provider and its MGL launchers,
and the provider-specific `main=` section in the active MiSTer INI. Keep
Degauss as the menu's Main. Follow the
[physical-disc setup](#physical-disc-setup), including the provider and disc
format requirements for MD+ and SNES MSU-1.

If the same disc plays through the provider's manual launcher but not
automatically, record the exact MGL selected and the game title. Save
`/tmp/degauss.log` after the failed automatic attempt, before restarting,
using the instructions below. Manual playback does not test automatic
identification.

### My problem is not listed here

Before contacting support, first check that Degauss Main is enabled in the active MiSTer INI's existing `[MiSTer]` section:

```ini
main=degauss/MiSTer_Degauss
```

Keep this selection in every INI profile used with Degauss, including alternate video profiles. See [custom or alternate INI profiles](#what-should-i-preserve-when-using-custom-or-alternate-ini-profiles). If you were using the stock-Main script-only setup, try the recommended full installation first. After changing the Main selection, reboot MiSTer and retry.

If the problem remains, reproduce it once, then save Degauss's log before restarting Degauss or rebooting MiSTer:

```bash
cp /tmp/degauss.log /media/fat/degauss.log
```

Degauss starts a fresh `/tmp/degauss.log` on every launch, and `/tmp` is cleared when MiSTer is power-cycled. Join the [Degauss Discord channel](https://discord.com/channels/647909397477195803/1547377865983660072) and send the saved log to me in a DM, together with the Degauss version, the steps that caused the problem and a photo of any message shown on screen.

## The command line (CLI)

Degauss is a normal program, so it can be run over SSH without taking the
screen. That is worth having for two things: finding out what it makes of a
card, and seeing what a change looks like without standing in front of the
machine.

```bash
/media/fat/Scripts/.config/degauss/degauss --help
```

`--version` (or `-V`) prints the installed Degauss version and exits.

`--config` and `--systems` default to `degauss.toml` and `systems.toml`
beside the binary, which is where they live, so the flags are only needed
to point somewhere else. `degauss.sh` passes them explicitly.

### Checking a card

| Flag | What it answers |
|---|---|
| `--audit` | Every system, one line each: games found, artwork bound, folders and any selected Artwork Pack health problem. A Gamelist system with a `gamelist.xml` but no artwork bound, a usable Pack that resolves no pictures, or a system with no games is listed again underneath as a problem, as is an archive, or a member of one, that was skipped, with its reason. A whole card checked without opening a hundred systems by hand. |
| `--list-systems` | Which systems this card actually has, and where each one resolved. The answer to "why is my system missing". |
| `--check-install` | The installation itself, including every saved Artwork Pack root and every pack state file written beside a system cache, read under the source the settings choose for that system now: an Automatic acceptance or decline, an explicit Artwork Pack choice's preparation, or a state kept behind a later Gamelist choice, a prepared state with how many games were left without pack data. What is present, missing, broken or left half-migrated. The first thing to run when something looks wrong. |
| `--report` | One system in detail, with `--system <id>`. It identifies Gamelist or Artwork Pack; for a Pack it also reports the selected root, health and the first game's local match method, a match that fails on an MGL names the file the MGL asked for and the folder it was looked for in, or the set name no games folder was found for, and a descriptor left out of the mapping is counted under its reason. Under Automatic it also says what the pack decision stands at: prepared and current, changed, unavailable, declined, or a candidate not yet asked about. A skipped archive or member is listed as `unreadable` with its reason. |
| `--dry-run-launch` | The MGL that *would* be written to start a game, printed instead of run. The answer to "why does this game not start". |

### Seeing it without the screen

`--render <file.bmp>` draws one frame to an image instead of the
framebuffer, which works while the frontend is running. `--screen`,
`--layout`, `--system`, `--select` and `--find` choose what that frame
shows. `--layout` accepts `details`, `tiled`, `list`, `carousel`,
`multi-list` and `gallery`. An explicit `--layout` is temporary and takes
precedence over saved global and custom views; without it, render, bench and
selftest use Details. A Details frame follows the Details Style saved in
`settings.toml`; there is no separate flag for it. This headless facility is
useful for inspection and diagnostics; it is separate from capturing the live
MiSTer framebuffer.

`--screen options` shows the Options categories. Add
`--options-page navigation|shortcuts|appearance|library|display|developer` to render
a settings page directly. `--screen advanced` remains a direct alias for the
Developer page. `--screen actions` shows Actions, with the existing
`--screen context` spelling retained as an alias. `--screen information`
shows Game Information for the playable game chosen with `--system` and
`--select`. `--screen scripts` opens the Scripts browser under the configured
`menu_root`.

```bash
degauss --system PSX --layout tiled --render /tmp/shot.bmp --geometry 352x240
```

### Measuring it

`--bench <frames>` scrolls a folder in memory and reports frame times,
decode cost and cache behaviour. It never touches the framebuffer, so it is
safe to run while the frontend is up. Run it twice and read the second: the
first pays for a cold card.

`--import-favorites <file>` writes a favourite per line of a list, in
MiSTer's own format, for moving a collection over in one go.

## Building it yourself

Every release carries a ready binary, so building is optional.

The static cross build uses rustup's ARM target, linker and self-contained musl.
Web Access's HTTPS cryptography also requires Clang with ARM support at build
time. No Docker or extra library on MiSTer is needed. The build script uses
macOS Command Line Tools Clang when installed, otherwise `clang` on the path;
`CC_armv7_unknown_linux_musleabihf` can select an explicit compiler.
On macOS, also run `rustup component add llvm-tools` for the ARM-compatible
archive tool. Apple's archive tool does not support these ARM ELF objects.

```bash
rustup target add armv7-unknown-linux-musleabihf
./scripts/build-arm.sh
```

That writes the binary and everything beside it into `deploy/Scripts`, ready
to copy onto the card. It builds on Linux, macOS and Windows alike.

The MiSTer package script refuses to build unless the application credentials
issued to Degauss are supplied at compile time. Authorized maintainers can put
them in an untracked `screenscraper-developer.toml` at the repository root:

```toml
developer_id = "your_developer_id"
developer_password = "your_developer_password"
```

The same two values can instead be supplied as
`DEGAUSS_SCREENSCRAPER_DEVID` and `DEGAUSS_SCREENSCRAPER_DEVPASSWORD`, or the
file can be selected with `DEGAUSS_SCREENSCRAPER_CREDENTIAL_FILE`. The values
are embedded in the executable; the credentials file is never copied into
`deploy/`.

The repository ignores both that file and the local `screenscraper.toml`
account file. The scraper, Discover with AI and manual catalogue updater use the
card’s `curl` for HTTPS. Normal game browsing needs no provider account or internet connection.

`MiSTer_Degauss` is built from its own repository, which carries the script
that does it. That one is C++ and does need a cross-compiler.

<a id="explore-with-ai-create-and-add-an-api-key"></a>

## Discover with AI: create and add an API key

**Discover with AI** is optional. Answers use GPT-6 Luna with OpenAI or Haiku 5.5
with Claude. Choose one provider:

- **OpenAI:** Open [OpenAI API Keys](https://platform.openai.com/api-keys) in
  your API project. Select **Create new secret key**, name it `Degauss`,
  create it and copy the key before closing the dialog.
- **Claude (Anthropic):** Open [Claude Console API Keys](https://platform.claude.com/settings/keys).
  Select **Create key**, name it `Degauss`, choose an expiration and set
  **Linked account** to yourself. Select a workspace if needed, then create
  and copy the key.

On MiSTer, open **Options → Library → Discover with AI**. Choose your **Provider**,
select **Set API key**, enter the key and confirm **Save key on this card**.
To paste a long key instead, open Degauss Web Access over **HTTPS**, then
**Settings → Library → Discover with AI**. Anyone who can read the card can
read a saved key. **Clear saved key** removes it from Degauss; revoke it in
the provider’s console if needed. Requests use your provider's API balance.
If Degauss reports that its key file is invalid, rename
`/media/fat/Scripts/.config/degauss/ai-keys.toml` to a backup, then re-enter
your keys. Degauss does not overwrite an unreadable key file.

Turn **Show on Home** on, then open **Discover with AI** on MiSTer Home or
directly below **Explore Games** in the web navigation. Choose **I’m Feeling
Lucky** for varied picks, what you do in each game and why to try it, or select
a built-in topic. Choose **Ask quick question**, type your question and select **Send**
to ask once without adding it to your saved prompts. To keep a question for later,
press **X (Options) → Manage custom prompts** on MiSTer or choose **New custom prompt** in Web Access.
Save a name and question, then select that name to run it. Both interfaces share
the same saved prompts. You can also edit them in `degauss-user.toml`:

```toml
[ai_prompts]
"Arcade to Amiga" = "Find arcade originals and their Amiga conversions and tell me what changed."
```

Finish saving hand edits to this file before saving a prompt on MiSTer or in Web Access.
Degauss checks for changes immediately before replacing the file; other text editors do not share that check.

Degauss asks before sharing your game titles and played/unplayed status with the selected provider.
If you previously confirmed only the title upload, it asks once more and keeps the existing
catalogue and conversation. A change to the title list also needs confirmation.
Questions can refer naturally to play history, for example “Which arcade games
have I never played?” There is no AI setting for this. The conversation receives
platform/title play marks when they change or a new conversation starts, not
dates, session logs or card paths. Playing a game does not re-upload the catalogue.
The file contains one system heading and one line per title, not ROMs, paths or artwork.
If Discover needs to rebuild this list, “Reading indexed games” counts the folders checked on your MiSTer. This is local work, before the provider is contacted. Restarting Degauss reuses the saved list when the index and title rules are unchanged.
After replacing a ZIP, rebuild that system's list to update its games in Explore and Discover. Individual prompts do not reread the archive.
Organiser links resolve to the real game. Regional copies and numbered dump revisions share one discovery title; different systems and named editions stay distinct. The ordinary library keeps the individual launch choices.
Arcade discovery keeps the indexed game name and real names from alternate MRAs. Board revisions and forced 240p/480i versions can share a recommendation; the normal MRA is preferred when installed.
The catalogue tells the provider what is installed. It uses its own game knowledge for recommendations, gameplay comparisons and history; you do not need scraped descriptions or genre tags. The provider decides which games to recommend and how many. Degauss checks each returned
system and title against this catalogue before offering to launch it. Repeated
recommendations for the same installed game appear once, in their original order.
Discover shows the game title on MiSTer and web. It adds a filename to distinguish
editions only when the answer shows two games with the same title on the same system. If a name has
no installed match, the other games remain playable. Open **Unmatched recommendations**
in the web result or in **X Actions** on MiSTer to see those names. If none match, the
list opens automatically. Viewing it does not make another paid request. If the catalogue does
not fit the model’s context or the account’s limits, Degauss reports that rather than sending a sample.

Native Degauss and Web Access share the selected provider’s conversation. Subsequent
questions reuse it without uploading the unchanged file. When a Claude thread expires,
Degauss starts a new one using the same file; if the file itself has expired it uploads the catalogue again.
Reusing an upload does not make subsequent questions free: the provider still counts input context.
Claude also needs the catalogue text for its initial token count. After a count that fits, later questions do not resend it. If the first request is too large, a shorter question can be counted against the same uploaded file. If your Claude organization disables provider-held conversations, Degauss reports that instead of switching to stateless requests.

Selecting a prompt sends its saved text unchanged, even if you select it twice. Only
**Ask again** (beside **Back to prompts** on the web, or in **X Actions** on MiSTer results)
appends a short note that you would likely prefer a different answer. **Last Prompt**
reopens the latest answer, including a quick question, without another paid request.
Older saved answers without a recorded question still open; select the original prompt to run it again.

Artwork and launches stay on MiSTer. Results use the normal game browser: choose
**Actions → Change View** for an AI-specific layout or keep the global layout. **Why this game?**
shows the provider’s explanation. Web Access uses its independent **View as** setting.
Hiding a game hides it from the displayed result without editing the saved answer.

To find installed games like a particular title, highlight it on MiSTer, open
**X Actions → Game → Game Information**, then press **A: Explore similar**. In
Web Access, open the game's **Game information** and choose **Explore similar**.
Opening the information alone does not make an AI request.

## Licence

Degauss is under PolyForm Noncommercial 1.0.0. See [`LICENSE`](LICENSE).

The `rmp` and `rmpv` MessagePack crates use the
[MIT licence](assets/licenses/MessagePack-MIT.txt), included with the executable.

`MiSTer_Degauss`, shipped alongside it, is a separate program: a fork of
[MiSTer Main](https://github.com/MiSTer-devel/Main_MiSTer) under GPLv3, with
its source at
[giancarloerra/Degauss-Main](https://github.com/giancarloerra/Degauss-Main).

Four typefaces are baked into the binary:

- [DejaVu Sans](https://dejavu-fonts.github.io), under the Bitstream Vera and
  Arev licences ([text](assets/fonts/DejaVuSans-LICENSE.txt)). The original is
  unmodified; size variants have distinct family names.
- [Px437 DOS/V re. JPN12](https://int10h.org/oldschool-pc-fonts/), from The
  Ultimate Oldschool PC Font Pack, © 2016-2020 VileR, under
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)
  ([text](assets/fonts/Px437-LICENSE.txt)). The original is unmodified;
  size variants are derived from it for crisp list text.
- [Roboto Condensed Bold](https://github.com/googlefonts/roboto-2) v2.138,
  © Google, under the
  [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0)
  ([text](assets/fonts/RobotoCondensed-LICENSE.txt)). The original is
  unmodified; size variants have distinct family names.
- [Tamzen 6x12 Bold](https://github.com/sunaku/tamzen-font), © 2011 Suraj
  N. Kurapati, derived from Tamsyn © 2010 Scott Fial, free to use, copy,
  modify and distribute ([text](assets/fonts/Tamzen-LICENSE.txt)).
  The original is unmodified; size variants are derived from it.

Names are drawn in the Latin, Greek and Cyrillic alphabets, with the accents
and marks of each. A name in Japanese or Chinese draws as a gap: neither
typeface has those characters.
