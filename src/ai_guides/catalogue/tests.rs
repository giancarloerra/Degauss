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
fn matching_an_ai_pick_keeps_the_indexed_title_and_the_specific_launch() {
    let mut cat = Catalogue::ranked_games(["First.nes", "Second.nes"].into_iter().map(|file| {
        (
            "NES".into(),
            "NES".into(),
            "Console".into(),
            row("Same name", Kind::Play(Launch::File(file.into()))),
        )
    }));
    cat.present_names(crate::name_display::GameNameDisplay::Full, false);
    assert_eq!(cat.entries[0].row.name, "Same name · First.nes");
    let export = Export::new(BTreeMap::from([(
        "NES".into(),
        BTreeMap::from([("Same name".into(), vec![0])]),
    )]))
    .unwrap();
    let picks = crate::ai_guides::local_games(
        vec![crate::ai_guides::Pick {
            title: "Same name".into(),
            system: "NES".into(),
            note: "Pick.".into(),
        }],
        &export,
        &cat,
    )
    .unwrap();
    assert_eq!(picks[0].row.name, "Same name");
    assert_eq!(picks[0].row.kind, cat.entries[0].row.kind);
    assert_eq!(
        cat.entries[0].row.name, "Same name · First.nes",
        "Explore is unchanged"
    );
}

#[test]
fn old_answer_qualifiers_are_not_part_of_the_game_title() {
    for (title, key, path, expected) in [
        (
            "Fighter · Fighter (World).mra",
            "fighter",
            "Arcade/Fighter (World).mra",
            "Fighter",
        ),
        (
            "Fighter · card/Fighter.nes",
            "fighter (japan)",
            "card/Fighter.nes",
            "Fighter",
        ),
        (
            "One · Two · Game · Set.md",
            "one · two",
            "games/Game · Set.md",
            "One · Two",
        ),
        (
            "One · Real.nes",
            "one · real.nes",
            "games/Real.nes",
            "One · Real.nes",
        ),
        (
            "One · Different.nes",
            "one",
            "games/Actual.nes",
            "One · Different.nes",
        ),
    ] {
        let mut saved = row(title, Kind::Play(Launch::File(path.into())));
        saved.sort_key = key.into();
        crate::ai_guides::restore_saved_title(&mut saved);
        assert_eq!(saved.name, expected);
    }
}

