// Included in the existing Explore tests to use the ordinary NES/SNES index fixture.
use super::*;
use std::sync::atomic::AtomicBool;

pub(super) fn request(old: &Request) -> Request {
    Request {
        cache_dir: old.cache_dir.clone(),
        sources: old.sources.clone(),
        hidden: old.hidden.clone(),
        language: old.language.clone(),
        names: old.names,
        mra_filenames: old.mra_filenames,
        previous: None,
    }
}

fn cold(old: &Request) -> Snapshot {
    SharedCatalogue::default()
        .read(request(old), &AtomicBool::new(false), |_| {})
        .unwrap()
        .unwrap()
}

#[test]
fn web_recovers_the_original_index_when_a_concurrent_install_rolls_back() {
    let (_root, r) = fixture();
    crate::web::library::check_restored_index_after_web_miss(&r);
}

#[test]
fn cancellation_during_final_source_observations_is_not_a_library_change() {
    let (root, mut r) = fixture();
    r.sources[0].config.extensions.push("mgl".into());
    std::fs::write(
        root.path().join("NES/Link.mgl"),
        r#"<mistergamedescription><rbf>NES</rbf><file path="Alpha.nes"/></mistergamedescription>"#,
    )
    .unwrap();
    publish(&r.sources[0], &r.cache_dir);
    let stop = Arc::new(AtomicBool::new(false));
    let during_validation = Arc::clone(&stop);
    let result = SharedCatalogue::default().read_observed(
        request(&r),
        &stop,
        |_| {},
        || {},
        || {
            disk::CHECKED_SHORTCUTS.set(Some(Box::new(move || {
                during_validation.store(true, Ordering::Relaxed);
            })));
        },
    );
    assert!(
        stop.load(Ordering::Relaxed),
        "game file validation was reached"
    );
    assert!(
        matches!(result, Ok(None)),
        "a cancelled final observation must not be reported as a failed index"
    );
    assert!(!r.cache_dir.join("explore-catalogue.bin").exists());
}

#[cfg(unix)]
#[test]
#[ignore = "requires real unprivileged POSIX permissions"]
fn posix_search_unreadable_change_marker_warns_without_losing_authoritative_games() {
    use std::os::unix::fs::PermissionsExt;
    let (_root, r) = fixture();
    let warm = SharedCatalogue::default();
    let stop = AtomicBool::new(false);
    let first = warm.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    let marker = r.cache_dir.join("explore-catalogue.generation");
    let accessible = marker.metadata().unwrap().permissions();
    std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(
        std::fs::read(&marker).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let cold_worker = SharedCatalogue::default();
    for reader in [&warm, &cold_worker] {
        let before = crate::cache::SYSTEM_CACHE_READS.get();
        let result = reader.read(request(&r), &stop, |_| {}).unwrap().unwrap();
        assert!(
            crate::cache::SYSTEM_CACHE_READS.get() > before,
            "unverifiable saved rows cannot be used"
        );
        assert_eq!(result.entries.len(), first.entries.len());
        assert_eq!(count_launches(&result, "Alpha.nes"), 1);
        assert!(result.disk_ticket.is_none());
        assert!(result
            .save_error
            .as_deref()
            .unwrap()
            .contains("Permission denied"));
    }
    std::fs::set_permissions(&marker, accessible).unwrap();
    let repaired = warm.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    assert!(repaired.save_error.is_none() && repaired.disk_ticket.is_some());
    assert!(!cold(&r).rebuilt);
    // Losing read access *after* reserving a generation must not discard real
    // rows or leave the unverifiable ticket eligible for later reuse.
    std::fs::remove_file(r.cache_dir.join("explore-catalogue.bin")).unwrap();
    let late = SharedCatalogue::default();
    let permissions = marker.metadata().unwrap().permissions();
    let result = late.read_observed(
        request(&r),
        &stop,
        |_| {},
        || {},
        || {
            std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o000)).unwrap();
        },
    );
    std::fs::set_permissions(&marker, permissions).unwrap();
    let result = result.unwrap().unwrap();
    assert!(
        result.disk_ticket.is_none()
            && result
                .save_error
                .as_deref()
                .unwrap()
                .contains("Permission denied")
    );
    assert_eq!(count_launches(&result, "Alpha.nes"), 1);
    assert!(!r.cache_dir.join("explore-catalogue.bin").exists());
    assert!(late
        .read(request(&r), &stop, |_| {})
        .unwrap()
        .unwrap()
        .save_error
        .is_none());
    let mut partial = request(&r);
    partial.sources[0].revision += 1;
    let before_loss = std::cell::Cell::new(0);
    let permissions = marker.metadata().unwrap().permissions();
    let result = late.read_observed(
        partial,
        &stop,
        |_| {},
        || {},
        || {
            before_loss.set(crate::cache::SYSTEM_CACHE_READS.get());
            std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o000)).unwrap();
        },
    );
    std::fs::set_permissions(&marker, permissions).unwrap();
    let result = result.unwrap().unwrap();
    assert!(result.save_error.is_some() && result.disk_ticket.is_none());
    assert!(
        crate::cache::SYSTEM_CACHE_READS.get() > before_loss.get(),
        "unverifiable reused rows must be read from their source"
    );
    assert_eq!(count_launches(&result, "Alpha.nes"), 1);
}

#[cfg(unix)]
#[test]
#[ignore = "requires a filesystem that permits a literal pipe in a directory name"]
fn posix_search_hidden_files_and_folders_in_a_pipe_named_root_stay_hidden_on_reopen() {
    let (root, mut r) = fixture();
    r.sources.truncate(1);
    let old = PathBuf::from(&r.sources[0].config.path);
    let new = root.path().join("NES|Mods");
    std::fs::rename(old, &new).unwrap();
    r.sources[0].config.path = new.to_string_lossy().into_owned();
    publish(&r.sources[0], &r.cache_dir);
    assert_eq!(count_launches(&cold(&r), "Alpha.nes"), 1);
    let file = new.join("Alpha.nes");
    r.hidden.insert(format!("f:{}", file.display()));
    let filtered = cold(&r);
    assert_eq!(count_launches(&filtered, "Alpha.nes"), 0);
    assert_eq!(count_launches(&filtered, "Secret.nes"), 1);
    assert!(!cold(&r).rebuilt);
    r.hidden.clear();
    r.hidden
        .insert(format!("d:{}", new.join("Hidden").display()));
    let filtered = cold(&r);
    assert_eq!(count_launches(&filtered, "Secret.nes"), 0);
    assert_eq!(count_launches(&filtered, "Alpha.nes"), 1);
    assert!(!cold(&r).rebuilt);
}

