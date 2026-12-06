//! Exercise the same Slint bindings, software renderer and timers as MiSTer,
//! with a deterministic platform clock instead of wall-clock sleeps.
use super::*;
use crate::render::DegaussPlatform;
use crate::CustomPanel;
use slint::platform::software_renderer::{RenderingRotation, RepaintBufferType, Rgb565Pixel};
use slint::platform::{self, Platform, PlatformError, WindowAdapter};
use std::cell::Cell;

#[derive(Clone)]
pub(crate) struct TextScrollTestClock {
    platform: Rc<DegaussPlatform>,
    time: Rc<Cell<Option<Duration>>>,
}

impl Platform for TextScrollTestClock {
    fn create_window_adapter(&self) -> std::result::Result<Rc<dyn WindowAdapter>, PlatformError> {
        self.platform.create_window_adapter()
    }

    fn duration_since_start(&self) -> Duration {
        self.time
            .get()
            .unwrap_or_else(|| self.platform.duration_since_start())
    }
}

impl TextScrollTestClock {
    pub(crate) fn install(repaint: RepaintBufferType) -> Self {
        let clock = Self {
            platform: Rc::new(DegaussPlatform::new(repaint)),
            time: Default::default(),
        };
        platform::set_platform(Box::new(clock.clone())).expect("test platform installs once");
        clock
    }

    pub(crate) fn window(&self) -> Rc<MinimalSoftwareWindow> {
        self.platform.window()
    }

    pub(crate) fn verify_horizontal_text_speed(&self) {
        self.time.set(Some(self.platform.duration_since_start()));
        platform::update_timers_and_animations();
        horizontal_text_speed_persists_and_matches_native_travel(self);
    }

    fn advance(&self, milliseconds: u64) {
        self.time.set(Some(
            self.duration_since_start() + Duration::from_millis(milliseconds),
        ));
        platform::update_timers_and_animations();
    }

    fn frame(&self, ui: &DegaussWindow) -> Vec<Rgb565Pixel> {
        let size = ui.window().size();
        let mut pixels = vec![Rgb565Pixel::default(); (size.width * size.height) as usize];
        let window = self.window();
        window.request_redraw();
        assert!(window.draw_if_needed(|renderer| {
            let previous = renderer.repaint_buffer_type();
            renderer.set_repaint_buffer_type(RepaintBufferType::NewBuffer);
            renderer.set_rendering_rotation(RenderingRotation::NoRotation);
            renderer.render(&mut pixels, size.width as usize);
            renderer.set_repaint_buffer_type(previous);
        }));
        pixels
    }
}

