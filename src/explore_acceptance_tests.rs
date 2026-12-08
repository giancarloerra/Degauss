use super::*;

/// Run each surface in a separate process with private writable cache storage.
/// The test configuration must use the inert key below and contain no provider
/// sessions. Both paths stop at consent, without contacting a provider.
#[test]
#[ignore = "requires an explicitly isolated, indexed test configuration"]
fn discover_reopens_the_shared_catalogue_on_device() {
    let directory = PathBuf::from(
        std::env::var_os("DEGAUSS_TEST_SEARCH_CONFIG").expect("isolated test configuration"),
    );
    assert_eq!(
        std::fs::read(directory.join("search-test.marker")).unwrap(),
        b"isolated catalogue acceptance\n"
    );
    let cache = directory.join("cache");
    assert!(std::fs::read_dir(&cache).unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("ai-session-")));
    let web = match std::env::var("DEGAUSS_TEST_SEARCH_SURFACE")
        .unwrap()
        .as_str()
    {
        "web" => true,
        "native" => false,
        other => panic!("unexpected surface: {other}"),
    };
    let args = crate::Args {
        config: Some(directory.join("degauss.toml")),
        systems: Some(directory.join("systems.toml")),
        ..Default::default()
    };
    let mut app = crate::build_app(
        crate::load_everything(&args).unwrap(),
        352,
        240,
        slint::platform::software_renderer::RepaintBufferType::ReusedBuffer,
        None,
    )
    .unwrap();
    assert_eq!(
        guides::key(app.ai_dir(), app.ai_provider()).unwrap(),
        "offline-catalogue-acceptance"
    );
    let search = cache.join("explore-catalogue.bin");
    let export = cache.join("ai-catalogue-v1.bin");
    let existing = search.is_file() && export.is_file();
    let case = std::env::var("DEGAUSS_TEST_SEARCH_CASE").expect("explicit catalogue scenario");
    let mut retained_system = None;
    let expect_folder_read = match case.as_str() {
        "fresh" | "read-only-request-error" => {
            assert!(!search.exists() && !export.exists());
            true
        }
        "reuse" => {
            assert!(existing);
            false
        }
        "mapping-only" => {
            assert!(!search.exists() && export.is_file());
            false
        }
        "changed" => {
            assert!(existing);
            let before = app.indexed_library_request(false);
            let mut playable = before.sources.iter().filter(|source| {
                !app.settings.hidden.contains(&source.id)
                    && crate::explore::read_source(&before, source).is_ok_and(|(index, _)| {
                        index.folders.values().any(|f| {
                            f.rows
                                .iter()
                                .any(|row| matches!(row.kind, browse::Kind::Play(_)))
                        })
                    })
            });
            let id = playable
                .next()
                .expect("a visible playable system to hide")
                .id
                .clone();
            let keep = playable
                .next()
                .expect("a second playable system must remain")
                .id
                .clone();
            app.show_hidden = false;
            app.settings.hidden.push(id.clone());
            app.rebuild_system_list();
            let after = app.indexed_library_request(false);
            assert!(!after.sources.iter().any(|s| s.id == id));
            assert!(after.sources.iter().any(|s| s.id == keep));
            retained_system = Some(keep);
            true
        }
        other => panic!("unexpected catalogue scenario: {other}"),
    };
    let start = Instant::now();
    if web {
        assert!(app
            .web_command(WebCommand::AiGenerate {
                question: "Which games are in my library?".into(),
                whole: false
            })
            .is_ok());
    } else {
        app.ai_open(AiPage::Prompts);
        let choice = app
            .menu
            .iter()
            .position(|s| s == guides::PROMPTS[0].0)
            .unwrap();
        app.ai_choose(AiPage::Prompts, choice).unwrap();
    }
    let mut folder_progress = false;
    while app.ai.job.is_some() {
        app.ai_poll();
        folder_progress |= app.ai.progress.starts_with("Reading indexed games:");
        assert!(
            start.elapsed() < std::time::Duration::from_secs(420),
            "catalogue preparation timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let view = app.web_ai_guides().unwrap();
    assert_eq!(view["web_controls"], web);
    if case == "read-only-request-error" {
        let error = view["error"]
            .as_str()
            .expect("required AI catalogue write failed");
        let warnings = view["warnings"].as_array().unwrap();
        assert_eq!(warnings.len(), 1);
        let warning = warnings[0].as_str().unwrap();
        assert!(
            error.contains("AI catalogue") && error.contains("Read-only file system"),
            "{error}"
        );
        assert!(
            warning.contains("Search list not saved") && warning.contains("Read-only file system"),
            "{warning}"
        );
        assert!(view["confirm"].is_null() && !search.exists() && !export.exists());
        if !web {
            assert_eq!(app.message, Some(format!("{error}\n\n{warning}")));
        }
        println!("read-only request error and cache warning verified");
        return;
    }
    assert!(view["error"].is_null(), "{}", view["error"]);
    let notice = view["confirm"]
        .as_str()
        .expect("confirmation before any provider call");
    if let Some(keep) = retained_system {
        assert!(
            app.ai
                .ready
                .as_ref()
                .unwrap()
                .catalogue
                .entries
                .iter()
                .any(|e| e.system == keep && matches!(e.row.kind, browse::Kind::Play(_))),
            "the second system contributed playable games to Discover"
        );
    }
    assert!(notice.contains("titles") && notice.contains("played/unplayed"));
    let expected_problem = std::env::var("DEGAUSS_TEST_SEARCH_WRITE_ERROR").ok();
    assert!(export.is_file());
    let warnings = view["warnings"].as_array().unwrap();
    if let Some(cause) = &expected_problem {
        assert!(!search.exists() && warnings.len() == 1);
        let warning = warnings[0].as_str().unwrap();
        assert!(
            warning.contains("Search list not saved") && warning.contains(cause),
            "{warning}"
        );
        assert!(!warning.contains(directory.to_str().unwrap()));
        if !web {
            assert!(app.ai_chrome().1.contains(warning));
        }
    } else {
        assert!(search.is_file() && warnings.is_empty());
    }
    assert_eq!(
        folder_progress, expect_folder_read,
        "Discover folder preparation in scenario {case}"
    );
    println!(
        "catalogue readiness: web={web} existing={existing} folders_read={folder_progress} write_warning={} ms={}",
        expected_problem.is_some(),
        start.elapsed().as_millis()
    );
    if web {
        assert!(app
            .web_command(WebCommand::AiCancel {
                operation_id: view["operation_id"].as_str().unwrap().into()
            })
            .is_ok());
    } else {
        app.ai_choose(AiPage::Confirm, 0).unwrap();
    }
    assert!(app.ai.ready.is_none() && app.ai.job.is_none());
    if expected_problem.is_some() && cache.join("explore-catalogue.generation").is_file() {
        let warning = warnings[0].as_str().unwrap();
        for first in [true, false] {
            app.open_explore(None);
            app.finish_background_work_for_headless();
            assert!(!app.explore.catalogue.as_ref().unwrap().rebuilt);
            assert_eq!(
                app.message.as_deref().is_some_and(|m| m.contains(warning)),
                first
            );
            app.message = None;
            app.leave_explore();
        }
    }
    assert!(std::fs::read_dir(cache).unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("ai-session-")));
}