fn publish(source: &Source, dir: &std::path::Path) {
    let lib = crate::browse::Library::open(&source.config).unwrap();
    let rows = crate::cache::build_system_checked(&lib, &mut Vec::new()).unwrap();
    let mut index = crate::cache::load_index(dir).unwrap_or_default();
    index
        .systems
        .insert(source.id.clone(), rows.summary(&lib.start()));
    crate::cache::save_system_with_index(
        dir,
        crate::cache::CacheKind::Gamelist,
        &source.id,
        &rows,
        &index,
    )
    .unwrap();
}

fn count_launches(c: &Catalogue, suffix: &str) -> usize {
    c.entries
        .iter()
        .filter(|e| matches!(&e.row.kind, Kind::Play(Launch::File(p)) if p.ends_with(suffix)))
        .count()
}

#[test]
fn older_ngage_indexes_hide_only_firmware_drives() {
    let (root, mut request) = fixture();
    let folder = root.path().join("NGage");
    std::fs::create_dir_all(folder.join("Games")).unwrap();
    for file in ["c.vhd", "PMM.VHD", "Game.vhd", "Other.mmc"] {
        std::fs::write(folder.join("Games").join(file), [0; 512]).unwrap();
    }
    let source = &mut request.sources[0];
    source.id = "CustomNokia".into();
    source.config.path = folder.to_string_lossy().into_owned();
    source.config.extensions = vec!["vhd".into(), "mmc".into()];
    // Before the N-Gage exclusion, an ordinary VHD index included both drive files.
    source.config.rbf = "_Computer/PCAT-286".into();
    publish(source, &request.cache_dir);
    let old = cold(&request);
    assert_eq!(count_launches(&old, "c.vhd"), 1);
    assert_eq!(count_launches(&old, "PMM.VHD"), 1);
    assert!(!cold(&request).rebuilt);
    request.sources[0].config.rbf = "_Console/NGage_20261216".into();
    let cached = cold(&request);
    assert_eq!(old.export_sources()["SNES"], cached.export_sources()["SNES"]);
    assert_ne!(
        old.export_sources()["CustomNokia"],
        cached.export_sources()["CustomNokia"]
    );
    let source = &request.sources[0];
    let (index, _) = read_source(&request, source).unwrap();
    let start = crate::browse::start_for(&source.config);
    assert_eq!(
        (index.summary(&start).games, count_launches(&cached, "c.vhd")),
        (2, 0)
    );
    assert_eq!(index.get(&start).unwrap().rows[0].below, Some(2));
    let reopened = cold(&request);
    assert!(!reopened.rebuilt);
    for results in [cached, reopened] {
        assert_eq!(count_launches(&results, "c.vhd"), 0);
        assert_eq!(count_launches(&results, "PMM.VHD"), 0);
        assert_eq!(count_launches(&results, "Game.vhd"), 1);
        assert_eq!(count_launches(&results, "Other.mmc"), 1);
        assert_eq!(count_launches(&results, "Alpha.sfc"), 1);
    }
}

#[test]
fn an_independent_system_can_publish_while_search_verifies_game_files() {
    let (_root, r) = fixture();
    let stop = AtomicBool::new(false);
    let mut pending = disk::Pending::begin(&r.cache_dir, &stop).unwrap().unwrap();
    let rows = load(request(&r), &stop, |_| {}).unwrap().unwrap();
    let mut system_published = false;
    let saved = pending
        .publish(&rows, &rows.durable_sources, &stop, || {
            assert!(rows.matches_inputs(&r, &stop).unwrap());
            let file = std::fs::File::open(&r.cache_dir).unwrap();
            match file.try_lock() {
                Ok(()) => drop(file),
                Err(std::fs::TryLockError::WouldBlock) => return false,
                Err(error) => panic!("checking system writer lock: {error}"),
            }
            publish(&r.sources[1], &r.cache_dir);
            system_published = true;
            true
        })
        .unwrap();
    assert!(
        system_published,
        "a game lookup must not lock out a system rebuild"
    );
    assert!(
        !saved,
        "a search staged before the rebuild cannot replace it"
    );
    assert!(!r.cache_dir.join("explore-catalogue.bin").exists());
}

#[test]
fn game_details_cannot_reuse_a_row_after_an_equal_stamp_index_replacement() {
    let (root, r) = fixture();
    let stop = AtomicBool::new(false);
    let shared = SharedCatalogue::default();
    let source = &r.sources[0];
    let old_name = root.path().join("NES/CacheA.nes");
    std::fs::write(&old_name, b"game").unwrap();
    publish(source, &r.cache_dir);
    let saved = shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    let target = Launch::File(old_name.clone());
    assert!(shared.cached_game(&r, source, &target).is_some());
    let file = crate::cache::system_path(&r.cache_dir, &source.id);
    let before = file.metadata().unwrap();
    let renamed = root.path().join("NES/CacheB.nes");
    let dir = r.cache_dir.clone();
    let changed_source = source.clone();
    disk::PREPARED_GAME.set(Some(Box::new(move || {
        std::fs::rename(old_name, renamed).unwrap();
        publish(&changed_source, &dir);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(before.modified().unwrap())
            .unwrap();
        assert_eq!(before.len(), file.metadata().unwrap().len());
    })));
    assert!(
        shared.cached_game(&r, source, &target).is_none(),
        "Game Information must not return a row removed during lookup"
    );
    assert_eq!(saved.signatures[&source.id], r.source_signature(source));
    assert!(
        shared.cached_game(&r, source, &target).is_none(),
        "the removed row must not reach Game Information"
    );
}

#[test]
fn fresh_reader_reuses_one_file_and_updates_play_via_a_duplicate() {
    let (root, mut r) = fixture();
    r.sources.truncate(1);
    let primary = root.path().join("NES/Orbit.nes");
    let other = root.path().join("NES/Sorted/Orbit.nes");
    std::fs::create_dir(other.parent().unwrap()).unwrap();
    for p in [&primary, &other] {
        std::fs::write(p, b"game").unwrap();
    }
    publish(&r.sources[0], &r.cache_dir);
    let path = r.cache_dir.join("explore-catalogue.bin");
    assert!(
        !path.exists(),
        "ordinary indexing does not precompute an optional feature"
    );
    let first = cold(&r);
    assert!(first.rebuilt && count_launches(&first, "Orbit.nes") == 1);
    let written = std::fs::read(&path).expect("first use must save the shared list");
    crate::history::Played::record(
        &r.cache_dir.with_file_name("last-played.toml"),
        &crate::history::Entry {
            system: "NES".into(),
            name: "Orbit".into(),
            launch: Launch::File(other),
        },
    )
    .unwrap();
    let again = cold(&r);
    assert!(
        !again.rebuilt,
        "a new reader must not rebuild a current saved list"
    );
    assert!(again
        .entries
        .iter()
        .any(|e| e.played && matches!(&e.row.kind,Kind::Play(Launch::File(p)) if p==&primary)));
    assert_eq!(
        std::fs::read(&path).unwrap(),
        written,
        "playing does not rewrite the catalogue"
    );
}