fn horizontal_text_speed_persists_and_matches_native_travel(clock: &TextScrollTestClock) {
    let root = fixture_directory();
    let games = root.join("games/NES");
    std::fs::create_dir_all(&games).unwrap();
    for name in ["First.nes", "Second.nes"] {
        std::fs::write(games.join(name), b"fixture").unwrap();
    }
    let mut settings: Settings =
        toml::from_str("scroll_title_strip = false\nspeed_step = 2\n").unwrap();
    assert_eq!(settings.text_scroll_speed, None);
    let appearance = OptionsPage::Appearance.ids();
    assert!(appearance
        .windows(2)
        .any(|pair| pair == [OptionId::ScrollTitleStrip, OptionId::TextScrollSpeed]));
    assert!(!OptionsPage::Navigation
        .ids()
        .contains(&OptionId::TextScrollSpeed));

    for (input, choice, label, title_ms, detail_ms) in [
        (None, None, "3 (Normal)", 1_400, 8_000),
        (Some(Action::Slower), Some(2), "2 (Slow)", 2_100, 12_000),
        (
            Some(Action::Slower),
            Some(1),
            "1 (Very Slow)",
            2_800,
            16_000,
        ),
        (Some(Action::Slower), Some(5), "5 (Very Fast)", 700, 4_000),
        (
            Some(Action::Faster),
            Some(1),
            "1 (Very Slow)",
            2_800,
            16_000,
        ),
        (Some(Action::Accept), Some(2), "2 (Slow)", 2_100, 12_000),
        (Some(Action::Faster), Some(3), "3 (Normal)", 1_400, 8_000),
        (Some(Action::Faster), Some(4), "4 (Fast)", 1_050, 6_000),
        (Some(Action::Faster), Some(5), "5 (Very Fast)", 700, 4_000),
    ] {
        let mut app = fixture_app(&root, clock.window(), settings.clone());
        assert_eq!(app.settings.text_scroll_speed, settings.text_scroll_speed);
        let navigation_speed = app.speed;
        select_option(&mut app, OptionsPage::Appearance, OptionId::TextScrollSpeed);
        if let Some(action) = input {
            app.handle(action);
        }
        assert_eq!(app.option_value(OptionId::TextScrollSpeed), label);
        assert_eq!(app.speed, navigation_speed);
        app.touch_selection();
        clock.advance(249);
        assert!(
            !app.ui.get_marquee_end() && !app.ui.get_detail_end() && !app.ui.get_plain_help_end()
        );
        clock.advance(1);
        assert!(app.ui.get_marquee_end() && app.ui.get_detail_end() && app.ui.get_plain_help_end());
        assert_eq!(
            app.marquee.interval(),
            Duration::from_millis(title_ms + 250)
        );
        assert_eq!(
            app.detail_marquee.interval(),
            Duration::from_millis(detail_ms + 250)
        );
        assert_eq!(
            app.plain_help_marquee.interval(),
            Duration::from_millis(1_650)
        );
        clock.advance(title_ms + 249);
        assert!(
            app.ui.get_marquee_end(),
            "hold at the far end before returning"
        );
        clock.advance(1);
        assert!(!app.ui.get_marquee_end());
        app.pause_index_marquees();
        assert!(
            !app.marquee.running()
                && !app.detail_marquee.running()
                && !app.plain_help_marquee.running()
        );
        assert!(
            !app.ui.get_marquee_end() && !app.ui.get_detail_end() && !app.ui.get_plain_help_end()
        );
        app.handle(Action::Quit);
        app.handle(Action::Quit);
        app.handle(Action::Quit);
        settings = Settings::load(&app.settings_path).unwrap();
        assert_eq!(
            settings.text_scroll_speed, choice,
            "save the new pace on exit"
        );
        assert_eq!(settings.scroll_title_strip, Some(false));
        assert_eq!(settings.speed_step, Some(2));
        app.ui.hide().unwrap();
    }
    let mut app = fixture_app(&root, clock.window(), settings);
    assert_eq!(app.option_value(OptionId::TextScrollSpeed), "5 (Very Fast)");
    app.ui.show().unwrap();
    exercise_renderer(clock, &mut app);
    app.ui.hide().unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Heading,
    HeadingDetail,
    Name,
    Value,
    Query,
    Metadata,
    Help,
}