#[test]
fn play_marks_do_not_change_the_catalogue_file_and_send_only_the_smaller_group() {
    let rows = ["First", "Second", "Third"].map(|name| {
        (
            "NES".into(),
            "NES".into(),
            "Console".into(),
            row(
                name,
                Kind::Play(Launch::File(PathBuf::from(format!(
                    "/private/games/{name}.nes"
                )))),
            ),
        )
    });
    let mut cat = Catalogue::ranked_games(rows.into_iter());
    let platforms = || {
        BTreeMap::from([(
            "NES".into(),
            ["First", "Second", "Third"]
                .map(str::to_owned)
                .into_iter()
                .enumerate()
                .map(|(i, t)| (t, vec![i]))
                .collect(),
        )])
    };
    let stop = AtomicBool::new(false);
    let mut one = Export::new(platforms()).unwrap();
    cat.entries[0].played = true;
    one.read_history(&cat, &stop).unwrap();
    assert_eq!(
        one.history_text,
        serde_json::json!({"played":{"NES":["First"]}}).to_string()
    );
    let mut two = Export::new(platforms()).unwrap();
    cat.entries[1].played = true;
    two.read_history(&cat, &stop).unwrap();
    assert_eq!(
        two.history_text,
        serde_json::json!({"unplayed":{"NES":["Third"]}}).to_string()
    );
    assert_eq!((one.digest, one.text), (two.digest, two.text));
    assert_ne!(one.history_digest, two.history_digest);
    cat.played_error = Some("private path: unreadable history".into());
    let mut bad = Export::new(platforms()).unwrap();
    bad.read_history(&cat, &stop).unwrap();
    assert_eq!(bad.history_text, r#"{"available":false}"#);
    assert!(!bad.history_text.contains("private"));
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
    let mut progress = Vec::new();
    let exp = cache
        .get(&c, &root, &stop, |done, total| progress.push((done, total)))
        .unwrap();
    assert_eq!(progress.first(), Some(&(0, 0)));
    let (finished, folders) = *progress.last().unwrap();
    assert!(
        folders > 0 && finished == folders,
        "only a real rebuild reports completed directories"
    );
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
            .get(&c, &root, &stop, |_, _| panic!(
                "warm prompts must not revisit the game directories"
            ))
            .unwrap()
    ));
    let restarted = ExportCache::default();
    assert_eq!(
        restarted
            .get(&Arc::new((*c).clone()), &root, &stop, |_, _| panic!(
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
        .get(&c, &root, &AtomicBool::new(false), |_, _| {})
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
        compact("Adventure (T-Rex Edition) [T+Eng1.0]", false).0,
        "Adventure (T-Rex Edition)"
    );
    assert_eq!(compact("Adventure [T-Spa1.0_Wave]", false).0, "Adventure");
    assert_eq!(
        compact("Street Fighter II (Champion Edition) (World) (Rev 1)", true).0,
        "Street Fighter II (Champion Edition)"
    );
    assert_eq!(compact("A (USA) Story (Europe)", false).0, "A (USA) Story");
    assert_eq!(
        compact("Quest (1987) [T+Eng1.0]", false).1.as_deref(),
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
        .get(&c, &root, &AtomicBool::new(false), |_, _| {})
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
#[test]
fn mra_board_revisions_and_timing_overrides_share_the_normal_arcade_launch() {
    let root = testdir();
    let alt = root.join("_alternatives").join("_Road Rivals");
    fs::create_dir_all(&alt).unwrap();
    let inputs = [
        (&alt, "Road Rivals (Japan, RD1 Ver. B) (480i)"),
        (&alt, "Road Rivals (Japan, RD1 Ver. B)"),
        (&root, "Road Rivals (World, RD2 Ver. A)"),
        (&alt, "Road Rivals (World, RD2 Ver. A) (240p)"),
        (&root, "Road Rivals (Special Edition)"),
    ];
    let mut rows = vec![];
    for (d, label) in inputs {
        let p = d.join(format!("{label}.mra"));
        fs::write(&p, b"game").unwrap();
        rows.push((
            "Arcade".into(),
            "Arcade".into(),
            String::new(),
            row(label, Kind::Play(Launch::File(p))),
        ));
    }
    let c = Arc::new(Catalogue::ranked_games(rows.into_iter()));
    let stop = AtomicBool::new(false);
    // On upgrade the same library index must not reuse the previous naming rules.
    let mut legacy = Sha256::new();
    legacy.update(b"discovery-title-rules:2\0");
    for e in &c.entries {
        legacy.update(e.key());
        legacy.update([0]);
        legacy.update(e.guide_title());
        legacy.update([0]);
    }
    let old = Saved {
        revision: super::super::hex(&legacy.finalize()),
        platforms: [(
            "Arcade".into(),
            [("Legacy board list".into(), vec![0])].into(),
        )]
        .into(),
    };
    fs::write(
        root.join("ai-catalogue-v1.bin"),
        postcard::to_stdvec(&old).unwrap(),
    )
    .unwrap();
    let e = ExportCache::default()
        .get(&c, &root, &stop, |_, _| {})
        .unwrap();
    assert_eq!(e.count, 2);
    assert_eq!(e.lookup("Arcade", "Road Rivals"), Some(2));
    assert_eq!(e.platforms["Arcade"]["Road Rivals"].len(), 4);
    assert!(e
        .lookup("Arcade", "Road Rivals (Special Edition)")
        .is_some());
    assert_eq!(
        compact("Road Rivals (World, Champion Edition)", true).0,
        "Road Rivals (World, Champion Edition)"
    );
    assert_eq!(
        compact("Road Rivals (World, RD2 Ver. A) (480i)", false).0,
        "Road Rivals (World, RD2 Ver. A) (480i)"
    );
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn real_arcade_index_names_and_alternate_market_names_remain_verbatim_in_the_catalogue() {
    let root = testdir();
    let alt = root.join("_alternatives");
    fs::create_dir(&alt).unwrap();
    let data = [
        ("Orbit Pilot", &alt, "Orbit Pilot (Other Maker)"),
        ("Orbit Pilot", &root, "Orbit Pilot (Maker, Set 1)"),
        ("Blue Street", &alt, "Blue Street (USA)"),
        ("Blue Street", &root, "Rue Bleue (World)"),
        ("Blue Street", &alt, "Calle Azul (Spain)"),
    ];
    let mut rows = vec![];
    for (title, d, file) in data {
        let p = d.join(format!("{file}.mra"));
        fs::write(&p, b"game").unwrap();
        rows.push((
            "Arcade".into(),
            "Arcade".into(),
            String::new(),
            row(title, Kind::Play(Launch::File(p))),
        ));
    }
    let c = Arc::new(Catalogue::ranked_games(rows.into_iter()));
    let e = ExportCache::default()
        .get(&c, &root, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    for (t, id) in [
        ("Orbit Pilot", 1),
        ("Orbit Pilot (Other Maker)", 0),
        ("Blue Street", 2),
        ("Rue Bleue", 3),
        ("Calle Azul", 4),
    ] {
        assert!(e.text.lines().any(|line| line == t));
        assert_eq!(e.lookup("Arcade", t), Some(id));
    }
    assert_eq!(e.count, 5);
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn an_ambiguous_arcade_filename_does_not_merge_two_different_indexed_games() {
    let root = testdir();
    let mut rows = vec![];
    for (title, alternate) in [
        ("Blue Moon", "Interlude"),
        ("Red Trail", "Interlude"),
        ("Green Field", "Blue Moon (Interlude)"),
        ("Yellow Lake", "Green Field (Blue Moon (Interlude))"),
        ("Copper Sky", "Overture"),
        ("White Sand", "Overture"),
    ] {
        let d = root.join(title);
        fs::create_dir(&d).unwrap();
        for disk in [title, alternate] {
            let f = d.join(format!("{disk}.mra"));
            fs::write(&f, b"game").unwrap();
            rows.push((
                "Arcade".into(),
                "Arcade".into(),
                String::new(),
                row(title, Kind::Play(Launch::File(f))),
            ));
        }
    }
    // The literal indexed primary must keep its real name even when an alternate
    // from a different game would otherwise generate that same qualified name.
    let primary = root.join("Copper Sky (Overture).mra");
    fs::write(&primary, b"game").unwrap();
    rows.push((
        "Arcade".into(),
        "Arcade".into(),
        String::new(),
        row("Copper Sky (Overture)", Kind::Play(Launch::File(primary))),
    ));
    let c = Arc::new(Catalogue::ranked_games(rows.into_iter()));
    let e = ExportCache::default()
        .get(&c, &root, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    assert!(e.lookup("Arcade", "Interlude").is_none());
    assert_eq!(e.lookup("Arcade", "Blue Moon (Interlude)"), Some(1));
    assert_eq!(e.lookup("Arcade", "Red Trail (Interlude)"), Some(3));
    assert_eq!(e.lookup("Arcade", "Copper Sky (Overture)"), Some(12));
    assert_eq!(e.lookup("Arcade", "Copper Sky (Overture) [2]"), Some(9));
    assert_eq!(
        e.lookup("Arcade", "Green Field (Blue Moon (Interlude))"),
        Some(5)
    );
    assert_eq!(
        e.lookup(
            "Arcade",
            "Yellow Lake (Green Field (Blue Moon (Interlude)))"
        ),
        Some(7)
    );
    assert_eq!(
        e.platforms["Arcade"].values().map(Vec::len).sum::<usize>(),
        13
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn catalogue_primary_console_title_keeps_its_own_launch_over_a_generated_filename() {
    let root = testdir();
    let indexed = root.join("indexed");
    fs::create_dir(&indexed).unwrap();
    let files = [
        root.join("Quest.nes"),
        root.join("Quest Deluxe.nes"),
        indexed.join("Quest Deluxe.nes"),
    ];
    for (i, f) in files.iter().enumerate() {
        fs::write(f, [i as u8]).unwrap();
    }
    for order in [[0, 1, 2], [2, 1, 0]] {
        let c = Catalogue::ranked_games(order.iter().map(|&i| {
            (
                "NES".into(),
                "NES".into(),
                "Console".into(),
                row(
                    if i == 2 { "Quest Deluxe" } else { "Quest" },
                    Kind::Play(Launch::File(files[i].clone())),
                ),
            )
        }));
        let exported =
            Export::new(build(&c, &AtomicBool::new(false), &mut |_, _| {}).unwrap()).unwrap();
        for (name, expected) in [
            ("Quest", 0),
            ("Quest Deluxe", 2),
            ("Quest (Quest Deluxe)", 1),
        ] {
            assert_eq!(
                exported.lookup("NES", name).map(|idx| order[idx]),
                Some(expected),
                "{name}"
            );
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn indexed_group_names_and_normal_arcade_timing_beat_generated_aliases() {
    let root = testdir();
    let mut rows = Vec::new();
    for (system, title, dir, file) in [
        ("NES", "Quest", "one", "Quest.nes"),
        ("NES", "Quest", "one", "Quest Deluxe.nes"),
        ("NES", "Quest Deluxe", "two", "Quest Deluxe A.nes"),
        ("NES", "Quest Deluxe", "two", "Quest Deluxe B.nes"),
        (
            "Arcade",
            "Orbit Pilot",
            "_alternatives",
            "Orbit Pilot (480i).mra",
        ),
        (
            "Arcade",
            "Orbit Pilot",
            "arcade",
            "Orbit Pilot (Other Maker).mra",
        ),
    ] {
        let p = root.join(dir).join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"game").unwrap();
        rows.push((
            system.into(),
            system.into(),
            String::new(),
            row(title, Kind::Play(Launch::File(p))),
        ));
    }
    let c = Catalogue::ranked_games(rows.into_iter());
    let e = Export::new(build(&c, &AtomicBool::new(false), &mut |_, _| {}).unwrap()).unwrap();
    assert!(e.lookup("NES", "Quest Deluxe").is_none());
    assert_eq!(e.lookup("NES", "Quest (Quest Deluxe)"), Some(1));
    assert_eq!(e.lookup("NES", "Quest Deluxe A"), Some(2));
    assert_eq!(e.lookup("Arcade", "Orbit Pilot"), Some(5));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn listed_regular_files_match_full_checks_without_trusting_links_or_missing_games() {
    use std::os::unix::fs::symlink;
    let root = testdir();
    let flat = fs::canonicalize(&root).unwrap().join("Card");
    fs::create_dir(&flat).unwrap();
    let file = flat.join("Orbit.nes");
    let archive = flat.join("Games.zip");
    for p in [&file, &archive] {
        fs::write(p, b"indexed file").unwrap();
    }
    let real = root.join("External.nes");
    fs::write(&real, b"other game").unwrap();
    let hard = root.join("Other name.nes");
    fs::hard_link(&real, &hard).unwrap();
    let linked = flat.join("Organised.nes");
    symlink(&file, &linked).unwrap();
    let outside = flat.join("External link.nes");
    symlink(&real, &outside).unwrap();
    let broken = flat.join("Broken.nes");
    symlink(flat.join("Removed.nes"), &broken).unwrap();
    let missing = flat.join("Not installed.nes");
    let paths: HashSet<_> = [
        &file, &archive, &real, &hard, &linked, &outside, &broken, &missing,
    ]
    .into_iter()
    .cloned()
    .collect();
    let stop = AtomicBool::new(false);
    let reference = resolve_entries(paths.clone(), &stop, &[], &mut |_, _| {}).unwrap();
    let mut seen = Vec::new();
    let checked = resolve_entries(
        paths.clone(),
        &stop,
        std::slice::from_ref(&flat),
        &mut |n, t| seen.push((n, t)),
    )
    .unwrap();
    assert_eq!(reference.len(), 6);
    assert_eq!(checked.len(), reference.len());
    for (p, v) in &reference {
        let current = &checked[p];
        assert!(v.id == current.id && v.stem == current.stem && v.link == current.link);
    }
    assert!(checked[&file].id == checked[&linked].id);
    assert!(checked[&real].id == checked[&hard].id && checked[&real].id == checked[&outside].id);
    assert!(!checked.contains_key(&missing) && !checked.contains_key(&broken));
    let total = seen[0].1;
    assert_eq!(seen, [(0, total), (1, total), (total, total)]);
    let stopped = resolve_entries(paths, &stop, &[flat], &mut |_, _| {
        stop.store(true, Ordering::Relaxed)
    });
    assert!(matches!(stopped,Err(e) if e=="Request cancelled."));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn physical_targets_are_stable_for_links_and_case_aliases() {
    use std::os::unix::fs::symlink;
    let root = testdir();
    let games = root.join("Games");
    fs::create_dir(&games).unwrap();
    let game = games.join("Orbit.mra");
    fs::write(&game, b"disk").unwrap();
    let alias = root.join("Organised Orbit.mra");
    symlink(&game, &alias).unwrap();
    let directory_alias = root.join("Organised");
    symlink(&games, &directory_alias).unwrap();
    let other_case = games.join("oRBiT.mra");
    let case_distinct = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&other_case)
    {
        Ok(_) => true,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => false,
        Err(e) => panic!("{e}"),
    };
    let hard = games.join("Linked.mra");
    fs::write(&hard, b"another disk").unwrap();
    let second = root.join("Other hardlink name.mra");
    fs::hard_link(&hard, &second).unwrap();
    let paths = [
        game.clone(),
        alias.clone(),
        directory_alias.join("Orbit.mra"),
        other_case.clone(),
        hard.clone(),
        second.clone(),
    ];
    let cancelled = AtomicBool::new(false);
    let first = resolve(paths.iter().cloned().collect(), &cancelled, &mut |_, _| {}).unwrap();
    let second_read = resolve(
        paths.iter().rev().cloned().collect(),
        &cancelled,
        &mut |_, _| {},
    )
    .unwrap();
    // MiSTer's exFAT directory iterator can emit a new inode on every read of an
    // unchanged ordinary file. Never use those numbers to identify the launch.
    assert!(matches!(first[&game].id, FileId::Path(_)));
    assert!(
        first[&alias].id == first[&game].id
            && first[&directory_alias.join("Orbit.mra")].id == first[&game].id
    );
    assert!(first[&alias].link && !first[&game].link);
    assert_eq!(first[&other_case].id != first[&game].id, case_distinct);
    assert!(first[&hard].id == first[&second].id && first[&hard].id != first[&game].id);
    for p in paths {
        assert!(first[&p].id == second_read[&p].id);
    }
    fs::remove_dir_all(root).unwrap();
}