#[test]
fn restart_rebinds_live_revisions_without_expiring_the_saved_discover_mapping() {
    let (_root, mut r) = fixture();
    r.sources[0].revision = 7;
    let original = cold(&r);
    let export = original.export_sources().clone();
    r.sources[0].revision = 0;
    let after = cold(&r);
    assert!(!after.rebuilt && after.signatures != original.signatures);
    assert_eq!(after.export_sources(), &export);
    r.hidden
        .insert(format!("d:{}/Hidden", r.sources[0].config.path));
    let hidden = cold(&r);
    assert!(hidden.rebuilt && hidden.entries.len() < original.entries.len());
    assert!(!cold(&r).rebuilt);
    let root = PathBuf::from(&r.sources[0].config.path);
    let unplugged = root.with_extension("disconnected");
    std::fs::rename(&root, &unplugged).unwrap();
    assert!(cold(&r).entries.iter().all(|e| e.system != "NES"));
    std::fs::rename(&unplugged, &root).unwrap();
    assert!(cold(&r).entries.iter().any(|e| e.system == "NES"));
}

#[test]
fn a_partly_published_rebuild_never_reopens_the_old_search() {
    let (root, r) = fixture();
    let first = cold(&r);
    assert_eq!(count_launches(&first, "Alpha.nes"), 1);
    assert_eq!(count_launches(&first, "Alpha.sfc"), 1);
    let ordinary = crate::cache::system_path(&r.cache_dir, "NES");
    let before = ordinary.metadata().unwrap().modified().unwrap();
    std::fs::rename(
        root.path().join("NES/Alpha.nes"),
        root.path().join("NES/Omega.nes"),
    )
    .unwrap();
    std::fs::rename(
        root.path().join("SNES/Alpha.sfc"),
        root.path().join("SNES/Omega.sfc"),
    )
    .unwrap();
    // A full rebuild publishes a complete system at a time. Stop after NES,
    // before SNES is published, just as when the user leaves mid-rebuild.
    publish(&r.sources[0], &r.cache_dir);
    std::fs::File::options()
        .write(true)
        .open(&ordinary)
        .unwrap()
        .set_modified(before)
        .unwrap();
    let mid = cold(&r);
    assert!(mid.rebuilt);
    assert_eq!(
        (
            count_launches(&mid, "Alpha.nes"),
            count_launches(&mid, "Omega.nes")
        ),
        (0, 1)
    );
    assert_eq!(
        (
            count_launches(&mid, "Alpha.sfc"),
            count_launches(&mid, "Omega.sfc")
        ),
        (1, 0)
    );
    publish(&r.sources[1], &r.cache_dir);
    let complete = cold(&r);
    assert_eq!(
        (
            count_launches(&complete, "Alpha.sfc"),
            count_launches(&complete, "Omega.sfc")
        ),
        (0, 1)
    );
    assert!(!cold(&r).rebuilt);
}

#[test]
fn edited_removed_and_restored_mgl_are_observed_without_a_rom_scan() {
    let (root, mut r) = fixture();
    let config = &mut r.sources[0].config;
    config.extensions.push("mgl".into());
    let a = root.path().join("NES/Original/Link.mgl");
    let b = root.path().join("NES/Sorted/Link.mgl");
    let body = |name: &str| {
        format!("<mistergamedescription><rbf>NES</rbf><file path=\"{name}.nes\"/></mistergamedescription>")
    };
    for p in [&a, &b] {
        std::fs::create_dir(p.parent().unwrap()).unwrap();
        std::fs::write(p, body("One")).unwrap();
    }
    publish(&r.sources[0], &r.cache_dir);
    assert_eq!(count_launches(&cold(&r), "Link.mgl"), 1);
    let warm = SharedCatalogue::default();
    let partial = SharedCatalogue::default();
    let read = |worker: &SharedCatalogue, req: &Request| {
        worker
            .read(request(req), &AtomicBool::new(false), |_| {})
            .unwrap()
            .unwrap()
    };
    for worker in [&warm, &partial] {
        assert_eq!(count_launches(&read(worker, &r), "Link.mgl"), 1);
    }
    let when = b.metadata().unwrap().modified().unwrap();
    std::fs::write(&b, body("Two")).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&b)
        .unwrap()
        .set_modified(when)
        .unwrap();
    assert_eq!(
        count_launches(&cold(&r), "Link.mgl"),
        2,
        "same size and timestamp is not the same shortcut"
    );
    let reads = crate::cache::SYSTEM_CACHE_READS.get();
    assert_eq!(
        count_launches(&read(&warm, &r), "Link.mgl"),
        2,
        "a warm reader must see the same shortcut edit as a cold reader"
    );
    assert_eq!(
        crate::cache::SYSTEM_CACHE_READS.get() - reads,
        1,
        "only the system owning the edited shortcut is reread"
    );
    r.sources[1].revision += 1;
    assert_eq!(
        count_launches(&read(&partial, &r), "Link.mgl"),
        2,
        "refreshing a different system cannot carry over stale shortcut groups"
    );
    std::fs::remove_file(&b).unwrap();
    let removed = cold(&r);
    assert_eq!(count_launches(&removed, "Link.mgl"), 1);
    assert_eq!(count_launches(&read(&warm, &r), "Link.mgl"), 1);
    assert!(removed
        .omitted
        .iter()
        .any(|s| s.contains("missing indexed game")));
    std::fs::write(&b, body("Two")).unwrap();
    let restored = cold(&r);
    assert_eq!(count_launches(&restored, "Link.mgl"), 2);
    assert_eq!(count_launches(&read(&warm, &r), "Link.mgl"), 2);
    assert!(!restored
        .omitted
        .iter()
        .any(|s| s.contains("missing indexed game")));
    assert!(!cold(&r).rebuilt);
    std::fs::write(&b, b"<mistergamedescription><rbf").unwrap();
    assert!(
        warm.read(request(&r), &AtomicBool::new(false), |_| {})
            .is_err(),
        "an invalid edited descriptor must not return the previous results"
    );
}

