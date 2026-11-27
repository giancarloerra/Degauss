use super::*;
use crate::browse::{Details, Row};
fn row(name: &str, kind: Kind) -> Row {
    Row {
        name: name.into(),
        sort_key: name.into(),
        kind,
        cover: None,
        genre: None,
        favorite: false,
        below: None,
        details: Details::default(),
    }
}
fn testdir() -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "degauss-ai-inventory-{}",
        crate::web::random_token().unwrap()
    ));
    fs::create_dir(&d).unwrap();
    d
}
#[test]
fn disk_targets_links_zip_members_and_disk_listings_become_titles_without_directories() {
    let root = testdir();
    let archive = root.join("Archive.zip");
    let disk = root.join("Real Name (Japan).nes");
    let copy = root.join("copy");
    fs::create_dir(&copy).unwrap();
    fs::write(
        &archive,
        crate::zip::tests_archive(&["inner/Member.nes"], false),
    )
    .unwrap();
    fs::write(&disk, b"game").unwrap();
    fs::write(copy.join("Real Name (Japan).nes"), b"game").unwrap();
    let mut entries = vec![
        (
            "NES",
            row("Real Name", Kind::Play(Launch::File(disk.clone()))),
        ),
        (
            "NES",
            row(
                "Real Name",
                Kind::Play(Launch::File(copy.join("Real Name (Japan).nes"))),
            ),
        ),
        (
            "NES",
            row(
                "Missing",
                Kind::Play(Launch::File(root.join("Missing.nes"))),
            ),
        ),
        (
            "NES",
            row(
                "Member",
                Kind::Play(Launch::File(archive.join("inner/Member.nes"))),
            ),
        ),
        (
            "Amiga",
            row(
                "An Amiga title",
                Kind::Play(Launch::AmigaVision {
                    install: root.clone(),
                    title: "An Amiga title".into(),
                }),
            ),
        ),
    ];
    #[cfg(unix)]
    {
        let alias = root.join("Alias in organiser.nes");
        std::os::unix::fs::symlink(&disk, &alias).unwrap();
        entries.push((
            "NES",
            row("Alias in organiser", Kind::Play(Launch::File(alias))),
        ));
    }
    let c = Arc::new(Catalogue::ranked_games(
        entries
            .into_iter()
            .map(|(s, r)| (s.into(), s.into(), String::new(), r)),
    ));
    let cache = ExportCache::default();
    let stop = AtomicBool::new(false);
    let exp = cache.get(&c, &root, &stop, || {}).unwrap();
    assert_eq!(
        exp.text,
        "[Amiga]\nAn Amiga title\n\n[NES]\nMember\nReal Name\n"
    );
    assert_eq!(exp.count, 3);
    assert_eq!(exp.lookup("NES", "Real Name"), Some(0));
    assert!(
        exp.platforms["NES"]["Real Name"].len() >= 2,
        "real choices remain local"
    );
    assert!(Arc::ptr_eq(
        &exp,
        &cache
            .get(&c, &root, &stop, || panic!(
                "warm prompts must not revisit the game directories"
            ))
            .unwrap()
    ));
    let restarted = ExportCache::default();
    assert_eq!(
        restarted
            .get(&Arc::new((*c).clone()), &root, &stop, || panic!(
                "unchanged index after restart must use disk cache"
            ))
            .unwrap()
            .digest,
        exp.digest
    );
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn identical_filenames_with_distinct_indexed_games_remain_selectable_without_leaking_paths() {
    let root = testdir();
    let mut v = vec![];
    for (folder, title) in [("private-a", "Alpha"), ("private-b", "Beta")] {
        let d = root.join(folder);
        fs::create_dir(&d).unwrap();
        let p = d.join("Disk 1.adf");
        fs::write(&p, title.as_bytes()).unwrap();
        v.push((
            "Amiga".into(),
            "Amiga".into(),
            String::new(),
            row(title, Kind::Play(Launch::File(p))),
        ));
    }
    let c = Arc::new(Catalogue::ranked_games(v.into_iter()));
    let e = ExportCache::default()
        .get(&c, &root, &AtomicBool::new(false), || {})
        .unwrap();
    assert_eq!(e.count, 2);
    assert_eq!(e.lookup("Amiga", "Alpha"), Some(0));
    assert_eq!(e.lookup("Amiga", "Beta"), Some(1));
    assert!(!e.text.contains("private-"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn compact_names_keep_edition_names_middle_parentheses_and_ambiguous_years() {
    assert_eq!(
        compact("Adventure (T-Rex Edition) [T+Eng1.0]").0,
        "Adventure (T-Rex Edition)"
    );
    assert_eq!(compact("Adventure [T-Spa1.0_Wave]").0, "Adventure");
    assert_eq!(
        compact("Street Fighter II (Champion Edition) (World) (Rev 1)").0,
        "Street Fighter II (Champion Edition)"
    );
    assert_eq!(compact("A (USA) Story (Europe)").0, "A (USA) Story");
    assert_eq!(
        compact("Quest (1987) [T+Eng1.0]").1.as_deref(),
        Some("1987")
    );
    let root = testdir();
    let mut rows = vec![];
    for n in [
        "Quest (1987) (USA)",
        "Quest (1987) (Japan)",
        "Quest (1987) (Japan) (Rev 2)",
        "Quest (1994) (Europe)",
        "Quest (Special Edition) (Europe)",
    ] {
        let p = root.join(format!("{n}.nes"));
        fs::write(&p, b"game").unwrap();
        rows.push((
            "NES".into(),
            "NES".into(),
            String::new(),
            row(n, Kind::Play(Launch::File(p))),
        ));
    }
    let c = Arc::new(Catalogue::ranked_games(rows.into_iter()));
    let exp = ExportCache::default()
        .get(&c, &root, &AtomicBool::new(false), || {})
        .unwrap();
    assert_eq!(exp.count, 3);
    assert_eq!(exp.platforms["NES"]["Quest (1987)"].len(), 3);
    assert!(exp.lookup("NES", "Quest (1994)").is_some());
    assert!(exp.lookup("NES", "Quest (Special Edition)").is_some());
    assert_eq!(
        exp.platforms["NES"].values().map(Vec::len).sum::<usize>(),
        c.entries.len()
    );
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn bracketed_game_names_are_titles_not_new_systems_in_the_wire_format() {
    let platforms: Platforms = [
        ("Arcade".into(), [("[Prototype]".into(), vec![0])].into()),
        ("NES".into(), [("Game".into(), vec![1])].into()),
    ]
    .into();
    let e = Export::new(platforms).unwrap();
    let blocks: Vec<_> = e
        .text
        .trim_end()
        .split("\n\n")
        .map(|s| s.lines().collect::<Vec<_>>())
        .collect();
    assert_eq!(
        blocks,
        [vec!["[Arcade]", "[Prototype]"], vec!["[NES]", "Game"]]
    );
    assert_eq!(e.lookup("Arcade", "[Prototype]"), Some(0));
}