pub(super) fn run(root: &Path, window: Rc<MinimalSoftwareWindow>) {
    let root = root.join("explore-games");
    for system in ["NES", "SNES"] {
        std::fs::create_dir_all(root.join("games").join(system)).unwrap();
        for name in ["Alpha", "Beta"] {
            let extension = if system == "NES" { "nes" } else { "sfc" };
            std::fs::write(
                root.join(format!("games/{system}/{name}.{extension}")),
                b"fixture",
            )
            .unwrap();
        }
        let extension = if system == "NES" { "nes" } else { "sfc" };
        std::fs::write(root.join(format!("games/{system}/gamelist.xml")), format!("<gameList><game><path>Alpha.{extension}</path><name>Alpha</name><genre>Action</genre><developer>Studio</developer><releasedate>19930101</releasedate><desc>Complete description</desc><players>1-4</players></game><game><path>Beta.{extension}</path><name>Beta</name><genre>Puzzle</genre><players>1-3</players></game></gameList>")).unwrap();
    }
    let mut app = unopened_fixture_app_with_systems(
        &root,
        window.clone(),
        Settings::default(),
        &["NES", "SNES"],
        "games/NES",
    );
    app.all_systems[1].paths = vec![root.join("games/SNES")];
    app.rebuild_system_list();
    let prior_hidden = app.settings.hidden_paths.clone();
    for (kind, hidden) in [
        ("d", root.join("games/NES|Mods")),
        ("f", root.join("games/NES|Mods/Alpha.nes")),
    ] {
        app.settings.hidden_paths = vec![format!("{kind}:{}", hidden.display())];
        assert!(app.home_hidden_path("NES", &hidden));
        assert!(!app.home_hidden_path("NES", &root.join("games/NES/Other.nes")));
    }
    let install = root.join("games/AmigaVision");
    app.settings.hidden_paths = vec![format!("a:{}|Title", install.display())];
    assert!(app.home_hidden_path("Amiga", &install));
    app.settings.hidden_paths = prior_hidden;
    for system in &app.all_systems {
        let library = Library::open(&system.to_config()).unwrap();
        let cache = crate::cache::build_system(&library);
        crate::cache::save_system(&app.cache_dir, &system.def.id, &cache).unwrap();
    }
    app.leave_splash();
    app.finish_background_work_for_headless();
    assert!(
        app.build.is_none(),
        "fixture startup must finish before measuring Explore"
    );
    assert!(app
        .categories
        .iter()
        .all(|(name, _)| name != crate::explore::NAME));
    app.settings.last_played = Some(5);
    app.rebuild_system_list();
    select_option(&mut app, OptionsPage::Library, OptionId::ShowExplore);
    assert_eq!(app.option_value(OptionId::ShowExplore), "Off");
    app.handle(Action::Accept);
    assert_eq!(app.settings.show_explore, Some(true));
    leave_options_to_browse(&mut app);
    let recent = app
        .categories
        .iter()
        .position(|(name, _)| name == LAST_PLAYED_CATEGORY)
        .unwrap();
    assert_eq!(app.categories[recent + 1].0, crate::explore::NAME);
    let enabled = Settings::load(&app.settings_path).unwrap();
    assert_eq!(
        enabled.show_explore,
        Some(true),
        "Options persists the opt-in"
    );
    app.home.folder = None;
    app.home_editor();
    let explore_key = crate::home::category_key(crate::explore::NAME);
    app.home_entry_actions(explore_key.clone());
    app.menu_list.select(
        app.menu
            .iter()
            .position(|label| label == "Hide on Home")
            .unwrap(),
    );
    app.handle(Action::Accept);
    app.finish_home_edit(true);
    assert_eq!(app.settings.show_explore, Some(false));
    assert!(app
        .categories
        .iter()
        .all(|(name, _)| name != crate::explore::NAME));
    app.home_editor();
    app.home_entry_actions(explore_key.clone());
    app.menu_list.select(
        app.menu
            .iter()
            .position(|label| label == "Show on Home")
            .unwrap(),
    );
    app.handle(Action::Accept);
    app.finish_home_edit(false);
    assert_eq!(
        app.settings.show_explore,
        Some(false),
        "Cancel does not enable Explore"
    );
    app.home_editor();
    app.home_entry_actions(explore_key);
    app.menu_list.select(
        app.menu
            .iter()
            .position(|label| label == "Show on Home")
            .unwrap(),
    );
    app.handle(Action::Accept);
    app.finish_home_edit(true);
    assert_eq!(
        Settings::load(&app.settings_path).unwrap().show_explore,
        Some(true)
    );
    let source_snapshot = cache_snapshot(&app.cache_dir);
    let search_file = app.cache_dir.join("explore-catalogue.bin");
    assert!(
        !search_file.exists(),
        "Home and ordinary indexing do not build the search catalogue"
    );
    let origin = app.position();
    app.open_explore(None);
    paint_index_frame(&mut app);
    assert!(
        !app.ui.get_overlay().contains("B Cancel"),
        "the body must not duplicate the control hint"
    );
    assert_eq!(app.ui.get_overlay_close_controls(), "B Cancel");
    assert!(
        app.ui.get_bottom_controls().is_empty(),
        "indexing has one Back hint, not another browser Back row"
    );
    app.finish_background_work_for_headless();
    assert!(app.explore.active);
    assert!(app.explore.job.is_none());
    assert!(app.explore.catalogue.as_ref().unwrap().rebuilt);
    assert_eq!(
        app.browse_count(),
        4,
        "identical titles keep their system owners"
    );
    assert!(app.explore.catalogue.as_ref().unwrap().omitted.is_empty());
    let mut after = cache_snapshot(&app.cache_dir);
    let search = after
        .iter()
        .position(|(path, _)| path == &search_file)
        .expect("first Explore use must persist its searchable rows");
    assert!(!after.remove(search).1.is_empty());
    let generation = after
        .iter()
        .position(|(p, _)| p == &app.cache_dir.join("explore-catalogue.generation"))
        .unwrap();
    assert_eq!(
        after.remove(generation).1.len(),
        16,
        "one small freshness marker, not a second catalogue"
    );
    let lock = after
        .iter()
        .position(|(p, _)| p == &app.cache_dir.join("explore-catalogue.lock"))
        .unwrap();
    assert!(
        after.remove(lock).1.is_empty(),
        "the writer lock contains no catalogue data"
    );
    assert_eq!(
        after, source_snapshot,
        "first use adds one search file and its coordination files; every ordinary index stays byte-for-byte unchanged"
    );
    assert!(
        app.explore
            .catalogue
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .all(|entry| entry.row.details.desc.is_empty()),
        "full descriptions are not duplicated in the projection"
    );
    inclusive_player_filter_journey(&mut app);
    for layout in Layout::ALL {
        app.layout = layout;
        app.apply_geometry();
        app.refresh();
        assert_eq!(app.browse_count(), 4);
        assert!(app.browse_row(0).is_some());
        let first = app.ui.get_rows().row_data(0).unwrap();
        if layout.rows_have_art() {
            assert!(
                first.title.contains('('),
                "image views show the owning system in each caption"
            );
        } else {
            assert!(
                !first.value.is_empty(),
                "list views show the owning system beside each title"
            );
        }
    }
    app.explore_pivot(MORE_DEVELOPER);
    app.finish_background_work_for_headless();
    assert_eq!(app.browse_count(), 2);
    assert_eq!(app.explore.pivots.len(), 1);
    app.explore_back();
    assert_eq!(app.browse_count(), 4);
    app.explore.query.title = "beta".into();
    app.filter = "beta".into();
    app.filter_explore(false);
    assert_eq!(app.browse_count(), 2);
    app.game_list.select(1);
    let selected = app.explore_selected().unwrap().key();
    assert_eq!(app.context_system_id(), Some("SNES"));
    app.settings.collections.insert(
        "back-check".into(),
        crate::explore::Collection {
            name: "Earlier query".into(),
            query: crate::explore::Query {
                title: "alpha".into(),
                ..Default::default()
            },
        },
    );
    app.explore_menu(
        ExploreMenu::Collection("back-check".into()),
        vec!["Open".into(), "Rename".into(), "Delete".into()],
    );
    app.handle(Action::Accept);
    app.finish_background_work_for_headless();
    assert_eq!(app.explore.query.title, "alpha");
    app.explore_back();
    app.finish_background_work_for_headless();
    assert!(
        app.explore.active,
        "Back returns to the query before opening a collection"
    );
    assert_eq!(app.explore.query.title, "beta");
    assert_eq!(app.explore_selected().unwrap().key(), selected);
    app.settings.collections.remove("back-check");
    app.explore_fields();
    assert_eq!(app.explore_menu_heading(), "Explore / Filters");
    app.menu_list.select(1);
    app.accept_explore_menu();
    assert_eq!(app.explore_menu_heading(), "Explore / System");
    app.explore_actions();
    assert!(app.menu.iter().any(|entry| entry == CLEAR_SEARCH));
    let version = app
        .menu
        .iter()
        .position(|entry| entry == GAME_CORE_VERSION)
        .expect("an eligible Explore result offers its own Core Version");
    app.menu_list.select(version);
    app.handle(Action::Accept);
    assert_eq!(app.screen, Screen::LaunchCore);
    assert!(matches!(
        app.launch_core_target.as_ref(),
        Some(LaunchCoreTarget::GameVersion(_))
    ));
    assert_eq!(
        app.menu.first().map(String::as_str),
        Some("Use System Setting")
    );
    app.handle(Action::Quit);
    app.filter = "no such title".into();
    app.apply_filter();
    app.explore_actions();
    assert!(!app.menu.iter().any(|entry| entry == GAME_INFORMATION));
    assert!(!app.menu.iter().any(|entry| entry == GAME_LAUNCH_CORE));
    assert!(!app.menu.iter().any(|entry| entry == GAME_CORE_VERSION));
    app.filter = "beta".into();
    app.apply_filter();
    app.game_list.select(1);
    app.open_name_keyboard(NamePurpose::SaveCollection, "Do not save".into());
    app.handle(Action::Quit);
    assert!(
        app.settings.collections.is_empty(),
        "Back cancels a new collection without persisting it"
    );
    app.open_name_keyboard(NamePurpose::SaveCollection, "Puzzle picks".into());
    let save = name_keyboard::keys(app.name_keyboard_page, true)
        .iter()
        .position(|key| matches!(key, NameKey::Save))
        .unwrap();
    app.name_keyboard_list.select(save);
    app.handle(Action::Accept);
    assert_eq!(app.explore_menu_heading(), "Saved Collections");
    let (id, collection) = app.settings.collections.iter().next().unwrap();
    let id = id.clone();
    assert_eq!(collection.query.title, "beta");
    app.save_explore_collection(Some(&id), "Renamed picks");
    assert_eq!(app.settings.collections[&id].name, "Renamed picks");
    assert_eq!(app.settings.collections[&id].query.title, "beta");
    app.screen = Screen::Browse;
    let saved = app.position();
    assert_eq!(saved.selected_row.as_deref(), Some(selected.as_str()));
    let serialized = toml::to_string(&saved).unwrap();
    let saved: crate::state::State = toml::from_str(&serialized).unwrap();
    app.leave_explore();
    assert!(!app.explore.active);
    assert_eq!(app.browsing, Browsing::Categories);
    assert_eq!(app.position().system, origin.system);
    app.restore_position(&saved);
    app.finish_background_work_for_headless();
    assert!(app.explore.active);
    assert_eq!(app.browse_count(), 2);
    assert_eq!(app.explore_selected().unwrap().key(), selected);
    collection_updates(&mut app, &id);
    app.leave_explore();
    app.open_explore(None);
    assert!(
        app.explore.job.is_some(),
        "source probes run on the worker, not before its loading screen"
    );
    app.explore.match_warning = Some("Saved match warning".into());
    assert!(app.handle_explore_input(Action::Quit));
    assert!(
        app.explore.job.is_none(),
        "Back must not wait for a blocked filesystem probe"
    );
    assert!(!app.explore.active);
    assert_eq!(app.browsing, Browsing::Categories);
    assert!(app.message.as_ref().unwrap().contains("cancelled"));
    assert!(app
        .message
        .as_ref()
        .unwrap()
        .contains("Saved match warning"));
    assert!(app.explore.match_warning.is_none());
    app.open_explore(Some(saved.explore.as_ref().unwrap().query.clone()));
    app.finish_background_work_for_headless();
    app.explore.query = Default::default();
    app.filter_explore(false);
    app.leave_explore();
    app.settings.hidden.push("SNES".into());
    app.rebuild_system_list();
    app.open_explore(None);
    app.finish_background_work_for_headless();
    assert_eq!(
        app.browse_count(),
        2,
        "hidden systems cannot leak into Explore"
    );
    app.leave_explore();
    app.settings.hidden.clear();
    app.rebuild_system_list();
    std::fs::remove_file(crate::cache::system_path(&app.cache_dir, "SNES")).unwrap();
    app.open_explore(None);
    app.finish_background_work_for_headless();
    assert_eq!(app.browse_count(), 2);
    assert_eq!(app.explore.catalogue.as_ref().unwrap().omitted.len(), 1);
    assert!(app.explore.catalogue.as_ref().unwrap().rebuilt);
    assert!(app.message.as_ref().unwrap().contains("omitted"));
    assert!(app
        .message
        .as_ref()
        .unwrap()
        .contains("Game list not indexed"));
    assert!(!app.message.as_ref().unwrap().contains("unsupported"));
    assert!(!crate::cache::system_path(&app.cache_dir, "SNES").exists());
    let coverage = app.explore.catalogue.as_ref().unwrap().omitted.clone();
    app.message = None;
    app.leave_explore();
    app.open_explore(None);
    app.finish_background_work_for_headless();
    assert_eq!(app.browse_count(), 2);
    assert!(!app.explore.catalogue.as_ref().unwrap().rebuilt);
    assert!(
        app.message.is_none(),
        "cached reopening must not repeat the indexing warning"
    );
    assert_eq!(
        app.explore.catalogue.as_ref().unwrap().omitted,
        coverage,
        "the complete coverage report remains available after cached reopening"
    );
    app.leave_explore();
    // Discover and Explore share rows; Explore's first visit still reports a
    // failed save even when its own retry reuses another reader's catalogue.
    app.settings.hidden.push("SNES".into());
    app.rebuild_system_list();
    let part = app.cache_dir.join("explore-catalogue.part");
    std::fs::create_dir(&part).unwrap();
    let shared = app
        .explore
        .shared
        .read(
            app.indexed_library_request(false),
            &std::sync::atomic::AtomicBool::new(false),
            |_| {},
        )
        .unwrap()
        .unwrap();
    let warning = shared.save_error.as_ref().unwrap().clone();
    drop(shared);
    for first in [true, false] {
        app.open_explore(None);
        app.finish_background_work_for_headless();
        assert!(!app.explore.catalogue.as_ref().unwrap().rebuilt);
        assert_eq!(
            app.message.as_deref().is_some_and(|m| m.contains(&warning)),
            first,
            "show the current save failure once in Explore"
        );
        app.message = None;
        app.leave_explore();
    }
    std::fs::remove_dir(part).unwrap();
    app.open_explore(None);
    app.finish_background_work_for_headless();
    assert!(app.explore.catalogue.as_ref().unwrap().save_error.is_none() && app.message.is_none());
    app.leave_explore();
    app.settings.show_explore = Some(false);
    app.rebuild_system_list();
    assert!(!app
        .categories
        .iter()
        .any(|(name, _)| name == crate::explore::NAME));
    app.ui.hide().unwrap();
}