#[test]
fn a_drive_detached_during_shortcut_validation_is_excluded_without_a_ticket_change() {
    let (root, mut r) = fixture();
    r.sources[0].config.extensions.push("mgl".into());
    let dir = root.path().join("NES");
    let offline = root.path().join("detached");
    std::fs::write(
        dir.join("Link.mgl"),
        "<mistergamedescription><rbf>NES</rbf></mistergamedescription>",
    )
    .unwrap();
    publish(&r.sources[0], &r.cache_dir);
    let shared = SharedCatalogue::default();
    let stop = AtomicBool::new(false);
    assert!(shared
        .read(request(&r), &stop, |_| {})
        .unwrap()
        .unwrap()
        .entries
        .iter()
        .any(|e| e.system == "NES"));
    let a = dir.clone();
    let b = offline.clone();
    disk::CHECKED_SHORTCUTS.set(Some(Box::new(move || std::fs::rename(a, b).unwrap())));
    let detached = shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    assert!(
        !detached.entries.iter().any(|e| e.system == "NES"),
        "do not return a root detached during a warm read"
    );
    assert!(detached.entries.iter().any(|e| e.system == "SNES"));
    std::fs::rename(offline, dir).unwrap();
    assert!(shared
        .read(request(&r), &stop, |_| {})
        .unwrap()
        .unwrap()
        .entries
        .iter()
        .any(|e| e.system == "NES"));
}

#[test]
fn descriptor_failure_from_a_superseded_saved_catalogue_is_not_a_current_source_failure() {
    let (root, mut r) = fixture();
    r.sources[0].config.extensions.push("mgl".into());
    let shortcut = root.path().join("NES/Link.mgl");
    std::fs::write(
        &shortcut,
        "<mistergamedescription><rbf>NES</rbf></mistergamedescription>",
    )
    .unwrap();
    publish(&r.sources[0], &r.cache_dir);
    assert_eq!(count_launches(&cold(&r), "Link.mgl"), 1);
    let dir = r.cache_dir.clone();
    let source = r.sources[0].clone();
    r.names = crate::name_display::GameNameDisplay::RemoveParentheses;
    disk::PRESENTED_NAMES.set(Some(Box::new(move || {
        std::fs::remove_file(&shortcut).unwrap();
        publish(&source, &dir);
        std::fs::create_dir(&shortcut).unwrap();
    })));
    let stop = AtomicBool::new(false);
    let result = SharedCatalogue::default().read(request(&r), &stop, |_| {});
    let current = result
        .expect("an obsolete descriptor failure must not abort the current catalogue")
        .unwrap();
    assert_eq!(count_launches(&current, "Link.mgl"), 0);
    assert_eq!(count_launches(&current, "Alpha.nes"), 1);
}

#[test]
fn a_commit_during_warm_shortcut_validation_cannot_return_old_rows_or_names() {
    for (rename_only, during_names, restart) in [
        (false, false, false),
        (true, false, false),
        (true, true, false),
        (true, true, true),
    ] {
        let (root, mut r) = fixture();
        r.sources[0].config.extensions.push("mgl".into());
        let a = root.path().join("NES/CacheA.nes");
        let b = root.path().join("NES/CacheB.nes");
        std::fs::write(&a, b"game").unwrap();
        std::fs::write(
            root.path().join("NES/Link.mgl"),
            "<mistergamedescription><rbf>NES</rbf></mistergamedescription>",
        )
        .unwrap();
        publish(&r.sources[0], &r.cache_dir);
        let shared = SharedCatalogue::default();
        let stop = AtomicBool::new(false);
        assert_eq!(
            count_launches(
                &shared.read(request(&r), &stop, |_| {}).unwrap().unwrap(),
                "CacheA.nes"
            ),
            1
        );
        let dir = r.cache_dir.clone();
        let source = r.sources[0].clone();
        let path = crate::cache::system_path(&dir, "NES");
        let meta = path.metadata().unwrap();
        let change: Box<dyn FnOnce()> = Box::new(move || {
            std::fs::rename(a, b).unwrap();
            publish(&source, &dir);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(meta.modified().unwrap())
                .unwrap();
            assert_eq!(meta.len(), path.metadata().unwrap().len());
        });
        if during_names {
            disk::PRESENTED_NAMES.set(Some(change));
        } else {
            disk::CHECKED_SHORTCUTS.set(Some(change));
        }
        if rename_only {
            r.names = crate::name_display::GameNameDisplay::RemoveParentheses;
        }
        let reader = if restart {
            SharedCatalogue::default()
        } else {
            shared
        };
        let current = reader.read(request(&r), &stop, |_| {}).unwrap().unwrap();
        assert_eq!(
            (
                count_launches(&current, "CacheA.nes"),
                count_launches(&current, "CacheB.nes")
            ),
            (0, 1),
            "validate source publication at final warm acceptance, naming change: {rename_only}"
        );
    }
}