fn exercise_renderer(clock: &TextScrollTestClock, app: &mut App) {
    use Field::*;
    let long = "Beginning of the entry: ".to_owned()
        + &"a long and varied piece of text with a distinct start and end. ".repeat(10)
        + "THE END";
    for (width, height) in [(352, 240), (240, 352)] {
        app.width = width;
        app.height = height;
        app.ui
            .window()
            .set_size(slint::PhysicalSize::new(width, height));
        for (label, screen, layout, custom, field) in [
            ("heading", Screen::Browse, Layout::Carousel, false, Heading),
            (
                "right heading",
                Screen::Browse,
                Layout::Carousel,
                false,
                HeadingDetail,
            ),
            ("list title", Screen::Browse, Layout::List, false, Name),
            ("list value", Screen::Browse, Layout::List, false, Value),
            (
                "multi list title",
                Screen::Browse,
                Layout::MultiList,
                false,
                Name,
            ),
            (
                "multi list value",
                Screen::Browse,
                Layout::MultiList,
                false,
                Value,
            ),
            (
                "details title",
                Screen::Browse,
                Layout::Details,
                false,
                Name,
            ),
            (
                "details value",
                Screen::Browse,
                Layout::Details,
                false,
                Value,
            ),
            (
                "custom list title",
                Screen::Browse,
                Layout::Details,
                true,
                Name,
            ),
            (
                "custom list value",
                Screen::Browse,
                Layout::Details,
                true,
                Value,
            ),
            ("tile title", Screen::Browse, Layout::Tiled, false, Name),
            (
                "carousel title",
                Screen::Browse,
                Layout::Carousel,
                false,
                Name,
            ),
            (
                "carousel metadata",
                Screen::Browse,
                Layout::Carousel,
                false,
                Metadata,
            ),
            (
                "shared menu title",
                Screen::Options,
                Layout::List,
                false,
                Name,
            ),
            (
                "shared menu value",
                Screen::Options,
                Layout::List,
                false,
                Value,
            ),
            (
                "image picker",
                Screen::CategoryImage,
                Layout::List,
                false,
                Name,
            ),
            (
                "pack match",
                Screen::ArtworkPackMatch,
                Layout::List,
                false,
                Name,
            ),
            (
                "scraper matches",
                Screen::ScraperMatches,
                Layout::List,
                false,
                Name,
            ),
            ("folder search", Screen::Find, Layout::List, false, Query),
            (
                "shared name keyboard",
                Screen::NameKeyboard,
                Layout::List,
                false,
                Query,
            ),
            (
                "theme editor",
                Screen::ThemeEditor,
                Layout::List,
                false,
                Name,
            ),
            (
                "vertical options help",
                Screen::Options,
                Layout::List,
                false,
                Help,
            ),
        ] {
            app.screen = screen;
            app.layout = layout;
            app.apply_geometry();
            let ui = &app.ui;
            ui.set_scroll_title_strip(true);
            ui.set_show_brand(false);
            ui.set_selected(0);
            ui.set_columns(if layout == Layout::MultiList && width > height {
                2
            } else {
                1
            });
            ui.set_tile_width(width as f32 / 2.0);
            ui.set_tile_height(100.0);
            ui.set_custom_view(custom);
            ui.set_custom_panels(ModelRc::new(VecModel::from(vec![CustomPanel {
                x: 0.0,
                y: 0.0,
                width: 150.0,
                height: 110.0,
                content: 0,
            }])));
            ui.set_find_filtering(matches!(field, Query));
            ui.set_theme_editor_mode(0);
            if field == Metadata {
                assert_eq!(ui.get_detail_height(), 0.0);
                // Carousel does not allocate a metadata panel today. Give
                // its existing renderer room only in this rendering test.
                ui.set_detail_height(48.0);
            }
            // Isolate one moving field at a time, but keep the real layout.
            app.pause_index_marquees();
            for (text, moves) in [("OK", false), (long.as_str(), true)] {
                let ui = &app.ui;
                let value = |target| {
                    if field == target {
                        SharedString::from(text)
                    } else {
                        SharedString::default()
                    }
                };
                ui.set_heading(value(Heading));
                ui.set_heading_detail(value(HeadingDetail));
                ui.set_rows(ModelRc::new(VecModel::from(vec![Row {
                    title: value(Name),
                    value: value(Value),
                    ..Default::default()
                }])));
                ui.set_find_query(value(Query));
                ui.set_detail_lines(ModelRc::new(VecModel::from(vec![DetailLine {
                    label: "Genre:".into(),
                    value: value(Metadata),
                }])));
                ui.set_status(value(Help));
                let (set_end, cap_ms): (fn(&DegaussWindow, bool), u64) = match field {
                    // Settings were reloaded at 5 (Very Fast). Both caps
                    // must match the shorter animation, not the old period.
                    Metadata => (DegaussWindow::set_detail_end, 4_000),
                    Help => (DegaussWindow::set_plain_help_end, 1_400),
                    _ => (DegaussWindow::set_marquee_end, 700),
                };
                clock.advance(20_000);
                let start = clock.frame(ui);
                set_end(ui, true);
                clock.frame(ui);
                clock.advance(cap_ms / 2);
                let middle = clock.frame(ui);
                clock.advance(cap_ms / 2);
                let end = clock.frame(ui);
                clock.advance(100);
                assert!(end == clock.frame(ui), "{label}: settled by its travel cap");
                assert_eq!(
                    start != middle,
                    moves,
                    "{label} {width}×{height}: outbound motion"
                );
                assert_eq!(
                    middle != end,
                    moves,
                    "{label} {width}×{height}: reaches its far end"
                );
                set_end(ui, false);
                clock.frame(ui);
                clock.advance(cap_ms);
                assert!(
                    start == clock.frame(ui),
                    "{label} {width}×{height}: returns to its start"
                );
            }
        }
        let ui = &app.ui;
        ui.set_plain_help_height(0.0);
        ui.set_scroll_title_strip(false);
        ui.set_heading(long.as_str().into());
        ui.set_heading_detail(long.as_str().into());
        ui.set_rows(ModelRc::default());
        clock.advance(20_000);
        let disabled = clock.frame(ui);
        ui.set_marquee_end(true);
        clock.advance(2_000);
        assert!(
            disabled == clock.frame(ui),
            "Off still elides both heading fields"
        );
    }
}
