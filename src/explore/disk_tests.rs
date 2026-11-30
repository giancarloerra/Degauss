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
    r.sources.truncate(1);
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
    std::fs::remove_file(&b).unwrap();
    let removed = cold(&r);
    assert_eq!(count_launches(&removed, "Link.mgl"), 1);
    assert!(removed
        .omitted
        .iter()
        .any(|s| s.contains("missing indexed game")));
    std::fs::write(&b, body("Two")).unwrap();
    let restored = cold(&r);
    assert_eq!(count_launches(&restored, "Link.mgl"), 2);
    assert!(!restored
        .omitted
        .iter()
        .any(|s| s.contains("missing indexed game")));
    assert!(!cold(&r).rebuilt);
}

#[test]
fn old_and_incomplete_search_files_do_not_pass_as_current() {
    let (_root, r) = fixture();
    let rows = cold(&r).entries.len();
    let path = r.cache_dir.join("explore-catalogue.bin");
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[20] = 0; // older disk format; ordinary indexes remain valid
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
    let key = r.durable_signatures(&flag);
    {
        let mut pending = disk::Pending::begin(&r.cache_dir).unwrap();
        publish(&r.sources[0], &r.cache_dir);
        assert!(!pending.publish(&first, &key, &flag).unwrap());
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
            SharedCatalogue::default()
                .read(req, &AtomicBool::new(false), |_| wait_to_be_killed())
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