#[test]
fn a_shortcut_changed_while_reopening_cannot_return_old_duplicate_groups() {
    let (root, mut r) = fixture();
    r.sources.truncate(1);
    r.sources[0].config.extensions.push("mgl".into());
    let first = root.path().join("NES/Original/Link.mgl");
    let second = root.path().join("NES/Sorted/Link.mgl");
    let text = |game: &str| {
        format!("<mistergamedescription><rbf>NES</rbf><file path=\"{game}.nes\"/></mistergamedescription>")
    };
    for path in [&first, &second] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text("One")).unwrap();
    }
    publish(&r.sources[0], &r.cache_dir);
    assert_eq!(count_launches(&cold(&r), "Link.mgl"), 1);
    let stop = AtomicBool::new(false);
    let stale = disk::open_before_acceptance(&r, &r.observations(&stop), &stop, || {
        std::fs::write(&second, text("Two")).unwrap();
    })
    .unwrap();
    assert!(stale.is_none(), "a shortcut changed before acceptance");
    assert_eq!(count_launches(&cold(&r), "Link.mgl"), 2);
    std::fs::remove_file(r.cache_dir.join("explore-catalogue.bin")).unwrap();
    std::fs::write(&second, text("One")).unwrap();
    let shared = SharedCatalogue::default();
    let result = shared.read_observed(
        request(&r),
        &stop,
        |_| {},
        || {},
        || {
            std::fs::write(&second, text("Two")).unwrap();
        },
    );
    assert!(
        result
            .err()
            .is_some_and(|error| error.to_string().contains("library changed")),
        "a shortcut changed between deduplication and final verification"
    );
    assert!(!r.cache_dir.join("explore-catalogue.bin").exists());
    std::fs::write(&second, text("One")).unwrap();
    let pending = disk::Pending::begin(&r.cache_dir, &stop).unwrap().unwrap();
    let rows = load(request(&r), &stop, |_| {}).unwrap().unwrap();
    let staged = pending
        .publish_observed(
            &rows,
            &rows.durable_sources,
            &stop,
            || {
                std::fs::write(&second, text("Two")).unwrap();
            },
            || rows.matches_inputs(&r, &stop).unwrap(),
        )
        .unwrap();
    assert!(
        !staged && !r.cache_dir.join("explore-catalogue.bin").exists(),
        "a shortcut edited while staging cannot be published"
    );
    // The directory may be contended after staging too. Change the shortcut
    // only once the writer is actually waiting on that specific lock.
    std::fs::write(&second, text("One")).unwrap();
    let hold = std::fs::File::open(&r.cache_dir).unwrap();
    hold.lock().unwrap();
    let (observed, waiting) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let task = scope.spawn(|| {
            disk::LOCK_CONTENDED.set(Some(observed));
            pending
                .publish_observed(
                    &rows,
                    &rows.durable_sources,
                    &stop,
                    || {},
                    || rows.matches_inputs(&r, &stop).unwrap(),
                )
                .unwrap()
        });
        let contended = waiting.recv_timeout(std::time::Duration::from_secs(5));
        std::fs::write(&second, text("Two")).unwrap();
        drop(hold);
        assert_eq!(contended, Ok(r.cache_dir.clone()));
        assert!(
            !task.join().unwrap(),
            "a shortcut edited while waiting for commit cannot be published"
        );
    });
    assert!(!r.cache_dir.join("explore-catalogue.bin").exists());
    assert_eq!(
        count_launches(
            &shared.read(request(&r), &stop, |_| {}).unwrap().unwrap(),
            "Link.mgl"
        ),
        2
    );
}

#[cfg(unix)]
#[test]
#[ignore = "requires a non-root process on a filesystem with POSIX permissions"]
fn posix_search_marker_permissions_do_not_block_an_ordinary_rebuild() {
    use std::os::unix::fs::PermissionsExt;
    assert_ne!(unsafe { libc::geteuid() }, 0, "run as an unprivileged user");
    let (root, r) = fixture();
    let first = cold(&r);
    let marker = r.cache_dir.join("explore-catalogue.generation");
    std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o444)).unwrap();
    assert_eq!(
        std::fs::File::options()
            .write(true)
            .open(&marker)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::PermissionDenied
    );
    std::fs::write(root.path().join("NES/Committed.nes"), b"game").unwrap();
    publish(&r.sources[0], &r.cache_dir);
    let current = cold(&r);
    assert!(
        current.entries.len() > first.entries.len()
            && count_launches(&current, "Committed.nes") == 1
    );
}

#[cfg(unix)]
#[test]
#[ignore = "requires a filesystem with POSIX FIFOs"]
fn posix_search_reader_rejects_a_non_regular_handle_without_waiting() {
    use std::os::unix::ffi::OsStrExt;
    use std::process::Command;
    use std::time::{Duration, Instant};
    const CHILD: &str = "DEGAUSS_TEST_FIFO_READER_CACHE";
    if let Some(cache_dir) = std::env::var_os(CHILD) {
        let (_root, mut r) = fixture();
        r.cache_dir = cache_dir.into();
        let error = SharedCatalogue::default()
            .read(r, &AtomicBool::new(false), |_| {})
            .err()
            .expect("a FIFO is not a saved games file");
        assert!(error.to_string().contains("not a regular file"));
        return;
    }
    let (root, r) = fixture();
    let _first = cold(&r);
    let search = r.cache_dir.join("explore-catalogue.bin");
    std::fs::remove_file(&search).unwrap();
    let name = std::ffi::CString::new(search.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "explore::tests::disk_cases::posix_search_reader_rejects_a_non_regular_handle_without_waiting", "--ignored", "--test-threads=1"])
        .env(CHILD, &r.cache_dir).env("TMPDIR", root.path()).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("reading a FIFO as a search file blocked");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_directory_is_not_a_saved_search_file() {
    let (_root, r) = fixture();
    let _first = cold(&r);
    let path = r.cache_dir.join("explore-catalogue.bin");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let result = SharedCatalogue::default().read(request(&r), &AtomicBool::new(false), |_| {});
    assert!(result
        .err()
        .is_some_and(|e| e.to_string().contains("not a regular file")));
}

#[test]
fn old_and_incomplete_search_files_do_not_pass_as_current() {
    let (_root, r) = fixture();
    let rows = cold(&r).entries.len();
    let path = r.cache_dir.join("explore-catalogue.bin");
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[20] = 1; // the earlier shared catalogue had no prepared Pack identity
    std::fs::write(&path, &bytes).unwrap();
    assert!(cold(&r).rebuilt);
    std::fs::write(&path, b"truncated").unwrap();
    let failed = SharedCatalogue::default().read(request(&r), &AtomicBool::new(false), |_| {});
    assert!(
        failed.is_err(),
        "a failed cache read must be reported, not presented as an empty library"
    );
    publish(&r.sources[0], &r.cache_dir);
    assert_eq!(cold(&r).entries.len(), rows);
}

#[test]
fn cancelled_or_superseded_reader_cannot_publish_a_search_file() {
    let (_root, r) = fixture();
    let path = r.cache_dir.join("explore-catalogue.bin");
    let first = cold(&r);
    let flag = AtomicBool::new(false);
    let key = r.observations(&flag).durable;
    {
        let mut pending = disk::Pending::begin(&r.cache_dir, &flag).unwrap().unwrap();
        publish(&r.sources[0], &r.cache_dir);
        assert!(!pending.publish(&first, &key, &flag, || true).unwrap());
    }
    assert!(
        !path.exists(),
        "a rebuild may not be overtaken by an earlier reader"
    );
    assert!(SharedCatalogue::default()
        .read(request(&r), &flag, |_| flag.store(true, Ordering::Relaxed))
        .unwrap()
        .is_none());
    assert!(!path.exists() && !r.cache_dir.join("explore-catalogue.part").exists());
    assert!(cold(&r).rebuilt);
}