fn inclusive_player_filter_journey(app: &mut App) {
    app.explore_fields();
    for label in ["4+", "Any"] {
        app.menu_list
            .select(app.menu.iter().position(|name| name == "Players").unwrap());
        app.handle(Action::Accept);
        app.menu_list
            .select(app.menu.iter().position(|name| name == label).unwrap());
        app.handle(Action::Accept);
        if label == "4+" {
            let entries = &app.explore.catalogue.as_ref().unwrap().entries;
            assert_eq!(app.browse_count(), 2);
            assert!(app
                .explore
                .matches
                .iter()
                .all(|&i| entries[i].row.details.players == "1-4"));
        }
    }
    app.handle(Action::Quit); // Fields -> Actions
    app.handle(Action::Quit); // Actions -> Browse
    assert_eq!(app.browse_count(), 4);

    // Use the wire representation and the actual web worker independently
    // of the native selection. Both systems have one 1-4 and one 1-3 game.
    let query: crate::explore::Query =
        serde_json::from_str(r#"{"fields":{"Players":{"Known":{"label":"4+","key":"4+"}}}}"#)
            .unwrap();
    for (request, expected) in [
        (
            WebCommand::Explore {
                query: query.clone(),
                offset: 0,
                limit: 60,
            },
            2,
        ),
        (
            WebCommand::Browse {
                system: "NES".into(),
                folder: None,
                offset: 0,
                limit: 60,
                search: String::new(),
                filters: query,
            },
            1,
        ),
    ] {
        let is_explore = matches!(request, WebCommand::Explore { .. });
        let WebReply::Json(start) = app.web_command(request).unwrap() else {
            panic!("expected a web job")
        };
        let id = start["job"].as_u64().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while app.web.reading.is_some() {
            app.poll_web_jobs();
            assert!(
                std::time::Instant::now() < deadline,
                "web library read did not finish"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        let job = &app.web.jobs[&id];
        assert_eq!(job["state"], "complete", "{job}");
        let page = &job["result"];
        let games: Vec<_> = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["kind"] == "game")
            .collect();
        assert_eq!(games.len(), expected);
        assert!(games.iter().all(|item| item["details"]["players"] == "1-4"));
        let four = page["facets"]["Players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|choice| choice["label"] == "4+")
            .unwrap();
        if is_explore {
            assert_eq!(page["total"], expected);
            assert_eq!(four["count"], expected);
        }
    }
}

fn collection_updates(app: &mut App, id: &str) {
    fn choose(app: &mut App, label: &str) {
        app.menu_list
            .select(app.menu.iter().position(|row| row == label).unwrap());
        app.handle(Action::Accept);
    }

    fn open(app: &mut App, name: &str) {
        app.handle(Action::Context);
        choose(app, OPEN_COLLECTION);
        choose(app, name);
        choose(app, "Open");
        app.finish_background_work_for_headless();
        assert_eq!(app.here_label(), name);
    }

    let initial = app.settings.collections[id].query.clone();
    let unchanged_home = app.settings.home.clone();
    let next = app.settings.next_collection;
    open(app, "Renamed picks");
    app.handle(Action::Context);
    assert!(!app.menu.iter().any(|row| row == UPDATE_COLLECTION));
    choose(app, FILTER_GAMES);
    choose(app, "System");
    choose(app, "NES");
    app.handle(Action::Quit);
    assert!(app.menu.iter().any(|row| row == UPDATE_COLLECTION));
    choose(app, CLEAR_SEARCH);
    app.handle(Action::Context);
    assert_eq!(app.explore.query.title, "");
    assert_eq!(app.explore.query.system.as_deref(), Some("NES"));
    assert_eq!(app.settings.collections[id].query, initial);

    let edited = app.explore.query.clone();
    let settings_path = app.settings_path.clone();
    app.settings_path = settings_path.parent().unwrap().into();
    choose(app, UPDATE_COLLECTION);
    assert!(app.message.is_some(), "a failed write must be visible");
    assert_eq!(app.settings.collections[id].query, initial);
    assert_eq!(
        Settings::load(&settings_path).unwrap().collections[id].query,
        initial
    );
    assert_eq!(
        app.explore.query, edited,
        "the draft remains available for retry"
    );
    app.settings_path = settings_path.clone();
    app.handle(Action::Quit);
    choose(app, UPDATE_COLLECTION);
    assert_eq!(app.message.as_deref(), Some("Collection updated."));
    assert_eq!(app.screen, Screen::Browse);
    let persisted = Settings::load(&settings_path).unwrap();
    assert_eq!(persisted.next_collection, next);
    assert_eq!(persisted.collections.len(), 1);
    assert_eq!(persisted.collections[id].name, "Renamed picks");
    assert_eq!(persisted.collections[id].query, edited);
    assert_eq!(persisted.home, unchanged_home);
    app.handle(Action::Quit);

    // A metadata pivot must not turn a related search into an update to
    // the collection. Back restores the editable collection and its draft.
    app.search_for("alpha");
    let alpha_search = squashed("alpha");
    app.handle(Action::Quit);
    app.explore_pivot(MORE_DEVELOPER);
    app.finish_background_work_for_headless();
    app.handle(Action::Context);
    assert!(!app.menu.iter().any(|row| row == UPDATE_COLLECTION));
    app.handle(Action::Quit);
    app.handle(Action::Quit);
    assert_eq!(app.explore.query.title, alpha_search);
    let resumed =
        toml::from_str::<crate::state::State>(&toml::to_string(&app.position()).unwrap()).unwrap();
    app.handle(Action::Quit);
    app.handle(Action::Quit);
    app.restore_position(&resumed);
    app.finish_background_work_for_headless();
    assert_eq!(app.here_label(), "Renamed picks");
    assert_eq!(app.explore.query.title, alpha_search);
    app.handle(Action::Context);
    assert!(app.menu.iter().any(|row| row == UPDATE_COLLECTION));

    // Save Collection still makes a copy while a collection is open.
    choose(app, SAVE_COLLECTION);
    assert!(app.name_keyboard_draft.is_empty());
    app.name_keyboard_draft = "A separate search".into();
    let save = name_keyboard::keys(app.name_keyboard_page, true)
        .iter()
        .position(|key| matches!(key, NameKey::Save))
        .unwrap();
    app.name_keyboard_list.select(save);
    app.handle(Action::Accept);
    let persisted = Settings::load(&settings_path).unwrap();
    assert_eq!(persisted.collections.len(), 2);
    assert_eq!(persisted.collections[id].query, edited);
    let (other_id, copy) = persisted
        .collections
        .iter()
        .find(|(key, _)| key.as_str() != id)
        .unwrap();
    assert_eq!(copy.name, "A separate search");
    assert_eq!(copy.query.title, alpha_search);
    assert_eq!(copy.query.system.as_deref(), Some("NES"));
    app.handle(Action::Quit);
    app.handle(Action::Quit);

    open(app, "A separate search");
    app.search_for("beta");
    app.handle(Action::Quit);
    app.handle(Action::Context);
    assert!(app.menu.iter().any(|row| row == UPDATE_COLLECTION));
    app.handle(Action::Quit);
    app.handle(Action::Quit);
    assert_eq!(app.here_label(), "Renamed picks");
    assert_eq!(app.explore.query.title, alpha_search);
    assert_eq!(app.settings.collections[other_id].query, copy.query);

    // Web Access can update a saved query while native Browse is open.
    // The native draft must not silently overwrite the newer criteria.
    let web_query = crate::explore::Query {
        title: "beta".into(),
        ..edited.clone()
    };
    let revision = app.web_revision();
    assert!(app
        .web_command(WebCommand::CollectionSave {
            revision,
            id: Some(id.into()),
            name: "Renamed picks".into(),
            query: web_query.clone()
        })
        .is_ok());
    app.handle(Action::Context);
    choose(app, UPDATE_COLLECTION);
    assert!(app.message.as_deref().unwrap().contains("Reopen it"));
    assert_eq!(
        Settings::load(&settings_path).unwrap().collections[id].query,
        web_query
    );
    app.handle(Action::Quit);
    app.handle(Action::Quit);
    app.handle(Action::Quit);
    assert_eq!(
        app.explore.query.title, "beta",
        "Back restores ordinary Explore"
    );
    app.handle(Action::Context);
    assert!(!app.menu.iter().any(|row| row == UPDATE_COLLECTION));
    app.handle(Action::Quit);

    // Going back without an update must not change even the latest
    // collection as stored by Web Access.
    open(app, "Renamed picks");
    assert_eq!(app.explore.query, web_query);
    app.search_for("alpha");
    app.handle(Action::Quit);
    app.handle(Action::Quit);
    assert_eq!(app.settings.collections[id].query, web_query);

    // A launch from a collection pinned inside a personal folder needs to
    // restore the edited query, the related-game pivot, and the Home shortcut.
    app.handle(Action::Quit);
    let folder = app
        .settings
        .home
        .add(
            crate::home::Entry {
                name: "My games".into(),
                target: crate::home::Target::Folder {
                    children: Vec::new(),
                },
                image: None,
            },
            None,
        )
        .unwrap();
    let shortcut = app
        .settings
        .home
        .add(
            crate::home::Entry {
                name: "My picks".into(),
                target: crate::home::Target::Collection {
                    collection: id.into(),
                },
                image: None,
            },
            Some(&folder),
        )
        .unwrap();
    let key = crate::home::entry_key(&shortcut);
    app.restore_home(crate::home::Resume {
        folder: Some(folder.clone()),
        key: key.clone(),
        anchor: None,
    });
    assert_eq!(app.selected_home_key(), Some(key.as_str()));
    app.handle(Action::Accept);
    app.finish_background_work_for_headless();
    app.search_for("alpha");
    app.handle(Action::Quit);
    let draft = app.explore.query.clone();
    assert_ne!(draft, web_query);
    app.explore_pivot(MORE_DEVELOPER);
    app.finish_background_work_for_headless();
    assert_eq!(app.explore.pivots.len(), 1);
    assert!(app.explore_collection_edit().is_none());
    let related = app.explore.query.clone();
    let selected = app.explore_selected().unwrap().key();
    let saved: crate::state::State =
        toml::from_str(&toml::to_string(&app.position()).unwrap()).unwrap();
    let home = saved.home.clone().unwrap();
    app.restore_home(home);
    app.restore_position(&saved);
    app.finish_background_work_for_headless();
    assert!(
        app.explore.active,
        "a pinned collection must reopen after a game"
    );
    assert_eq!(app.explore.query, related);
    assert_eq!(app.explore_selected().unwrap().key(), selected);
    app.handle(Action::Quit);
    assert_eq!(app.explore.query, draft);
    assert_eq!(app.here_label(), "Renamed picks");
    app.handle(Action::Context);
    assert!(app.menu.iter().any(|row| row == UPDATE_COLLECTION));
    app.handle(Action::Quit);
    app.handle(Action::Quit);
    assert!(!app.explore.active);
    assert_eq!(app.home.folder.as_deref(), Some(folder.as_str()));
    assert_eq!(app.selected_home_key(), Some(key.as_str()));
    assert_eq!(
        Settings::load(&settings_path).unwrap().collections[id].query,
        web_query,
        "the restored editor cannot save a draft implicitly"
    );
}