#[test]
fn an_initially_missing_cache_directory_does_not_disable_later_saves() {
    let (_root, mut r) = fixture();
    r.cache_dir = r.cache_dir.join("later");
    let shared = SharedCatalogue::default();
    let stop = AtomicBool::new(false);
    let initial = shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    assert!(initial.entries.is_empty() && !r.cache_dir.exists());
    std::fs::create_dir(&r.cache_dir).unwrap();
    shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    assert!(r.cache_dir.join("explore-catalogue.bin").is_file());
    publish(&r.sources[0], &r.cache_dir);
    assert_eq!(count_launches(&cold(&r), "Alpha.nes"), 1);
}

#[test]
fn cancelling_a_reader_does_not_wait_for_another_cache_writer_to_unlock() {
    use std::{fs::File, sync::mpsc, time::Duration};
    for lock in ["reservation", "publication", "reopen"] {
        let (_root, r) = fixture();
        let _ = cold(&r);
        if lock != "reopen" {
            std::fs::remove_file(r.cache_dir.join("explore-catalogue.bin")).unwrap();
        }
        let path = if lock == "publication" {
            r.cache_dir.join("explore-catalogue.lock")
        } else {
            r.cache_dir.clone()
        };
        let holder = File::open(&path).unwrap();
        holder.lock().unwrap();
        let stop = AtomicBool::new(false);
        let (started, entered) = mpsc::channel();
        let (completed, observed) = mpsc::channel();
        std::thread::scope(|scope| {
            let stop = &stop;
            scope.spawn(move || {
                disk::LOCK_CONTENDED.set(Some(started));
                let result = SharedCatalogue::default().read(r, stop, |_| {});
                completed.send(matches!(result, Ok(None))).unwrap();
            });
            let contention = entered.recv_timeout(Duration::from_secs(5));
            stop.store(true, Ordering::Relaxed);
            let result = observed.recv_timeout(Duration::from_secs(3));
            drop(holder);
            assert_eq!(contention, Ok(path), "reader reached the {lock} lock");
            assert_eq!(result, Ok(true), "cancel while waiting for {lock}");
        });
    }
}

#[test]
fn replacing_a_generation_never_allows_two_staging_writers_to_overlap() {
    use std::{sync::mpsc, time::Duration};
    let (root, r) = fixture();
    let first = cold(&r);
    let stop = AtomicBool::new(false);
    let old = disk::Pending::begin(&r.cache_dir, &stop).unwrap().unwrap();
    let saved_sources = first.durable_sources.clone();
    let (staged, at_stage) = mpsc::channel();
    let (release, continue_old) = mpsc::channel();
    let (next_stage, at_next) = mpsc::channel();
    let (contended, at_lock) = mpsc::channel();
    std::thread::scope(|threads| {
        let stop = &stop;
        let earlier = threads.spawn(move || {
            old.publish_observed(
                &first,
                &saved_sources,
                stop,
                || {
                    staged.send(()).unwrap();
                    continue_old.recv_timeout(Duration::from_secs(12)).unwrap();
                },
                || true,
            )
            .unwrap()
        });
        at_stage.recv_timeout(Duration::from_secs(5)).unwrap();
        std::fs::write(root.path().join("NES/New.nes"), b"game").unwrap();
        publish(&r.sources[0], &r.cache_dir);
        let new = disk::Pending::begin(&r.cache_dir, stop).unwrap().unwrap();
        let data = load(request(&r), stop, |_| {}).unwrap().unwrap();
        let newer = threads.spawn(move || {
            disk::LOCK_CONTENDED.set(Some(contended));
            new.publish_observed(
                &data,
                &data.durable_sources,
                stop,
                || next_stage.send(()).unwrap(),
                || true,
            )
            .unwrap()
        });
        let contention = at_lock.recv_timeout(Duration::from_secs(5));
        let overlapping = at_next.try_recv();
        release.send(()).unwrap();
        assert!(!earlier.join().unwrap());
        assert!(newer.join().unwrap());
        assert_eq!(contention, Ok(r.cache_dir.join("explore-catalogue.lock")));
        assert_eq!(overlapping, Err(mpsc::TryRecvError::Empty));
        assert_eq!(at_next.try_recv(), Ok(()));
    });
    assert_eq!(count_launches(&cold(&r), "New.nes"), 1);
}

#[test]
fn independent_readers_can_publish_the_same_source_generation() {
    let (_root, r) = fixture();
    let first = cold(&r);
    let stop = AtomicBool::new(false);
    let sources = r.observations(&stop).durable;
    let mut a = disk::Pending::begin(&r.cache_dir, &stop).unwrap().unwrap();
    let mut b = disk::Pending::begin(&r.cache_dir, &stop).unwrap().unwrap();
    assert!(
        a.publish(&first, &sources, &stop, || true).unwrap(),
        "another reader did not change any source"
    );
    assert!(b.publish(&first, &sources, &stop, || true).unwrap());
    assert!(!cold(&r).rebuilt);
}

#[test]
fn a_directory_at_the_optional_staging_name_does_not_block_ordinary_indexing() {
    let (root, r) = fixture();
    let _before = cold(&r);
    let wrong = r.cache_dir.join("explore-catalogue.part");
    std::fs::create_dir(&wrong).unwrap();
    std::fs::write(root.path().join("NES/Committed.nes"), b"game").unwrap();
    publish(&r.sources[0], &r.cache_dir);
    assert!(wrong.is_dir(), "never remove an unexpected directory");
    let index = crate::cache::load_system_checked(&r.cache_dir, "NES")
        .unwrap()
        .unwrap();
    assert!(index.folders.values().flat_map(|f| &f.rows).any(
        |row| matches!(&row.kind,Kind::Play(Launch::File(p)) if p.ends_with("Committed.nes"))
    ));
    let result = cold(&r);
    assert_eq!(count_launches(&result, "Committed.nes"), 1);
    assert!(result
        .save_error
        .as_deref()
        .unwrap()
        .contains("Search list not saved"));
    assert!(wrong.is_dir() && !r.cache_dir.join("explore-catalogue.bin").exists());
    std::fs::remove_dir(&wrong).unwrap();
    assert!(cold(&r).save_error.is_none());
    assert!(
        !cold(&r).rebuilt,
        "normal saving resumes without rebuilding a system"
    );
}

#[test]
fn inability_to_begin_persistence_does_not_hide_readable_systems_or_the_error() {
    let (_root, r) = fixture();
    let blocked = r.cache_dir.join("explore-catalogue.generation");
    std::fs::create_dir(&blocked).unwrap();
    let saved = cold(&r);
    assert_eq!(count_launches(&saved, "Alpha.nes"), 1);
    assert!(saved
        .save_error
        .as_deref()
        .unwrap()
        .contains("not a regular file"));
    assert!(
        !saved
            .save_error
            .as_deref()
            .unwrap()
            .contains(r.cache_dir.to_str().unwrap()),
        "warnings shared with Web Access must not contain the local cache path"
    );
    assert!(!r.cache_dir.join("explore-catalogue.bin").exists());
    std::fs::remove_dir(&blocked).unwrap();
    assert!(cold(&r).save_error.is_none());
}

#[test]
fn a_normal_rebuild_recovers_an_index_restored_with_identical_metadata() {
    let (root, r) = fixture();
    let a = root.path().join("NES/SaveA.nes");
    let b = root.path().join("NES/SaveB.nes");
    std::fs::write(&a, b"game").unwrap();
    publish(&r.sources[0], &r.cache_dir);
    assert_eq!(count_launches(&cold(&r), "SaveA.nes"), 1);
    let path = crate::cache::system_path(&r.cache_dir, "NES");
    let before = path.metadata().unwrap();
    std::fs::rename(a, b).unwrap();
    // Restore a genuinely different system index without involving the current writer.
    let other = root.path().join("backup");
    publish(&r.sources[0], &other);
    let replacement = crate::cache::system_path(&other, "NES");
    assert_ne!(
        std::fs::read(&replacement).unwrap(),
        std::fs::read(&path).unwrap()
    );
    std::fs::copy(replacement, &path).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(before.modified().unwrap())
        .unwrap();
    assert_eq!(path.metadata().unwrap().len(), before.len());
    assert_eq!(
        path.metadata().unwrap().modified().unwrap(),
        before.modified().unwrap()
    );
    publish(&r.sources[0], &r.cache_dir);
    for _ in 0..2 {
        let rows = cold(&r);
        assert_eq!(count_launches(&rows, "SaveA.nes"), 0);
        assert_eq!(count_launches(&rows, "SaveB.nes"), 1);
    }
}

#[test]
fn a_second_changed_system_cannot_hide_a_same_stamp_replacement() {
    let (root, mut r) = fixture();
    let stop = AtomicBool::new(false);
    let a = root.path().join("NES/CacheA.nes");
    let b = root.path().join("NES/CacheB.nes");
    std::fs::write(&a, b"game").unwrap();
    publish(&r.sources[0], &r.cache_dir);
    let shared = SharedCatalogue::default();
    let first = shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    let path = crate::cache::system_path(&r.cache_dir, "NES");
    let before = path.metadata().unwrap();
    std::fs::rename(a, b).unwrap();
    publish(&r.sources[0], &r.cache_dir);
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(before.modified().unwrap())
        .unwrap();
    assert_eq!(path.metadata().unwrap().len(), before.len());
    assert_eq!(first.signatures["NES"], r.source_signature(&r.sources[0]));
    r.sources[1].revision += 1;
    let next = shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    assert_eq!(
        (
            count_launches(&next, "CacheA.nes"),
            count_launches(&next, "CacheB.nes")
        ),
        (0, 1)
    );
    assert_eq!(count_launches(&cold(&r), "CacheB.nes"), 1);
}

#[test]
fn a_commit_between_the_memory_check_and_reservation_cannot_relabel_old_rows() {
    let (root, mut r) = fixture();
    let stop = AtomicBool::new(false);
    let a = root.path().join("NES/CacheA.nes");
    let b = root.path().join("NES/CacheB.nes");
    std::fs::write(&a, b"game").unwrap();
    publish(&r.sources[0], &r.cache_dir);
    let shared = SharedCatalogue::default();
    let first = shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    let path = crate::cache::system_path(&r.cache_dir, "NES");
    let stamp = path.metadata().unwrap().modified().unwrap();
    r.sources[1].revision += 1;
    let next = shared
        .read_observed(
            request(&r),
            &stop,
            |_| {},
            || {
                std::fs::rename(&a, &b).unwrap();
                publish(&r.sources[0], &r.cache_dir);
                std::fs::File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_modified(stamp)
                    .unwrap();
                assert_eq!(first.signatures["NES"], r.source_signature(&r.sources[0]));
            },
            || {},
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            count_launches(&next, "CacheA.nes"),
            count_launches(&next, "CacheB.nes")
        ),
        (0, 1)
    );
    assert_eq!(
        count_launches(&cold(&r), "CacheB.nes"),
        1,
        "a fresh process must see the replacement too"
    );
}

#[test]
fn recovery_from_a_write_error_saves_the_same_rows_without_a_restart() {
    let (_root, r) = fixture();
    let stage = r.cache_dir.join("explore-catalogue.part");
    std::fs::create_dir(&stage).unwrap();
    let shared = SharedCatalogue::default();
    let stop = AtomicBool::new(false);
    let first = shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    assert!(first.save_error.is_some() && first.disk_ticket.is_some());
    let blocked = shared
        .read(request(&r), &stop, |_| panic!("unchanged rows reread"))
        .unwrap()
        .unwrap();
    assert!(blocked.save_error.is_some());
    std::fs::remove_dir(&stage).unwrap();
    let again = shared
        .read(request(&r), &stop, |_| {
            panic!("recovering storage must not rescan games")
        })
        .unwrap()
        .unwrap();
    assert!(again.save_error.is_none() && !again.rebuilt);
    assert!(r.cache_dir.join("explore-catalogue.bin").is_file());
    assert_eq!(again.entries.len(), first.entries.len());
    assert!(!cold(&r).rebuilt);
}

#[test]
fn recovery_from_a_bad_play_ledger_never_reuses_superseded_games() {
    let (root, r) = fixture();
    let stop = AtomicBool::new(false);
    let a = root.path().join("NES/CacheA.nes");
    let b = root.path().join("NES/CacheB.nes");
    std::fs::write(&a, b"game").unwrap();
    publish(&r.sources[0], &r.cache_dir);
    let ledger = r.cache_dir.with_file_name("played-games.toml");
    std::fs::write(&ledger, "[broken").unwrap();
    let shared = SharedCatalogue::default();
    let first = shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    assert!(first.played_error.is_some());
    let path = crate::cache::system_path(&r.cache_dir, "NES");
    let stamp = path.metadata().unwrap().modified().unwrap();
    std::fs::rename(&a, &b).unwrap();
    publish(&r.sources[0], &r.cache_dir);
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    assert_eq!(first.signatures["NES"], r.source_signature(&r.sources[0]));
    let changed = shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    assert!(changed.played_error.is_some());
    assert_eq!(
        (
            count_launches(&changed, "CacheA.nes"),
            count_launches(&changed, "CacheB.nes")
        ),
        (0, 1)
    );
    assert!(
        !r.cache_dir.join("explore-catalogue.bin").exists(),
        "a partial catalogue must not be persisted"
    );
    std::fs::remove_file(&ledger).unwrap();
    assert!(shared
        .read(request(&r), &stop, |_| {})
        .unwrap()
        .unwrap()
        .played_error
        .is_none());
    assert!(!cold(&r).rebuilt);
}

#[test]
fn reopened_rows_can_never_be_labelled_with_an_earlier_offline_observation() {
    let (root, r) = fixture();
    let stop = AtomicBool::new(false);
    let original = cold(&r);
    let games = root.path().join("NES");
    let detached = root.path().join("detached");
    std::fs::rename(&games, &detached).unwrap();
    let offline = r.observations(&stop);
    std::fs::rename(&detached, &games).unwrap();
    let reopened = disk::open(&r, &offline, &stop).unwrap();
    if let Some(c) = reopened {
        assert_eq!(
            c.signatures, original.signatures,
            "online rows must carry the online observation"
        );
    }
    assert!(cold(&r).entries.iter().any(|e| e.system == "NES"));
}

#[test]
fn superseded_single_system_refresh_keeps_the_previous_shared_snapshot() {
    let (_root, mut r) = fixture();
    let stop = AtomicBool::new(false);
    let shared = SharedCatalogue::default();
    let first = shared.read(request(&r), &stop, |_| {}).unwrap().unwrap();
    r.sources[0].revision += 1;
    let mut replaced = false;
    let result = shared.read(request(&r), &stop, |progress| {
        if !replaced && progress.ends_with("checking duplicate references") {
            replaced = true;
            publish(&r.sources[0], &r.cache_dir);
        }
    });
    assert!(replaced && result.is_err());
    let held = shared.0.lock().unwrap();
    assert!(held.as_ref().is_some_and(|c| Arc::ptr_eq(c, &first.data)));
}

// The parent stops only its own test executable, never a user's frontend.
// These are independent processes and real index writes on the test filesystem.
#[test]
fn abrupt_worker_exit_recovers_committed_systems_and_ignores_partial_search() {
    use std::{
        process::Command,
        time::{Duration, Instant},
    };
    const CHILD: &str = "DEGAUSS_TEST_INTERRUPTED_SEARCH";
    if let Some(root) = std::env::var_os(CHILD) {
        let root = PathBuf::from(root);
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        let mode = std::fs::read_to_string(root.join("interrupt-case")).unwrap();
        let table = crate::systems::parse_table(
            include_str!("../../assets/systems.toml"),
            std::path::Path::new("systems.toml"),
        )
        .unwrap();
        let sources = ["NES", "SNES"]
            .into_iter()
            .map(|id| {
                let found = crate::systems::FoundSystem {
                    def: table.iter().find(|s| s.id == id).unwrap().clone(),
                    paths: vec![root.join(id)],
                    logo_dir: None,
                    menu_folder: None,
                };
                Source {
                    id: id.into(),
                    name: id.into(),
                    category: "Consoles".into(),
                    config: found.to_config(),
                    pack: None,
                    error: None,
                    revision: 0,
                }
            })
            .collect::<Vec<_>>();
        let cache = root.join("cache");
        let wait_to_be_killed = || {
            std::fs::write(root.join("worker-at-boundary"), b"ready").unwrap();
            std::thread::sleep(Duration::from_secs(45));
            panic!("parent did not interrupt this worker");
        };
        if mode == "index" {
            publish(&sources[0], &cache);
            let lib = crate::browse::Library::open(&sources[1].config).unwrap();
            crate::cache::build_system_observed(
                &lib,
                &AtomicBool::new(false),
                &mut Vec::new(),
                &mut |_, _, _, _| wait_to_be_killed(),
            )
            .unwrap();
        } else {
            assert_eq!(mode, "search");
            let req = Request {
                cache_dir: cache,
                sources,
                hidden: Default::default(),
                language: None,
                names: Default::default(),
                mra_filenames: false,
                previous: None,
            };
            let stop = AtomicBool::new(false);
            let pending = disk::Pending::begin(&req.cache_dir, &stop)
                .unwrap()
                .unwrap();
            let cat = load(req, &stop, |_| {}).unwrap().unwrap();
            pending
                .publish_observed(&cat, &cat.durable_sources, &stop, wait_to_be_killed, || {
                    true
                })
                .unwrap();
        }
        unreachable!("the worker should have been interrupted");
    }
    let (root, r) = fixture();
    let path = r.cache_dir.join("explore-catalogue.bin");
    let part = r.cache_dir.join("explore-catalogue.part");
    assert_eq!(count_launches(&cold(&r), "Alpha.nes"), 1);
    std::fs::rename(
        root.path().join("NES/Alpha.nes"),
        root.path().join("NES/Omega.nes"),
    )
    .unwrap();
    std::fs::rename(
        root.path().join("SNES/Alpha.sfc"),
        root.path().join("SNES/Omega.sfc"),
    )
    .unwrap();
    let ready = root.path().join("worker-at-boundary");
    for phase in ["index", "search"] {
        std::fs::write(root.path().join("interrupt-case"), phase).unwrap();
        let mut child=Command::new(std::env::current_exe().unwrap()).arg("--exact")
            .arg("explore::tests::disk_cases::abrupt_worker_exit_recovers_committed_systems_and_ignores_partial_search")
            .env(CHILD,root.path()).spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        while !ready.is_file() && Instant::now() < end && child.try_wait().unwrap().is_none() {
            std::thread::sleep(Duration::from_millis(10));
        }
        let observed = ready.is_file();
        if child.try_wait().unwrap().is_none() {
            child.kill().unwrap();
        }
        assert!(
            !child.wait().unwrap().success() && observed,
            "worker did not reach the intended boundary"
        );
        std::fs::remove_file(&ready).unwrap();
        assert!(!path.exists());
        if phase == "search" {
            assert!(
                part.is_file(),
                "killed writer never published its unfinished file"
            );
        }
    }
    let restored = cold(&r);
    assert_eq!(
        (
            count_launches(&restored, "Omega.nes"),
            count_launches(&restored, "Alpha.sfc")
        ),
        (1, 1)
    );
    assert!(!part.exists() && path.is_file());
    assert!(!cold(&r).rebuilt);
}
